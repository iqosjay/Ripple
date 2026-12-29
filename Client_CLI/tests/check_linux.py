"""Exercise prebuilt Windows and Linux CLIs on an isolated MySQL/TLS server with mirrored WSL networking."""

from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from check_calls import main
from check_drafts import history, operation, snapshot
from check_email import receive, register

WSL = ["wsl.exe", "--distribution", os.environ.get("RIPPLE_TEST_WSL_DISTRO", "Ubuntu-26.04"), "--exec"]


def wsl_path(path):
    result = subprocess.run([*WSL, "wslpath", "-a", "-u", str(path.resolve(strict=True))],
                            capture_output=True, timeout=30, check=True)
    return result.stdout.decode("utf-8").strip()


def expect_status(output, status):
    if output.strip() == status:
        return
    failure = re.fullmatch(rb"failed ([A-Za-z]+)((?: [0-9]+)+)", output.strip())
    if failure:
        raise AssertionError(f"linux_terminal.py {failure[1].decode()} at lines{failure[2].decode()}")
    raise AssertionError(f"WSL helper did not reach {status.decode()}")


def exercise(binaries, folder, ca, port, uid, email, password, member, group, listener):
    assert email.endswith(b"@example.test")
    endpoint = f"127.0.0.1:{port}"
    windows = [binaries / "ripple-cli.exe", "login", "--server", endpoint, "--ca", ca]
    env = dict(os.environ, LOCALAPPDATA=str(folder / "windows"))
    credentials = b"\n" + email + b"\n" + password + b"\n"

    def run_windows(commands, login):
        data = (credentials if login else b"") + commands.encode()
        result = subprocess.run(windows, cwd=folder, env=env, input=data, capture_output=True, timeout=25)
        assert result.returncode == 0 and password not in result.stdout + result.stderr
        assert (b"Signed in." if login else b"Session restored.") in result.stdout
        assert f"Account #{uid}".encode() in result.stdout and b"Loopback profile" in result.stdout
        return result.stdout

    helper = wsl_path(Path(__file__).with_name("linux_terminal.py"))
    linux = [*WSL, "python3", "-I", "-B", "-u", helper, str(port), wsl_path(ca),
             str(uid), str(member), str(group)]
    if binary := os.environ.get("RIPPLE_TEST_LINUX_CLI"):
        linux.append(binary)
    # The helper owns the Linux home and PTY. Only control messages cross stdout.
    with ThreadPoolExecutor(max_workers=1) as pool, subprocess.Popen(
            linux, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL) as process:
        try:
            process.stdin.write(email + b"\n" + password + b"\n")
            process.stdin.flush()
            ready = pool.submit(process.stdout.readline).result(timeout=60)
            expect_status(ready, b"ready")
            output = run_windows(f"/profile\n/chat {member}\n/draft\n/back\n/group {group}\n/draft\n"
                                 "/draft Windows group\n/back\n/quit\n", login=True)
            assert f"Draft #{member}  Linux private".encode() in output
            assert f"Draft #{group}  Linux group".encode() in output
            assert f"Draft #{group}  Windows group".encode() in output
            assert b"Closed. Session saved." in output
            # Prove the original Linux socket still works after the Windows login.
            process.stdin.write(b"continue\n")
            process.stdin.flush()
            for _ in range(2):
                expect_status(pool.submit(process.stdout.readline).result(timeout=60), b"mail")
                process.stdin.write(receive(listener).encode("ascii") + b"\n")
                process.stdin.flush()
            output, _ = process.communicate(timeout=30)
            expect_status(output, b"done")
            assert process.returncode == 0
        finally:
            if process.poll() is None:
                process.stdin.close()
                try:
                    process.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(timeout=5)
    assert b"Signed out." in run_windows("/profile\n/logout\n", login=False)


def suite(server, connect, listener, *, binaries, folder, tls):
    with server() as port, connect(port) as owner, connect(port) as peer:
        uid, email, password = register(owner, listener)
        member, _, _ = register(peer, listener)
        owner.call("update_profile", operation_id=operation(), bio="Loopback profile")
        peer.call("update_profile", operation_id=operation(), nickname="Terminal Peer")
        request = owner.call("request_contact", target_id=member, operation_id=operation())
        peer.call("decide_contact", application_id=request.contact.application_id, accept=True,
                  operation_id=operation())
        direct = (max(uid, member) << 32) | min(uid, member)
        group = owner.call("create_group", name="Loopback", join_policy="JOIN_POLICY_OPEN",
                           operation_id=operation()).group.group_id
        peer.call("join_group", group_id=group, operation_id=operation())
        exercise(binaries, folder, tls / "ca.pem", port, uid, email, password, member, group, listener)
        messages = peer.call("get_history", conversation_id=direct, include_media=True).messages
        text, audio = sorted(messages, key=lambda item: item.key.message_id)
        assert text.body.text.text == "Linux private PTY"
        assert audio.body.audio.file.mime_type == "audio/wav" and audio.body.audio.duration_ms == 1000
        assert history(peer, group) == ["Windows group"]
        assert all(not row.draft for row in snapshot(owner).values())
        assert owner.call("get_profile").account.profile.user_id == uid
        print("Linux PTY registration, reset, F3, chat, Ctrl+O upload, F6 save, drafts, Windows coexistence and restore passed.")


if __name__ == "__main__":
    main(suite, __doc__)
