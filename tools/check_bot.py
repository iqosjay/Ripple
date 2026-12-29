"""Exercise consent, context and the AI queue with isolated MySQL and a synthetic provider."""

from contextlib import ExitStack
import json
import time

from check_calls import main
from check_drafts import history, operation
from check_email import register
from check_mysql import expect_error


ANSWER = "synthetic 🌊"
LABELED = "【AI · 智谱】\n" + ANSWER
MOCK = r'''
import json
import os
from pathlib import Path
import sys
import time

assert len(sys.argv) == 1
assert not any(key in os.environ for key in ("RIPPLE_MYSQL_URL", "RIPPLE_AUTH_KEY_FILE", "RIPPLE_SES_CONFIG"))
assert Path(os.environ["RIPPLE_AI_KEY_FILE"]).name == "fake.key"
messages = json.load(sys.stdin.buffer)
assert isinstance(messages, list) and 1 <= len(messages) <= 13 and len(messages) % 2 == 1
for i, item in enumerate(messages):
    assert set(item) == {"role", "content"} and item["role"] == ("assistant" if i % 2 else "user")
    assert 0 < len(item["content"].encode()) <= 4096
assert sum(len(item["content"].encode()) for item in messages) <= 16384
with open("requests.jsonl", "a", encoding="ascii") as out:
    print(json.dumps(messages), file=out)
prompt = messages[-1]["content"]
gates = {"slow\n🌊": "release", "interrupted": "restart", "remove": "removed", "cancel": "canceled"}
if prompt in gates:
    gate = Path(gates[prompt])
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
if prompt in ("overloaded", "frequency", "quota"):
    sys.exit({"overloaded": 4, "frequency": 5, "quota": 6}[prompt])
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


def requests(folder):
    path = folder / "requests.jsonl"
    # The provider writes one line per call. Ignore a partial line while it holds the file.
    data = path.read_bytes() if path.exists() else b""
    return [json.loads(row) for row in data.split(b"\n")[:-1]]


def local(client, room, message):
    send(client, room, message)
    original, reply = history(client, room)[-2:]
    assert original == message
    return reply


def approve(client, room, first="not for the model"):
    disclosure = local(client, room, first)
    assert "智谱" in disclosure and "/agree" in disclosure
    assert "已开启" in local(client, room, "/agree")


def ask(folder, client, room, question, previous=()):
    before = len(requests(folder))
    sent = send(client, room, question)
    wait_for(lambda: history(client, room)[-2:] == [question, LABELED])
    expected = []
    for earlier in previous:
        expected.extend([{"role": "user", "content": earlier}, {"role": "assistant", "content": ANSWER}])
    expected.append({"role": "user", "content": question})
    assert requests(folder)[before:] == [expected]
    return sent.key.message_id


def conversation_checks(folder, port, connect, listener):
    with connect(port) as client:
        uid, _, _ = register(client, listener)
        room = (uid << 32) | 1
        before = len(requests(folder))
        # Pre-emptive consent must only produce the disclosure, even on exact replay.
        first = operation()
        sent = send(client, room, "/agree", first)
        assert send(client, room, "/agree", first) == sent
        notice = history(client, room)
        assert len(notice) == 2 and "/agree" in notice[-1] and "智谱" in notice[-1]
        assert "/agree" in local(client, room, "before consent")
        assert local(client, room, "/echo hello") == "hello"
        consent_id = operation()
        consent = send(client, room, "/agree", consent_id)
        assert "已开启" in history(client, room)[-1] and len(requests(folder)) == before
        # An echo that looks like a real answer cannot inject a fabricated assistant turn.
        assert local(client, room, "/echo " + LABELED) == LABELED
        question = ask(folder, client, room, "first question")
        assert local(client, room, "/echo\n/stop") == "/stop"
        follow_up = ask(folder, client, room, "follow up", ["first question"])
        # A deleted question or a hidden answer must exclude its entire pair from the next prompt.
        client.call("delete_messages", conversation_id=room, message_ids=[question],
                    for_everyone=True, operation_id=operation())
        client.call("delete_messages", conversation_id=room, message_ids=[follow_up + 1],
                    for_everyone=False, operation_id=operation())
        ask(folder, client, room, "after deletion")
        assert "已清空" in local(client, room, "/reset")
        ask(folder, client, room, "after reset")
        assert "已关闭" in local(client, room, "/stop")
        assert send(client, room, "/agree", consent_id) == consent
        assert "/agree" in local(client, room, "after stop")
        assert "已开启" in local(client, room, "/agree")
        ask(folder, client, room, "after reactivation")
        assert len(requests(folder)) == before + 5
    print("First-use consent, revocation, command replay, partial deletions and context reset passed.")

    with connect(port) as client:
        uid, _, _ = register(client, listener)
        room = (uid << 32) | 1
        approve(client, room)
        # Embedded spaces and multi-byte characters exercise the byte budget and the stdin pipe.
        questions = [str(i) + " 🌊" * 819 for i in range(5)]
        before = len(requests(folder))
        started = time.monotonic()
        for index, question in enumerate(questions):
            ask(folder, client, room, question, questions[max(0, index - 2):index])
        assert "已清空" in local(client, room, "/reset")
        assert "已关闭" in local(client, room, "/stop")
        assert "已开启" in local(client, room, "/agree")
        assert time.monotonic() - started < 12, "Burst fixture exceeded the refill window"
        assert "12 秒" in local(client, room, "over budget")
        assert len(requests(folder)) == before + 5
    print("Whole-turn UTF-8 context trimming and burst limits across reset and opt-out passed.")

    with connect(port) as client, connect(port) as queued:
        uid, _, _ = register(client, listener)
        other, _, _ = register(queued, listener)
        room, waiting = (uid << 32) | 1, (other << 32) | 1
        approve(client, room)
        approve(queued, waiting)
        before = len(requests(folder))
        send(client, room, "cancel")
        wait_for(lambda: len(requests(folder)) == before + 1)
        send(queued, waiting, "never submit this")
        assert "已关闭" in local(queued, waiting, "/stop")
        assert "已关闭" in local(client, room, "/stop")
        (folder / "canceled").touch()
        assert "已开启" in local(queued, waiting, "/agree")
        ask(folder, queued, waiting, "fresh start")
        assert len(requests(folder)) == before + 2
        assert "已关闭" in history(client, room)[-1]
        assert history(queued, waiting).count(LABELED) == 1
    print("Revocation suppressed in-flight replies and canceled queued questions before dispatch.")


def suite(server, connect, listener, *, binaries, folder, tls):
    (folder / "mock_ai.py").write_text(MOCK, encoding="utf-8")
    (folder / "fake.key").touch()
    with server() as port, connect(port) as client:
        uid, _, _ = register(client, listener)
        room = (uid << 32) | 1
        notice = local(client, room, "ordinary")
        assert "智谱" in notice and "暂未启用" in notice
        assert "暂未启用" in local(client, room, "/agree")
        assert local(client, room, "/echo offline") == "offline" and not requests(folder)
    print("Disabled AI, disclosure and explicit offline echo passed.")

    with server(mock_ai=True) as port, ExitStack() as stack:
        accounts = []
        for _ in range(9):
            client = stack.enter_context(connect(port))
            uid, _, _ = register(client, listener)
            chat = (uid << 32) | 1
            approve(client, chat)
            accounts.append((client, chat))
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
        for message in ("ordinary group message", "/echo group"):
            send(first, group, message)
        assert history(first, group) == ["ordinary group message", "/echo group"]
        for command in ("/ai", "/echo", "/echoes private", "/unknown"):
            assert "/echo" in local(first, room, command)
        assert local(first, room, "/echo  leading\n🌊 ") == " leading\n🌊 "
        assert not requests(folder)
        key = operation()
        question = "slow\n🌊"
        sent = send(first, room, question, key)
        wait_for(lambda: len(requests(folder)) == 1)
        assert requests(folder) == [[{"role": "user", "content": question}]]
        assert history(first, room)[-1] == question
        assert send(first, room, question, key) == sent
        expect_error(first, "send_message", first.frames.errors.ERROR_CODE_IDEMPOTENCY_MISMATCH,
                     conversation_id=room, client_message_id=key, body={"text": {"text": "/ai different"}})
        assert "处理中" in local(first, room, "too soon")
        assert local(first, room, "/echo independent") == "independent"
        # Remove a queued question. It must never cross the provider boundary.
        pending = send(peer, second, "withdrawn")
        peer.call("delete_messages", conversation_id=second, message_ids=[pending.key.message_id],
                  for_everyone=True, operation_id=operation())
        for (client, chat), mode in zip(accounts[2:8], ("timeout", "throttle", "invalid", "good", "good", "good")):
            send(client, chat, mode)
        last, full = accounts[-1]
        assert "提问较多" in local(last, full, "full")
        (folder / "release").touch()
        wait_for(lambda: all(history(*account)[-1] == LABELED for account in accounts[5:8]))
        assert send(first, room, question, key) == sent
        assert history(first, room).count(LABELED) == 1
        assert "已开启" in history(peer, second)[-1]
        assert "超时" in history(*accounts[2])[-1]
        assert "智谱 AI 请求受限" in history(*accounts[3])[-1]
        assert "暂时不可用" in history(*accounts[4])[-1]
        assert len(requests(folder)) == 7
        assert all(len(turn) == 1 and turn[0]["content"] != "withdrawn" for turn in requests(folder))
        ask(folder, first, room, "continue", [question])
        ask(folder, *accounts[2], "after timeout")
        for (client, chat), mode, message in zip(accounts[5:8], ("overloaded", "frequency", "quota"),
                                                 ("模型当前繁忙", "请求频率受限", "服务额度已达上限")):
            send(client, chat, mode)
            wait_for(lambda: message in history(client, chat)[-1])
        print("Command routing, nonblocking sends, idempotency, limits, withdrawal and provider errors passed.")
        interrupted = operation()
        saved_device, access = last.device, last.access
        submitted = len(requests(folder)) + 1
        prior = len(history(last, full))
        original = send(last, full, "interrupted", interrupted)
        wait_for(lambda: len(requests(folder)) == submitted)
        assert requests(folder)[-1] == [{"role": "user", "content": "interrupted"}]
        other_device, other_access = first.device, first.access
    (folder / "restart").touch()
    with server(mock_ai=True) as port, connect(port, saved_device) as restored:
        restored.call("resume_session", access_token=access)
        wait_for(lambda: "中断" in history(restored, full)[-1])
        assert send(restored, full, "interrupted", interrupted) == original
        assert len(requests(folder)) == submitted and len(history(restored, full)) == prior + 2
        with connect(port, other_device) as resumed:
            resumed.call("resume_session", access_token=other_access)
            ask(folder, resumed, room, "after restart", [question, "continue"])
    print("Restart after claim and delivery replay issued no second provider request.")

    with server(mock_ai=True) as port, connect(port) as author, connect(port) as other, connect(port) as series:
        conversation_checks(folder, port, connect, listener)
        uid, _, _ = register(author, listener)
        other_uid, _, _ = register(other, listener)
        series_uid, _, _ = register(series, listener)
        room, next_room = (uid << 32) | 1, (other_uid << 32) | 1
        series_room = (series_uid << 32) | 1
        approve(author, room)
        approve(other, next_room)
        approve(series, series_room)
        # The timeout below also replenishes two tokens without a separate sleep.
        turns = [f"number {index}" for index in range(7)]
        for index in range(5):
            ask(folder, series, series_room, turns[index], turns[:index])
        before = len(requests(folder))
        pending = send(author, room, "remove")
        wait_for(lambda: len(requests(folder)) == before + 1)
        author.call("delete_messages", conversation_id=room, message_ids=[pending.key.message_id],
                    for_everyone=True, operation_id=operation())
        send(other, next_room, "hang")
        (folder / "removed").touch()
        wait_for(lambda: len(requests(folder)) == before + 2)
        assert "已开启" in history(author, room)[-1]
        assert local(other, next_room, "/echo ordinary") == "ordinary"
        wait_for(lambda: "回复超时" in history(other, next_room)[-1], timeout=35)
        assert len(requests(folder)) == before + 2
        for index in range(5, 7):
            ask(folder, series, series_room, turns[index], turns[:index])
    print("In-flight deletion suppressed delivery and an unresponsive provider was stopped.")


if __name__ == "__main__":
    main(suite, __doc__)
