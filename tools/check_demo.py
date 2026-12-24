"""Windows release smoke test. Run only against a disposable local demo."""

import os
import queue
import re
import socket
import subprocess
import threading
import time
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]


class Console:
    def __init__(self, script, *args, env):
        self.process = subprocess.Popen(
            ["cmd.exe", "/d", "/c", script, *args], cwd=ROOT,
            env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            creationflags=subprocess.CREATE_NO_WINDOW,
        )
        self.lines = queue.Queue()
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        for line in self.process.stdout:
            self.lines.put(line)
        self.lines.put(None)

    def wait_for(self, expression, timeout=18):
        deadline = time.monotonic() + timeout
        while True:
            line = self.lines.get(timeout=max(0, deadline - time.monotonic()))
            if line is None:
                raise RuntimeError(f"Console exited before {expression!r}")
            match = re.search(expression, line)
            if match:
                return match

    def send(self, data):
        self.process.stdin.write(data + b"\n")
        self.process.stdin.flush()

    def close(self):
        if self.process.poll() is None:
            # Only stop the command tree created by this test.
            subprocess.run(["taskkill.exe", "/PID", str(self.process.pid), "/T", "/F"],
                           capture_output=True, creationflags=subprocess.CREATE_NO_WINDOW)
            self.process.wait(timeout=10)


def main():
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]
    env = dict(os.environ, RIPPLE_IP="127.0.0.1", RIPPLE_PORT=str(port),
               RIPPLE_DEMO_ALLOW_PIPE="1", RIPPLE_CA="")
    sessions = []
    try:
        server = Console("launch_server.cmd", env=env)
        sessions.append(server)
        server.wait_for(b"Ripple listening on")
        probe = Console("launch_client_local.cmd", "probe", env=env)
        try:
            probe.wait_for(rb"Ripple v1 .*Ping")
            if probe.process.wait(timeout=10):
                raise RuntimeError("Local probe failed")
        finally:
            probe.close()
        for name in ("Alice", "Bob"):
            client = Console("launch_client_local.cmd", name, env=env)
            sessions.append(client)
            code = server.wait_for(name.encode() + rb" verification code: (\d{6})").group(1)
            if code != b"123456":
                raise RuntimeError(f"Unexpected demo code for {name}")
            if name == "Alice":
                client.send(b"000000")
                client.wait_for(b"Invalid or expired code")
            client.send(code)
            client.wait_for(b"Logged in as " + name.encode())
            print(name + " signed in", flush=True)
        _, alice, bob = sessions
        greeting = "Hello, Bob! 你好 👋".encode("utf-8")
        alice.send(greeting)
        bob.wait_for(b"Alice: " + re.escape(greeting))
        bob.send(b"reply from Bob")
        alice.wait_for(b"Bob: reply from Bob")
        for client in (alice, bob):
            client.send(b"/quit")
            client.wait_for(b"Signed out")
            if client.process.wait(timeout=10):
                raise RuntimeError("Bad client exit status")
        print("Local server and client launchers, probe, code retry, both sign-ins, Unicode chat and logouts passed.")
    finally:
        for console in reversed(sessions):
            console.close()


if __name__ == "__main__":
    main()
