"""Exercise Android v1 group RPCs and notifications on a disposable loopback MySQL server."""

import argparse
from contextlib import closing, contextmanager
import os
from pathlib import Path
import tempfile
import time
from urllib.parse import urlsplit
import uuid

from check_mysql import LocalServer, ROOT, bindings, expect_error, login, prepare_tls, single_pixel_jpeg


def operation():
    return uuid.uuid4().bytes


def send(client, group_id, text):
    fields = dict(conversation_id=group_id, client_message_id=operation(), body={"text": {"text": text}})
    reply = client.call("send_message", **fields)
    assert reply.key.conversation_id == group_id
    assert client.call("send_message", **fields) == reply
    return reply.key.message_id


def check_notice(client):
    event = client.read_packet().event
    assert event.HasField("group_list_changed") and not event.group_list_changed.ByteSize()


def exercise(directory, database, binary):
    frames = bindings(directory)
    tls = prepare_tls(directory)

    @contextmanager
    def server():
        with closing(LocalServer(binary, tls, directory, database)) as instance:
            instance.port = int(instance.wait_for(rb"Ripple listening on 127\.0\.0\.1:(\d+)").group(1))
            yield instance

    with server() as first, login(first, "Alice", frames, directory) as a, login(first, "Bob", frames, directory) as b:
        assert a.call("list_groups", watch_changes=True).watching
        jpeg = single_pixel_jpeg()
        description = "Local 🌊\nDescription"
        created = a.call("create_group", operation_id=operation(), name="Local 🌊", join_policy="JOIN_POLICY_OPEN",
                         description=description, avatar_jpeg=jpeg)
        assert created.group.description == description and len(created.group.avatar_file_id) == 16
        group_id = created.group.group_id
        assert created.group.owner_id == a.user_id
        assert send(a, group_id, "before") == 1
        expect_error(b, "get_history", 201, conversation_id=group_id)
        expect_error(b, "get_group", 201, group_id=group_id, include_avatar=True)
        b.call("join_group", group_id=group_id, operation_id=operation())
        assert b.call("list_groups", watch_changes=True).watching
        visible = b.call("get_history", conversation_id=group_id)
        assert not visible.messages
        start = time.monotonic()
        assert send(a, group_id, "line one\n🌊") == 2
        check_notice(b)
        latest = b.call("get_history", conversation_id=group_id)
        assert len(latest.messages) == 1 and latest.messages[0].body.text.text == "line one\n🌊"
        elapsed = (time.monotonic() - start) * 1000
        assert send(b, group_id, "reply") == 3
        for index in range(4, 46):
            assert send(a, group_id, f"synthetic-{index}") == index
        b.call("leave_group", group_id=group_id, operation_id=operation())
        assert send(a, group_id, "absent") == 46
        b.call("join_group", group_id=group_id, operation_id=operation())
        assert send(b, group_id, "back") == 47
        assert not b.call("get_updates", after_seq=0).events

    with server() as second, login(second, "Bob", frames, directory) as b:
        rows = b.call("list_groups", watch_changes=True).groups
        room = next(row for row in rows if row.group_id == group_id)
        assert room.avatar_file_id == created.group.avatar_file_id and room.description == description
        assert not b.call("get_group", group_id=group_id).avatar_jpeg
        assert b.call("get_group", group_id=group_id, include_avatar=True).avatar_jpeg == jpeg
        roster = b.call("list_members", group_id=group_id).members
        assert len(roster) == 2
        cursor = b""
        ids = []
        while True:
            batch = b.call("get_history", conversation_id=group_id, pagination={"page": {"cursor": cursor, "limit": 40}})
            ids[:0] = [m.key.message_id for m in batch.messages]
            if not batch.page.has_more:
                break
            cursor = batch.page.next_cursor
            assert cursor and len(ids) <= 45
        assert ids == [*range(2, 46), 47]
    print(f"Android v1 loopback passed. Notification, send retry and read took {elapsed:.1f} ms.")
    print("After process restart, two history batches returned exactly 45 authorized messages.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binaries", type=Path, default=ROOT / "target/debug")
    options = parser.parse_args()
    database = os.environ["RIPPLE_MYSQL_URL"]
    parsed = urlsplit(database)
    if parsed.hostname != "127.0.0.1" or parsed.path != "/ripple_group_test" or parsed.query or parsed.fragment:
        raise RuntimeError("Use an isolated local ripple_group_test database")
    os.environ.pop("RIPPLE_AUTH_KEY_FILE", None)
    with tempfile.TemporaryDirectory() as temporary:
        exercise(Path(temporary), database, options.binaries.resolve() / "ripple-server.exe")
