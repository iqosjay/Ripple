"""Exercise keyboard navigation and media in a Windows pseudo-terminal.

Run from the repository root with pywinpty and pyte, using the local Release binaries.
"""

import contextlib
import os
from pathlib import Path
import queue
import socket
import sys
import tempfile
import threading
import time

from pyte import Stream, Screen
from winpty import PtyProcess

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
import check_demo
from check_mysql import single_pixel_jpeg


def main():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    env = dict(
        os.environ,
        RIPPLE_IP="127.0.0.1",
        RIPPLE_PORT=str(port),
        RIPPLE_STORAGE="memory",
        RIPPLE_DEMO_ALLOW_PIPE="1",
        RIPPLE_CA="",
    )
    with contextlib.ExitStack() as stack:
        temp = Path(stack.enter_context(tempfile.TemporaryDirectory()))
        (temp / "image.jpg").write_bytes(single_pixel_jpeg())
        server = stack.enter_context(contextlib.closing(check_demo.Console("launch_server.cmd", env=env)))
        server.wait_for(b"Ripple listening on")
        bob = stack.enter_context(
            contextlib.closing(check_demo.Console("launch_client_local.cmd", "Bob", env=env))
        )
        bob.send(server.wait_for(rb"Bob verification code: (\d{6})").group(1))
        bob.wait_for(b"Logged in as Bob")
        bob.send(b"live example")
        bob.wait_for(b"Bob: live example")
        cli = PtyProcess.spawn(
            [
                str(Path("target/release/ripple-cli.exe").resolve()),
                "demo",
                "--user",
                "Alice",
                "--ca",
                str(Path(".local/smoke-tls/ca.pem").resolve()),
                "--server",
                f"127.0.0.1:{port}",
            ],
            cwd=str(temp),
            env=env,
            dimensions=(26, 96),
        )
        stack.callback(cli.close, True)
        out = queue.Queue()

        def capture():
            try:
                while True:
                    out.put(cli.read(2048))
            except (EOFError, OSError):
                out.put(None)

        thread = threading.Thread(target=capture, daemon=True)
        thread.start()
        screen = Screen(96, 26)
        stream = Stream(screen)

        def check(wanted, keys=None, timeout=7):
            if keys:
                cli.write(keys)
            until = time.monotonic() + timeout
            while time.monotonic() < until:
                try:
                    piece = out.get(timeout=0.15)
                except queue.Empty:
                    continue
                if piece is None:
                    break
                stream.feed(piece)
                if wanted in "".join(line.rstrip() for line in screen.display):
                    return
            raise AssertionError(f"Terminal did not display {wanted!r}")

        code = server.wait_for(rb"Alice verification code: (\d{6})").group(1)
        check("Verification code")
        check("最近会话", code.decode() + "\r")
        del code
        if not any("1 未读" in line for line in screen.display):
            check("1 未读")
        check("查看资料", "\t")
        check("发消息", "\r")
        check("live example", "\r")
        bob.wait_for(b"#1 read", timeout=5)
        bob.send(b"follow-up")
        bob.wait_for(b"#2 read", timeout=5)
        print("Unread, contacts, peer detail, chat visibility and read receipts passed.")
        check("hello from terminal", "hello from terminal\r")
        bob.wait_for(b"Alice: hello from terminal")
        check("撤回", "\x1b[A")
        check("为双方撤回", "u")
        check("已为双方撤回", "\r")
        bob.wait_for(b"#3 deleted")
        check("最近会话", "\x1b")
        check("查看资料", "\t")
        check("上传头像", "\t")
        check("/nick", "n")
        check("确认执行", "NewName\r")
        check("资料已更新", "\r")
        check("/avatar", "a")
        check("使用这张头像", "image.jpg\r")
        check("资料已更新", "\r")
        bob.send(b"/photo peer " + str(temp / "new.jpg").encode())
        bob.wait_for(b"Saved avatar")
        assert (temp / "new.jpg").read_bytes().startswith(b"\xff\xd8")
        print("Interactive unsend, nickname edit and avatar preview, upload and download passed.")
        check("最近会话", "\x1b")
        check("live example", "\r")
        check("确认执行", "/send image.jpg\r")
        cli.write("\r")
        bob.wait_for(rb"NewName: \[#4 Image", timeout=6)
        check("Image 1x1")
        check("撤回", "\x1b[A")
        check("服务器副本", "\x1b[3~")
        check("已从我的设备", "\r")
        bob.send(b"/save 4 " + str(temp / "retained.jpg").encode())
        bob.wait_for(b"Saved attachment #4")
        assert (temp / "retained.jpg").is_file()
        check("确认执行", "/quit\r")
        # ConPTY can reflow the first glyph as it restores the normal screen buffer.
        check("igned out.", "\r")
        thread.join(timeout=3)
        bob.send(b"/quit")
        bob.wait_for(b"Signed out")
        print("Interactive photo sending, self-delete, retained peer copy and clean logout passed.")


if __name__ == "__main__":
    main()
