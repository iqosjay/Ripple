"""Exercise interrupted sends from repeated Windows CLI processes in a disposable database."""

from functools import partial
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tools"))
from check_calls import arguments, temporary_database
from check_drafts import operation, snapshot
from check_email import fixture_database, register, run
from check_reset import platform_client
from sealed_fixture import publish


def suite(server, connect, listener, *, binaries, folder, tls, sql):
    with server() as port, connect(port) as phone, connect(port) as peer:
        me, address, password = register(phone, listener)
        member, email, secret = register(peer, listener)
        publish(phone)
        publish(peer)
        chat = (max(me, member) << 32) | min(me, member)
        contact = phone.call("request_contact", target_id=member, operation_id=operation()).contact
        peer.call("decide_contact", application_id=contact.application_id, accept=True, operation_id=operation())

        def cli(*commands, login=False):
            lines = [f"/chat {member}", *commands, "/quit", ""]
            prefix = b"\n" + address + b"\n" + password + b"\n" if login else b""
            result = subprocess.run(
                [binaries / "ripple-cli.exe", "login", "--server", f"127.0.0.1:{port}", "--ca", tls / "ca.pem"],
                cwd=folder, env=dict(os.environ, LOCALAPPDATA=str(folder / "vault")), timeout=25,
                input=prefix + "\n".join(lines).encode(), capture_output=True, creationflags=subprocess.CREATE_NO_WINDOW)
            assert result.returncode == 0 and password not in result.stdout + result.stderr
            assert (b"Signed in." if login else b"Session restored.") in result.stdout
            return result.stdout

        def block():
            # A future-dated predecessor pauses delivery without holding the account lock.
            sql(f"""INSERT INTO ripple_send_queue
                (sender_id,client_message_id,conversation_id,request_digest,session_id,platform,body,accepted_ms,ready_ms)
                VALUES ({me},UNHEX(REPEAT('00',16)),{chat},REPEAT('x',32),REPEAT('x',16),1,0x01,1,9223372036854775807)""")

        def release():
            sql("DELETE FROM ripple_send_queue WHERE client_message_id=UNHEX(REPEAT('00',16))")
            deadline = time.monotonic() + 12
            while sql("SELECT COUNT(*) FROM ripple_send_queue WHERE failure IS NULL") != b"0":
                assert time.monotonic() < deadline
                time.sleep(0.1)

        block()
        assert "已受理".encode() in cli("/draft first", "/send", login=True)
        assert snapshot(phone)[chat].draft
        assert "等待确认".encode() in cli("/send")
        assert sql("SELECT COUNT(*) FROM ripple_send_queue") == b"2"
        release()
        assert b"first" in cli("/draft") and not snapshot(phone)[chat].draft
        rows = phone.call("get_history", conversation_id=chat).messages
        assert len(rows) == 1

        block()
        cli("/draft second", "/send")
        release()
        rows = phone.call("get_history", conversation_id=chat).messages
        assert len(rows) == 2
        phone.call("delete_messages", operation_id=operation(), conversation_id=chat,
                   message_ids=[max(row.key.message_id for row in rows)], for_everyone=True)
        assert b"second" not in cli("/draft") and not snapshot(phone)[chat].draft

        block()
        cli("/draft changed", "/send")
        with platform_client(peer.frames, folder, port, "PLATFORM_LINUX_CLI") as other:
            other.call("password_login", email=email.decode(), password=secret)
            publish(other)
            release()
            assert "发送失败".encode() in cli("/draft") and snapshot(phone)[chat].draft
            assert "发送失败".encode() in cli("/history")
            cli("/retry")
            assert "发送失败".encode() not in cli("/history")
            assert not snapshot(phone)[chat].draft
            assert len(phone.call("get_history", conversation_id=chat).messages) == 2
    print("CLI restart, draft confirmation, deletion before replay, terminal failure and explicit retry passed.")


def main():
    mysql_bin, binaries = arguments(__doc__)
    for key in ("RIPPLE_MYSQL_URL", "RIPPLE_TURN_SECRET_FILE", "RIPPLE_TURN_URLS"):
        os.environ.pop(key, None)
    with tempfile.TemporaryDirectory(prefix="ripple-cli-send-") as temp, socket.socket() as listener:
        folder = Path(temp)
        for name in ("ripple-server.exe", "ripple-cli.exe", "rlc.exe"):
            shutil.copyfile(binaries / name, folder / name)
        listener.bind(("127.0.0.1", 0))
        listener.listen()
        listener.settimeout(15)
        with temporary_database(mysql_bin, folder) as url:
            args, env = fixture_database(mysql_bin, url)

            def query(statement):
                return subprocess.run(args, input=statement.encode("ascii"), env=env, check=True,
                                      capture_output=True, timeout=8).stdout.strip()

            run(folder, folder, url, listener, False, suite=partial(suite, sql=query), mysql_bin=mysql_bin)


if __name__ == "__main__":
    main()
