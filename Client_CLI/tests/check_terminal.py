"""Exercise the email CLI with pywinpty and pyte in an isolated Windows terminal."""

import contextlib
import os
from pathlib import Path
import queue
import subprocess
import sys
import threading
import time
import uuid

from pyte import Stream, Screen
from winpty import PtyProcess

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from check_email import main, receive, register


def exercise(server, connect, listener, *, binaries, folder, tls):
    with contextlib.ExitStack() as stack:
        port = stack.enter_context(server())
        first = stack.enter_context(connect(port))
        peer = stack.enter_context(connect(port))
        owner, address, secret = register(first, listener)
        member, peer_email, peer_secret = register(peer, listener)
        request = first.call("request_contact", target_id=member, operation_id=uuid.uuid4().bytes)
        peer.call("decide_contact", application_id=request.contact.application_id, accept=True,
                  operation_id=uuid.uuid4().bytes)
        direct = (max(owner, member) << 32) | min(owner, member)
        command = [str(binaries / "ripple-cli.exe"), "login", "--server", f"127.0.0.1:{port}",
                   "--ca", str(tls / "ca.pem")]

        def peer_chat(commands, *, login=False):
            # Use the real sender after the terminal has enrolled its device key.
            prefix = b"\n" + peer_email + b"\n" + peer_secret + b"\n" if login else b""
            data = prefix + f"/chat {owner}\n{commands}\n/quit\n".encode()
            result = subprocess.run(command, cwd=folder, env=dict(os.environ, LOCALAPPDATA=str(folder / "peer")),
                                    input=data, capture_output=True, timeout=20, check=True)
            assert peer_secret not in result.stdout + result.stderr
            assert (b"Signed in." if login else b"Session restored.") in result.stdout
            return result.stdout

        env = dict(os.environ, LOCALAPPDATA=str(folder / "windows"))
        cli = PtyProcess.spawn(command, cwd=str(folder), env=env, dimensions=(26, 96))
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

        def check(wanted, keys=None, timeout=7, *, prompt=False):
            def visible():
                if prompt:
                    return screen.display[screen.cursor.y].rstrip() == wanted
                return wanted in "".join(line.rstrip() for line in screen.display)

            if keys:
                cli.write(keys)
            elif visible():
                return ""
            output = ""
            until = time.monotonic() + timeout
            while time.monotonic() < until:
                try:
                    piece = out.get(timeout=0.15)
                except queue.Empty:
                    continue
                if piece is None:
                    break
                output += piece
                stream.feed(piece)
                if visible():
                    return output
            raise AssertionError(f"Terminal did not display {wanted!r}")

        def masked(label, password):
            # Observe the active line before Enter so a static mask cannot satisfy the test.
            check(label + " *", "x", prompt=True)
            check(label, "\x7f", prompt=True)
            output = check(label + " " + "*" * len(password), password, prompt=True)
            assert password not in output

        check("Sign in")
        signup = f"{uuid.uuid4().hex}@example.test"
        for action in ("r", "f"):
            password = uuid.uuid4().hex
            check("Email:", action + "\r", prompt=True)
            label = "New password (15-128 characters):"
            check(label, signup + "\r", prompt=True)
            masked(label, password)
            confirmation = check("Confirm password:", "\r", prompt=True)
            masked("Confirm password:", password)
            verification = check("Verification code:", "\r", prompt=True)
            assert password not in confirmation + verification
            code = receive(listener)
            if action == "r":
                reply = check("[Enter] Sign in    [B] Back >", code + "\r", prompt=True)
                # The registration summary contains a fixed mask after the OTP prompt.
                assert "*" not in reply.partition("Registered")[0]
                check(">", "b\r", prompt=True)
            else:
                reply = check("Password:", code + "\r", prompt=True)
                assert "*" not in reply
                check(">", "\r", prompt=True)
            assert code not in reply and password not in reply

        check("Email:", "\r", prompt=True)
        check("Password:", address.decode() + "\r", prompt=True)
        masked("Password:", secret.decode())
        signed_in = check("我的群聊", "\r")
        assert secret.decode() not in signed_in
        del secret
        peer_chat("/send from peer", login=True)
        check("1 未读", "\t")
        # EchoBot can precede the human contact. Open the row carrying the unread message.
        friends = [line for line in screen.display if "已是好友" in line]
        unread = next(i for i, line in enumerate(friends) if "1 未读" in line)
        check("from peer", "\x1b[B" * unread + "\r")
        check(f"#{member}")
        peer_chat("/send while reading")
        check("while reading")
        check("from terminal", "from terminal\r")
        check("已发送")
        history = peer.call("get_history", conversation_id=direct).messages
        assert len(history) == 3 and all(row.author_summary.read == 1 for row in history[:2])
        assert all(row.body.has("sealed") for row in history)
        assert b"from terminal" not in history[2].body.sealed.ciphertext
        assert b"from terminal" in peer_chat("/back")
        check("联系人与好友申请", "\x1b")
        check("邮箱", "\t")
        check("退出登录并移除", "l")
        check("igned out.", "\r")
        thread.join(timeout=3)
        # A piped sign-in must accept the reset password without emitting any feedback.
        result = subprocess.run(command, cwd=folder, env=env, input=f"\n{signup}\n{password}\n/logout\n".encode(),
                                capture_output=True, timeout=15)
        assert result.returncode == 0 and b"Signed in." in result.stdout and b"Signed out." in result.stdout
        assert password.encode() not in result.stdout + result.stderr and b"*" not in result.stdout + result.stderr
        print("Windows PTY masks, backspace, silent codes, signup, reset, login, chat, logout and piped input passed.")


if __name__ == "__main__":
    main(exercise)
