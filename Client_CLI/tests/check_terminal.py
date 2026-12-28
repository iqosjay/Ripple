"""Exercise the email CLI with pywinpty and pyte in an isolated Windows terminal."""

import contextlib
import os
from pathlib import Path
import queue
import sys
import threading
import time
import uuid

from pyte import Stream, Screen
from winpty import PtyProcess

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from check_email import main, register


def exercise(server, connect, listener, *, binaries, folder, tls):
    with contextlib.ExitStack() as stack:
        port = stack.enter_context(server())
        first = stack.enter_context(connect(port))
        peer = stack.enter_context(connect(port))
        owner, address, secret = register(first, listener)
        member, _, _ = register(peer, listener)
        request = first.call("request_contact", target_id=member, operation_id=uuid.uuid4().bytes)
        peer.call("decide_contact", application_id=request.contact.application_id, accept=True,
                  operation_id=uuid.uuid4().bytes)
        direct = (max(owner, member) << 32) | min(owner, member)
        peer.call("send_message", conversation_id=direct, client_message_id=uuid.uuid4().bytes,
                  body={"text": {"text": "from peer"}})
        cli = PtyProcess.spawn(
            [str(binaries / "ripple-cli.exe"), "login", "--server", f"127.0.0.1:{port}",
             "--ca", str(tls / "ca.pem")],
            cwd=str(folder),
            env=dict(os.environ, LOCALAPPDATA=str(folder / "windows")),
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
            elif wanted in "".join(line.rstrip() for line in screen.display):
                return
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

        check("Sign in")
        check("Email:", "\r")
        check("Password:", address.decode() + "\r")
        check("我的群聊", secret.decode() + "\r")
        del secret
        check("1 未读", "\t")
        # EchoBot can precede the human contact. Open the row carrying the unread message.
        friends = [line for line in screen.display if "已是好友" in line]
        unread = next(i for i, line in enumerate(friends) if "1 未读" in line)
        check("from peer", "\x1b[B" * unread + "\r")
        check(f"#{member}")
        peer.call("send_message", conversation_id=direct, client_message_id=uuid.uuid4().bytes,
                  body={"text": {"text": "while reading"}})
        check("while reading")
        check("from terminal", "from terminal\r")
        check("已发送")
        history = peer.call("get_history", conversation_id=direct).messages
        assert len(history) == 3 and all(row.author_summary.read == 1 for row in history[:2])
        assert history[2].body.text.text == "from terminal"
        check("联系人与好友申请", "\x1b")
        check("邮箱", "\t")
        check("退出登录并移除", "l")
        check("igned out.", "\r")
        thread.join(timeout=3)
        print("Terminal login, unread count, chat, read receipt, profile and logout passed.")


if __name__ == "__main__":
    main(exercise)
