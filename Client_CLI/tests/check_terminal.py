"""Exercise the email CLI with pywinpty and pyte in an isolated Windows terminal."""

import contextlib
import os
from pathlib import Path
import queue
import struct
import subprocess
import sys
import threading
import time
import uuid
import zlib

from pyte import Stream, Screen
from winpty import PtyProcess

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from check_email import main, receive, register
from check_groups import send


def sample_photo(path):
    def chunk(name, data):
        return (struct.pack(">I", len(data)) + name + data
                + struct.pack(">I", zlib.crc32(name + data)))

    header = struct.pack(">2I5B", 144, 72, 8, 2, 0, 0, 0)
    row = bytes([0]) + bytes([20, 40, 220]) * 72 + bytes([210, 60, 10]) * 72
    path.write_bytes(bytes.fromhex("89504e470d0a1a0a") + chunk(b"IHDR", header)
                     + chunk(b"IDAT", zlib.compress(row * 72)) + chunk(b"IEND", b""))


def exercise(server, connect, listener, *, binaries, folder, tls):
    with contextlib.ExitStack() as stack:
        port = stack.enter_context(server())
        first = stack.enter_context(connect(port))
        peer = stack.enter_context(connect(port))
        owner, address, secret = register(first, listener)
        member, peer_email, peer_secret = register(peer, listener)
        peer.call("update_profile", nickname="MarkerFox", operation_id=uuid.uuid4().bytes)
        request = first.call("request_contact", target_id=member, operation_id=uuid.uuid4().bytes)
        peer.call("decide_contact", application_id=request.contact.application_id, accept=True,
                  operation_id=uuid.uuid4().bytes)
        group = first.call("create_group", name="LagoonTeam", join_policy="JOIN_POLICY_OPEN",
                           operation_id=uuid.uuid4().bytes).group.group_id
        peer.call("join_group", group_id=group, operation_id=uuid.uuid4().bytes)
        send(peer, group, "reef tide")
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
        language = folder / "windows" / "Ripple" / "CLI" / "language"
        language.parent.mkdir(parents=True)
        language.write_text("en", encoding="ascii")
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

        def rows():
            # ConPTY can split a redraw between overwriting a wide glyph and its trailing
            # cell. pyte.display indexes the empty cell during that intermediate frame.
            return ["".join(screen.buffer[y][x].data for x in range(screen.columns))
                    for y in range(screen.lines)]

        def check(wanted, keys=None, timeout=7, *, prompt=False, absent=(), copies=1):
            def visible():
                if prompt:
                    return rows()[screen.cursor.y].rstrip() == wanted
                content = "\n".join(rows())
                return content.count(wanted) >= copies and not any(text in content for text in absent)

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
        signed_in = check("Select a chat", "\r")
        assert secret.decode() not in signed_in
        del secret
        check("Settings   /   Language", "\x1b[18~")
        for heading, tag in [("设置   /   语言", "zh-CN"), ("設定   /   語言", "zh-TW"),
                             ("設定   /   言語", "ja"), ("설정   /   언어", "ko")]:
            check(heading, "\x1b[B\r")
            assert language.read_text(encoding="ascii") == tag
        check("设置   /   语言", "\x1b[H\x1b[B\x1b[B\r")
        check("选择一个会话", "\x1b")
        check("LagoonTeam")
        check("reef tide")
        assert not peer.call("get_history", conversation_id=group).messages[-1].author_summary.read
        peer_chat("/send from peer", login=True)
        check("from peer")
        assert any("MarkerFox" in row and "[1]" in row for row in rows())
        assert not peer.call("get_history", conversation_id=direct).messages[-1].author_summary.read
        # Latest first; move between the unread private and group rows without opening either.
        check("› MarkerFox", "\x1b[H")
        check("› 群 · LagoonTeam", "\x1b[B")
        check("› MarkerFox", "\x1b[A")
        check("MarkerFox", "\x06marker", absent=("LagoonTeam",))
        check("端到端加密", "\r")
        check(f"#{member}")
        check("LagoonTeam")
        check("from peer", copies=2)
        assert any("MarkerFox" in row and row.index("MarkerFox") < 28 for row in rows())
        assert any("MarkerFox" in row and row.rindex("MarkerFox") >= 28 for row in rows())
        peer_chat("/send while reading")
        check("while reading", copies=2)
        check("from terminal", "from terminal")
        # Switching layout and focus must not discard a draft or send it to a different room.
        screen.resize(24, 64)
        cli.setwinsize(24, 64)
        check("from terminal", absent=("LagoonTeam",))
        check("LagoonTeam", "\t", absent=("端到端加密",))
        peer_chat("/send while hidden")
        check("[1]", copies=2)
        hidden = peer.call("get_history", conversation_id=direct).messages
        assert len(hidden) == 3 and not hidden[-1].author_summary.read
        check("端到端加密", "\t", absent=("LagoonTeam",))
        check("while hidden")
        screen.resize(24, 80)
        cli.setwinsize(24, 80)
        check("LagoonTeam")
        check("from terminal", copies=2)
        assert "端到端加密" in "".join(rows())
        check("非端到端加密", "\x06lagoon\r")
        check("reef tide", copies=2)
        check("from terminal", f"\x06{member}\r", copies=2, absent=("非端到端加密",))
        check("已发送", "\r")
        history = peer.call("get_history", conversation_id=direct).messages
        assert len(history) == 4 and all(row.author_summary.read == 1 for row in history[:3])
        assert all(row.body.has("sealed") for row in history)
        assert b"from terminal" not in history[-1].body.sealed.ciphertext
        assert b"from terminal" in peer_chat("/back")
        group_history = peer.call("get_history", conversation_id=group).messages
        assert len(group_history) == 1 and group_history[-1].author_summary.read == 1
        check("联系人与好友申请", "\x1bOR")
        check("邮箱", "\x1bOS")
        def profile():
            return first.call("get_profile").account.profile

        original = profile()
        check("修改 · 昵称", "\r")
        check("昵称需要", "\x15\r")
        check("DiscardMe", "DiscardMe")
        check("邮箱", "\x1b", absent=("修改 · 昵称", "DiscardMe"))
        assert profile() == original
        for label, field, value in [("昵称", "nickname", "Waterfall"), ("个签", "bio", "Ocean breeze"),
                                    ("性别", "gender", "Other")]:
            check(f"修改 · {label}", "\r" if field == "nickname" else "\x1b[B\r")
            check(value, "\x15" + value)
            check("资料已更新", "\r", absent=(f"修改 · {label}",))
            assert getattr(profile(), field) == value
        check("修改 · 头像", "\x1b[B\r")
        check("无法打开本地文件", "missing.jpg\r")
        sample_photo(folder / "photo test.png")
        check("x36 y0", '\x15"photo test.png"\r')
        check("x39 y0", "\x1b[C")
        check("63×63", "+")
        check("x36 y0", "r")
        check("邮箱", "\x1b", absent=("裁剪头像",))
        assert not profile().avatar_file_id
        check("图片路径", "\r")
        check("裁剪头像", "photo test.png\r")
        check("x33 y0", "\x1b[D")
        check("资料已更新", "\r", absent=("裁剪头像",))
        uploaded = profile()
        assert uploaded.avatar_file_id and uploaded.avatar.mime_type == "image/jpeg"
        assert (uploaded.nickname, uploaded.bio, uploaded.gender) == ("Waterfall", "Ocean breeze", "Other")
        jpeg = first.call("download_chunk", file_id=uploaded.avatar_file_id, user_id=owner, length=1024).data
        assert jpeg.startswith(b"\xff\xd8") and b"\xff\xc0\x00\x11\x08\x02\x00\x02\x00" in jpeg
        check("退出登录并移除", "l")
        check("退出登录。", "\r")
        thread.join(timeout=3)
        assert language.read_text(encoding="ascii") == "zh-CN"
        assert not list(language.parent.rglob("*.session"))
        # A piped sign-in must accept the reset password without emitting any feedback.
        result = subprocess.run(command, cwd=folder, env=env, input=f"\n{signup}\n{password}\n/logout\n".encode(),
                                capture_output=True, timeout=15)
        assert result.returncode == 0 and b"Signed in." in result.stdout and b"Signed out." in result.stdout
        assert password.encode() not in result.stdout + result.stderr and b"*" not in result.stdout + result.stderr
        print("Windows PTY masks, signup, reset, split view, search, resize, focus, drafts, reads, languages, profile edits, avatar crop, upload and logout passed.")


if __name__ == "__main__":
    if "--mysql-bin" in sys.argv:
        from check_calls import main as isolated
        isolated(exercise, __doc__)
    else:
        main(exercise)
