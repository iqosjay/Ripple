"""Exercise MySQL chat recovery on Windows with an empty, migrated local *_test database.

Set RIPPLE_MYSQL_URL in the environment and run py -3 -B tools/check_mysql.py.
The caller owns database setup and cleanup. Only the temporary TLS and media files are removed.
"""

import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing, contextmanager
import hashlib
import os
from pathlib import Path
import queue
import re
import secrets
import shutil
import subprocess
import sys
import tempfile
import threading
import uuid

import check_demo

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "Client_Windows/tests"))
from check_media import CHAT, CHUNK, Sender, bindings, opaque_fixture


def prepare_tls(directory):
    openssl = shutil.which("openssl.exe")
    if not openssl:
        git = shutil.which("git.exe")
        if git:
            base = Path(git).parents[1]
            openssl = next((p for p in (base / "mingw64/bin/openssl.exe", base / "usr/bin/openssl.exe")
                            if p.is_file()), None)
    if not openssl:
        raise RuntimeError("Install OpenSSL 3 or Git for Windows")
    tls = directory / ".local/smoke-tls"
    tls.mkdir(parents=True)
    # The wire client trusts this disposable, self-signed loopback certificate directly.
    subprocess.run([openssl, "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1",
                    "-noenc", "-days", "1", "-subj", "/CN=Ripple MySQL test",
                    "-addext", "subjectAltName=IP:127.0.0.1", "-addext", "basicConstraints=critical,CA:false",
                    "-addext", "keyUsage=critical,digitalSignature", "-addext", "extendedKeyUsage=serverAuth",
                    "-keyout", "server.key", "-out", "ca.pem"], cwd=tls, check=True)
    return tls


class LocalServer(check_demo.Console):
    """Launch the executable directly so kill() targets only this test's server."""

    def __init__(self, binary, tls, directory, database_url):
        self.process = subprocess.Popen(
            [binary, "--bind", "127.0.0.1:0", "--cert", tls / "ca.pem", "--key", tls / "server.key",
             "--demo", "--mysql", "--media-dir", directory / "media"],
            cwd=directory, env=dict(os.environ, RIPPLE_MYSQL_URL=database_url, RIPPLE_DEMO_ALLOW_PIPE="1"),
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, creationflags=subprocess.CREATE_NO_WINDOW,
        )
        self.lines = queue.Queue()
        self.reader = threading.Thread(target=self.read, daemon=True)
        self.reader.start()

    def close(self):
        self.process.kill()
        self.process.wait(timeout=10)
        self.reader.join(timeout=5)
        self.process.stdout.close()


@contextmanager
def login(server, name, frames, directory):
    with closing(Sender(frames, directory, server.port)) as client:
        client.connect()
        challenge = client.call("send_email_code", email=f"{name.lower()}@example.test",
                                operation_id=uuid.uuid4().bytes)
        code = server.wait_for(name.encode() + rb" verification code: (\d{6})").group(1).decode()
        client.access = client.call("login", challenge_id=challenge.challenge_id,
                                    operation_id=uuid.uuid4().bytes, code=code).session.access_token
        yield client


def concurrent_send(alice, directory, request):
    # Two connections to the same device session race to commit the same operation.
    barrier = threading.Barrier(2, timeout=10)

    def send(client):
        barrier.wait()
        return client.call("send_message", **request)

    with closing(Sender(alice.frames, directory, alice.port)) as other:
        other.device = alice.device
        other.connect()
        other.call("resume_session", access_token=alice.access)
        with ThreadPoolExecutor(max_workers=2) as workers:
            first, second = workers.map(send, [alice, other])
        assert first == second
        return first


def expect_error(client, method, expected_code, **fields):
    try:
        client.call(method, **fields)
    except AssertionError as error:
        # Sender.call reports a protocol rejection as (method, error code).
        if error.args != ((method, expected_code),):
            raise
        return
    raise AssertionError(f"{method} succeeded despite an expected rejection")


def check_history(client, expected):
    # The two-account demo exposes its history through GetUpdates.
    for seq, message in enumerate(expected, start=1):
        page = client.call("get_updates", after_seq=seq - 1, limit=1)
        assert page.through_seq == len(expected) and page.has_more == (seq < len(expected))
        assert len(page.events) == 1 and page.events[0].sync_seq == seq
        assert page.events[0].message == message
    tail = client.call("get_updates", after_seq=len(expected), limit=1)
    assert not tail.events and not tail.has_more and tail.through_seq == len(expected)


