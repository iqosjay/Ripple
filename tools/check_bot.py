"""Exercise the AI queue with a synthetic provider on isolated MySQL, TLS and mail fixtures."""

from contextlib import ExitStack
import time

from check_calls import main
from check_drafts import history, operation
from check_email import register
from check_mysql import expect_error


MOCK = r'''
import os
from pathlib import Path
import sys
import time

assert len(sys.argv) == 1
assert not any(key in os.environ for key in ("RIPPLE_MYSQL_URL", "RIPPLE_AUTH_KEY_FILE", "RIPPLE_SES_CONFIG"))
assert Path(os.environ["RIPPLE_AI_KEY_FILE"]).name == "fake.key"
prompt = sys.stdin.buffer.read().decode("utf-8")
with open("count", "ab") as counter:
    counter.write(b".")
assert prompt in ("slow\n🌊", "interrupted", "timeout", "throttle", "invalid", "good", "remove", "hang")
if prompt in ("slow\n🌊", "interrupted", "remove"):
    gate = Path({"slow\n🌊": "release", "interrupted": "restart", "remove": "removed"}[prompt])
    deadline = time.monotonic() + 12
    while not gate.exists():
        if time.monotonic() > deadline:
            sys.exit(1)
        time.sleep(0.03)
if prompt == "timeout":
    sys.exit(3)
if prompt == "hang":
    time.sleep(60)
if prompt == "throttle":
    sys.exit(2)
if prompt == "invalid":
    sys.stdout.buffer.write(b"\x00")
else:
    sys.stdout.buffer.write("synthetic 🌊".encode())
'''


def wait_for(predicate, timeout=10):
    deadline = time.monotonic() + timeout
    while not predicate():
        if time.monotonic() > deadline:
            raise AssertionError("Timed out waiting for the local bot")
        time.sleep(0.05)


def send(client, room, message, key=None):
    return client.call("send_message", conversation_id=room, client_message_id=key or operation(),
                       body={"text": {"text": message}})


def suite(server, connect, listener, *, binaries, folder, tls):
    (folder / "mock_ai.py").write_text(MOCK, encoding="utf-8")
    (folder / "fake.key").touch()
    count = folder / "count"
    with server() as port, connect(port) as client:
        uid, _, _ = register(client, listener)
        room = (uid << 32) | 1
        for body in ["/ai", "/ai disabled", "ordinary"]:
            send(client, room, body)
        rows = history(client, room)
        assert "智谱" in rows[1] and "不发送账号" in rows[1] and "暂未启用" in rows[3]
        assert rows[-2:] == ["ordinary", "ordinary"] and not count.exists()
    print("Disabled AI, usage disclosure and default echo passed.")

    with server(mock_ai=True) as port, ExitStack() as stack:
        accounts = []
        for _ in range(9):
            client = stack.enter_context(connect(port))
            uid, _, _ = register(client, listener)
            accounts.append((client, (uid << 32) | 1))
        first, room = accounts[0]
        peer, second = accounts[1]
        owner, member = room >> 32, second >> 32
        pending = first.call("request_contact", target_id=member, operation_id=operation()).contact
        peer.call("decide_contact", application_id=pending.application_id, accept=True, operation_id=operation())
        private = (max(owner, member) << 32) | min(owner, member)
        expect_error(first, "send_message", first.frames.errors.ERROR_CODE_INVALID_ARGUMENT,
                     conversation_id=private, client_message_id=operation(), body={"text": {"text": "/ai private"}})
        assert not history(peer, private)
        group = first.call("create_group", name="Test", operation_id=operation()).group.group_id
        send(first, group, "/ai group")
        assert history(first, group) == ["/ai group"]
        for normal in (" /ai leading", "/air", "/AI case", "/ai"):
            send(first, room, normal)
        assert not count.exists()
        key = operation()
        question = "/ai slow\n🌊"
        sent = send(first, room, question, key)
        wait_for(count.exists)
        assert history(first, room)[-1] == question
        assert send(first, room, question, key) == sent
        expect_error(first, "send_message", first.frames.errors.ERROR_CODE_IDEMPOTENCY_MISMATCH,
                     conversation_id=room, client_message_id=key, body={"text": {"text": "/ai different"}})
        send(first, room, "/ai too soon")
        assert "处理中" in history(first, room)[-1]
        send(first, room, "independent")
        assert history(first, room)[-2:] == ["independent"] * 2
        # Remove a queued question. It must never cross the provider boundary.
        pending = send(peer, second, "/ai withdrawn")
        peer.call("delete_messages", conversation_id=second, message_ids=[pending.key.message_id],
                  for_everyone=True, operation_id=operation())
        for (client, chat), mode in zip(accounts[2:8], ("timeout", "throttle", "invalid", "good", "good", "good")):
            send(client, chat, "/ai " + mode)
        last, full = accounts[-1]
        send(last, full, "/ai full")
        assert "提问较多" in history(last, full)[-1]
        (folder / "release").touch()
        label = "【AI · 智谱】\nsynthetic 🌊"
        wait_for(lambda: history(*accounts[7])[-1] == label)
        assert send(first, room, question, key) == sent
        assert history(first, room).count(label) == 1
        assert not history(peer, second)
        assert "超时" in history(*accounts[2])[-1]
        assert "请求受限" in history(*accounts[3])[-1]
        assert "暂时不可用" in history(*accounts[4])[-1]
        send(first, room, "/ai cooldown")
        assert "12 秒" in history(first, room)[-1]
        assert count.stat().st_size == 7
        print("Command routing, nonblocking sends, idempotency, limits, withdrawal and provider errors passed.")
        interrupted = operation()
        saved_device, access = last.device, last.access
        original = send(last, full, "/ai interrupted", interrupted)
        wait_for(lambda: count.stat().st_size == 8)
    (folder / "restart").touch()
    with server(mock_ai=True) as port, connect(port, saved_device) as restored:
        restored.call("resume_session", access_token=access)
        wait_for(lambda: "中断" in history(restored, full)[-1])
        assert send(restored, full, "/ai interrupted", interrupted) == original
        assert count.stat().st_size == 8 and len(history(restored, full)) == 4
    print("Restart after claim and delivery replay issued no second provider request.")

    with server(mock_ai=True) as port, connect(port) as author, connect(port) as other:
        uid, _, _ = register(author, listener)
        other_uid, _, _ = register(other, listener)
        room, next_room = (uid << 32) | 1, (other_uid << 32) | 1
        pending = send(author, room, "/ai remove")
        wait_for(lambda: count.stat().st_size == 9)
        author.call("delete_messages", conversation_id=room, message_ids=[pending.key.message_id],
                    for_everyone=True, operation_id=operation())
        send(other, next_room, "/ai hang")
        (folder / "removed").touch()
        wait_for(lambda: count.stat().st_size == 10)
        assert not history(author, room)
        send(other, next_room, "ordinary")
        assert history(other, next_room)[-2:] == ["ordinary"] * 2
        wait_for(lambda: "回复超时" in history(other, next_room)[-1], timeout=35)
        assert count.stat().st_size == 10
    print("In-flight deletion suppressed delivery and an unresponsive provider was stopped.")


if __name__ == "__main__":
    main(suite, __doc__)
