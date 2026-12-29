"""Host a disposable server, MySQL and mail sink for the WSL desktop test."""

from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "Client_CLI/tests"))
from check_linux import WSL, wsl_path
from check_calls import main
from check_drafts import history, operation, snapshot
from check_email import receive, register
from check_mysql import single_pixel_jpeg


def account(client, listener, name):
    uid, email, password = register(client, listener)
    assert email.endswith(b"@example.test")
    client.call("update_profile", nickname=name, operation_id=operation())
    return dict(uid=uid, email=email.decode(), password=password.decode())


def verify(phone, peer, uid, member, group):
    # Independent Android-platform sessions also establish that desktop login did not replace them.
    assert phone.call("get_profile").account.profile.gender == "Linux"
    assert peer.call("get_profile").account.profile.user_id == member
    direct = (max(uid, member) << 32) | min(uid, member)
    rows = peer.call("get_history", conversation_id=direct, include_media=True).messages
    text, audio = sorted(rows, key=lambda m: m.key.message_id)
    assert not text.body.sealed.file_id and len(audio.body.sealed.file_id) == 16
    for row in rows:
        assert len(row.body.sealed.keys) == 2
        assert "Linux 🌊".encode() not in row.body.sealed.ciphertext
        assert b"audio/wav" not in row.body.sealed.ciphertext
    assert phone.call("get_history", conversation_id=direct).messages[0].author_summary.read == 1
    assert history(phone, group) == ["Group 🌊"]
    assert peer.call("get_history", conversation_id=group).messages[0].author_summary.read == 1
    assert snapshot(phone)[group].draft == "Desktop draft"


def exercise(config, listener, check):
    script = wsl_path(Path(__file__).with_name("loopback.py"))
    command = [*WSL, "python3", "-I", "-B", "-u", script, "--fixture"]
    with ThreadPoolExecutor(1) as pool, subprocess.Popen(
            command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL) as process:
        try:
            # Only synthetic credentials cross this pipe. Do not print child output or command payloads.
            process.stdin.write(json.dumps(config).encode() + b"\n")
            process.stdin.flush()
            checked = config["gui_only"]
            while True:
                line = pool.submit(process.stdout.readline).result(timeout=120).strip()
                if line == b"done":
                    assert checked and process.wait(timeout=10) == 0
                    return
                if line == b"mail":
                    reply = receive(listener)
                elif line == b"verify" and not checked:
                    check()
                    checked, reply = True, "verified"
                elif re.fullmatch(rb"failed [A-Za-z]+(?: [0-9]+)+", line):
                    raise AssertionError("WSL desktop test " + line.decode())
                else:
                    raise AssertionError("WSL desktop fixture exited unexpectedly")
                process.stdin.write(reply.encode() + b"\n")
                process.stdin.flush()
        finally:
            if process.poll() is None:
                process.stdin.close()
                try:
                    process.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    process.kill()


def suite(server, connect, listener, *, binaries, folder, tls):
    gui = os.environ.get("RIPPLE_TEST_LINUX_GUI", "")
    if gui and not gui.startswith("/"):
        gui = wsl_path(Path(gui))
    gui_only = os.environ.get("RIPPLE_TEST_LINUX_GUI_ONLY") == "1"
    if gui_only and not gui:
        raise ValueError("Set RIPPLE_TEST_LINUX_GUI to a local Python smoke test")
    with server() as port, connect(port) as phone, connect(port) as peer:
        owner = account(phone, listener, "Desktop Owner")
        friend = account(peer, listener, "Desktop Peer")
        group = phone.call("create_group", name="Desktop Loopback", join_policy="JOIN_POLICY_OPEN",
                           operation_id=operation()).group.group_id
        if gui_only:
            pending = phone.call("request_contact", target_id=friend["uid"], operation_id=operation()).contact
            peer.call("decide_contact", application_id=pending.application_id, accept=True, operation_id=operation())
            peer.call("join_group", group_id=group, operation_id=operation())
        config = dict(owner=owner, friend=friend, group=group, gui=gui, gui_only=gui_only, jpeg=single_pixel_jpeg().hex(),
                      binary=os.environ.get("RIPPLE_TEST_LINUX_DESKTOP"), port=port, ca=wsl_path(tls / "ca.pem"))
        exercise(config, listener, lambda: verify(phone, peer, owner["uid"], friend["uid"], group))
    if not gui_only:
        print("Linux desktop auth, restore, contacts, avatar, private and group chat, approval, read, media and draft passed.")
    if gui:
        print("Linux desktop GTK smoke test passed under Xvfb.")


def run(description):
    main(suite, description)
