"""Write a private Linux SES configuration from an interactive terminal without sending mail."""

import getpass
import grp
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import warnings


def main():
    if os.geteuid() != 0 or not sys.stdin.isatty() or not sys.stderr.isatty() or len(sys.argv) != 1:
        raise SystemExit("Run as root in an interactive terminal without arguments.")
    warnings.simplefilter("error", getpass.GetPassWarning)
    destination = Path("/etc/ripple/ses.json")
    if destination.exists() and input("Replace the existing SES configuration? [y/N] ").strip().lower() != "y":
        return
    region = input("SES region (ap-guangzhou or ap-hongkong): ").strip()
    sender = input("Verified sender address: ").strip()
    template = input("Approved registration template ID: ").strip()
    reset = input("Approved password reset template ID: ").strip()
    if any(not value.isascii() or not value.isdigit() or len(value) > 18 for value in (template, reset)):
        raise SystemExit("Invalid template ID.")
    settings = {
        "region": region,
        "from_email": sender,
        "template_id": int(template),
        "reset_template_id": int(reset),
        "secret_id": getpass.getpass("CAM SecretId (hidden): "),
        "secret_key": getpass.getpass("CAM SecretKey (hidden): "),
    }
    group = grp.getgrnam("ripple").gr_gid
    script = Path(__file__).with_name("send_code.py")
    with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", dir=destination.parent,
                                     prefix=".ses-", delete=False) as tmp:
        temporary = Path(tmp.name)
        try:
            json.dump(settings, tmp)
            tmp.flush()
            os.fsync(tmp.fileno())
            os.fchown(tmp.fileno(), 0, group)
            os.fchmod(tmp.fileno(), 0o640)
            result = subprocess.run(
                ["/opt/ripple/venv/bin/python", "-I", "-B", script, "--check"],
                env={"RIPPLE_SES_CONFIG": str(temporary)}, user="ripple", group="ripple", extra_groups=[],
                stdin=subprocess.DEVNULL, timeout=10, check=False,
            )
            if result.returncode:
                raise SystemExit("Offline validation failed. Existing configuration is unchanged.")
            os.replace(temporary, destination)
        finally:
            temporary.unlink(missing_ok=True)
    print("Local configuration checked and saved. Provider permissions and delivery remain untested.")


if __name__ == "__main__":
    main()
