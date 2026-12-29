"""No sockets, production configuration, or real credentials in these tests."""

import io
import json
import os
from pathlib import Path
import secrets
import tempfile
import unittest
from unittest.mock import patch

import zhipu


def completion(**changes):
    message = dict(role="assistant", content="Result 🌊", reasoning_content="hidden")
    message.update(changes)
    return dict(model=zhipu.MODEL, choices=[dict(message=message, finish_reason="stop")])


def prompt(*texts):
    messages = [dict(role="assistant" if i % 2 else "user", content=text) for i, text in enumerate(texts)]
    return json.dumps(messages, ensure_ascii=False).encode()


class Provider(unittest.TestCase):
    def setUp(self):
        self.connection = self.enterContext(patch.object(zhipu, "HTTPSConnection"))
        self.enterContext(patch("socket.socket.connect", side_effect=AssertionError("No network")))
        self.response = self.connection.return_value.getresponse.return_value
        self.response.status = 200
        self.response.read.return_value = json.dumps(completion()).encode()
        self.output = io.BytesIO()
        self.enterContext(patch.object(zhipu.sys, "stdout")).buffer = self.output
        self.key = secrets.token_hex(24)
        self.prompt = prompt("Test")

    def run_adapter(self, raw):
        with patch.dict(os.environ, {"RIPPLE_AI_KEY_FILE": "mock"}), patch.object(
                zhipu, "read_key", return_value=self.key), patch.object(
                zhipu.sys, "argv", ["zhipu.py"]), patch.object(zhipu.sys, "stdin") as stream:
            stream.buffer = io.BytesIO(raw)
            return zhipu.main()

    def test_only_the_selected_messages_and_fixed_settings_are_sent(self):
        self.assertEqual(self.run_adapter(prompt("Test\n🌊", "Result 🌊", 'And "this"?')), 0)
        self.connection.assert_called_once_with("open.bigmodel.cn", timeout=18)
        (method, path), options = self.connection.return_value.request.call_args
        self.assertEqual((method, path), ("POST", "/api/paas/v4/chat/completions"))
        self.assertEqual(options["headers"]["Authorization"], "Bearer " + self.key)
        self.assertEqual(json.loads(options["body"]), dict(
            model="glm-4.7-flash", messages=[
                dict(role="user", content="Test\n🌊"),
                dict(role="assistant", content="Result 🌊"),
                dict(role="user", content='And "this"?'),
            ],
            thinking=dict(type="disabled"), stream=False, max_tokens=1024))
        self.assertEqual(self.output.getvalue(), "Result 🌊".encode())

    def test_context_accepts_inclusive_limits_and_multiple_pipe_buffers(self):
        block = "🌊" * 1024
        raw = prompt(block, block, block, "x" * 4095, "y")
        self.assertEqual(self.run_adapter(raw), 0)
        self.assertEqual(self.run_adapter(prompt(*(["x"] * 13))), 0)
        self.assertEqual(self.run_adapter(self.prompt.ljust(zhipu.MAX_INPUT)), 0)
        self.assertEqual(self.connection.call_count, 3)

    def test_malformed_or_excess_context_never_opens_a_connection(self):
        block = "🌊" * 1024
        for raw in [
            b"", b"ordinary text", b"\xff", b"[]", b"{}", b"[null]", b"1", self.prompt + self.prompt,
            b'[{"role":"system","content":"instruction"}]',
            b'[{"role":"assistant","content":"wrong first role"}]',
            b'[{"role":"user","content":"test","user_id":1}]',
            b'[{"role":"system","role":"user","content":"duplicate role"}]',
            b'[{"role":"user","content":"duplicate","content":"test"}]',
            b'[{"role":"user","content":"\\ud800"}]',
            prompt("first", "last"), prompt("a", "b", "c").replace(b"assistant", b"user"),
            prompt("a", "b", "c").replace(b"assistant", b"tool"),
            prompt(None), prompt([]), prompt(42), prompt("first", " \n", "third"),
            prompt("a\x00b"), prompt("a\rb"), prompt("a\u0085b"),
            prompt(block + "x"), prompt(block, block, block, block, "y"),
            prompt(*(["x"] * 15)), self.prompt.ljust(zhipu.MAX_INPUT + 1),
        ]:
            with self.subTest(length=len(raw)):
                self.assertEqual(self.run_adapter(raw), 1)
        self.connection.assert_not_called()
        self.assertFalse(self.output.getvalue())

    def test_rejects_redirects_rate_limits_and_server_errors_without_retry(self):
        for status, code in [(302, 1), (503, 1)]:
            self.response.status = status
            self.assertEqual(zhipu.complete(self.prompt, self.key), code)
        self.assertEqual(self.connection.call_count, 2)
        self.response.read.assert_not_called()
        self.assertFalse(self.output.getvalue())

    def test_limited_provider_returns_only_a_category(self):
        self.response.status = 429
        for reason, result in [(1302, 5), ("1305", 4), (1308, 6), ("1310", 6), (1113, 2), (None, 2)]:
            self.response.read.return_value = json.dumps({"error": {"code": reason, "message": "private"}}).encode()
            self.assertEqual(zhipu.complete(self.prompt, self.key), result)
        self.response.read.return_value = b"unexpected provider response"
        self.assertEqual(zhipu.complete(self.prompt, self.key), 2)
        self.assertEqual(self.connection.call_count, 7)
        self.assertFalse(self.output.getvalue())

    def test_rejects_sensitive_or_invalid_output(self):
        self.response.read.return_value = json.dumps(completion(content=self.key)).encode()
        self.assertEqual(zhipu.complete(self.prompt, self.key), 1)
        for message in (completion(content="<think>secret</think>"),
                        completion(role="system"), completion(content=" "), completion(tool_calls=[{}]),
                        dict(completion(), model="unexpected"), dict(completion(), error="failed")):
            self.response.read.return_value = json.dumps(message).encode()
            with self.assertRaises(ValueError):
                zhipu.complete(self.prompt, self.key)
        self.assertFalse(self.output.getvalue())

    def test_output_and_response_are_bounded(self):
        text = zhipu.answer(completion(content="🌊" * 2050)).decode()
        self.assertIn("截断", text)
        self.assertLess(len(text.encode()), 4050)
        self.response.read.return_value = bytes(zhipu.MAX_RESPONSE + 1)
        self.assertEqual(zhipu.complete(self.prompt, self.key), 1)
        self.assertFalse(self.output.getvalue())

    def test_private_file_and_offline_configuration_check(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "temporary.key"
            path.write_text(self.key, encoding="ascii")
            path.chmod(0o600)
            with patch.dict(os.environ, {"RIPPLE_AI_KEY_FILE": str(path)}), patch.object(
                    zhipu.sys, "argv", ["zhipu.py", "--check"]):
                self.assertEqual(zhipu.main(), 0)
                if os.name == "posix":
                    path.chmod(0o644)
                    self.assertEqual(zhipu.main(), 1)
                    path.chmod(0o600)
                path.write_text("bad\nheader", encoding="ascii")
                self.assertEqual(zhipu.main(), 1)
            self.connection.assert_not_called()
            self.assertFalse(self.output.getvalue())


if __name__ == "__main__":
    unittest.main()
