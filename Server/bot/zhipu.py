"""Read a bounded conversation from stdin and return only the final assistant text."""

from http.client import HTTPSConnection
import json
import os
import stat
import sys


MODEL = "glm-4.7-flash"
MAX_INPUT = 65_536
MAX_PAIRS = 6
MAX_CONTENT = 4096
MAX_CONTEXT = 16_384
MAX_RESPONSE = 128 * 1024
MAX_TEXT = 4000


def read_key(path):
    if not os.path.isabs(path):
        raise ValueError
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
    with os.fdopen(os.open(path, flags), "rb") as source:
        info = os.fstat(source.fileno())
        if not stat.S_ISREG(info.st_mode):
            raise ValueError
        if os.name == "posix" and (info.st_uid not in (0, os.geteuid()) or info.st_mode & 0o077):
            raise PermissionError
        data = source.read(1025)
    key = data.rstrip(b"\r\n")
    if not key or len(data) > 1024 or any(c < 33 or c > 126 for c in key):
        raise ValueError
    return key.decode("ascii")


def answer(payload):
    if payload.get("error") or payload.get("model", MODEL).lower() != MODEL:
        raise ValueError
    choice, = payload["choices"]
    message = choice["message"]
    finish = choice["finish_reason"]
    if finish not in ("stop", "length") or message.get("role") != "assistant" or message.get("tool_calls"):
        raise ValueError
    content = message["content"]
    if not isinstance(content, str) or "<think" in content.lower() or "</think" in content.lower():
        raise ValueError
    value = content.replace("\r\n", "\n").replace("\r", "\n").replace("\t", "    ").strip()
    if not value:
        raise ValueError
    raw = value.encode("utf-8")
    if len(raw) > MAX_TEXT or finish == "length":
        raw = raw[:MAX_TEXT].decode("utf-8", errors="ignore").encode("utf-8") + "\n…（回复已截断）".encode()
    return raw


def message_fields(pairs):
    # Reject duplicate fields before the JSON decoder can discard an earlier value.
    message = dict(pairs)
    if len(pairs) != 2 or message.keys() != {"role", "content"}:
        raise ValueError
    return message


def conversation(raw):
    if len(raw) > MAX_INPUT:
        raise ValueError
    messages = json.loads(raw.decode("utf-8"), object_pairs_hook=message_fields)
    if not isinstance(messages, list) or len(messages) % 2 != 1 or len(messages) > 2 * MAX_PAIRS + 1:
        raise ValueError
    total = 0
    for index, message in enumerate(messages):
        role = "assistant" if index % 2 else "user"
        if not isinstance(message, dict) or message["role"] != role:
            raise ValueError
        content = message["content"]
        if not isinstance(content, str) or not content.strip():
            raise ValueError
        size = len(content.encode("utf-8"))
        total += size
        if size > MAX_CONTENT or total > MAX_CONTEXT:
            raise ValueError
        if any(ch != "\n" and (ord(ch) < 32 or 127 <= ord(ch) <= 159) for ch in content):
            raise ValueError
    return messages


def complete(raw, key):
    data = json.dumps({
        "model": MODEL,
        "messages": conversation(raw),
        "thinking": {"type": "disabled"},
        "stream": False,
        "max_tokens": 1024,
    }, ensure_ascii=False).encode("utf-8")
    # HTTPSConnection verifies the requested host and never follows redirects with the credential.
    connection = HTTPSConnection("open.bigmodel.cn", timeout=18)
    try:
        connection.request("POST", "/api/paas/v4/chat/completions", body=data, headers={
            "Content-Type": "application/json",
            "Authorization": "Bearer " + key,
        })
        response = connection.getresponse()
        if response.status == 429:
            # Only pass a fixed category to Ripple. Provider details can contain account data.
            try:
                reason = json.loads(response.read(8192))["error"]["code"]
            except (ValueError, KeyError, TypeError, RecursionError):
                return 2
            if reason in ("1305", 1305):
                return 4
            if reason in ("1302", 1302):
                return 5
            if reason in ("1308", 1308, "1310", 1310):
                return 6
            return 2
        if response.status != 200:
            return 1
        body = response.read(MAX_RESPONSE + 1)
        if len(body) > MAX_RESPONSE:
            return 1
        content = answer(json.loads(body.decode("utf-8")))
        if key.encode("ascii") in content:
            return 1
        sys.stdout.buffer.write(content)
        return 0
    finally:
        connection.close()


def main():
    try:
        key = read_key(os.environ["RIPPLE_AI_KEY_FILE"])
        if sys.argv[1:] == ["--check"]:
            return 0
        if len(sys.argv) != 1:
            return 1
        return complete(sys.stdin.buffer.read(MAX_INPUT + 1), key)
    except TimeoutError:
        return 3
    except Exception:
        # Never propagate provider errors, response data or credentials into the server journal.
        return 1


if __name__ == "__main__":
    sys.exit(main())
