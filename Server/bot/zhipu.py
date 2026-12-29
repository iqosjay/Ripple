"""Read exactly one private question from stdin and return only the final assistant text."""

from http.client import HTTPSConnection
import json
import os
import stat
import sys


MODEL = "glm-4.7-flash"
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


def complete(prompt, key):
    data = json.dumps({
        "model": MODEL,
        "messages": [{"role": "user", "content": prompt}],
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
        prompt = sys.stdin.buffer.read(4097)
        if len(sys.argv) != 1 or not prompt.strip() or len(prompt) > 4096:
            return 1
        return complete(prompt.decode("utf-8"), key)
    except TimeoutError:
        return 3
    except Exception:
        # Never propagate provider errors, response data or credentials into the server journal.
        return 1


if __name__ == "__main__":
    sys.exit(main())
