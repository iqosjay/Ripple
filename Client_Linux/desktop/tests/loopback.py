"""Test the prebuilt Linux desktop bridge over mirrored WSL networking.

Run from the Windows checkout with --mysql-bin and --binaries. The default
bridge is ~/.cache/ripple-linux-cli/target/debug/ripple-desktop-linux in WSL.
Set RIPPLE_TEST_LINUX_DESKTOP to override its Linux path. An optional Python
smoke test in RIPPLE_TEST_LINUX_GUI runs under Xvfb with two synthetic friends.
Set RIPPLE_TEST_LINUX_GUI_ONLY=1 to run only that smoke test.
"""

import base64
from contextlib import contextmanager
import json
import os
from pathlib import Path
import queue
import re
import secrets
import signal
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
import traceback
import wave


class Bridge:
    def __init__(self, process):
        self.process = process
        self.seq = 0
        self.pending = []
        self.lines = queue.Queue()
        self.secrets = set()
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        for line in self.process.stdout:
            self.lines.put(line)
        self.lines.put(None)

    def event(self, kind, matches=lambda event: True):
        # A push can arrive while the frontend is still waiting for the command result.
        deadline = time.monotonic() + 15
        while True:
            for index, event in enumerate(self.pending):
                if event["event"] == kind and matches(event):
                    return self.pending.pop(index)
            line = self.lines.get(timeout=max(0, deadline - time.monotonic()))
            if line is None:
                raise EOFError("Desktop bridge closed")
            assert not any(secret in line for secret in self.secrets)
            self.pending.append(json.loads(line))

    def call(self, op, *, expect=True, **fields):
        self.seq += 1
        if "password" in fields:
            self.secrets.add(fields["password"].encode())
        request = dict(op=op, seq=self.seq, **fields)
        self.process.stdin.write(json.dumps(request, ensure_ascii=False).encode() + b"\n")
        self.process.stdin.flush()
        result = self.event("result")
        assert result["seq"] == self.seq and result["op"] == op
        assert result["ok"] is expect and (expect or result["error"])
        return result

    def auth(self, state):
        assert self.event("auth")["state"] == state

    def login(self, account):
        self.auth("login")
        self.call("login", email=account["email"], password=account["password"])
        self.auth("ready")
        assert self.event("home")["me"]["id"] == account["uid"]

    def contact(self, uid, state):
        def find(event):
            return next((c for c in event["contacts"] if c["id"] == uid and c["state"] == state), None)

        return find(self.event("home", find))

    def message(self, room, kind):
        def find(event):
            if event["room"] == room:
                return next((m for m in event["messages"] if m["kind"] == kind), None)

        return find(self.event("history", find))


@contextmanager
def bridge(env):
    with subprocess.Popen([env["RIPPLE_TEST_LINUX_DESKTOP"]], cwd=env["HOME"], env=env,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL) as process:
        try:
            client = Bridge(process)
            yield client
            client.call("quit")
            assert process.wait(timeout=8) == 0
        finally:
            if process.poll() is None:
                process.kill()


def environment(home, config):
    home.mkdir(mode=0o700)
    env = dict(PATH="/usr/bin:/bin", HOME=str(home), LANG="C.UTF-8",
               RIPPLE_TEST_CA=config["ca"], RIPPLE_TEST_PORT=str(config["port"]),
               RIPPLE_TEST_LINUX_DESKTOP=str(config["binary"]))
    for key in ("XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME", "XDG_RUNTIME_DIR", "TMPDIR"):
        path = home / key.lower()
        path.mkdir(mode=0o700)
        env[key] = str(path)
    return env


def check_debug_only(env):
    # Release builds ignore test overrides. Reject them without sending any login command.
    probe = subprocess.run([env["RIPPLE_TEST_LINUX_DESKTOP"]], cwd=env["HOME"],
                           env=dict(env, RIPPLE_TEST_PORT="0"), input=b"", capture_output=True,
                           check=True, timeout=10)
    event = json.loads(probe.stdout)
    assert event["event"] == "auth" and event["state"] == "login" and event["error"]


def signup(env):
    address = secrets.token_hex(16) + "@example.test"
    original, replacement = secrets.token_urlsafe(24), secrets.token_urlsafe(24)
    with bridge(env) as client:
        client.auth("login")
        for purpose, password in (("register", original), ("reset", replacement)):
            assert client.call("code", email=address, purpose=purpose)["retry"] > 0
            print("mail", flush=True)
            code = input()
            assert len(code) == 6 and code.isdigit()
            client.call(purpose, email=address, password=password, code=code)
        client.call("login", email=address, password=original, expect=False)
        client.call("login", email=address, password=replacement)
        client.auth("ready")
        assert client.event("home")["me"]["email"] == address
        client.call("logout")
        client.auth("login")


