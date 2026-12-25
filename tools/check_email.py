"""Offline Windows login test. Use an empty, migrated loopback *_test schema only."""

import argparse
from contextlib import closing, contextmanager
import os
from pathlib import Path
import re
import secrets
import socket
import subprocess
import sys
import tempfile
import time
import uuid

from check_mysql import ROOT, Sender, bindings, expect_error, prepare_tls

# The subprocess never loads the cloud SDK. The code stays in local pipes and sockets.
STUB = r"""
import os, socket, sys
if sys.argv[1:] == ["--check"]:
    raise SystemExit(0)
address, code = sys.stdin.buffer.read().splitlines()
if not address.endswith(b"@example.test") or address.startswith(b"reject@"):
    raise SystemExit(1)
with open(os.environ["RIPPLE_SES_CONFIG"], "r", encoding="ascii") as config:
    port = int(config.read())
with socket.create_connection(("127.0.0.1", port), timeout=3) as target:
    target.sendall(code)
"""


def receive(listener):
    with closing(listener.accept()[0]) as source:
        value = source.recv(6, socket.MSG_WAITALL).decode("ascii")
        assert len(value) == 6 and value.isdigit()
        return value


def social(first, second, listener):
    def register(client):
        challenge = client.call("send_email_code", email=f"{uuid.uuid4().hex}@example.test", operation_id=uuid.uuid4().bytes)
        reply = client.call("login", challenge_id=challenge.challenge_id, operation_id=uuid.uuid4().bytes, code=receive(listener))
        assert reply.registered
        return reply.session.account.profile.user_id

    owner, member = register(first), register(second)
    application = first.call("request_contact", target_id=member, operation_id=uuid.uuid4().bytes).contact
    pending, = second.call("list_contacts").contacts
    assert pending.application_id == application.application_id and pending.peer.user_id == owner
    second.call("decide_contact", application_id=pending.application_id, operation_id=uuid.uuid4().bytes, accept=True)
    accepted, = first.call("list_contacts").contacts
    assert accepted.state == 2 and accepted.peer.user_id == member
    room = first.call("create_group", name="Email test", join_policy="JOIN_POLICY_OPEN", operation_id=uuid.uuid4().bytes).group
    second.call("join_group", group_id=room.group_id, operation_id=uuid.uuid4().bytes)
    assert second.call("list_groups", watch_changes=True).watching
    first.call("send_message", conversation_id=room.group_id, client_message_id=uuid.uuid4().bytes, body={"text": {"text": "test"}})
    assert second.read_packet().event.HasField("group_list_changed")
    message, = second.call("get_history", conversation_id=room.group_id).messages
    assert message.sender_id == owner and message.body.text.text == "test"
    print("Offline email registration, contact approval, group notification and message history passed.")


