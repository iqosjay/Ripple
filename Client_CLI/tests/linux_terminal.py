"""WSL side of check_linux.py. Only the disposable loopback identity travels over stdin."""

from contextlib import contextmanager
import os
from pathlib import Path
import pty
import secrets
import select
import subprocess
import sys
import tempfile
import termios
import time
import traceback
import wave


def until(fd, marker, keys=b""):
    if keys:
        os.write(fd, keys)
    deadline = time.monotonic() + 10
    output = bytearray()
    while marker.encode() not in output:
        remaining = deadline - time.monotonic()
        if remaining <= 0 or not select.select([fd], [], [], remaining)[0]:
            raise TimeoutError("Terminal did not reach expected screen")
        chunk = os.read(fd, 65536)
        if not chunk:
            raise EOFError("Terminal closed early")
        output.extend(chunk)
    return output.partition(marker.encode())[0].decode("utf-8", errors="replace")


def attachments(master, home):
    # Exercise the path editor with spaces and Unicode in a terminal without a GUI.
    original = home / "测试 audio.wav"
    saved = home / "saved.wav"
    with wave.open(str(original), "wb") as audio:
        audio.setnchannels(1)
        audio.setsampwidth(2)
        audio.setframerate(8000)
        audio.writeframes(bytes(16000))
    until(master, "Enter 发送附件", b"\x0f")
    until(master, "[音频]", b"\x1b[200~" + original.name.encode() + b"\x1b[201~\r")
    until(master, "S 另存", b"\x1b[17~")
    until(master, "没有图形桌面", b"\r")
    until(master, "Enter 保存", b"s")
    until(master, "附件已保存", saved.name.encode() + b"\r")
    assert saved.read_bytes() == original.read_bytes()
    assert saved.stat().st_mode & 0o777 == 0o600
    until(master, "Enter 保存", b"s")
    until(master, "无法保存附件", saved.name.encode() + b"\r")
    assert saved.read_bytes() == original.read_bytes()
    until(master, "F6 预览", b"\x1b")


@contextmanager
def terminal(command, env):
    master, slave = pty.openpty()
    try:
        termios.tcsetwinsize(slave, (28, 110))
        # Give crossterm a controlling terminal as well as interactive stdin and stdout.
        with subprocess.Popen(command, env=env, cwd=env["HOME"], pass_fds=(slave,),
                              preexec_fn=lambda: os.login_tty(slave)) as cli:
            try:
                yield master
                assert cli.wait(timeout=5) == 0
            finally:
                if cli.poll() is None:
                    cli.kill()
    finally:
        os.close(slave)
        os.close(master)


def interactive(command, env, member):
    with terminal(command, env) as master:
        initial = until(master, "Select a chat")
        assert "Session restored." in initial
        assert "Terminal Peer" in initial and "Loopback" in initial
        until(master, "Settings   /   Language", b"\x1b[18~")
        until(master, "设置   /   语言", b"\x1b[B\x1b[B\r")
        until(master, "选择一个会话", b"\x1b")
        until(master, "修改 · 昵称", b"\x1bOS\r")
        until(master, "LinuxCrop", b"\x15LinuxCrop")
        until(master, "邮箱", b"\x1b")
        until(master, "选择一个会话", b"\x1b")
        print("ready", flush=True)
        if not select.select([sys.stdin], [], [], 40)[0] or sys.stdin.buffer.readline().strip() != b"continue":
            raise RuntimeError("Windows login did not finish")
        # Ignore any earlier redraws queued while Windows was writing a draft.
        contacts = until(master, "Enter 和好友聊天", b"\x1bOR").rsplit("\x1b[2J", 1)[-1]
        assert "联系人与好友申请" in contacts
        until(master, "选择一个会话", b"\x1b")
        # SGR coordinates use one-based cells. Click search, paste and select the sole match.
        until(master, "terminal", b"\x1b[<0;6;3M\x1b[<0;6;3m\x1b[200~terminal\x1b[201~")
        chat = until(master, "Enter 发送", b"\x1b[<0;6;5M\x1b[<0;6;5m").rsplit("\x1b[2J", 1)[-1]
        assert f"#{member}" in chat and "Linux private" in chat
        assert "Loopback" in chat and "端到端加密" in chat
        until(master, "Tab 返回聊天", b"\t")
        assert "Linux private" in until(master, "Enter 发送", b"\t")
        until(master, "已发送", b" PTY\r")
        attachments(master, Path(env["HOME"]))
        until(master, "Tab 返回聊天", b"\x1b")
        until(master, "关闭 Ripple 并保留登录状态", b"q")
        until(master, "已关闭，下次将自动登录。", b"\r")


def type_secret(master, value, *, masked=True):
    # The label is flushed just before the input thread switches off echo.
    deadline = time.monotonic() + 3
    while termios.tcgetattr(master)[3] & termios.ECHO:
        if time.monotonic() > deadline:
            raise AssertionError("Secret input still echoed")
        time.sleep(0.01)
    if masked:
        # Feedback must arrive before Enter. Backspace erases exactly one mask.
        assert until(master, "\b \b", b"x\x7f").endswith("*")
        assert until(master, "*" * len(value), value) == ""
        os.write(master, b"\r")
    else:
        os.write(master, value + b"\r")


