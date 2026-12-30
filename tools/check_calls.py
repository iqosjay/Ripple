"""Exercise Android and desktop signaling against a fresh, private Windows MySQL instance."""

import argparse
from contextlib import contextmanager
import os
from pathlib import Path
import secrets
import socket
import subprocess
import tempfile
import time
import uuid
from unittest.mock import patch

from check_email import register, run
from check_mysql import ROOT, expect_error


@contextmanager
def temporary_database(bin_dir, folder):
    # Never open an existing schema or read the user's database options.
    data = folder / "mysql"
    with socket.socket() as reservation:
        reservation.bind(("127.0.0.1", 0))
        port = reservation.getsockname()[1]
    password = secrets.token_hex(32)
    runtime_password = secrets.token_hex(32)
    init = folder / "bootstrap.sql"
    init.write_text(
        "ALTER USER 'root'@'localhost' ACCOUNT LOCK;\n"
        "CREATE DATABASE ripple_calls_test;\n"
        f"CREATE USER 'fixture'@'127.0.0.1' IDENTIFIED BY '{password}';\n"
        f"CREATE USER 'ripple_layer1'@'127.0.0.1' IDENTIFIED BY '{runtime_password}';\n"
        "GRANT ALL ON ripple_calls_test.* TO 'fixture'@'127.0.0.1' WITH GRANT OPTION;\n"
        "GRANT SHUTDOWN ON *.* TO 'fixture'@'127.0.0.1';\n", encoding="ascii")
    daemon = [bin_dir / "mysqld.exe", "--no-defaults", f"--basedir={bin_dir.parent}",
              f"--datadir={data}", "--skip-log-bin", "--mysqlx=OFF", "--secure-file-priv=NULL",
              "--innodb-buffer-pool-size=64M"]
    client = ["--no-defaults", "--no-login-paths", "--protocol=TCP", "--host=127.0.0.1",
              f"--port={port}", "--user=fixture", "--connect-timeout=2", "--ssl-mode=REQUIRED"]
    env = dict(os.environ, MYSQL_PWD=password)
    mysql = [bin_dir / "mysql.exe", *client, "--batch", "--skip-column-names", "--database=ripple_calls_test"]
    # Initialize offline and lock root before accepting any network connections.
    subprocess.run([*daemon, "--initialize-insecure"], cwd=folder, capture_output=True, check=True, timeout=90)
    process = subprocess.Popen([*daemon, "--bind-address=127.0.0.1", f"--port={port}", "--skip-name-resolve",
                                f"--init-file={init}", "--console"], cwd=folder, stdout=subprocess.DEVNULL,
                               stderr=subprocess.DEVNULL)
    verified = False
    try:
        deadline = time.monotonic() + 40
        while process.poll() is None and time.monotonic() < deadline:
            try:
                status = subprocess.run([*mysql, "--execute=SELECT @@datadir"], env=env, capture_output=True, timeout=5)
            except subprocess.TimeoutExpired:
                # The first TLS connection can stall while the temporary server starts.
                continue
            if status.returncode == 0:
                if not data.samefile(Path(os.fsdecode(status.stdout.strip()))):
                    raise RuntimeError("Unexpected test server data directory")
                verified = True
                break
            time.sleep(0.2)
        if not verified:
            raise RuntimeError("Private MySQL 8.4 instance failed to start")
        init.unlink()
        schema = (ROOT / "Server/migrations/mysql/0001_layer1.sql").read_bytes()
        grants = (ROOT / "Server/deploy/mysql_layer1_grants.sql").read_bytes()
        for sql in (schema, grants.replace(b"ripple_layer1.", b"ripple_calls_test.")):
            subprocess.run(mysql, input=sql, cwd=folder, env=env, check=True, timeout=30)
        yield f"mysql://ripple_layer1:{runtime_password}@127.0.0.1:{port}/ripple_calls_test"
    finally:
        try:
            if verified and process.poll() is None:
                subprocess.run([bin_dir / "mysqladmin.exe", *client, "shutdown"], cwd=folder,
                               env=env, capture_output=True, timeout=20)
                process.wait(timeout=10)
        finally:
            if process.poll() is None:
                process.kill()
                process.wait(timeout=10)