def run(folder, binaries, url, listener, replacement, social_only=False):
    frames = bindings(folder)
    from ripple.v1 import error_pb2 as error
    tls = prepare_tls(folder)
    key, helper, config = folder / "auth.key", folder / "stub.py", folder / "port"
    key.write_bytes(secrets.token_bytes(32))
    helper.write_text(STUB, encoding="utf-8")
    config.write_text(str(listener.getsockname()[1]), encoding="ascii")
    env = dict(os.environ, RIPPLE_MYSQL_URL=url, RIPPLE_AUTH_KEY_FILE=str(key),
               RIPPLE_SES_SCRIPT=str(helper), RIPPLE_SES_CONFIG=str(config),
               RIPPLE_SES_PYTHON=sys.executable)

    @contextmanager
    def server():
        command = [binaries / "ripple-server.exe", "--email", "--bind", "127.0.0.1:0",
                   "--cert", tls / "ca.pem", "--key", tls / "server.key"]
        process = subprocess.Popen(command, env=env, cwd=folder, stderr=subprocess.PIPE)
        try:
            line = process.stderr.readline()
            match = re.search(rb"Ripple listening on 127\.0\.0\.1:(\d+)", line)
            if not match:
                raise RuntimeError("Email service startup failed. Check the isolated DB and key.")
            yield int(match[1])
        finally:
            process.kill()
            process.wait(timeout=10)
            process.stderr.close()

    @contextmanager
    def connect(port, device=None):
        with closing(Sender(frames, folder, port)) as client:
            if device:
                client.device = device
            client.connect()
            yield client

    if social_only:
        with server() as port, connect(port) as first, connect(port) as second:
            social(first, second, listener)
        return

    address = f"{uuid.uuid4().hex}@example.test"
    with server() as port, connect(port) as client:
        device = client.device
        expect_error(client, "get_profile", error.ERROR_CODE_UNAUTHENTICATED)
        expect_error(client, "send_email_code", error.ERROR_CODE_INVALID_ARGUMENT,
                     operation_id=uuid.uuid4().bytes, email="bad\nheader@example.test")
        expect_error(client, "send_email_code", error.ERROR_CODE_UNAVAILABLE,
                     operation_id=uuid.uuid4().bytes, email="reject@example.test")
        request = dict(email=address.upper(), operation_id=uuid.uuid4().bytes)
        challenge = client.call("send_email_code", **request)
        resend_at = time.monotonic() + challenge.resend_after_ms / 1000
        code = receive(listener)
        assert 0 < challenge.resend_after_ms <= 60000
        assert client.call("send_email_code", **request).challenge_id == challenge.challenge_id
        expect_error(client, "send_email_code", error.ERROR_CODE_RATE_LIMITED,
                     operation_id=uuid.uuid4().bytes, email=address)
        login = dict(challenge_id=challenge.challenge_id, operation_id=uuid.uuid4().bytes, code=code)
        with connect(port) as other:
            expect_error(other, "login", error.ERROR_CODE_INVALID_CODE, **login)
        wrong = f"{(int(code)+1)%1000000:06d}"
        expect_error(client, "login", error.ERROR_CODE_INVALID_CODE, **dict(login, code=wrong))
        reply = client.call("login", **login)
        auth = reply.session
        assert reply.registered and auth.account.email == address
        assert auth.account.profile.user_id >= 10000 and len(auth.access_token) == 32
        assert client.call("get_profile").account == auth.account
        assert not client.call("get_updates", after_seq=0).events
        expect_error(client, "send_message", error.ERROR_CODE_UNSUPPORTED_METHOD)
    print("Offline delivery, validation, resend limit, registration and demo isolation passed.")
    with server() as port, connect(port, device) as client:
        with connect(port, device) as retry:
            assert retry.call("login", **login) == reply
        with connect(port, device) as consumed:
            expect_error(consumed, "login", error.ERROR_CODE_INVALID_CODE,
                         **dict(login, operation_id=uuid.uuid4().bytes))
        with connect(port) as wrong_device:
            expect_error(wrong_device, "resume_session", error.ERROR_CODE_UNAUTHENTICATED,
                         access_token=auth.access_token)
        assert client.call("resume_session", access_token=auth.access_token).session_id == auth.session_id
        rotate = dict(operation_id=uuid.uuid4().bytes, refresh_token=auth.refresh_token)
        fresh = client.call("refresh_session", **rotate).session
        assert fresh.refresh_token != auth.refresh_token and fresh.session_id == auth.session_id
    with server() as port, connect(port, device) as client:
        assert client.call("refresh_session", **rotate).session == fresh
        with connect(port, device) as other:
            expect_error(other, "resume_session", error.ERROR_CODE_UNAUTHENTICATED,
                         access_token=auth.access_token)
            expect_error(other, "refresh_session", error.ERROR_CODE_UNAUTHENTICATED,
                         **dict(rotate, operation_id=uuid.uuid4().bytes))
        if replacement:
            # Wait out the real cooldown. Keep the old session bound while replacing it.
            time.sleep(max(0, resend_at - time.monotonic() + 1))
            with connect(port) as newer:
                challenge = newer.call("send_email_code", email=address, operation_id=uuid.uuid4().bytes)
                issued = newer.call("login", code=receive(listener), challenge_id=challenge.challenge_id,
                                    operation_id=uuid.uuid4().bytes)
                assert not issued.registered and issued.session.account == auth.account
                expect_error(client, "get_profile", error.ERROR_CODE_SESSION_REPLACED)
                device, fresh = newer.device, issued.session
                newer.call("logout")
            print("Returning account kept its original ID and replaced the older Android session.")
        else:
            client.call("logout")
    with server() as port, connect(port, device) as client:
        expect_error(client, "resume_session", error.ERROR_CODE_UNAUTHENTICATED,
                     access_token=fresh.access_token)
        expect_error(client, "refresh_session", error.ERROR_CODE_UNAUTHENTICATED,
                     operation_id=uuid.uuid4().bytes, refresh_token=fresh.refresh_token)
        exhausted = client.call("send_email_code", email="attempts@example.test", operation_id=uuid.uuid4().bytes)
        value = receive(listener)
        for attempt in range(6):
            expect_error(client, "login", error.ERROR_CODE_INVALID_CODE,
                         challenge_id=exhausted.challenge_id, operation_id=uuid.uuid4().bytes,
                         code=value if attempt == 5 else f"{(int(value)+1)%1000000:06d}")
        print("Restart, login replay, device binding, refresh replay, logout and attempt limits passed.")
        proc = subprocess.Popen([binaries / "ripple-cli.exe", "login", "--server",
                                 f"127.0.0.1:{port}", "--ca", tls / "ca.pem"],
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        try:
            proc.stdin.write(b"cli@example.test\n")
            proc.stdin.flush()
            code = receive(listener)
            out, err = proc.communicate((code + "\n").encode(), timeout=12)
            assert proc.returncode == 0 and b"Profile verified" in out and b"Signed out" in out
            assert code.encode() not in out + err
        finally:
            proc.kill()
            proc.wait(timeout=5)
        print("Windows CLI login, profile and logout passed.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binaries", type=Path, default=ROOT / "target/release")
    parser.add_argument("--replacement", action="store_true", help="wait 60 seconds for same-account login")
    parser.add_argument("--social-only", action="store_true", help="use two offline email accounts with migrations 0003, 0006 and 0007")
    args = parser.parse_args()
    url = os.environ.pop("RIPPLE_MYSQL_URL", "")
    if not __debug__ or not re.fullmatch(r"mysql://[^@\s/?#\\]+@127\.0\.0\.1:[1-9][0-9]{0,4}/[A-Za-z0-9_]+_test", url):
        parser.error("Use normal Python and a dedicated loopback *_test schema with an explicit port")
    with tempfile.TemporaryDirectory() as folder, socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen()
        listener.settimeout(12)
        run(Path(folder), args.binaries.resolve(strict=True), url, listener, args.replacement, args.social_only)


if __name__ == "__main__":
    main()