def check_download(bob, message, data):
    info = message.body.image.image
    for offset in range(0, len(data), CHUNK):
        chunk = bob.call("download_chunk", file_id=info.file_id, message=message.key,
                         offset=offset, length=CHUNK)
        assert chunk.offset == offset and chunk.data == data[offset:offset + CHUNK]
        assert chunk.eof == (offset + CHUNK >= len(data))


class PullClient(Sender):
    """Use the supported polling client version to keep the bulk test focused on commits."""

    def call(self, method, **fields):
        if method == "hello":
            fields["client_version"] = "0.1.0"
        return super().call(method, **fields)


def bulk_recovery(running, frames, directory, history):
    workers, batch = 4, 1025
    barrier = threading.Barrier(workers, timeout=10)
    committed = {item.key.message_id: item.client_message_id for item in history}
    with running() as server:
        with login(server, "Alice", frames, directory) as alice:
            device, access = alice.device, alice.access

        def send_batch(worker):
            with closing(PullClient(frames, directory, server.port)) as client:
                client.device = device
                client.connect()
                client.call("resume_session", access_token=access)
                barrier.wait()
                sent = {}
                for index in range(batch):
                    operation = uuid.uuid4().bytes
                    request = dict(conversation_id=CHAT, client_message_id=operation,
                                   body={"text": {"text": f"Synthetic {worker} {index}"}})
                    reply = client.call("send_message", **request)
                    if index % 64 == 0:
                        assert client.call("send_message", **request) == reply
                    sent[reply.key.message_id] = operation
                return sent

        with ThreadPoolExecutor(max_workers=workers) as pool:
            for sent in pool.map(send_batch, range(workers)):
                committed.update(sent)
    assert len(committed) == len(history) + workers * batch
    with running() as server, login(server, "Bob", frames, directory) as bob:
        seen = 0
        while True:
            page = bob.call("get_updates", after_seq=seen, limit=128)
            assert page.through_seq == len(committed) and 0 < len(page.events) <= 128
            for event in page.events:
                seen += 1
                assert event.sync_seq == event.message.key.message_id == seen
                assert event.message.client_message_id == committed[seen]
            if not page.has_more:
                break
        assert seen == len(committed)
    print("Four concurrent writers, 4,100 additional messages, 68 retries and ordered recovery passed.")