def terminal_records(server, connect, listener):
    # Exercise publisher-only metadata and deletion with raw RL, independent of UI projections.
    with server() as port, connect(port) as caller, connect(port) as callee:
        owner, _, _ = register(caller, listener)
        member, _, _ = register(callee, listener)
        room = (max(owner, member) << 32) | min(owner, member)
        contact = caller.call("request_contact", target_id=member, operation_id=uuid.uuid4().bytes).contact
        callee.call("decide_contact", application_id=contact.application_id, accept=True, operation_id=uuid.uuid4().bytes)
        for client in (caller, callee):
            client.call("watch_calls", enabled=True)
        for actor, outcome in ((callee, 3), (caller, 4)):
            call_id = uuid.uuid4().bytes
            caller.call("start_call", call_id=call_id, peer_id=member, kind="CALL_KIND_VOICE")
            terminal = dict(call_id=call_id, operation_id=uuid.uuid4().bytes, state=outcome)
            response = actor.call("change_call", **terminal)
            assert response == actor.call("change_call", **terminal)
            item, = callee.call("get_history", conversation_id=room).messages
            assert item.body.call.result == outcome and item.body.call.duration_ms == 0
            assert item.sender_id == owner and item.client_message_id == item.body.call.call_id == call_id
            conversation, = callee.call("list_conversations").conversations
            assert conversation.last_message.body == item.body
            assert conversation.unread_count == (1 if actor is caller else 0)
            expect_error(caller, "send_message", caller.frames.errors.ERROR_CODE_INVALID_ARGUMENT,
                         conversation_id=room, client_message_id=uuid.uuid4().bytes, body=item.body)
            if actor is callee:
                caller.call("delete_messages", operation_id=uuid.uuid4().bytes, conversation_id=room,
                            message_ids=[item.key.message_id], for_everyone=True)
                assert response == actor.call("change_call", **terminal)
                assert not callee.call("get_history", conversation_id=room).messages
        device, access = callee.device, callee.access
    with server() as port, connect(port, device) as restored:
        restored.call("resume_session", access_token=access)
        saved, = restored.call("get_history", conversation_id=room).messages
        assert saved == item
    print("Recorded rejection and cancellation, unread state, forgery rejection, deletion, retry and restart passed.")


def call_suite(server, connect, listener, *, binaries, folder, tls):
    terminal_records(server, connect, listener)
    with server() as port:
        env = dict(os.environ, RIPPLE_TEST_CA=str(tls / "ca.pem"), RIPPLE_TEST_PORT=str(port))
        for role in ("CALLER", "CALLEE", "STRANGER"):
            with connect(port) as client:
                expect_error(client, "watch_calls", client.frames.errors.ERROR_CODE_UNAUTHENTICATED, enabled=True)
                _, address, password = register(client, listener)
                env[f"RIPPLE_TEST_{role}_EMAIL"] = address.decode("ascii")
                env[f"RIPPLE_TEST_{role}_PASSWORD"] = password.decode("ascii")
        # Only generated example.test accounts and the temporary CA reach the Rust client.
        subprocess.run(["cargo", "test", "--locked", "-p", "ripple-client-core", "--test", "calls",
                        "--", "--ignored", "--exact", "android_desktop_call_flow"], cwd=ROOT, env=env, check=True, timeout=240)


@patch.dict(os.environ)
def run_isolated(mysql_bin, binaries, suite=None, *, replacement=False, social_only=False):
    # Each suite owns its database, mail sink and optional TURN fixture.
    for key in ("RIPPLE_MYSQL_URL", "RIPPLE_TURN_SECRET_FILE", "RIPPLE_TURN_URLS"):
        os.environ.pop(key, None)
    with tempfile.TemporaryDirectory(prefix="ripple-loopback-") as temp, socket.socket() as listener:
        folder = Path(temp)
        listener.bind(("127.0.0.1", 0))
        listener.listen()
        listener.settimeout(15)
        if suite is call_suite:
            secret_file = folder / "turn.secret"
            secret_file.write_text(secrets.token_hex(32), encoding="ascii")
            os.environ.update(RIPPLE_TURN_SECRET_FILE=str(secret_file),
                              RIPPLE_TURN_URLS="turn:example.test:3478?transport=udp,turn:example.test:3478?transport=tcp")
        with temporary_database(mysql_bin, folder) as url:
            run(folder, binaries, url, listener, replacement, social_only=social_only, suite=suite,
                mysql_bin=mysql_bin)


def arguments(description):
    parser = argparse.ArgumentParser(description=description)
    parser.add_argument("--mysql-bin", type=Path, required=True, help="MySQL 8.4 bin directory")
    parser.add_argument("--binaries", type=Path, default=ROOT / "target/debug", help="Folder containing Ripple binaries")
    args = parser.parse_args()
    if not __debug__:
        parser.error("Run without Python optimization so integration checks remain enabled")
    binaries = args.binaries.resolve(strict=True)
    for name in ("ripple-server.exe", "rlc.exe"):
        if not (binaries / name).is_file():
            parser.error(f"Build {name} first")
    return args.mysql_bin.resolve(strict=True), binaries


def main(suite=call_suite, description=__doc__):
    run_isolated(*arguments(description), suite=suite)


if __name__ == "__main__":
    main()