def media(home, sender, receiver, uid, member):
    source = home / "语音 file.wav"
    target = home / "保存 file.wav"
    with wave.open(str(source), "wb") as audio:
        audio.setparams((1, 2, 8000, 0, "NONE", "not compressed"))
        audio.writeframes(bytes(16000))
    sender.call("attach", room=member, path=str(source))
    item = receiver.message(uid, "audio")
    assert item["sender"] == uid and item["mime"] == "audio/wav"
    echo = sender.event("history", lambda e: e["room"] == member and
                        any(m["id"] == item["id"] for m in e["messages"]))
    assert [m["id"] for m in echo["messages"] if m["kind"] == "audio"] == [item["id"]]
    receiver.call("download", room=uid, id=item["id"], path=str(target))
    assert target.read_bytes() == source.read_bytes()
    target.write_bytes(b"keep")
    receiver.call("download", room=uid, id=item["id"], path=str(target), expect=False)
    assert target.read_bytes() == b"keep"


def approval(owner, applicant, member):
    room = owner.call("create", name="Desktop approval", description="Loopback")["room"]
    assert room < 0 and applicant.call("join", id=-room)["room"] == 0
    pending, = owner.call("applications", room=room)["applications"]
    assert pending["user"]["id"] == member
    owner.call("approve", room=room, id=pending["id"], accept=True)
    applicant.event("home", lambda e: any(r["room"] == room for r in e["rooms"]))


def conversations(home, config, env):
    owner, friend = config["owner"], config["friend"]
    uid, member, group = owner["uid"], friend["uid"], config["group"]
    with bridge(env) as sender, bridge(environment(home / "friend", config)) as receiver:
        sender.login(owner)
        receiver.login(friend)
        photo = home / "测试 photo.jpg"
        photo.write_bytes(bytes.fromhex(config["jpeg"]))
        sender.call("profile", name="Loopback", bio="Desktop", gender="Linux", path=str(photo))
        assert sender.event("home", lambda e: e["me"]["gender"] == "Linux")["me"]["bio"] == "Desktop"
        avatar = sender.event("avatar", lambda e: e["id"] == uid and e["data"])["data"]
        assert base64.b64decode(avatar, validate=True).startswith(b"\xff\xd8")
        assert sender.call("search", query=str(member))["user"]["id"] == member
        sender.call("request", id=member)
        sender.contact(member, "outgoing")
        application = receiver.contact(uid, "incoming")["application"]
        receiver.call("decide", id=application, accept=True)
        sender.contact(member, "friend")
        receiver.contact(uid, "friend")
        assert receiver.event("avatar", lambda e: e["id"] == uid and e["data"])["data"] == avatar
        sender.call("open", room=member)
        sender.call("typing", room=member, active=True)
        hint = receiver.event("chat_action", lambda e: e["room"] == uid)
        assert hint["action"] == 1 and 0 < hint["remaining_ms"] <= 6000
        sender.call("typing", room=member, active=False)
        idle = receiver.event("chat_action", lambda e: e["room"] == uid)
        assert idle["action"] == 0 and idle["remaining_ms"] == 0
        sender.call("send", room=member, text="Linux 🌊\n第二行")
        pending = sender.message(member, "text")
        assert pending["delivery"] == "发送中…" and isinstance(pending["id"], str)
        accepted = sender.message(member, "text")
        assert accepted["delivery"] == "已受理" and accepted["id"] == pending["id"]
        echoed = sender.event("history", lambda e: e["room"] == member and
                              any(isinstance(m["id"], int) for m in e["messages"]))
        confirmed, = echoed["messages"]
        assert confirmed["text"] == pending["text"] and "delivery" not in confirmed
        receiver.event("home", lambda e: any(r["room"] == uid and r["unread"] == 1 for r in e["rooms"]))
        receiver.call("open", room=uid)
        text = receiver.message(uid, "text")
        assert text["id"] == confirmed["id"]
        assert text["sender"] == uid and text["text"] == "Linux 🌊\n第二行"
        receiver.call("read", room=uid, ids=[text["id"]])
        media(home, sender, receiver, uid, member)
        assert receiver.call("join", id=group)["room"] == -group
        receiver.call("open", room=-group)
        receiver.call("send", room=-group, text="Group 🌊")
        sender.call("open", room=-group)
        received = sender.message(-group, "text")
        assert received["text"] == "Group 🌊"
        sender.call("read", room=-group, ids=[received["id"]])
        sender.call("draft", room=-group, text="Desktop draft")
        approval(sender, receiver, member)
        receiver.call("logout")
        receiver.auth("login")

    session, = Path(env["XDG_STATE_HOME"]).rglob("*.session")
    key, = Path(env["XDG_CONFIG_HOME"]).rglob("*.key")
    delivery, = session.parent.glob("delivery-*.db")
    assert "Linux 🌊".encode() not in delivery.read_bytes()
    with sqlite3.connect(f"file:{delivery}?mode=ro", uri=True) as db:
        assert db.execute("SELECT seq FROM progress").fetchone()[0] >= 1
        assert not db.execute("SELECT 1 FROM outbox").fetchall()
    assert all(path.stat().st_mode & 0o777 == 0o600 for path in (session, key))
    assert all(owner[k].encode() not in session.read_bytes() for k in ("email", "password"))
    with bridge(env) as restored:
        restored.auth("resuming")
        restored.auth("ready")
        assert restored.event("home")["me"]["id"] == uid
        restored.call("open", room=member)
        assert restored.message(member, "text")["text"] == "Linux 🌊\n第二行"
        restored.call("logout")
        restored.auth("login")
    assert not session.exists() and not key.exists()
    with bridge(env) as signed_out:
        signed_out.auth("login")