def signup_and_reset(command, env):
    address = secrets.token_hex(12).encode() + b"@example.test"
    for action in (b"r", b"f"):
        with terminal(command, env) as master:
            password = secrets.token_urlsafe(24).encode()
            until(master, "[R] Register")
            until(master, "Email: ", action + b"\r")
            until(master, "New password (", address + b"\r")
            type_secret(master, password)
            assert password.decode() not in until(master, "Confirm password: ")
            type_secret(master, password)
            assert password.decode() not in until(master, "Verification code: ")
            print("mail", flush=True)
            code = sys.stdin.buffer.readline().strip()
            assert len(code) == 6 and code.isdigit()
            type_secret(master, code, masked=False)
            if action == b"r":
                reply = until(master, "[B] Back")
                assert "Registered" in reply and code.decode() not in reply
                assert "*" not in reply.partition("Registered")[0]
                os.write(master, b"\r")
            else:
                reply = until(master, "Password: ")
                assert "Password reset." in reply and code.decode() not in reply and "*" not in reply
                type_secret(master, password)
            screen = until(master, "Select a chat")
            assert "Signed in." in screen and password.decode() not in screen
            until(master, "Sign out and remove", b"l")
            until(master, "Signed out.", b"\r")


def exercise(command, env, uid, member, group):
    email = sys.stdin.buffer.readline().strip()
    password = sys.stdin.buffer.readline().strip()
    assert email.endswith(b"@example.test") and password

    def lines(commands, login=False):
        credentials = b"\n" + email + b"\n" + password + b"\n" if login else b""
        result = subprocess.run(command, env=env, cwd=env["HOME"], input=credentials + commands.encode(),
                                capture_output=True, timeout=20)
        assert result.returncode == 0 and password not in result.stdout + result.stderr
        return result.stdout.decode("utf-8")

    output = lines(f"/profile\n/chat {member}\n/draft Linux private\n/back\n"
                   f"/group {group}\n/draft Linux group\n/back\n/quit\n", login=True)
    assert "Signed in." in output and "Closed. Session saved." in output
    assert f"Account #{uid}" in output and "Loopback profile" in output
    assert "📞 语音通话  00:" in output and "📹 视频通话  已拒绝" in output
    assert f"Draft #{member}  Linux private" in output and f"Draft #{group}  Linux group" in output
    session, = Path(env["XDG_STATE_HOME"]).glob("ripple/cli/layer1/*.session")
    key, = Path(env["XDG_CONFIG_HOME"]).glob("ripple/cli/layer1/*.key")
    for path in (session, key):
        assert path.is_file() and not path.is_symlink() and path.stat().st_mode & 0o777 == 0o600
        assert path.parent.stat().st_mode & 0o777 == 0o700
    interactive(command, env, member)
    output = lines(f"/profile\n/group {group}\n/draft\n/send\n/back\n/logout\n")
    assert "Session restored." in output and f"Account #{uid}" in output and "Loopback profile" in output
    assert f"Draft #{group}  Windows group" in output and "Signed out." in output
    assert not session.exists() and not key.exists()
    output = lines("q\n")
    assert "[Enter] Sign in" in output and "Session restored." not in output


def main():
    if not __debug__:
        raise RuntimeError("Assertions must be enabled")
    port, ca, uid, member, group, *override = sys.argv[1:]
    binary = Path(override[0]) if override else (
        Path.home() / ".cache/ripple-linux-cli/target/x86_64-unknown-linux-musl/release/ripple-cli")
    assert binary.is_absolute() and binary.is_file() and Path(ca).is_file()
    command = [binary, "login", "--server", f"127.0.0.1:{int(port)}", "--ca", ca]
    os.umask(0o077)
    with tempfile.TemporaryDirectory(prefix="ripple-linux-", dir="/tmp") as home:
        env = dict(PATH="/usr/bin:/bin", HOME=home, LANG="C.UTF-8", TERM="xterm-256color")
        for key in ("XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME", "XDG_RUNTIME_DIR"):
            path = Path(home) / key.lower()
            path.mkdir(mode=0o700)
            env[key] = str(path)
        exercise(command, env, int(uid), int(member), int(group))
        language = Path(env["XDG_CONFIG_HOME"]) / "ripple/cli/language"
        assert language.read_text() == "zh-CN" and language.stat().st_mode & 0o777 == 0o600
        language.write_text("en")
        signup_and_reset(command, env)
    print("done")


if __name__ == "__main__":
    try:
        main()
    except Exception as error:
        # Keep credentials, command output and terminal contents out of diagnostics.
        steps = traceback.extract_tb(error.__traceback__)
        print("failed", type(error).__name__, *(s.lineno for s in steps if s.filename == __file__))
        sys.exit(1)
