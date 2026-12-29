"""Offline Windows login test. Use a fresh loopback *_test schema initialized for RL Layer 1."""

import argparse
import hashlib
import wave
from contextlib import closing, contextmanager
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import re
import secrets
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import uuid
from urllib.parse import urlsplit

from check_mysql import single_pixel_jpeg, ROOT, Sender, bindings, expect_error, prepare_tls
from sealed_fixture import draft, envelope, publish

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
if sys.argv[1:] == ["--reset"]:
    # Reproduce a mailbox receiving the code before the provider returns its acknowledgement.
    import time
    time.sleep(0.25)
    if address.startswith(b"unconfirmed-"):
        raise SystemExit(1)
"""


def receive(listener):
    with closing(listener.accept()[0]) as source:
        value = source.recv(6, socket.MSG_WAITALL).decode("ascii")
        assert len(value) == 6 and value.isdigit()
        return value


def register(client, listener):
    email = f"{uuid.uuid4().hex}@example.test"
    password = secrets.token_urlsafe(20).encode()
    challenge = client.call("registration_code", email=email, operation_id=uuid.uuid4().bytes)
    client.call("register", email=email, password=password, challenge_id=challenge.challenge_id,
                operation_id=uuid.uuid4().bytes, code=receive(listener))
    reply = client.call("password_login", email=email, password=password)
    client.access = reply.session.access_token
    return reply.session.account.profile.user_id, email.encode(), password


def take_notice(client, name):
    # A push may already have arrived while Sender.call was awaiting the matching RPC.
    for _ in range(64):
        for index, event in enumerate(client.pushes):
            if event.has(name):
                client.pushes.pop(index)
                return getattr(event, name)
        assert client.read_packet().has("event")
    raise AssertionError(f"No {name} in bounded notification window")


def revision_notice(client, user_id, revision):
    hint = take_notice(client, "profile_changed")
    assert vars(hint) == {"user_id": user_id, "revision": revision}


def raw_request(client, method, fields):
    client.counter += 1
    body = client.frames.encode("Frame", dict(request_id=client.counter, request={method: fields}))
    return struct.pack(">I", len(body)) + body


def fixture_database(mysql_bin, url):
    # Only the disposable local fixture passes mysql_bin. Neither credentials nor
    # statement text from another session should appear on a process command line.
    address = urlsplit(url)
    assert address.hostname == "127.0.0.1" and address.path == "/ripple_calls_test"
    args = [mysql_bin / "mysql.exe", "--no-defaults", "--no-login-paths", "--protocol=TCP",
            "--host=127.0.0.1", f"--port={address.port}", f"--user={address.username}",
            "--database=ripple_calls_test", "--ssl-mode=REQUIRED", "--connect-timeout=2",
            "--batch", "--skip-column-names", "--unbuffered"]
    env = dict(os.environ, MYSQL_PWD=address.password)
    return args, env


@contextmanager
def pause_profile_write(mysql_bin, url, viewer):
    assert isinstance(viewer, int) and viewer >= 10000
    args, env = fixture_database(mysql_bin, url)
    with subprocess.Popen(args, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.DEVNULL) as lock:
        deadline = threading.Timer(15, lock.kill)
        deadline.start()
        try:
            sql = f"START TRANSACTION; SELECT user_id FROM ripple_profiles WHERE user_id={viewer} FOR UPDATE;\n"
            lock.stdin.write(sql.encode("ascii"))
            lock.stdin.flush()
            assert lock.stdout.readline().strip() == str(viewer).encode("ascii")

            def wait_for_writer():
                # Observe only whether our own test account has reached its serialized upsert.
                query = ("SELECT COUNT(*) FROM information_schema.processlist WHERE id<>CONNECTION_ID() "
                         "AND info LIKE 'INSERT INTO ripple_profiles(%'")
                deadline = time.monotonic() + 3
                while time.monotonic() < deadline:
                    if subprocess.check_output([*args, "--execute=" + query], env=env, timeout=3).strip() == b"1":
                        return
                    time.sleep(0.025)
                raise AssertionError("Profile write did not reach the held row")

            yield wait_for_writer
        finally:
            deadline.cancel()
            if lock.poll() is None:
                try:
                    lock.communicate(b"ROLLBACK;\n", timeout=3)
                except subprocess.TimeoutExpired:
                    lock.kill()
                    lock.wait(timeout=3)


def profile_lifecycle(server, connect, listener, mysql_bin, url):
    def operation():
        return uuid.uuid4().bytes

    with server() as port, connect(port) as first, connect(port) as outsider:
        error = first.frames.errors
        assert first.layer == first.frames.layer == 2
        expect_error(first, "update_profile", error.ERROR_CODE_UNAUTHENTICATED,
                     operation_id=operation(), gender="test")
        uid, email, password = register(first, listener)
        viewer, _, _ = register(outsider, listener)
        initial = first.call("get_profile").account.profile
        assert initial.gender == "" and initial.revision == 1
        assert outsider.call("find_user", user_id=uid).user == initial
        expect_error(first, "update_profile", error.ERROR_CODE_INVALID_ARGUMENT, operation_id=operation())
        expect_error(first, "update_profile", error.ERROR_CODE_INVALID_ARGUMENT, operation_id=b"bad", gender="X")
        device, access = first.device, first.access
        with connect(port, device, layer=1) as parallel:
            parallel.call("resume_session", access_token=access)
            barrier = threading.Barrier(2, timeout=10)
            shared = dict(operation_id=operation(), gender="  自 定义　")

            def edit(client):
                barrier.wait()
                return client.call("update_profile", **shared).profile

            with ThreadPoolExecutor(max_workers=2) as pool:
                a, b = pool.map(edit, (first, parallel))
            assert a == b and a.revision == 2 and a.gender == "自 定义"
            for client in first, parallel:
                revision_notice(client, uid, 2)
            scratch = outsider.call("update_profile", **shared).profile
            # The viewer's own event is a barrier after the earlier commit. Searching
            # a public profile confers no subscription, and keys are scoped by account.
            revision_notice(outsider, viewer, 2)
            assert scratch.user_id == viewer and scratch.revision == 2
            assert not outsider.pushes
            op_a = dict(operation_id=operation(), gender="自定义")
            parallel.connection.write(raw_request(parallel, "update_profile", op_a))
            parallel.connection.flush()
            # The other connection proves commitment. Deliberately discard the reply.
            revision_notice(first, uid, 3)
        saved = first.call("get_profile").account.profile
        assert saved.revision == 3 and saved.gender == op_a["gender"]

    with server() as port, connect(port, device) as first, connect(port) as outsider:
        assert first.call("resume_session", access_token=access).account.profile == saved
        other_id, _, _ = register(outsider, listener)
        assert first.call("update_profile", **op_a).profile == saved
        for gender in ("", " 自定义 "):
            expect_error(first, "update_profile", error.ERROR_CODE_IDEMPOTENCY_MISMATCH, **dict(op_a, gender=gender))
        for invalid in ("x" * 33, "🌊" * 33, "A\nB", "\u0000", "\u061c", "\u2028", "\u202e", "\u206f"):
            expect_error(first, "update_profile", error.ERROR_CODE_INVALID_ARGUMENT,
                         **dict(op_a, nickname="Must roll back", gender=invalid))
        assert first.call("get_profile").account.profile == saved
        renamed = first.call("update_profile", operation_id=operation(), nickname="Layer 1").profile
        assert renamed.gender == saved.gender and renamed.revision == 4
        revision_notice(first, uid, 4)
        cleared = first.call("update_profile", operation_id=operation(), gender="").profile
        assert cleared.gender == "" and cleared.revision == 5 and cleared.nickname == renamed.nickname
        revision_notice(first, uid, 5)
        assert first.call("update_profile", **op_a).profile == cleared
        for text in ("🌊" * 32, "　 ", "A e\u0301 B"):
            updated = first.call("update_profile", operation_id=operation(), gender=text).profile
            assert updated.gender == text.strip()
            revision_notice(first, uid, updated.revision)
        # Invalid record shapes are framing errors. None may reach the profile transaction.
        for flags, suffix in ((0, bytes(4)), (8, b""), (16, b""), (8, b"\x01\xff\0\0")):
            with connect(port, device) as invalid:
                invalid.call("resume_session", access_token=access)
                body = raw_request(invalid, "update_profile", dict(operation_id=operation(), gender=""))[4:]
                start = body.index(bytes.fromhex("9eed3021")) + 4
                broken = body[:start] + struct.pack("<I", flags) + body[start+4:-4] + suffix
                invalid.connection.write(struct.pack(">I", len(broken)) + broken)
                invalid.connection.flush()
                try:
                    assert invalid.connection.read(1) == b""
                except ConnectionResetError:
                    pass
        assert first.call("get_profile").account.profile == updated
        print("Cross-layer concurrent first edit, lost reply, restart replay, validation and raw patch masks passed.")
        submit = dict(target_id=other_id, operation_id=operation())
        request = first.call("request_contact", **submit).contact
        assert request.peer is None and not request.remark
        for client in first, outsider:
            assert not vars(take_notice(client, "profile_access_changed"))
        # A push while the server is halfway through the next request must not lose the prefix.
        read = raw_request(outsider, "get_profile", {})
        outsider.connection.write(read[:2])
        outsider.connection.flush()
        pending = first.call("update_profile", operation_id=operation(), gender="pending").profile
        revision_notice(outsider, uid, pending.revision)
        outsider.connection.write(read[2:])
        outsider.connection.flush()
        reply = outsider.read_packet()
        assert reply.request_id == outsider.counter and reply.response.get_profile.account.profile.user_id == other_id
        assert next(c for c in outsider.call("list_contacts").contacts if c.peer.user_id == uid).peer == pending
        decline = dict(application_id=request.application_id, operation_id=operation(), accept=False)
        decision = outsider.call("decide_contact", **decline).contact
        assert decision.peer is None and not decision.remark
        for client in first, outsider:
            assert not vars(take_notice(client, "profile_access_changed"))
        first.call("update_profile", operation_id=operation(), gender="after refusal")
        marker = outsider.call("update_profile", operation_id=operation(), gender="marker").profile
        revision_notice(outsider, other_id, marker.revision)
        assert not outsider.pushes
        # A rejected operation is an acknowledgement, never an unmetered profile lookup.
        assert first.call("request_contact", **submit).contact == request
        assert outsider.call("decide_contact", **decline).contact == decision
        for client in first, outsider:
            assert all(c.peer.user_id == 1 for c in client.call("list_contacts").contacts)
        assert outsider.call("find_user", user_id=uid).user.gender == "after refusal"
        print("Contact replays after rejection returned no profile and restored no subscription.")
        group = first.call("create_group", operation_id=operation(), name="Scope", join_policy="JOIN_POLICY_OPEN").group
        outsider.call("join_group", group_id=group.group_id, operation_id=operation())
        assert not vars(take_notice(outsider, "profile_access_changed"))
        inside = first.call("update_profile", operation_id=operation(), gender="shared").profile
        revision_notice(outsider, uid, inside.revision)
        members = outsider.call("list_members", group_id=group.group_id).members
        assert next(m.user for m in members if m.user.user_id == uid) == inside
        if mysql_bin:
            # Hold one viewer connection inside its RPC. A separate connection for
            # the same session confirms fan-out and then revokes the queued grant.
            with connect(port, outsider.device) as peer:
                peer.call("resume_session", access_token=outsider.access)
                with pause_profile_write(mysql_bin, url, other_id) as wait_for_writer:
                    queued = dict(operation_id=operation(), gender="blocked editor")
                    outsider.connection.write(raw_request(outsider, "update_profile", queued))
                    outsider.connection.flush()
                    wait_for_writer()
                    changed = first.call("update_profile", operation_id=operation(), gender="queued").profile
                    revision_notice(peer, uid, changed.revision)
                    peer.call("leave_group", group_id=group.group_id, operation_id=operation())
                    assert not vars(take_notice(peer, "profile_access_changed"))
                result = outsider.read_packet()
                assert result.request_id == outsider.counter
                own = result.response.update_profile.profile
                assert own.user_id == other_id and own.gender == queued["gender"]
                revision_notice(outsider, other_id, own.revision)
                print("Queued profile hint rechecked after group access was revoked.")
        else:
            outsider.call("leave_group", group_id=group.group_id, operation_id=operation())
        assert not vars(take_notice(outsider, "profile_access_changed"))
        expect_error(outsider, "list_members", error.ERROR_CODE_NOT_MEMBER, group_id=group.group_id)
        final = first.call("update_profile", operation_id=operation(), gender="after exit").profile
        marker = outsider.call("update_profile", operation_id=operation(), gender="marker 2").profile
        revision_notice(outsider, other_id, marker.revision)
        assert not outsider.pushes
        with connect(port) as replacement, ThreadPoolExecutor(max_workers=1) as pool:
            if mysql_bin:
                # Replace the session after initial authentication, before commit.
                with pause_profile_write(mysql_bin, url, uid) as wait_for_writer:
                    expired = pool.submit(expect_error, first, "update_profile", error.ERROR_CODE_SESSION_REPLACED,
                                          operation_id=operation(), gender="must roll back")
                    wait_for_writer()
                    current = replacement.call("password_login", email=email.decode(), password=password).session
                expired.result(timeout=10)
                assert replacement.call("get_profile").account.profile == final
                print("In-flight profile edit rolled back when the session was replaced.")
            else:
                current = replacement.call("password_login", email=email.decode(), password=password).session
                expect_error(first, "update_profile", error.ERROR_CODE_SESSION_REPLACED, **op_a)
            assert current.account.profile == final
            assert replacement.call("update_profile", **op_a).profile == final
            replacement.call("logout")
            expect_error(replacement, "update_profile", error.ERROR_CODE_UNAUTHENTICATED, **op_a)
        print("Profile hint audience, access invalidation, partial frame, group exit and revoked session passed.")


def group_media(first, second, room, voice, movie, error):
    audio = first.upload("audio.wav", "audio/wav", voice)
    video = first.upload("round.mp4", "video/mp4", movie)
    bodies = [{"audio": {"file": audio, "duration_ms": 2300}}, {"file": video}]
    for body in bodies:
        request = dict(conversation_id=room, client_message_id=uuid.uuid4().bytes, body=body)
        sent = first.call("send_message", **request)
        assert sent == first.call("send_message", **request)
        expect_error(second, "send_message", error.ERROR_CODE_PERMISSION_DENIED, **request)
    rows = second.call("get_history", conversation_id=room, include_media=True).messages
    assert len(rows) == 3 and rows[1].body.audio.file == audio and rows[2].body.file == video
    assert all(row.body.has("text") for row in second.call("get_history", conversation_id=room).messages)
    for row, file, data in zip(rows[1:], [audio, video], [voice, movie]):
        received = bytearray()
        while len(received) < len(data):
            chunk = second.call("download_chunk", file_id=file.file_id, message=row.key, offset=len(received), length=32768)
            assert chunk.data
            received.extend(chunk.data)
        assert received == data
    expect_error(second, "download_chunk", error.ERROR_CODE_PERMISSION_DENIED,
                 file_id=audio.file_id, message=rows[2].key, length=1024)
    second.call("leave_group", group_id=room, operation_id=uuid.uuid4().bytes)
    expect_error(second, "download_chunk", error.ERROR_CODE_NOT_MEMBER,
                 file_id=audio.file_id, message=rows[1].key, length=1024)
    first.call("send_message", conversation_id=room, client_message_id=uuid.uuid4().bytes, body=bodies[0])
    hidden = first.call("get_history", conversation_id=room, include_media=True).messages[-1]
    second.call("join_group", group_id=room, operation_id=uuid.uuid4().bytes)
    expect_error(second, "download_chunk", error.ERROR_CODE_PERMISSION_DENIED,
                 file_id=audio.file_id, message=hidden.key, length=1024)
    assert second.call("download_chunk", file_id=audio.file_id, message=rows[1].key, length=1024).data == voice[:1024]
    print("Group audio, video, retry, ownership, membership intervals and chunk authorization passed.")


def attachment_cleanup(first, second, member, room, folder, mysql_bin, url):
    args, env = fixture_database(mysql_bin, url)

    def query(sql):
        return subprocess.run(args, input=sql.encode("ascii"), env=env, check=True,
                              capture_output=True, timeout=5).stdout.strip()

    def row(file):
        assert len(file.file_id) == 16
        return f"file_id=UNHEX('{file.file_id.hex()}')"

    def object_path(file):
        name = query(f"SELECT HEX(upload_id) FROM ripple_files WHERE {row(file)}").decode("ascii").lower()
        assert re.fullmatch("[0-9a-f]{32}", name)
        return folder / "email-media-layer1" / name

    def upload():
        return first.upload("sealed.bin", "application/octet-stream", secrets.token_bytes(70))

    def send(file):
        return first.call("send_message", conversation_id=room, client_message_id=uuid.uuid4().bytes,
                          body={"sealed": envelope(first, member, file.file_id)}).key

    held, abandoned, recent = upload(), upload(), upload()
    public = first.upload("photo.jpg", "image/jpeg", single_pixel_jpeg())
    linked = send(held)
    assert query(f"SELECT unclaimed_since_ms IS NULL FROM ripple_files WHERE {row(held)}") == b"1"
    assert query(f"SELECT unclaimed_since_ms IS NULL FROM ripple_files WHERE {row(public)}") == b"1"
    abandoned_path, public_path = object_path(abandoned), object_path(public)
    assert abandoned_path.is_file()
    # Simulate passage of time only for generated objects on this ephemeral loopback instance.
    query(f"UPDATE ripple_files SET unclaimed_since_ms=1 WHERE {row(abandoned)} OR {row(recent)}")
    upload_id = bytes.fromhex(object_path(recent).name)
    assert first.call("get_upload", upload_id=upload_id).completed == recent
    query(f"UPDATE ripple_files SET last_activity_ms=1 WHERE {row(held)} OR {row(public)}")
    racing = upload()
    assert not abandoned_path.exists() and public_path.is_file() and object_path(recent).is_file()
    assert not query(f"SELECT 1 FROM ripple_files WHERE {row(abandoned)}")
    assert second.call("download_chunk", file_id=held.file_id, message=linked, length=64).data
    query(f"UPDATE ripple_files SET unclaimed_since_ms=1 WHERE {row(racing)}")
    # Exactly one may win. A committed message must always retain the bytes it references.
    with ThreadPoolExecutor(2) as workers:
        candidate = workers.submit(send, racing)
        second.upload("sealed.bin", "application/octet-stream", secrets.token_bytes(70))
        try:
            key = candidate.result()
        except AssertionError as error:
            # A concurrent unlink can race the preliminary filesystem length check.
            codes = first.frames.errors
            assert error.args in [(("send_message", code),) for code in (codes.ERROR_CODE_NOT_FOUND, codes.ERROR_CODE_UNAVAILABLE)]
            assert not query(f"SELECT 1 FROM ripple_files WHERE {row(racing)}")
        else:
            assert second.call("download_chunk", file_id=racing.file_id, message=key, length=64).data
    assert second.call("download_chunk", file_id=held.file_id, message=linked, length=64).data
    print("Unclaimed file expiry, retention of fresh and committed objects, and concurrent publication passed.")


def social(first, second, listener, binaries, folder, port, tls, connect, mysql_bin, url):
    error = first.frames.errors

    expect_error(first, "find_user", error.ERROR_CODE_UNAUTHENTICATED, user_id=10001)
    expect_error(first, "find_user", error.ERROR_CODE_UNAUTHENTICATED, email="unknown@example.test")
    left, right = register(first, listener), register(second, listener)
    owner, member = left[0], right[0]
    publish(first)
    publish(second)
    # Exercise the first nickname edit without an avatar or account-table UPDATE privileges.
    rename = dict(operation_id=uuid.uuid4().bytes, nickname="涟音 🌊")
    edited = first.call("update_profile", **rename).profile
    assert edited.revision == 2 and edited.nickname == rename["nickname"] and not edited.avatar_file_id
    assert first.call("update_profile", **rename).profile == edited
    assert first.call("get_profile").account.profile == edited
    assert second.call("find_user", user_id=owner).user == edited
    print("Nickname-only first edit, retry, readback and public lookup passed.")
    assert not edited.bio
    expect_error(second, "find_user", error.ERROR_CODE_INVALID_ARGUMENT)
    expect_error(second, "find_user", error.ERROR_CODE_INVALID_ARGUMENT, email="incomplete@")
    expect_error(second, "find_user", error.ERROR_CODE_NOT_FOUND, email="absent@example.test")
    for invalid in ["🌊" * 141, "line\nbreak", "direction\u202e"]:
        expect_error(first, "update_profile", error.ERROR_CODE_INVALID_ARGUMENT, operation_id=uuid.uuid4().bytes, bio=invalid)
    update = dict(operation_id=uuid.uuid4().bytes, bio="🌊" * 140)
    public = first.call("update_profile", **update).profile
    assert public.bio == update["bio"] and public.nickname == edited.nickname
    assert first.call("update_profile", **update).profile == public
    expect_error(first, "update_profile", error.ERROR_CODE_IDEMPOTENCY_MISMATCH, **dict(update, bio=""))
    assert second.call("find_user", email=f" {left[1].decode().upper()} ").user == public
    assert second.call("find_user", user_id=owner).user == public
    assert left[1] not in first.frames.encode("User", public)
    assert first.call("update_profile", operation_id=uuid.uuid4().bytes, nickname=edited.nickname).profile.bio == public.bio
    assert first.call("update_profile", operation_id=uuid.uuid4().bytes, bio="").profile.bio == ""
    print("Non-contact bio, email lookup, omission, clearing and public data isolation passed.")
    # The avatar is public to authenticated viewers only while it is the current profile photo.
    jpeg = single_pixel_jpeg()
    uploaded = second.upload("avatar.jpg", "image/jpeg", jpeg, "FILE_PURPOSE_USER_AVATAR")
    change = dict(operation_id=uuid.uuid4().bytes, nickname="Profile 🌊", avatar_file_id=uploaded.file_id)
    expect_error(first, "update_profile", error.ERROR_CODE_PERMISSION_DENIED, **change)
    profile = second.call("update_profile", **change).profile
    assert profile.revision == 2 and profile.nickname == change["nickname"] and profile.avatar == uploaded
    assert second.call("update_profile", **change).profile == profile
    expect_error(second, "update_profile", error.ERROR_CODE_IDEMPOTENCY_MISMATCH, **dict(change, nickname="Changed"))
    assert second.call("get_profile").account.profile == profile
    assert first.call("find_user", user_id=member).user == profile
    photo = dict(file_id=uploaded.file_id, user_id=member, length=1024)
    assert first.call("download_chunk", **photo).data == jpeg
    renamed = second.call("update_profile", operation_id=uuid.uuid4().bytes, nickname="Renamed").profile
    assert renamed.revision == 3 and renamed.avatar == uploaded
    assert second.call("update_profile", **change).profile == renamed
    second.call("update_profile", operation_id=uuid.uuid4().bytes, nickname=f"Ripple {member}", avatar_file_id=b"")
    expect_error(first, "download_chunk", error.ERROR_CODE_PERMISSION_DENIED, **photo)
    print("Profile update, ownership, retry, public display and revocation passed.")
    expect_error(first, "find_user", error.ERROR_CODE_NOT_FOUND, user_id=2147483647)
    expect_error(first, "find_user", error.ERROR_CODE_INVALID_ARGUMENT, user_id=0)
    found = first.call("find_user", user_id=member).user
    assert found.user_id == member and found.nickname == f"Ripple {member}"
    def human_contacts(client):
        contacts = client.call("list_contacts").contacts
        bot, = (item for item in contacts if item.peer.user_id == 1)
        assert bot.state == 2 and bot.peer.nickname == "Ripple Bot"
        return [item for item in contacts if item.peer.user_id != 1]

    assert right[1] not in first.frames.encode("User", found) and not human_contacts(first)
    assert second.call("find_user", user_id=owner).user.user_id == owner

    def cli(person, commands, *expected, login=False):
        uid, address, secret = person
        args = [binaries / "ripple-cli.exe", "login", "--server", f"127.0.0.1:{port}", "--ca", tls / "ca.pem"]
        prefix = b"\n" + address + b"\n" + secret + b"\n" if login else b""
        env = dict(os.environ, LOCALAPPDATA=str(folder / f"windows-{uid}"))
        proc = subprocess.run(args, input=prefix + commands.encode() + b"\nq\n", env=env, capture_output=True, timeout=20)
        assert secret not in proc.stdout + proc.stderr
        assert proc.returncode == 0 and all(value in proc.stdout for value in expected)
        assert (b"Signed in." if login else b"Session restored.") in proc.stdout
        return proc.stdout

    direct = (max(owner, member) << 32) | min(owner, member)
    message = dict(conversation_id=direct, client_message_id=uuid.uuid4().bytes, body={"sealed": envelope(first, owner)})
    expect_error(first, "send_message", error.ERROR_CODE_PERMISSION_DENIED, **message)
    second.call("list_contacts", watch_changes=True)
    cli(left, f"/find {right[1].decode()}\n/add {right[1].decode()}\n/accept {member}", f"#{member}".encode(), b"[Outgoing]", login=True)
    take_notice(second, "inbox_changed")
    expect_error(first, "send_message", error.ERROR_CODE_PERMISSION_DENIED, **message)
    expect_error(second, "get_history", error.ERROR_CODE_PERMISSION_DENIED, conversation_id=direct)
    pending, = human_contacts(second)
    assert pending.applicant_id == owner and pending.target_id == member and pending.state == 1
    expect_error(second, "set_contact_remark", error.ERROR_CODE_PERMISSION_DENIED, peer_id=owner, remark="Pending")
    cli(right, f"c\n/decline {owner}", b"[Incoming]", b"Contacts and requests (1)", login=True)
    assert not human_contacts(first)
    cli(right, f"add {owner}", b"[Outgoing]")
    again, = human_contacts(first)
    assert again.application_id != pending.application_id
    cli(left, f"/contacts\naccept {member}", b"[Incoming]", b"[Friend]")
    cli(right, "c", b"[Friend]")
    accepted, = human_contacts(first)
    assert accepted.state == 2 and accepted.peer.user_id == member
    assert accepted.peer == found
    cli(left, "/bio Hello Ripple", b"Hello Ripple")
    assert human_contacts(second)[0].peer.bio == "Hello Ripple"
    cli(right, "/contacts", b"Hello Ripple")
    cli(left, "/gender custom text")
    profile = human_contacts(second)[0].peer
    assert profile.gender == "custom text" and profile.bio == "Hello Ripple"
    cli(right, "/contacts", b"custom text")
    cli(left, "/clear-gender")
    assert human_contacts(second)[0].peer.gender == ""
    cli(left, "/clear-bio")
    assert not human_contacts(second)[0].peer.bio
    before, = human_contacts(second)
    first.call("set_contact_remark", peer_id=member, remark="  Private 🌊  ")
    changed, = human_contacts(first)
    assert changed.remark == "Private 🌊" and changed.peer == found
    assert human_contacts(second) == [before]
    first.call("set_contact_remark", peer_id=member, remark="")
    assert human_contacts(first) == [accepted]
    assert not first.call("get_history", conversation_id=direct).messages
    second.call("list_contacts", watch_changes=True)
    message["body"] = {"sealed": envelope(first, member)}
    sent = first.call("send_message", **message)
    take_notice(second, "inbox_changed")
    second.call("list_contacts")
    assert first.call("send_message", **message) == sent
    expect_error(first, "send_message", error.ERROR_CODE_IDEMPOTENCY_MISMATCH,
                 **dict(message, body={"sealed": envelope(first, member)}))
    item, = second.call("list_conversations").conversations
    assert item.user_id == owner and item.last_message.key == sent.key and item.unread_count == 1
    assert item.last_message.my_receipt.key is None and item.last_message.my_receipt.user_id == member
    private = dict(conversation_id=direct)
    anchor = sent.key.message_id
    received = second.call("get_history", **private, around_message_id=anchor).messages[0]
    assert received.key == sent.key and received.my_receipt.key is None
    assert not second.call("get_history", **private, after_message_id=anchor).messages
    keys = dict(**private, message_ids=[anchor])
    assert second.call("report_read", **keys).receipts[0].key == sent.key
    assert second.call("list_conversations").conversations[0].unread_count == 0
    assert first.call("get_history", **private).messages[0].author_summary.read == 1
    expect_error(second, "delete_messages", error.ERROR_CODE_PERMISSION_DENIED,
                 **keys, for_everyone=True, operation_id=uuid.uuid4().bytes)
    cli(right, f"/chat {owner}\n/send CLI-Text-Case\n/back", b"CLI-Text-Case")
    cli(left, f"/chat {member}", b"CLI-Text-Case")
    latest = first.call("get_history", **private, pagination={"page": {"limit": 1}})
    assert latest.messages[0].body.has("sealed") and latest.page.has_more
    assert b"CLI-Text-Case" not in latest.messages[0].body.sealed.ciphertext
    older = {"page": {"cursor": latest.page.next_cursor}}
    assert first.call("get_history", **private, pagination=older).messages[0].key == sent.key
    expect_error(second, "get_history", error.ERROR_CODE_INVALID_ARGUMENT, **private, pagination=older)
    first.call("delete_messages", **keys, for_everyone=True, operation_id=uuid.uuid4().bytes)
    assert len(second.call("get_history", **private).messages) == 1
    last = latest.messages[0].key.message_id
    first.call("delete_messages", **private, message_ids=[last], operation_id=uuid.uuid4().bytes)
    assert not first.call("list_conversations").conversations
    assert second.call("get_history", **private).messages[0].key.message_id == last
    print("Friends-only chat, push, read receipts, CLI round trip, history, scoped deletion and retries passed.")
    # Exercise the same CLI uploader and download verifier as interactive preview.
    image, audio, movie = (folder / name for name in ("local photo.jpg", "local audio.wav", "local video.mp4"))
    image.write_bytes(single_pixel_jpeg())
    with wave.open(str(audio), "wb") as fixture:
        fixture.setparams((1, 2, 44100, 0, "NONE", "not compressed"))
        fixture.writeframes(bytes(88200))
    # Synthetic ftyp/mdat boxes exercise transport framing, not video playback.
    movie.write_bytes(bytes.fromhex("000000186674797069736f6d0000020069736f6d6d703432000000086d646174"))
    cli(left, f"/chat {member}\n/file {image}\n/file {audio}\n/file {movie}", b"KiB")
    media = first.call("get_history", **private, include_media=True).messages
    assert len(media) == 3
    files = [m.body.sealed.file_id for m in media]
    assert len(set(files)) == 3 and all(len(file_id) == 16 for file_id in files)
    assert all(m.body.has("sealed") for m in second.call("get_history", **private).messages)
    assert second.call("list_conversations").conversations[0].last_message.body == media[-1].body
    paths = [folder / ("download " + str(index)) for index in range(3)]
    saves = [f"/save {m.key.message_id} {dest}" for m, dest in zip(media, paths)]
    cli(right, f"/chat {owner}\n" + "\n".join(saves), b"KiB")
    for item, dest, row in zip(files, paths, media):
        opaque = second.call("download_chunk", file_id=item, message=row.key, length=1024).data
        assert opaque and opaque != dest.read_bytes()[:1024]
    assert paths[0].read_bytes().startswith(b"\xff\xd8")
    assert paths[1].read_bytes() == audio.read_bytes() and paths[2].read_bytes() == movie.read_bytes()
    expect_error(second, "download_chunk", error.ERROR_CODE_PERMISSION_DENIED,
                 file_id=files[1], message=media[0].key, length=1024)
    expect_error(second, "send_message", error.ERROR_CODE_PERMISSION_DENIED,
                 **private, client_message_id=uuid.uuid4().bytes, body=media[0].body)
    first.call("delete_messages", **private, message_ids=[m.key.message_id for m in media],
               operation_id=uuid.uuid4().bytes, for_everyone=True)
    for item, m in zip(files, media):
        expect_error(second, "download_chunk", error.ERROR_CODE_NOT_FOUND,
                     file_id=item, message=m.key, length=1024)
    print("Email photo, multi-chunk audio, MP4, download integrity, ownership and recall passed.")
    # Three ID lookups and two CLI email lookups have charged the same viewer, including one miss.
    for _ in range(25):
        assert first.call("find_user", user_id=member).user == found
    expect_error(first, "find_user", error.ERROR_CODE_RATE_LIMITED, user_id=member)
    expect_error(first, "find_user", error.ERROR_CODE_RATE_LIMITED, email=right[1].decode())
    first.call("get_profile")
    human_contacts(first)
    assert second.call("find_user", user_id=owner).user.user_id == owner
    print("Public user lookup, two Windows sessions, outgoing guard, decline, reverse request and acceptance passed.")
    room = first.call("create_group", name="Email test", join_policy="JOIN_POLICY_OPEN", operation_id=uuid.uuid4().bytes,
                      description="🌊" * 256, avatar_jpeg=single_pixel_jpeg()).group
    second.call("join_group", group_id=room.group_id, operation_id=uuid.uuid4().bytes)
    listing = second.call("list_groups", watch_changes=True)
    assert listing.watching and listing.groups[0].description == "🌊" * 256
    assert second.call("get_group", group_id=room.group_id, include_avatar=True).avatar_jpeg == single_pixel_jpeg()
    first.call("send_message", conversation_id=room.group_id, client_message_id=uuid.uuid4().bytes, body={"text": {"text": "test"}})
    take_notice(second, "group_list_changed")
    message, = second.call("get_history", conversation_id=room.group_id).messages
    assert message.sender_id == owner and message.body.text.text == "test"
    print("Offline email registration, contact approval, group notification and message history passed.")
    group_media(first, second, room.group_id, audio.read_bytes(), movie.read_bytes(), error)
    first.call("list_contacts")
    second.call("list_groups")
    bot_id = (owner << 32) | 1
    echo = dict(body={"text": {"text": "/echo Echo 🌊"}}, conversation_id=bot_id, client_message_id=uuid.uuid4().bytes)
    saved = first.call("send_message", **echo)
    assert saved == first.call("send_message", **echo)
    sent, received = first.call("get_history", conversation_id=bot_id).messages
    assert sent.sender_id == owner and sent.author_summary.read == 1
    assert received.sender_id == 1 and received.body.text.text == "Echo 🌊"
    cli(left, f"/chat 1\n/file {image}", b"KiB")
    _, _, uploaded, echoed = first.call("get_history", conversation_id=bot_id, include_media=True).messages
    assert echoed.sender_id == 1 and echoed.body == uploaded.body
    photo = dict(file_id=echoed.body.image.image.file_id, message=echoed.key, length=1024)
    # The CLI re-encodes the selected image before upload.
    downloaded = first.call("download_chunk", **photo).data
    assert hashlib.sha256(downloaded).digest() == echoed.body.image.image.sha256
    expect_error(second, "download_chunk", error.ERROR_CODE_PERMISSION_DENIED, **photo)
    expect_error(second, "get_history", error.ERROR_CODE_PERMISSION_DENIED, conversation_id=bot_id)
    expect_error(first, "request_contact", error.ERROR_CODE_PERMISSION_DENIED, target_id=1, operation_id=uuid.uuid4().bytes)
    patch = dict(conversation_id=direct, draft=draft(first, envelope(first, owner)), pinned=True, muted=True)
    current, = first.call("sync_dialogs", patch=patch).dialogs
    assert current.pinned and current.muted and current.draft == patch["draft"]
    assert not second.call("sync_dialogs").dialogs
    assert first.call("sync_dialogs", patch=dict(patch, draft="old")).conflict
    expect_error(second, "sync_dialogs", error.ERROR_CODE_PERMISSION_DENIED, patch=dict(patch, conversation_id=bot_id))
    archive = dict(conversation_id=direct, expected_revision=current.revision, archived=True)
    moved, = first.call("sync_dialogs", patch=archive).dialogs
    assert moved.archived and not moved.pinned and moved.draft == current.draft
    assert first.call("sync_dialogs", after_revision=current.revision).dialogs[0] == moved
    clear = dict(conversation_id=direct, expected_revision=moved.revision, hidden_through=anchor)
    dismissed, = first.call("sync_dialogs", patch=clear).dialogs
    assert not dismissed.draft and not dismissed.archived and dismissed.hidden_through == anchor
    group, = first.call("sync_dialogs", patch=dict(conversation_id=room.group_id, draft="group", muted=True)).dialogs
    assert group.muted and group.conversation_id in first.call("list_groups").muted_group_ids
    assert not second.call("sync_dialogs").dialogs
    # Bound a two-sided clear to the last visible ID. Concurrent sends must survive a retry.
    def sample(sender):
        peer = member if sender is first else owner
        return sender.call("send_message", **private, body={"sealed": envelope(sender, peer)},
                           client_message_id=uuid.uuid4().bytes).key.message_id

    sample(first)
    cutoff = sample(second)
    clear_request = dict(**private, through_message_id=cutoff, operation_id=uuid.uuid4().bytes)
    expect_error(second, "clear_private_history", error.ERROR_CODE_PERMISSION_DENIED,
                 **dict(clear_request, conversation_id=bot_id))
    expect_error(first, "clear_private_history", error.ERROR_CODE_INVALID_ARGUMENT,
                 **dict(clear_request, conversation_id=room.group_id))
    for invalid in [0, -1, cutoff + 1]:
        expect_error(first, "clear_private_history", error.ERROR_CODE_INVALID_ARGUMENT,
                     **dict(clear_request, through_message_id=invalid))
    later = sample(second)
    ack = first.call("clear_private_history", **clear_request)
    assert ack.conversation_id == direct and ack.through_message_id == cutoff
    assert first.call("clear_private_history", **clear_request) == ack
    expect_error(first, "clear_private_history", error.ERROR_CODE_IDEMPOTENCY_MISMATCH,
                 **dict(clear_request, through_message_id=later))
    for side in (first, second):
        survivor, = side.call("get_history", **private).messages
        assert survivor.key.message_id == later
    second.call("clear_private_history", **private, through_message_id=later, operation_id=uuid.uuid4().bytes)
    assert not first.call("get_history", **private).messages
    assert not second.call("get_history", **private).messages
    assert not second.call("list_conversations").conversations
    assert sample(first) > later
    first.call("clear_private_history", conversation_id=bot_id, operation_id=uuid.uuid4().bytes,
               through_message_id=echoed.key.message_id)
    expect_error(first, "download_chunk", error.ERROR_CODE_NOT_FOUND, **photo)
    print("Two-sided private history clear, retries, media revocation and concurrent sends passed.")
    if mysql_bin:
        attachment_cleanup(first, second, member, direct, folder, mysql_bin, url)
    with connect(port) as another_device:
        auth = another_device.call("password_login", email=left[1].decode(), password=left[2])
        another_device.access = auth.session.access_token
        assert list(another_device.call("sync_dialogs").dialogs) == [dismissed, group]
    print("Bot text and photo echo, CLI, retries, second-device drafts, isolation, archive and group mute passed.")
    print("ID and email lookups share one viewer quota, including misses.")


def run(folder, binaries, url, listener, replacement, social_only=False, suite=None, *, mysql_bin=None):
    frames = bindings(binaries)
    error = frames.errors
    tls = prepare_tls(folder)
    key, helper, config = folder / "auth.key", folder / "stub.py", folder / "port"
    key.write_bytes(secrets.token_bytes(32))
    helper.write_text(STUB, encoding="utf-8")
    config.write_text(str(listener.getsockname()[1]), encoding="ascii")
    env = dict(os.environ, RIPPLE_MYSQL_URL=url, RIPPLE_AUTH_KEY_FILE=str(key),
               RIPPLE_SES_SCRIPT=str(helper), RIPPLE_SES_CONFIG=str(config),
               RIPPLE_SES_PYTHON=sys.executable, RIPPLE_EMAIL_MEDIA_DIR=str(folder / "email-media-layer1"))
    # Local tests must never inherit a real provider, even when run from an administrator shell.
    env.pop("RIPPLE_AI_KEY_FILE", None)
    env.pop("RIPPLE_AI_SCRIPT", None)

    @contextmanager
    def server(*, mock_ai=False, web_origin=None):
        environment = dict(env)
        environment.pop("RIPPLE_WEB_ORIGIN", None)
        if web_origin:
            environment["RIPPLE_WEB_ORIGIN"] = web_origin
        if mock_ai:
            environment = dict(environment, RIPPLE_AI_KEY_FILE=str(folder / "fake.key"),
                               RIPPLE_AI_SCRIPT=str(folder / "mock_ai.py"))
        command = [binaries / "ripple-server.exe", "--email", "--bind", "127.0.0.1:0",
                   "--cert", tls / "ca.pem", "--key", tls / "server.key"]
        process = subprocess.Popen(command, env=environment, cwd=folder, stderr=subprocess.PIPE)
        try:
            line = process.stderr.readline()
            match = re.search(rb"Ripple listening on 127\.0\.0\.1:(\d+)", line)
            if not match:
                raise RuntimeError("Email service startup failed. Check the isolated Layer 1 schema, grants and key.")
            yield int(match[1])
        finally:
            process.kill()
            process.wait(timeout=10)
            process.stderr.close()

    @contextmanager
    def connect(port, device=None, *, layer=None):
        with closing(Sender(frames, folder, port)) as client:
            if layer is not None:
                client.layer = layer
            if device:
                client.device = device
            client.connect()
            yield client

    if suite:
        suite(server, connect, listener, binaries=binaries, folder=folder, tls=tls)
        return
    if social_only:
        profile_lifecycle(server, connect, listener, mysql_bin, url)
        with server() as port, connect(port) as first, connect(port) as second:
            social(first, second, listener, binaries, folder, port, tls, connect, mysql_bin, url)
        return

    address = f"{uuid.uuid4().hex}@example.test"
    with server() as port, connect(port) as client:
        device = client.device
        expect_error(client, "get_profile", error.ERROR_CODE_UNAUTHENTICATED)
        expect_error(client, "registration_code", error.ERROR_CODE_INVALID_ARGUMENT,
                     operation_id=uuid.uuid4().bytes, email="bad\nheader@example.test")
        expect_error(client, "registration_code", error.ERROR_CODE_UNAVAILABLE,
                     operation_id=uuid.uuid4().bytes, email="reject@example.test")
        request = dict(email=address.upper(), operation_id=uuid.uuid4().bytes)
        challenge = client.call("registration_code", **request)
        code = receive(listener)
        cooldown = time.monotonic() + challenge.resend_after_ms / 1000
        assert 0 < challenge.resend_after_ms <= 60000
        assert client.call("registration_code", **request).challenge_id == challenge.challenge_id
        expect_error(client, "registration_code", error.ERROR_CODE_RATE_LIMITED,
                     email=address, operation_id=uuid.uuid4().bytes)
        login = dict(challenge_id=challenge.challenge_id, operation_id=uuid.uuid4().bytes, code=code)
        password = secrets.token_urlsafe(25).encode()
        register = dict(login, email=address, password=password)
        with connect(port) as other:
            expect_error(other, "register", error.ERROR_CODE_INVALID_CODE, **register)
        wrong = f"{(int(code)+1)%1000000:06d}"
        expect_error(client, "register", error.ERROR_CODE_INVALID_CODE, **dict(register, code=wrong))
        expect_error(client, "register", error.ERROR_CODE_INVALID_ARGUMENT, **dict(register, password=b"short"))
        expect_error(client, "register", error.ERROR_CODE_INVALID_CODE, **dict(register, email="other@example.test"))
        reply = client.call("register", **register)
        assert not vars(reply)
        expect_error(client, "get_profile", error.ERROR_CODE_UNAUTHENTICATED)
        expect_error(client, "register", error.ERROR_CODE_IDEMPOTENCY_MISMATCH, **dict(register, password=password+b"!"))
        expect_error(client, "password_login", error.ERROR_CODE_UNAUTHENTICATED, email=address, password=password+b"!")
        expect_error(client, "password_login", error.ERROR_CODE_UNAUTHENTICATED, email="unknown@example.test", password=password)
        auth = client.call("password_login", email=address.upper(), password=password).session
        assert auth.account.email == address
        assert auth.account.profile.user_id >= 10000 and len(auth.access_token) == 32
        assert client.call("get_profile").account == auth.account
        assert not client.call("get_updates", after_seq=0).events
        expect_error(client, "send_message", error.ERROR_CODE_UNSUPPORTED_METHOD)
    print("Offline delivery, validation, resend limit, registration and session isolation passed.")
    with server() as port, connect(port, device) as client:
        with connect(port, device) as retry:
            assert retry.call("register", **register) == reply
            expect_error(retry, "get_profile", error.ERROR_CODE_UNAUTHENTICATED)
        with connect(port, device) as consumed:
            expect_error(consumed, "register", error.ERROR_CODE_INVALID_CODE,
                         **dict(register, operation_id=uuid.uuid4().bytes))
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
            # A second valid registration challenge must never turn into a password reset.
            time.sleep(max(0, cooldown - time.monotonic() + 0.1))
            with connect(port) as newer:
                duplicate = newer.call("registration_code", email=address, operation_id=uuid.uuid4().bytes)
                expect_error(newer, "register", error.ERROR_CODE_CONFLICT, email=address,
                             password=secrets.token_urlsafe(24).encode(), challenge_id=duplicate.challenge_id,
                             code=receive(listener), operation_id=uuid.uuid4().bytes)
                expect_error(newer, "get_profile", error.ERROR_CODE_UNAUTHENTICATED)
                issued = newer.call("password_login", email=address, password=password)
                assert issued.session.account == auth.account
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
        exhausted = client.call("registration_code", email="attempts@example.test", operation_id=uuid.uuid4().bytes)
        value = receive(listener)
        for attempt in range(6):
            expect_error(client, "register", error.ERROR_CODE_INVALID_CODE, email="attempts@example.test",
                         password=password, challenge_id=exhausted.challenge_id, operation_id=uuid.uuid4().bytes,
                         code=value if attempt == 5 else f"{(int(value)+1)%1000000:06d}")
        for attempt in range(11):
            expected = error.ERROR_CODE_UNAUTHENTICATED if attempt < 10 else error.ERROR_CODE_RATE_LIMITED
            expect_error(client, "password_login", expected, email="limit@example.test", password=password)
        print("Registration replay, password login, restart, device binding, rotation, logout and limits passed.")
        cli = [binaries / "ripple-cli.exe", "login", "--server", f"127.0.0.1:{port}", "--ca", tls / "ca.pem"]
        cli_env = dict(os.environ, LOCALAPPDATA=str(folder / "windows"))
        secret = secrets.token_urlsafe(24).encode()
        recipient = f"{uuid.uuid4().hex}@example.test".encode()
        with subprocess.Popen(cli, env=cli_env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
            proc.stdin.write(b"r\n"+recipient+b"\n"+secret+b"\nwrong\n"+secret+b"\n"+secret+b"\n")
            proc.stdin.flush()
            try:
                value = receive(listener).encode()
                out, err = proc.communicate(value+b"\n\nc\ng\nq\n", timeout=18)
            finally:
                if proc.poll() is None:
                    proc.kill()
            assert proc.returncode == 0 and b"Registered" in out and b"Signed in." in out
            assert b"do not match" in err and b"Groups (" in out and b"Contacts and requests (" in out
            assert secret not in out+err and value not in out+err
        saved, = (folder / "windows").rglob("*.session")
        assert secret not in saved.read_bytes() and recipient not in saved.read_bytes()

        def check_cli(lines, phrase):
            result = subprocess.run(cli, input=lines, env=cli_env, capture_output=True, timeout=16)
            assert secret not in result.stdout + result.stderr
            assert result.returncode == 0 and phrase in result.stdout

        check_cli(b"l\n", b"Session restored.")
        assert not saved.exists()
        check_cli(b"\n"+recipient+b"\n"+secret+b"\nq\n", b"Signed in.")
        check_cli(b"l\n", b"Signed out.")
        assert not saved.exists()
        print("CLI registration, confirmation, encrypted restart, password sign-in and explicit logout passed.")


def main(suite=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binaries", type=Path, default=ROOT / "target/release")
    parser.add_argument("--replacement", action="store_true", help="wait for a fresh code and check duplicate registration and replacement")
    parser.add_argument("--social-only", action="store_true", help="exercise profiles, contacts and messaging on an empty Layer 1 schema")
    args = parser.parse_args()
    url = os.environ.pop("RIPPLE_MYSQL_URL", "")
    if not __debug__ or not re.fullmatch(r"mysql://[^@\s/?#\\]+@127\.0\.0\.1:[1-9][0-9]{0,4}/[A-Za-z0-9_]+_test", url):
        parser.error("Use normal Python and a dedicated loopback *_test schema with an explicit port")
    with tempfile.TemporaryDirectory() as folder, socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen()
        listener.settimeout(12)
        run(Path(folder), args.binaries.resolve(strict=True), url, listener, args.replacement, args.social_only, suite)


if __name__ == "__main__":
    main()
