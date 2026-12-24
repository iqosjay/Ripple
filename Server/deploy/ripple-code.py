#!/usr/bin/python3 -I
"""Listen once for a demo login request in the operator's interactive terminal."""

import fcntl
import os
from pathlib import Path
import pwd
import re
import resource
import socket
import stat
import sys


RUNTIME = Path("/run/ripple-demo")
USERS = {"alice": 1001, "bob": 1002}


def receive(user_id):
    directory = RUNTIME.lstat()
    if not stat.S_ISDIR(directory.st_mode) or directory.st_uid != os.geteuid() or directory.st_mode & 0o077:
        raise SystemExit("The service runtime directory is not private.")
    os.umask(0o077)
    endpoint = RUNTIME / f"{user_id}.sock"
    with (RUNTIME / f"{user_id}.lock").open("a") as lock, socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as reader:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise SystemExit("Another operator is waiting for this account.") from None

        # A previous SSH disconnection may have left a stale endpoint.
        endpoint.unlink(missing_ok=True)
        reader.bind(str(endpoint))
        try:
            reader.settimeout(120)
            print("Ready. Request the demo code on your device within two minutes.", flush=True)
            return reader.recv(7)
        finally:
            endpoint.unlink(missing_ok=True)


def main():
    if len(sys.argv) != 2 or sys.argv[1].lower() not in USERS:
        raise SystemExit("Usage: sudo -u ripple-demo ripple-code Alice|Bob")
    if not sys.stdin.isatty() or not sys.stdout.isatty() or os.geteuid() != pwd.getpwnam("ripple-demo").pw_uid:
        raise SystemExit("Use an interactive operator terminal as ripple-demo.")
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    try:
        code = receive(USERS[sys.argv[1].lower()])
    except (KeyboardInterrupt, TimeoutError):
        raise SystemExit("No request received.") from None
    except OSError:
        raise SystemExit("Check the private demo service and its runtime directory.") from None
    if not re.fullmatch(rb"[0-9]{6}", code):
        raise SystemExit("Invalid delivery.")
    print("Demo code (request valid for 75 seconds):", code.decode("ascii"))


if __name__ == "__main__":
    main()
