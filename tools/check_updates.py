"""Exercise account event replay over RL with disposable MySQL and a loopback mail sink."""

import uuid

from check_calls import main
from check_email import register
from check_mysql import expect_error
from check_reset import platform_client
from sealed_fixture import envelope, publish


def read(client, after, count, *, limit=0, more=False):
    response = client.call("get_updates", after_seq=after, limit=limit)
    assert response.has_more == more and response.through_seq == after + count
    assert [item.sync_seq for item in response.events] == list(range(after + 1, after + count + 1))
    return response.events


def suite(server, connect, listener, *, binaries, folder, tls):
    with server() as port, connect(port) as first, connect(port) as second:
        errors = first.frames.errors
        expect_error(first, "get_updates", errors.ERROR_CODE_UNAUTHENTICATED, after_seq=0)
        owner, email, password = register(first, listener)
        member, _, _ = register(second, listener)
        read(first, 0, 0)
        expect_error(first, "get_updates", errors.ERROR_CODE_INVALID_ARGUMENT, after_seq=-1)
        expect_error(first, "get_updates", errors.ERROR_CODE_INVALID_ARGUMENT, after_seq=0, limit=257)
        expect_error(first, "get_updates", errors.ERROR_CODE_CURSOR_EXPIRED, after_seq=1)

        room = (max(owner, member) << 32) | min(owner, member)
        contact = first.call("request_contact", target_id=member, operation_id=uuid.uuid4().bytes).contact
        second.call("decide_contact", application_id=contact.application_id, accept=True, operation_id=uuid.uuid4().bytes)
        publish(first)
        publish(second)
        request = dict(conversation_id=room, client_message_id=uuid.uuid4().bytes,
                       body={"sealed": envelope(first, member)})
        saved = first.call("send_message", **request)
        assert first.call("send_message", **request) == saved
        outgoing, = read(first, 0, 1)
        incoming, = read(second, 0, 1)
        assert outgoing.message.key == incoming.message.key == saved.key
        assert incoming.message.client_message_id == request["client_message_id"]
        assert incoming.message.body.sealed.ciphertext == request["body"]["sealed"]["ciphertext"]
        assert incoming.message.my_receipt.key is None and incoming.message.author_summary is None
        assert outgoing.message.my_receipt is None and outgoing.message.author_summary.read == 0

        keys = dict(conversation_id=room, message_ids=[saved.key.message_id])
        second.call("report_delivered", **keys)
        second.call("report_read", **keys)
        second.call("report_read", **keys)
        for client in (first, second):
            delivered, = read(client, 1, 1, limit=1, more=True)
            latest, = read(client, 2, 1)
            assert delivered.receipt.receipt.key == latest.receipt.receipt.key == saved.key
            assert latest.receipt.receipt.read_at >= latest.receipt.receipt.delivered_at
            assert latest.receipt.has("author_summary") == (client is first)
            read(client, 3, 0)
        first_page = read(first, 0, 2, limit=2, more=True)
        with platform_client(first.frames, folder, port, "PLATFORM_LINUX_DESKTOP") as desktop:
            desktop.call("password_login", email=email.decode("ascii"), password=password)
            assert read(desktop, 0, 2, limit=2, more=True) == first_page
            read(desktop, 2, 1)

        second.call("delete_messages", operation_id=uuid.uuid4().bytes, **keys)
        assert all(item.deleted.message_ids == keys["message_ids"] for item in read(second, 0, 4))
        assert read(first, 0, 3)[0].message.key == saved.key
        first.call("delete_messages", operation_id=uuid.uuid4().bytes, for_everyone=True, **keys)
        for client in (first, second):
            assert all(item.deleted.conversation_id == room for item in read(client, 0, 4))

        for client in (first, second):
            client.call("watch_calls", enabled=True)
        call_id = uuid.uuid4().bytes
        first.call("start_call", call_id=call_id, peer_id=member, kind="CALL_KIND_VOICE")
        second.call("change_call", call_id=call_id, operation_id=uuid.uuid4().bytes, state=3)
        for client in (first, second):
            event, = read(client, 4, 1)
            assert event.message.body.call.call_id == call_id

        # Each echo generates two ordinary message records in the same account sequence.
        bot = (owner << 32) | 1
        for number in range(26):
            first.call("send_message", conversation_id=bot, client_message_id=uuid.uuid4().bytes,
                       body={"text": {"text": f"/echo test-{number}"}})
        assert read(first, 5, 50, more=True)[-1].message.body.text.text == "test-24"
        read(second, 5, 0)
        device, access = first.device, first.access
    with server() as port, connect(port, device) as restored:
        restored.call("resume_session", access_token=access)
        tail = read(restored, 55, 2, limit=256)
        assert tail[-1].message.body.text.text == "test-25"
        assert read(restored, 0, 57, limit=256)[-2:] == tail
        read(restored, 57, 0)
        expect_error(restored, "get_updates", errors.ERROR_CODE_CURSOR_EXPIRED, after_seq=58)
    print("Account event replay, independent cursors, receipts, tombstones, calls, Bot and restart passed.")


if __name__ == "__main__":
    main(suite, __doc__)
