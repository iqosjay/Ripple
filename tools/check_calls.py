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
    init = folder / "bootstrap.sql"
    init.write_text(
        "ALTER USER 'root'@'localhost' ACCOUNT LOCK;\n"
        "CREATE DATABASE ripple_calls_test;\n"
        f"CREATE USER 'fixture'@'127.0.0.1' IDENTIFIED BY '{password}';\n"
        "GRANT ALL ON ripple_calls_test.* TO 'fixture'@'127.0.0.1';\n"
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
            status = subprocess.run([*mysql, "--execute=SELECT @@datadir"], env=env, capture_output=True, timeout=5)
            if status.returncode == 0:
                if not data.samefile(Path(os.fsdecode(status.stdout.strip()))):
                    raise RuntimeError("Unexpected test server data directory")
                verified = True
                break
            time.sleep(0.2)
        if not verified:
            raise RuntimeError("Private MySQL 8.4 instance failed to start")
        init.unlink()
        for migration in sorted((ROOT / "Server/migrations/mysql").glob("*.sql")):
            subprocess.run(mysql, input=migration.read_bytes(), cwd=folder, env=env, check=True, timeout=30)
        yield f"mysql://fixture:{password}@127.0.0.1:{port}/ripple_calls_test"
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


def call_suite(server, connect, listener, *, binaries, folder, tls):
    from ripple.v1 import error_pb2 as error

    with server() as port:
        env = dict(os.environ, RIPPLE_TEST_CA=str(tls / "ca.pem"), RIPPLE_TEST_PORT=str(port))
        for role in ("CALLER", "CALLEE", "STRANGER"):
            with connect(port) as client:
                expect_error(client, "watch_calls", error.ERROR_CODE_UNAUTHENTICATED, enabled=True)
                _, address, password = register(client, listener)
                env[f"RIPPLE_TEST_{role}_EMAIL"] = address.decode("ascii")
                env[f"RIPPLE_TEST_{role}_PASSWORD"] = password.decode("ascii")
        # Only generated example.test accounts and the temporary CA reach the Rust client.
        subprocess.run(["cargo", "test", "--locked", "-p", "ripple-client-core", "--test", "calls",
                        "--", "--ignored", "--exact", "android_desktop_call_flow"], cwd=ROOT, env=env, check=True, timeout=240)


def main(suite=call_suite, description=__doc__):
    parser = argparse.ArgumentParser(description=description)
    parser.add_argument("--mysql-bin", type=Path, required=True, help="MySQL 8.4 bin directory")
    parser.add_argument("--binaries", type=Path, default=ROOT / "target/debug", help="Folder containing ripple-server.exe")
    args = parser.parse_args()
    if not __debug__:
        parser.error("Run without Python optimization so integration checks remain enabled")
    os.environ.pop("RIPPLE_MYSQL_URL", None)
    binaries = args.binaries.resolve(strict=True)
    if not (binaries / "ripple-server.exe").is_file():
        parser.error("Build ripple-server first")
    with tempfile.TemporaryDirectory(prefix="ripple-loopback-") as temp, socket.socket() as listener:
        folder = Path(temp)
        listener.bind(("127.0.0.1", 0))
        listener.listen()
        listener.settimeout(12)
        if suite is call_suite:
            secret_file = folder / "turn.secret"
            secret_file.write_text(secrets.token_hex(32), encoding="ascii")
            os.environ.update(RIPPLE_TURN_SECRET_FILE=str(secret_file),
                              RIPPLE_TURN_URLS="turn:example.test:3478?transport=udp,turn:example.test:3478?transport=tcp")
        with temporary_database(args.mysql_bin.resolve(strict=True), folder) as url:
            run(folder, binaries, url, listener, False, suite=suite)


if __name__ == "__main__":
    main()
