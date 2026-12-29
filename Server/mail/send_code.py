"""Submit one purpose-specific code to Tencent Cloud SES, or check readiness offline."""

import json
import os
import re
import sqlite3
import sys
from contextlib import closing, redirect_stderr, redirect_stdout
from pathlib import Path


MAX_ADDRESS_LENGTH = 254
MAX_FRAME_BYTES = MAX_ADDRESS_LENGTH + 1 + 6 + 1
MAX_CONFIG_BYTES = 4096
SEND_LIMIT = 100
DEFAULT_BUDGET = Path("/var/lib/ripple/ses-budget.sqlite3")


def initialize_budget(path):
    # Initialization is an explicit installation step. Never reset a live counter.
    if not path.is_absolute():
        raise ValueError
    os.close(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600))
    with closing(sqlite3.connect(path)) as db, db:
        db.execute("CREATE TABLE budget (id INTEGER PRIMARY KEY CHECK(id = 1), "
                   "used INTEGER NOT NULL CHECK(typeof(used) = 'integer' AND used >= 0))")
        db.execute("INSERT INTO budget VALUES (1, 0)")


def check_budget(path, *, reserve):
    # A missing or unreadable ledger must not grant another batch of sends.
    with closing(sqlite3.connect(path.as_uri() + "?mode=rw", uri=True, timeout=2)) as db, db:
        if not reserve:
            row = db.execute("SELECT used FROM budget WHERE id = 1").fetchone()
            return row is not None and type(row[0]) is int and row[0] >= 0
        # Commit before contacting SES. A timeout may mean the provider already accepted the mail.
        db.execute("PRAGMA synchronous = FULL")
        return db.execute("UPDATE budget SET used = used + 1 WHERE id = 1 AND used >= 0 AND used < ?",
                          (SEND_LIMIT,)).rowcount == 1


def valid_email(address):
    if not isinstance(address, str) or len(address) > MAX_ADDRESS_LENGTH:
        return False
    local, _, domain = address.partition("@")
    if len(local) > 64 or not re.fullmatch(r"[A-Za-z0-9_%+-]+(?:\.[A-Za-z0-9_%+-]+)*", local):
        return False
    labels = domain.split(".")
    return len(labels) >= 2 and all(
        re.fullmatch(r"[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?", label)
        for label in labels
    )


def unique_fields(items):
    fields = dict(items)
    if len(fields) != len(items):
        raise ValueError
    return fields


def read_config():
    path = Path(os.environ["RIPPLE_SES_CONFIG"])
    if not path.is_absolute() or not path.is_file():
        raise ValueError
    with path.open("rb") as file:
        data = file.read(MAX_CONFIG_BYTES + 1)
    if len(data) > MAX_CONFIG_BYTES:
        raise ValueError
    config = json.loads(data.decode("utf-8"), object_pairs_hook=unique_fields)
    required = {"secret_id", "secret_key", "region", "from_email", "template_id", "reset_template_id"}
    if not isinstance(config, dict) or config.keys() - {"budget_file"} != required:
        raise ValueError
    if "budget_file" in config and not Path(config["budget_file"]).is_absolute():
        raise ValueError
    for name in ("secret_id", "secret_key"):
        if not isinstance(config[name], str) or not re.fullmatch(r"[!-~]{1,256}", config[name]):
            raise ValueError
    if config["region"] not in ("ap-guangzhou", "ap-hongkong") or not valid_email(config["from_email"]):
        raise ValueError
    for template_id in (config["template_id"], config["reset_template_id"]):
        if type(template_id) is not int or not 0 < template_id < 2**63:
            raise ValueError
    if config["template_id"] == config["reset_template_id"]:
        raise ValueError
    return config


def main():
    args = sys.argv[1:]
    if args == ["--init-budget"]:
        initialize_budget(DEFAULT_BUDGET)
        return 0
    if args not in ([], ["--check"], ["--reset"]):
        return 1
    config = read_config()
    budget = Path(config.get("budget_file", DEFAULT_BUDGET))

    from tencentcloud.common.credential import Credential
    from tencentcloud.common.profile.client_profile import ClientProfile
    from tencentcloud.common.profile.http_profile import HttpProfile
    from tencentcloud.ses.v20201002 import models, ses_client

    credentials = Credential(config["secret_id"], config["secret_key"])
    http = HttpProfile(protocol="https", endpoint="ses.tencentcloudapi.com", reqTimeout=5)
    client = ses_client.SesClient(credentials, config["region"], ClientProfile(httpProfile=http))
    request = models.SendEmailRequest()
    request.FromEmailAddress = config["from_email"]
    reset = args == ["--reset"]
    request.Subject = "涟音 Ripple 重设密码验证码" if reset else "涟音 Ripple 注册验证码（仅用于注册）"
    request.TriggerType = 1
    request.Template = models.Template()
    request.Template.TemplateID = config["reset_template_id" if reset else "template_id"]
    if args == ["--check"]:
        return 0 if callable(client.SendEmail) and check_budget(budget, reserve=False) else 1

    # Read one byte beyond the maximum frame to reject trailing input.
    address, code, tail = sys.stdin.buffer.read(MAX_FRAME_BYTES + 1).decode("ascii").split("\n")
    if tail or not valid_email(address) or not re.fullmatch(r"[0-9]{6}", code):
        return 1
    request.Destination = [address]
    request.Template.TemplateData = json.dumps({"code": code})
    if not check_budget(budget, reserve=True):
        return 1
    message_id = client.SendEmail(request).MessageId
    return 0 if isinstance(message_id, str) and message_id.strip() else 1


if __name__ == "__main__":
    # SDK exceptions and diagnostics may include the recipient or request data.
    with redirect_stdout(None), redirect_stderr(None):
        try:
            status = main()
        except Exception:
            status = 1
    sys.exit(status)