def exercise(binary, directory, database_url, bulk, sessions):
    frames = bindings(directory)
    from ripple.v1 import error_pb2, message_pb2

    tls = prepare_tls(directory)
    # Never pass an operator's live key to a disposable server.
    os.environ.pop("RIPPLE_AUTH_KEY_FILE", None)
    if sessions:
        auth_key = directory / "auth.key"
        auth_key.write_bytes(secrets.token_bytes(32))
        os.environ["RIPPLE_AUTH_KEY_FILE"] = str(auth_key)

    @contextmanager
    def running():
        with closing(LocalServer(binary, tls, directory, database_url)) as server:
            server.port = int(server.wait_for(rb"Ripple listening on 127\.0\.0\.1:(\d+)").group(1))
            yield server

    def expected(reply, sender, request):
        assert reply.key.conversation_id == CHAT and reply.key.message_id > 0 and reply.created_at > 0
        return message_pb2.ChatMessage(key=reply.key, sender_id=sender, created_at=reply.created_at,
                                       client_message_id=request["client_message_id"], body=request["body"])

    text = dict(conversation_id=CHAT, client_message_id=uuid.uuid4().bytes,
                body={"text": {"text": "涟音 🌊\n\nOffline test 👋"}})
    changed = dict(text, body={"text": {"text": "Different content"}})
    data = opaque_fixture("mysql")
    audio = opaque_fixture("resume")
    declaration = dict(operation_id=uuid.uuid4().bytes, purpose="FILE_PURPOSE_CHAT",
                       name="voice.wav", mime_type="audio/wav", size_bytes=len(audio),
                       sha256=hashlib.sha256(audio).digest())
    with running() as server, login(server, "Alice", frames, directory) as alice:
        check_history(alice, [])
        first = concurrent_send(alice, directory, text)
        alice.wait_for_push(1)
        expect_error(alice, "send_message", error_pb2.ERROR_CODE_IDEMPOTENCY_MISMATCH, **changed)
        info = alice.upload("test.jpg", "image/jpeg", data)
        image = dict(conversation_id=CHAT, client_message_id=uuid.uuid4().bytes,
                     body={"image": {"image": info, "width": 1, "height": 1}})
        second = alice.call("send_message", **image)
        assert first.key.message_id < second.key.message_id
        history = [expected(first, 1001, text), expected(second, 1001, image)]
        check_history(alice, history)
        alice.wait_for_push(2)
        assert [event.message for event in alice.pushes] == history
        partial = alice.call("begin_upload", **declaration)
        ref = dict(upload_id=partial.upload_id)
        chunk = alice.call("upload_chunk", **ref, offset=0, data=audio[:CHUNK])
        assert chunk.next_offset == CHUNK
        device, access = alice.device, alice.access
    print("Concurrent retry, mismatch rejection and attachment upload passed. Server stopped.", flush=True)

    if sessions:
        with running() as server, closing(Sender(frames, directory, server.port)) as recovered:
            recovered.device = device
            recovered.connect()
            reply = recovered.call("resume_session", access_token=access)
            assert reply.account.profile.user_id == 1001
            check_history(recovered, history)
            recovered.call("logout")
        with running() as server, closing(Sender(frames, directory, server.port)) as revoked:
            revoked.device = device
            revoked.connect()
            expect_error(revoked, "resume_session", error_pb2.ERROR_CODE_UNAUTHENTICATED, access_token=access)
        print("Demo Android session survived restart and remained revoked after logout.")

    with (
        running() as server,
        login(server, "Bob", frames, directory) as bob,
        login(server, "Alice", frames, directory) as alice,
    ):
        check_history(bob, history)
        assert alice.call("send_message", **text) == first
        assert alice.call("send_message", **image) == second
        expect_error(alice, "send_message", error_pb2.ERROR_CODE_IDEMPOTENCY_MISMATCH, **changed)
        expect_error(bob, "download_chunk", error_pb2.ERROR_CODE_PERMISSION_DENIED,
                     file_id=info.file_id, message=first.key, offset=0, length=CHUNK)
        check_download(bob, history[1], data)
        resumed = alice.call("begin_upload", **declaration)
        assert resumed.upload_id == partial.upload_id and resumed.next_offset == CHUNK
        expect_error(bob, "get_upload", error_pb2.ERROR_CODE_NOT_FOUND, **ref)
        expect_error(alice, "upload_chunk", error_pb2.ERROR_CODE_IDEMPOTENCY_MISMATCH,
                     **ref, offset=0, data=bytes(CHUNK))
        for offset in range(CHUNK, len(audio), CHUNK):
            alice.call("upload_chunk", **ref, offset=offset, data=audio[offset:offset + CHUNK])
        finished = alice.call("finish_upload", **ref).file
        assert finished.sha256 == declaration["sha256"]
        assert alice.call("finish_upload", **ref).file == finished
        # A second sender may reuse the client ID without colliding with Alice's operation.
        third = bob.call("send_message", **changed)
        assert second.key.message_id < third.key.message_id
        history.append(expected(third, 1002, changed))
        check_history(alice, history)
        check_history(bob, history)
        if not alice.pushes:
            assert alice.read_packet().HasField("event")
        assert len(alice.pushes) == 1 and alice.pushes[0].sync_seq == len(history)
        assert alice.pushes[0].message == history[-1]
    print("Restart, offline history, pagination, scoped retries, resumable upload and byte-exact recovery passed.")
    if bulk:
        bulk_recovery(running, frames, directory, history)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", type=Path, default=ROOT / "target/debug/ripple-server.exe")
    parser.add_argument("--bulk", action="store_true", help="also cross the old 4096-message limit")
    parser.add_argument("--sessions", action="store_true", help="check durable sessions using migration 0003")
    args = parser.parse_args()
    if not __debug__:
        parser.error("Run without -O so all wire assertions are enabled")
    database_url = os.environ.pop("RIPPLE_MYSQL_URL", "")
    if not re.fullmatch(r"mysql://[^@\s/?#\\]+@127\.0\.0\.1:[1-9][0-9]{0,4}/[A-Za-z0-9_]+_test", database_url):
        parser.error("Set RIPPLE_MYSQL_URL for 127.0.0.1 with an explicit port and a dedicated *_test database")
    with tempfile.TemporaryDirectory() as temp:
        exercise(args.server.resolve(strict=True), Path(temp), database_url, args.bulk, args.sessions)


if __name__ == "__main__":
    main()
