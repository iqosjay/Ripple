"""Check ephemeral chat activity across concurrent sessions and mock AI."""

import subprocess

from check_bot import LABELED, MOCK, approve, send, wait_for
from check_calls import main
from check_drafts import history, operation, snapshot
from check_email import register, take_notice
from check_mysql import expect_error
from sealed_fixture import envelope, publish


IDLE, TYPING, AUDIO, VIDEO, THINKING = range(5)


def notice(client, peer, action):
    value = take_notice(client, "chat_action")
    assert (value.peer_id, value.action) == (peer, action)
    if action == IDLE:
        assert value.ttl_ms == 0
    else:
        assert 0 < value.ttl_ms <= (115_000 if action == THINKING else 6_000)
    return value.ttl_ms


def no_actions(client):
    # Force the reader to consume all frames preceding this ordinary response.
    client.call("get_profile")
    assert not any(event.has("chat_action") for event in client.pushes)


def suite(server, connect, listener, *, binaries, folder, tls):
    (folder / "mock_ai.py").write_text(MOCK, encoding="utf-8")
    (folder / "fake.key").touch()
    with server(mock_ai=True) as port, connect(port) as author, connect(port) as member:
        probe = subprocess.run([binaries / "ripple-cli.exe", "probe", "--server", f"127.0.0.1:{port}",
                                "--ca", tls / "ca.pem"], capture_output=True, check=True, timeout=15)
        assert b"RL layer 1 " in probe.stdout
        errors = author.frames.errors
        user, _, _ = register(author, listener)
        expect_error(member, "set_chat_action", errors.ERROR_CODE_UNAUTHENTICATED, peer_id=user, action=TYPING)
        peer, _, _ = register(member, listener)
        publish(author)
        publish(member)
        expect_error(author, "set_chat_action", errors.ERROR_CODE_PERMISSION_DENIED, peer_id=peer, action=TYPING)
        pending = author.call("request_contact", target_id=peer, operation_id=operation()).contact
        member.call("decide_contact", application_id=pending.application_id, accept=True, operation_id=operation())
        for target, action in [(user, TYPING), (1, TYPING), (peer, THINKING)]:
            expect_error(author, "set_chat_action", errors.ERROR_CODE_INVALID_ARGUMENT, peer_id=target, action=action)

        room = (max(user, peer) << 32) | min(user, peer)
        with connect(port, member.device, layer=1) as mirror:
            mirror.call("resume_session", access_token=member.access)
            before = snapshot(mirror)
            for action in [TYPING, AUDIO, VIDEO, IDLE]:
                author.call("set_chat_action", peer_id=peer, action=action)
                notice(member, user, action)
                notice(mirror, user, action)
            assert snapshot(mirror) == before
            assert not mirror.call("get_history", conversation_id=room).messages
            no_actions(mirror)

            author.call("set_chat_action", peer_id=peer, action=TYPING)
            notice(member, user, TYPING)
            notice(mirror, user, TYPING)
            message = envelope(author, peer)
            author.call("send_message", conversation_id=room, client_message_id=operation(), body={"sealed": message})
            notice(member, user, IDLE)
            notice(mirror, user, IDLE)
            received, = mirror.call("get_history", conversation_id=room).messages
            assert received.body.sealed.ciphertext == message["ciphertext"]
            no_actions(mirror)
            with connect(port, author.device) as extra:
                extra.call("resume_session", access_token=author.access)
                extra.call("set_chat_action", peer_id=peer, action=VIDEO)
                notice(member, user, VIDEO)
                notice(mirror, user, VIDEO)
            notice(member, user, IDLE)
            notice(mirror, user, IDLE)

            bot = (peer << 32) | 1
            approve(member, bot)
            send(member, bot, "/echo test")
            no_actions(member)
            send(member, bot, "slow\n🌊")
            ttl = notice(member, 1, THINKING)
            notice(mirror, 1, THINKING)
            with connect(port, member.device) as resumed:
                resumed.call("resume_session", access_token=member.access)
                assert notice(resumed, 1, THINKING) <= ttl
                no_actions(mirror)
                (folder / "release").touch()
                notice(member, 1, IDLE)
                notice(mirror, 1, IDLE)
                notice(resumed, 1, IDLE)
            wait_for(lambda: history(mirror, bot)[-1] == LABELED)
            no_actions(mirror)
            no_actions(author)


if __name__ == "__main__":
    main(suite, __doc__)
