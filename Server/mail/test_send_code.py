"""Offline checks for the isolated Python entry point. No SDK or account required."""

import io
import json
import os
import runpy
import sqlite3
import sys
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch


SCRIPT = Path(__file__).resolve().with_name("send_code.py")
HELPER = runpy.run_path(str(SCRIPT))
FRAME = b"user+tag@a-b.test\n001203\n"
CONFIG = dict(secret_id="test-id", secret_key="test-key", region="ap-guangzhou",
              from_email="sender@example.test", template_id=42, reset_template_id=43)


class SendCodeTest(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.path = Path(directory.name) / "config.json"
        self.budget = self.path.with_name("mail budget.sqlite3")
        HELPER["initialize_budget"](self.budget)
        self.config = dict(CONFIG, budget_file=str(self.budget))
        self.path.write_text(json.dumps(self.config), encoding="utf-8")
        self.send = Mock(return_value=SimpleNamespace(MessageId="accepted"))
        self.client = Mock(return_value=SimpleNamespace(SendEmail=self.send))
        self.modules = {
            "tencentcloud.common.credential": SimpleNamespace(Credential=Mock()),
            "tencentcloud.common.profile.client_profile": SimpleNamespace(ClientProfile=SimpleNamespace),
            "tencentcloud.common.profile.http_profile": SimpleNamespace(HttpProfile=SimpleNamespace),
            "tencentcloud.ses.v20201002": SimpleNamespace(
                models=SimpleNamespace(SendEmailRequest=SimpleNamespace, Template=SimpleNamespace),
                ses_client=SimpleNamespace(SesClient=self.client),
            ),
        }

    def invoke(self, *args, frame=FRAME):
        output = io.StringIO()
        streams = dict(stdin=SimpleNamespace(buffer=io.BytesIO(frame)), stdout=output, stderr=output)
        with patch.dict(os.environ, RIPPLE_SES_CONFIG=str(self.path)), patch.dict(sys.modules, self.modules):
            with patch.multiple(sys, argv=[str(SCRIPT), *args], **streams), self.assertRaises(SystemExit) as result:
                runpy.run_path(str(SCRIPT), run_name="__main__")
        self.assertEqual("", output.getvalue())
        return result.exception.code

    def test_offline_readiness(self):
        self.path.write_text(json.dumps(dict(self.config, region="ap-hongkong")), encoding="utf-8")
        self.assertEqual(0, self.invoke("--check", frame=b""))
        self.assertEqual("ap-hongkong", self.client.call_args.args[1])
        self.modules["tencentcloud.ses.v20201002"] = None
        self.assertEqual(1, self.invoke("--check"))
        self.send.assert_not_called()

    def test_single_template_request(self):
        self.assertEqual(0, self.invoke())
        _, region, profile = self.client.call_args.args
        self.assertEqual("ap-guangzhou", region)
        self.assertEqual(dict(protocol="https", endpoint="ses.tencentcloudapi.com", reqTimeout=5),
                         vars(profile.httpProfile))
        self.send.assert_called_once()
        request, = self.send.call_args.args
        self.assertEqual(SimpleNamespace(
            FromEmailAddress=CONFIG["from_email"], Subject="涟音 Ripple 注册验证码（仅用于注册）", TriggerType=1,
            Destination=["user+tag@a-b.test"],
            Template=SimpleNamespace(TemplateID=42, TemplateData=json.dumps({"code": "001203"})),
        ), request)

    def test_reset_template_and_shared_budget(self):
        self.assertEqual(0, self.invoke("--reset"))
        request, = self.send.call_args.args
        self.assertEqual("涟音 Ripple 重设密码验证码", request.Subject)
        self.assertEqual(43, request.Template.TemplateID)
        self.assertEqual({"code": "001203"}, json.loads(request.Template.TemplateData))
        self.assertEqual(0, self.invoke())
        with closing(sqlite3.connect(self.config["budget_file"])) as db:
            self.assertEqual((2,), db.execute("SELECT used FROM budget").fetchone())

    def test_invalid_config(self):
        for overrides in (dict(budget_file="relative.db"), dict(secret_key=""), dict(secret_id=" \n"), dict(region=""),
                          dict(template_id=True), dict(template_id=0), dict(template_id="42"),
                          dict(reset_template_id=True), dict(reset_template_id=42), dict(reset_template_id=0),
                          dict(from_email="a@example.test\r\nBcc: b@example.test"), dict(subject="custom")):
            self.path.write_text(json.dumps(dict(self.config, **overrides)), encoding="utf-8")
            self.assertEqual(1, self.invoke("--check"))
        for content in ("{}", "null", "{", " " * 4096 + json.dumps(CONFIG),
                        json.dumps(CONFIG)[:-1] + ', "template_id": 42}'):
            self.path.write_text(content, encoding="utf-8")
            self.assertEqual(1, self.invoke())
        self.path = Path("relative.json")
        self.assertEqual(1, self.invoke("--check"))
        self.client.assert_not_called()

    def test_invalid_input(self):
        for address in (b"a", b"..@a.test", b"x@a", b"a@a-.test", b"a@-b.test", b"a@b..test",
                        b"a@b.test,c@d.test", b"x@a.test\r\nCc: y@b.test", b"\xff@a.test",
                        b"u" * 65 + b"@a.test", b"x@" + b"b" * 64 + b".test"):
            self.assertEqual(1, self.invoke(frame=address + b"\n123456\n"))
        for frame in (b"", FRAME[:-1], FRAME + b"x", FRAME + b"\n", FRAME + FRAME,
                      FRAME.replace(b"001203", b"12345"), FRAME.replace(b"001203", b"00000a")):
            self.assertEqual(1, self.invoke(frame=frame))
        self.assertEqual(1, self.invoke("--send"))
        self.send.assert_not_called()

    def test_frame_length_limit(self):
        address = b"u" * 64 + b"@" + (b"a" * 63 + b".") * 2 + b"b" * 61
        self.assertEqual(254, len(address))
        self.assertEqual(0, self.invoke(frame=address + b"\n123456\n"))
        self.assertEqual(1, self.invoke(frame=address + b"c\n123456\n"))
        self.assertEqual(1, self.invoke(frame=address + b"\n123456\nx"))
        self.send.assert_called_once()

    def test_fail_closed_without_retry(self):
        def timeout(request):
            print(request)
            print("diagnostic", file=sys.stderr)
            raise TimeoutError("private request data")

        for message_id in (None, "", " ", 42):
            self.send.return_value.MessageId = message_id
            self.assertEqual(1, self.invoke())
        self.send.reset_mock()
        self.send.side_effect = timeout
        self.assertEqual(1, self.invoke())
        self.send.assert_called_once()

    def used(self):
        with closing(sqlite3.connect(self.budget)) as db:
            return db.execute("SELECT used FROM budget").fetchone()[0]

    def test_cap_survives_restarts_and_counts_uncertain_delivery(self):
        self.assertEqual(0, self.invoke("--check"))
        self.assertEqual(1, self.invoke(frame=b"invalid"))
        self.assertEqual(0, self.used())
        for _ in range(99):
            self.assertEqual(0, self.invoke())
        self.send.side_effect = TimeoutError()
        self.assertEqual(1, self.invoke())
        self.send.side_effect = None
        with self.assertRaises(FileExistsError):
            HELPER["initialize_budget"](self.budget)
        self.assertEqual(0, self.invoke("--check"))
        self.assertEqual(1, self.invoke(frame=b"other@example.test\n008121\n"))
        self.assertEqual(100, self.used())
        self.assertEqual(100, self.send.call_count)

    def test_concurrent_reservations_do_not_exceed_cap(self):
        def reserve(_):
            return HELPER["check_budget"](self.budget, reserve=True)

        with ThreadPoolExecutor(max_workers=12) as workers:
            self.assertEqual(100, sum(workers.map(reserve, range(140))))
        self.assertEqual(100, self.used())

    def test_missing_or_broken_budget_cannot_reset_limit(self):
        self.budget.unlink()
        self.assertEqual(1, self.invoke())
        self.assertFalse(self.budget.exists())
        self.budget.write_bytes(b"broken")
        self.assertEqual(1, self.invoke("--check"))
        self.assertEqual(1, self.invoke())
        self.send.assert_not_called()


if __name__ == "__main__":
    unittest.main()