def smoke(script, env, owner, friend, group):
    env.update(RIPPLE_TEST_EMAIL=owner["email"], RIPPLE_TEST_PASSWORD=owner["password"],
               RIPPLE_TEST_UID=str(owner["uid"]), RIPPLE_TEST_PEER=str(friend["uid"]),
               RIPPLE_TEST_PEER_EMAIL=friend["email"], RIPPLE_TEST_PEER_PASSWORD=friend["password"],
               RIPPLE_TEST_GROUP=str(group), GSETTINGS_BACKEND="memory")
    command = ["xvfb-run", "-a", "python3", "-B", script]
    with subprocess.Popen(command, env=env, cwd=env["HOME"], start_new_session=True,
                          stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE) as gui:
        try:
            _, errors = gui.communicate(timeout=90)
        except subprocess.TimeoutExpired:
            # Do not leave the virtual display or its clients behind on a hung test.
            os.killpg(gui.pid, signal.SIGKILL)
            raise
        if gui.returncode:
            # Python tracebacks may contain secrets. Only propagate the failing source line numbers.
            frames = re.findall(rb'File "[^"]+", line (\d+)', errors)
            print("failed GTKSmoke", abs(gui.returncode), *(int(line) for line in frames))
            sys.exit(1)


def run_linux():
    config = json.loads(input())
    binary = config["binary"] or Path.home() / ".cache/ripple-linux-cli/target/debug/ripple-desktop-linux"
    config["binary"] = Path(binary).expanduser().resolve(strict=True)
    assert Path(config["ca"]).is_file() and 0 < config["port"] < 65536
    os.umask(0o077)
    with tempfile.TemporaryDirectory(prefix="ripple-desktop-", dir="/tmp") as folder:
        home = Path(folder)
        env = environment(home / "owner", config)
        check_debug_only(env)
        if not config["gui_only"]:
            signup(environment(home / "auth", config))
            conversations(home, config, env)
            print("verify", flush=True)
            assert input() == "verified"
        if config["gui"]:
            with bridge(environment(home / "gui-peer", config)) as peer:
                peer.login(config["friend"])
                smoke(config["gui"], environment(home / "gui", config),
                      config["owner"], config["friend"], config["group"])
                peer.call("open", room=config["owner"]["uid"])
                peer.event("history", lambda e: any(m["text"] == "涟音桌面\nHello, GTK!" for m in e["messages"]))
                peer.call("logout")
    print("done")


if __name__ == "__main__":
    if os.name == "nt":
        from windows_fixture import run
        run(__doc__)
    elif sys.argv[1:] == ["--fixture"] and not sys.stdin.isatty() and __debug__:
        try:
            run_linux()
        except Exception as error:
            frames = traceback.extract_tb(error.__traceback__)
            print("failed", type(error).__name__, *(f.lineno for f in frames if f.filename == __file__))
            sys.exit(1)
    else:
        raise SystemExit("Run this fixture from the Windows checkout with mirrored WSL networking.")
