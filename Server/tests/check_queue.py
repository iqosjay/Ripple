"""Exercise durable private delivery against a disposable loopback MySQL instance."""
from concurrent.futures import ThreadPoolExecutor
from functools import partial
import os
from pathlib import Path
import secrets
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import uuid

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tools"))
from check_calls import arguments, temporary_database
from check_email import fixture_database, register, run
from check_mysql import expect_error
from sealed_fixture import envelope, publish


def operation():
    return uuid.uuid4().bytes


def status(client, request, *, wait=False):
    deadline = time.monotonic() + 8
    while True:
        result = client.call("get_send_status", conversation_id=request["conversation_id"],
                             client_message_id=request["client_message_id"]).result
        assert result.client_message_id == request["client_message_id"]
        if not wait or result.state != 1:
            return result
        if time.monotonic() >= deadline:
            raise AssertionError("Queued send did not reach a terminal state")
        time.sleep(0.05)


def suite(server, connect, listener, *, sql, **_):
    with server() as port, connect(port) as first, connect(port) as peer:
        errors = first.frames.errors
        owner, _, _ = register(first, listener)
        member, address, password = register(peer, listener)
        room = (max(owner, member) << 32) | min(owner, member)
        contact = first.call("request_contact", target_id=member, operation_id=operation()).contact
        peer.call("decide_contact", application_id=contact.application_id, accept=True, operation_id=operation())
        sender_key = publish(first)
        publish(peer)
        opaque = secrets.token_bytes(512)
        file = first.upload("sealed.bin", "application/octet-stream", opaque)

        def request(file_id=b""):
            return dict(conversation_id=room, client_message_id=operation(), allow_pending=True,
                        body={"sealed": envelope(first, member, file_id)})

        def block_head():
            # A future-dated predecessor lets the fixture pause one room without
            # holding a participant lock or adding a test switch to the service.
            sql(f"""INSERT INTO ripple_send_queue
                 (sender_id,client_message_id,conversation_id,request_digest,session_id,platform,body,accepted_ms,ready_ms)
                 VALUES ({owner},UNHEX(REPEAT('00',16)),{room},REPEAT('x',32),REPEAT('x',16),1,0x01,1,9223372036854775807)""")

        def release_head():
            sql("DELETE FROM ripple_send_queue WHERE client_message_id=UNHEX(REPEAT('00',16))")

        text, media, sync = request(), request(file.file_id), request()
        assert status(first, text).state == 4
        for field, limit in (("pending_count", 4096), ("pending_bytes", 16777216)):
            sql(f"UPDATE ripple_send_capacity SET {field}={limit}")
            expect_error(first, "send_message", errors.ERROR_CODE_RATE_LIMITED, **text)
            sql(f"UPDATE ripple_send_capacity SET {field}=0")
            assert status(first, text).state == 4
        block_head()
        with connect(port, first.device) as concurrent, ThreadPoolExecutor(max_workers=2) as threads:
            concurrent.call("resume_session", access_token=first.access)
            results = list(threads.map(lambda client: client.call("send_message", **text), (first, concurrent)))
        assert results[0] == results[1] == status(first, text)
        assert results[0].state == 1 and results[0].key is None and results[0].created_at == 0
        assert status(peer, text).state == 4
        assert first.call("send_message", **media).state == 1
        assert sql("SELECT pending_count FROM ripple_send_capacity") == b"2"
        assert not peer.call("get_history", conversation_id=room).messages
        assert not peer.call("get_updates", after_seq=0, limit=1).events
        for pending in (True, False):
            expect_error(first, "send_message", errors.ERROR_CODE_IDEMPOTENCY_MISMATCH,
                         **dict(text, body=sync["body"], allow_pending=pending))
        expect_error(first, "send_message", errors.ERROR_CODE_IDEMPOTENCY_MISMATCH,
                     **dict(text, conversation_id=(owner << 32) | 1, body={"text": {"text": "/echo isolated"}}))
        expect_error(first, "send_message", errors.ERROR_CODE_RATE_LIMITED, **dict(sync, allow_pending=False))
        # A lease that would normally expire on restart must survive a durable admission.
        sql("UPDATE ripple_files SET unclaimed_since_ms=1 WHERE file_id IS NOT NULL")
        sql("UPDATE ripple_send_queue SET ready_ms=9223372036854775807 WHERE body<>0x01 ORDER BY queue_id LIMIT 1")
        release_head()
        device, access = first.device, first.access
        peer_device, peer_access = peer.device, peer.access
    print("Admission, capacity, concurrent replay, sender isolation, synchronous order and operation conflicts passed.")

    with server() as port, connect(port, device) as first, connect(port, peer_device) as peer:
        first.call("resume_session", access_token=access)
        first.public_key = sender_key
        peer.call("resume_session", access_token=peer_access)
        assert status(first, text).state == status(first, media).state == 1
        assert sql("SELECT COUNT(*) FROM ripple_files WHERE file_id IS NOT NULL") == b"1"
        sql("UPDATE ripple_send_queue SET ready_ms=0")
        sent, attached = status(first, text, wait=True), status(first, media, wait=True)
        assert sent.state == attached.state == 2 and sent.created_at > 0
        assert (sent.key.message_id, attached.key.message_id) == (1, 2)
        assert sql("SELECT pending_count,pending_bytes FROM ripple_send_capacity") == b"0\t0"
        assert sql("SELECT COUNT(*) FROM ripple_send_queue") == b"0"
        assert sql("SELECT COUNT(*) FROM ripple_message_events") == b"4"
        assert peer.call("download_chunk", message=attached.key, file_id=file.file_id, length=512).data == opaque
        assert first.call("send_message", **dict(media, allow_pending=False)) == attached
        assert first.call("send_message", **text) == sent
        first.call("delete_messages", conversation_id=room, operation_id=operation(),
                   message_ids=[sent.key.message_id], for_everyone=True)
        assert first.call("send_message", **text) == status(first, text) == sent
        assert len(peer.call("get_history", conversation_id=room).messages) == 1
        print("Interrupted queue, FIFO, attachment pinning, one commit, and replay after revocation passed.")

        stale = request()
        block_head()
        assert first.call("send_message", **stale).state == 1
        with connect(port) as replacement:
            replacement.call("password_login", email=address.decode(), password=password)
            publish(replacement)
            release_head()
            failed = status(first, stale, wait=True)
            assert failed.state == 3 and failed.failure == errors.ERROR_CODE_CONFLICT and failed.key is None
            assert first.call("send_message", **stale) == failed
            assert sql("SELECT COUNT(*) FROM ripple_send_queue WHERE body IS NULL AND file_id IS NULL "
                       "AND session_id IS NULL AND platform IS NULL AND failure IS NOT NULL") == b"1"
            assert sql("SELECT COUNT(*) FROM ripple_messages") == b"2"
            assert sql("SELECT pending_count,pending_bytes FROM ripple_send_capacity") == b"0\t0"
            normal = request()
            assert first.call("send_message", **normal).state == 1
            assert status(first, normal, wait=True).key.message_id == 3
    with server() as port, connect(port, device) as first:
        first.call("resume_session", access_token=access)
        assert status(first, text) == sent and status(first, stale) == failed
        assert first.call("send_message", **normal) == status(first, normal)
        assert sql("SELECT COUNT(*) FROM ripple_messages") == b"3"
    print("Roster conflict, permanent failure, following sends and terminal replay after restart passed.")


def main():
    mysql_bin, binaries = arguments(__doc__)
    for key in ("RIPPLE_MYSQL_URL", "RIPPLE_TURN_SECRET_FILE", "RIPPLE_TURN_URLS"):
        os.environ.pop(key, None)
    with tempfile.TemporaryDirectory(prefix="ripple-queue-") as temp, socket.socket() as listener:
        folder = Path(temp)
        # Windows locks running executables. Isolate this suite from concurrent rebuilds.
        for name in ("ripple-server.exe", "rlc.exe"):
            shutil.copyfile(binaries / name, folder / name)
        listener.bind(("127.0.0.1", 0))
        listener.listen()
        listener.settimeout(15)
        with temporary_database(mysql_bin, folder) as url:
            args, env = fixture_database(mysql_bin, url)

            def query(statement):
                return subprocess.run(args, input=statement.encode("ascii"), env=env, check=True,
                                      capture_output=True, timeout=5).stdout.strip()

            run(folder, folder, url, listener, False, suite=partial(suite, sql=query), mysql_bin=mysql_bin)


if __name__ == "__main__":
    main()
