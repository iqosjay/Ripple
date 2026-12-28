"""Verify group membership boundaries, notifications and restart on an isolated email server."""

import secrets
import time
import uuid

from check_email import main, receive
from check_mysql import expect_error, single_pixel_jpeg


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
    assert event.has("group_list_changed") and not vars(event.group_list_changed)


def exercise(server, connect, listener, **_):
    def register(client):
        email = f"{uuid.uuid4().hex}@example.test"
        password = secrets.token_urlsafe(24).encode()
        challenge = client.call("registration_code", operation_id=operation(), email=email)
        client.call("register", email=email, password=password, code=receive(listener),
                    operation_id=operation(), challenge_id=challenge.challenge_id)
        session = client.call("password_login", email=email, password=password).session
        client.user_id = session.account.profile.user_id
        client.access = session.access_token
        return client.access

    with server() as port, connect(port) as a, connect(port) as b:
        register(a)
        token, device = register(b), b.device
        assert a.call("list_groups", watch_changes=True).watching
        jpeg = single_pixel_jpeg()
        secure = a.call("create_group", operation_id=operation(), name="Review").group
        assert secure.join_policy == 2
        gid = secure.group_id
        def edit(**fields):
            return a.call("update_group", operation_id=operation(), group_id=gid, **fields).group
        def apply():
            return b.call("join_group", operation_id=operation(), group_id=gid).application
        def pending():
            return a.call("list_join_applications", group_id=gid).applications
        def decide(request, accept):
            fields = dict(operation_id=operation(), group_id=gid, application_id=request.application_id, accept=accept)
            decision = a.call("decide_join", **fields)
            assert a.call("decide_join", **fields) == decision
            return decision.application
        assert send(a, gid, "before review") == 1
        first = apply()
        assert first.state == 1 and apply().application_id == first.application_id
        assert len(pending()) == 1 and pending()[0].applicant.user_id == b.user_id
        assert next(g for g in a.call("list_groups").groups if g.group_id == gid).pending_count == 1
        expect_error(b, "get_history", 201, conversation_id=gid)
        expect_error(b, "list_join_applications", 201, group_id=gid)
        assert decide(first, False).state == 3 and not pending()
        second = apply()
        assert second.application_id != first.application_id
        assert decide(second, True).state == 2 and not pending()
        expect_error(b, "decide_join", 103, group_id=gid, application_id=first.application_id, accept=True, operation_id=operation())
        expect_error(b, "update_group", 103, group_id=gid, name="Spoofed", operation_id=operation())
        expect_error(b, "list_join_applications", 103, group_id=gid)
        avatar = b.upload("avatar.jpg", "image/jpeg", jpeg, "FILE_PURPOSE_USER_AVATAR")
        profile = b.call("update_profile", operation_id=operation(), avatar_file_id=avatar.file_id).profile
        roster = a.call("list_members", group_id=gid).members
        assert next(m.user for m in roster if m.user.user_id == b.user_id) == profile
        assert edit(name=" Renamed ", avatar_jpeg=jpeg).name == "Renamed"
        assert b.call("get_group", group_id=gid, include_avatar=True).avatar_jpeg == jpeg
        assert not edit(avatar_jpeg=b"").avatar_file_id
        assert send(a, gid, "one") == 2 and send(a, gid, "two") == 3
        assert send(b, gid, "three") == 4
        def unread():
            return next(g for g in b.call("list_groups").groups if g.group_id == gid).unread_count
        assert unread() == 2
        expect_error(b, "report_read", 103, conversation_id=gid, message_ids=[2, 1])
        expect_error(b, "report_read", 103, conversation_id=gid, message_ids=[4])
        assert unread() == 2
        read = b.call("report_read", conversation_id=gid, message_ids=[3])
        assert read.receipts[0].key.message_id == 3 and read.receipts[0].key.conversation_id == gid
        assert b.call("report_read", conversation_id=gid, message_ids=[3]) == read
        assert unread() == 1
        history = a.call("get_history", conversation_id=gid).messages
        assert [m.author_summary.read for m in history[:3]] == [0, 0, 1]
        assert [m.author_summary.recipients for m in history[:3]] == [0, 1, 1]
        assert history[3].my_receipt.key is None and history[3].my_receipt.user_id == a.user_id
        b.call("leave_group", group_id=gid, operation_id=operation())
        assert apply().state == 1 and edit(join_policy="JOIN_POLICY_OPEN").join_policy == 1
        assert not pending() and apply().state == 2
        assert unread() == 1
        print("Owner profile, admission, membership boundaries and explicit group read receipts passed.")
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

    with server() as port, connect(port, device) as b:
        b.call("resume_session", access_token=token)
        rows = b.call("list_groups", watch_changes=True).groups
        assert next(g for g in rows if g.group_id == gid).unread_count == 1
        assert b.call("get_group", group_id=gid).group.name == "Renamed"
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
        params = dict(conversation_id=group_id, pagination={"page": {"limit": 6}})
        middle = b.call("get_history", **params, around_message_id=22)
        assert middle.has_newer and middle.page.has_more and 22 in [m.key.message_id for m in middle.messages]
        tail = b.call("get_history", **params, after_message_id=44)
        assert [m.key.message_id for m in tail.messages] == [45, 47] and not tail.has_newer
        print(f"Group notification, retry, restart and membership-scoped paging passed ({elapsed:.1f} ms).")


if __name__ == "__main__":
    main(exercise)
