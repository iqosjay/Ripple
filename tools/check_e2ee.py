"""Check server-side sealed chat policy on isolated MySQL, without any production accounts."""

import secrets
import uuid

from check_calls import main
from check_email import register
from check_mysql import expect_error, single_pixel_jpeg
from check_reset import platform_client
from sealed_fixture import devices, draft, envelope, public_key, publish


def operation():
    return uuid.uuid4().bytes


def suite(server, connect, listener, *, binaries, folder, tls):
    with server() as port, connect(port) as first, connect(port) as peer:
        errors = first.frames.errors
        denied, invalid = errors.ERROR_CODE_PERMISSION_DENIED, errors.ERROR_CODE_INVALID_ARGUMENT
        conflict = errors.ERROR_CODE_CONFLICT
        expect_error(first, "publish_device_key", errors.ERROR_CODE_UNAUTHENTICATED, public_key=public_key())
        owner, _, _ = register(first, listener)
        member, address, password = register(peer, listener)
        room = (max(owner, member) << 32) | min(owner, member)
        for key in (bytes(32), b"x" * 31, b"x" * 33):
            expect_error(first, "publish_device_key", invalid, public_key=key)
        key = publish(first)
        first.call("publish_device_key", public_key=key)
        expect_error(first, "publish_device_key", conflict, public_key=public_key())
        expect_error(peer, "publish_device_key", conflict, public_key=key)
        expect_error(first, "get_device_keys", denied, peer_id=1)
        expect_error(first, "get_device_keys", denied, peer_id=member)
        request = first.call("request_contact", target_id=member, operation_id=operation()).contact
        expect_error(first, "get_device_keys", denied, peer_id=member)
        peer.call("decide_contact", application_id=request.application_id, accept=True, operation_id=operation())
        assert devices(first, owner) == devices(first, member)
        expect_error(peer, "get_device_keys", conflict, peer_id=owner)
        expect_error(first, "send_message", invalid, conversation_id=room, client_message_id=operation(),
                     body={"text": {"text": "no fallback"}})
        peer_key = publish(peer)
        assert devices(first, member) == devices(peer, owner)
        message = envelope(first, member)
        fields = dict(conversation_id=room, client_message_id=operation(), body={"sealed": message})

        def reject(reason, **changes):
            attempted = dict(fields, body={"sealed": dict(message, **changes)})
            expect_error(first, "send_message", reason, **attempted)

        reject(denied, sender_key=peer_key)
        reject(invalid, keys=list(reversed(message["keys"])))
        reject(invalid, keys=message["keys"] * 2)
        reject(invalid, keys=message["keys"][:1])
        for field in ("encapsulated", "wrapped_key", "public_key"):
            reject(invalid, keys=[dict(message["keys"][0], **{field: b""}), message["keys"][1]])
        for n in (0, 27, 4801):
            reject(invalid, ciphertext=bytes(n))
        reject(invalid, file_id=b"not a uuid")
        sent = first.call("send_message", **fields)
        assert sent == first.call("send_message", **fields)
        reject(errors.ERROR_CODE_IDEMPOTENCY_MISMATCH, ciphertext=secrets.token_bytes(56))
        received, = peer.call("get_history", conversation_id=room).messages
        assert received.body.sealed.ciphertext == message["ciphertext"]
        assert peer.call("list_conversations").conversations[0].last_message == received
        print("Authenticated publication, friend-only lookup, envelope validation, history and retry passed.")

        with platform_client(first.frames, folder, port, "PLATFORM_LINUX_DESKTOP") as desktop:
            session = desktop.call("password_login", email=address.decode(), password=password).session
            desktop_key = publish(desktop)
            assert len(devices(first, member)) == 3 and len(devices(peer, member)) == 2
            assert sent == first.call("send_message", **fields)
            fields["client_message_id"] = operation()
            reject(conflict)
            rotated = desktop.call("refresh_session", operation_id=operation(), refresh_token=session.refresh_token)
            assert rotated.session.session_id == session.session_id
            assert desktop_key in [key.public_key for key in devices(first, member)]
            latest = envelope(first, member)
            desktop.call("logout")
            expect_error(first, "send_message", conflict, **dict(fields, body={"sealed": latest}))
            assert len(devices(first, member)) == 2
        print("Token rotation, stale roster rejection, logout and idempotent retry across enrollment passed.")

        group = first.call("create_group", name="Isolation", operation_id=operation()).group.group_id
        bot = (owner << 32) | 1
        for conversation in (group, bot):
            expect_error(first, "send_message", invalid, **dict(fields, conversation_id=conversation))
        patch = dict(conversation_id=room)
        for text in ("plaintext", "e2e1:", "e2e1:???", "e2e1:" + "A" * 24576,
                     draft(first, dict(envelope(first, owner), ciphertext=bytes(16413))),
                     draft(first, dict(envelope(first, owner), file_id=operation()))):
            expect_error(first, "sync_dialogs", invalid, patch=dict(patch, draft=text))
        expect_error(first, "sync_dialogs", conflict, patch=dict(patch, draft=draft(first, message)))
        text = draft(first, dict(envelope(first, owner), ciphertext=secrets.token_bytes(16412)))
        assert 16384 < len(text) <= 24576
        state, = first.call("sync_dialogs", patch=dict(patch, draft=text)).dialogs
        assert state.draft == text and not peer.call("sync_dialogs").dialogs
        clear = dict(patch, draft="", expected_revision=state.revision)
        assert not first.call("sync_dialogs", patch=clear).dialogs[0].draft
        print("No cleartext drafts, no peer keys in drafts, no sealed bot or group messages passed.")

        opaque = secrets.token_bytes(66000)
        file = first.upload("sealed.bin", "application/octet-stream", opaque)
        clear = first.upload("photo.jpg", "image/jpeg", single_pixel_jpeg())
        reject(invalid, file_id=clear.file_id)
        for conversation in (group, bot):
            expect_error(first, "send_message", invalid, conversation_id=conversation,
                         client_message_id=operation(), body={"file": file})
        licensed = dict(fields, body={"sealed": dict(message, file_id=file.file_id)})
        expect_error(peer, "send_message", denied, **licensed)
        stored = first.call("send_message", **licensed)
        get = dict(message=stored.key, file_id=file.file_id, length=1024)
        assert peer.call("download_chunk", **get).data == opaque[:1024]
        expect_error(peer, "download_chunk", denied, **dict(get, message=sent.key))
        expect_error(peer, "download_chunk", denied, **dict(get, file_id=clear.file_id))
        first.call("delete_messages", operation_id=operation(), conversation_id=room,
                   message_ids=[stored.key.message_id], for_everyone=True)
        expect_error(peer, "download_chunk", errors.ERROR_CODE_NOT_FOUND, **get)
        assert first.call("send_message", **licensed) == stored
        assert len(peer.call("get_history", conversation_id=room).messages) == 1
        with connect(port) as replacement:
            replacement.call("password_login", email=address.decode(), password=password)
            assert devices(first, owner) == devices(first, member)
            fields["client_message_id"] = operation()
            reject(conflict)
            publish(replacement)
            reject(conflict)
        print("Opaque attachment ownership, scoped downloads, revocation, no resurrection and replacement passed.")


if __name__ == "__main__":
    main(suite, __doc__)
