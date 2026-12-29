"""Exercise prebuilt Windows and Linux CLIs on an isolated MySQL/TLS server with mirrored WSL networking."""

from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import re
import subprocess
import sys
import time
import wave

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


def windows_cli(binaries, folder, ca, port, account):
    uid, email, password = account
    assert email.endswith(b"@example.test")
    endpoint = f"127.0.0.1:{port}"
    windows = [binaries / "ripple-cli.exe", "login", "--server", endpoint, "--ca", ca]
    env = dict(os.environ, LOCALAPPDATA=str(folder / f"windows-{uid}"))
    credentials = b"\n" + email + b"\n" + password + b"\n"

    def run(commands, login=False):
        data = (credentials if login else b"") + commands.encode()
        result = subprocess.run(windows, cwd=folder, env=env, input=data, capture_output=True, timeout=25)
        assert result.returncode == 0 and password not in result.stdout + result.stderr
        assert (b"Signed in." if login else b"Session restored.") in result.stdout
        if "/profile" in commands:
            assert f"Account #{uid}".encode() in result.stdout
        return result.stdout

    # Only devices enrolled before the draft or message is sealed can read it.
    run("/profile\n/quit\n", login=True)
    return run


def call_records(owner, peer, uid, member):
    # Synthetic Android wire clients perform signaling only, with no microphone or camera.
    owner.call("watch_calls", enabled=True)
    peer.call("watch_calls", enabled=True)
    voice, video = operation(), operation()
    owner.call("start_call", call_id=voice, peer_id=member, kind="CALL_KIND_VOICE")
    peer.call("change_call", call_id=voice, operation_id=operation(), state="CALL_STATE_ACCEPTED")
    time.sleep(1.05)
    owner.call("change_call", call_id=voice, operation_id=operation(), state="CALL_STATE_ENDED")
    peer.call("start_call", call_id=video, peer_id=uid, kind="CALL_KIND_VIDEO")
    owner.call("change_call", call_id=video, operation_id=operation(), state="CALL_STATE_REJECTED")
    owner.call("watch_calls", enabled=False)
    peer.call("watch_calls", enabled=False)


def exercise(run_windows, ca, port, uid, email, password, member, group, listener):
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
                                 "/draft Windows group\n/back\n/quit\n")
            assert b"Loopback profile" in output
            assert f"Draft #{member}  Linux private".encode() in output
            assert f"Draft #{group}  Linux group".encode() in output
            assert f"Draft #{group}  Windows group".encode() in output
            assert b"Closed. Session saved." in output
            # Prove the original Linux socket still works after the Windows restore.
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
    assert b"Signed out." in run_windows("/profile\n/logout\n")


def suite(server, connect, listener, *, binaries, folder, tls):
    with server() as port, connect(port) as owner, connect(port) as peer:
        sender = register(owner, listener)
        uid = sender[0]
        recipient = register(peer, listener)
        member = recipient[0]
        owner.call("update_profile", operation_id=operation(), bio="Loopback profile")
        peer.call("update_profile", operation_id=operation(), nickname="Terminal Peer")
        request = owner.call("request_contact", target_id=member, operation_id=operation())
        peer.call("decide_contact", application_id=request.contact.application_id, accept=True,
                  operation_id=operation())
        direct = (max(uid, member) << 32) | min(uid, member)
        group = owner.call("create_group", name="Loopback", join_policy="JOIN_POLICY_OPEN",
                           operation_id=operation()).group.group_id
        peer.call("join_group", group_id=group, operation_id=operation())
        ca = tls / "ca.pem"
        run_owner = windows_cli(binaries, folder, ca, port, sender)
        run_peer = windows_cli(binaries, folder, ca, port, recipient)
        call_records(owner, peer, uid, member)
        exercise(run_owner, ca, port, *sender, member, group, listener)
        messages = peer.call("get_history", conversation_id=direct, include_media=True).messages
        voice, video, text, audio = sorted(messages, key=lambda item: item.key.message_id)
        assert voice.sender_id == uid and video.sender_id == member
        seconds = voice.body.call.duration_ms // 1000
        assert seconds >= 1 and video.body.call.duration_ms == 0
        assert text.body.has("sealed") and not text.body.sealed.file_id
        assert b"Linux private PTY" not in text.body.sealed.ciphertext
        assert audio.body.has("sealed") and len(audio.body.sealed.file_id) == 16
        opaque = peer.call("download_chunk", file_id=audio.body.sealed.file_id, message=audio.key, length=128).data
        saved = folder / "received.wav"
        output = run_peer(f"/chat {uid}\n/save {audio.key.message_id} {saved}\n/logout\n")
        assert f"📞 语音通话  {seconds // 60:02}:{seconds % 60:02}".encode() in output
        assert "📹 视频通话  已拒绝".encode() in output
        assert b"Linux private PTY" in output and opaque and opaque != saved.read_bytes()[:len(opaque)]
        with wave.open(str(saved), "rb") as received:
            assert received.getframerate() == received.getnframes() == 8000
            assert received.readframes(8000) == bytes(16000)
        assert history(peer, group) == ["Windows group"]
        assert all(not row.draft for row in snapshot(owner).values())
        assert owner.call("get_profile").account.profile.user_id == uid
        print("Linux PTY registration, reset, F3, encrypted chat, Ctrl+O, F6, drafts, call records and Windows restore passed.")


if __name__ == "__main__":
    main(suite, __doc__)
