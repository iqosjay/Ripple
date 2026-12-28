"""Run the shared Rust client against an offline email server and disposable MySQL schema through 0015."""

import os
import subprocess
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing, contextmanager

from check_email import main, register
from check_mysql import ROOT, Sender, expect_error, single_pixel_jpeg


class CliSlot(Sender):
    def call(self, method, **fields):
        if method == "hello":
            fields["device"]["platform"] = "PLATFORM_WINDOWS_CLI"
        return super().call(method, **fields)


@contextmanager
def signed_in_cli(binaries, folder, tls, port, uid, address, password):
    endpoint = ["--server", f"127.0.0.1:{port}", "--ca", tls / "ca.pem"]
    args = [binaries / "ripple-cli.exe"]
    env = dict(os.environ, LOCALAPPDATA=str(folder / "cli"))
    probe = subprocess.run(args + ["probe", *endpoint], env=env, capture_output=True, timeout=20, check=True)
    assert b"Ping " in probe.stdout
    args += ["login", *endpoint]
    with subprocess.Popen(args, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as process:
        def ready():
            return any(f"Account #{uid}".encode() in line for line in process.stdout)

        with ThreadPoolExecutor(1) as pool:
            try:
                process.stdin.write(b"\n" + address + b"\n" + password + b"\n")
                process.stdin.flush()
                assert pool.submit(ready).result(timeout=20)
                yield
                out, _ = process.communicate(b"/chat 1\n/draft\nq\n", timeout=20)
                assert process.returncode == 0 and b"Desktop draft" in out
            finally:
                if process.poll() is None:
                    process.kill()
    restored = subprocess.run(args, env=env, input=b"l\n", capture_output=True, timeout=20, check=True)
    assert b"Session restored." in restored.stdout and b"Signed out." in restored.stdout


def suite(server, connect, listener, *, binaries, folder, tls):
    from ripple.v1 import error_pb2 as error

    with server() as port, connect(port) as phone, closing(CliSlot(phone.frames, folder, port)) as cli:
        uid, address, password = register(phone, listener)
        cli.connect()
        session = cli.call("password_login", email=address.decode(), password=password).session
        assert session.account.profile.user_id == uid
        expect_error(cli, "watch_calls", error.ERROR_CODE_PERMISSION_DENIED, enabled=True)
        expect_error(phone, "set_contact_remark", error.ERROR_CODE_PERMISSION_DENIED, peer_id=1, remark="Bot")
        # Pass only disposable test data. The Rust harness always connects to loopback.
        (folder / "test.jpg").write_bytes(single_pixel_jpeg())
        env = dict(os.environ, RIPPLE_TEST_CA=str(tls / "ca.pem"), RIPPLE_TEST_PORT=str(port),
                   RIPPLE_TEST_HOME=str(folder / "desktop"), RIPPLE_TEST_JPEG=str(folder / "test.jpg"), RIPPLE_TEST_EMAIL=address.decode(),
                   RIPPLE_TEST_PASSWORD=password.decode(), RIPPLE_TEST_DEVICE=phone.device.hex(),
                   RIPPLE_TEST_ACCESS=phone.access.hex())
        # Replace the synthetic CLI slot with the real binary before the desktop signs in.
        with signed_in_cli(binaries, folder, tls, port, uid, address, password):
            subprocess.run(["cargo", "test", "--locked", "-p", "ripple-client-core", "--test", "loopback",
                            "--", "--ignored", "--exact", "independent_sessions"], cwd=ROOT, env=env, check=True, timeout=240)
            # The test binary also includes opt-in WebView2 tests, which need a different runtime.
            subprocess.run(["cargo", "test", "--locked", "-p", "ripple-desktop", "--test", "desktop_storage",
                            "--", "--ignored", "--exact", "restore_encrypted_session"], cwd=ROOT, env=env, check=True, timeout=240)
        assert phone.call("get_profile").account.profile.user_id == uid
        assert phone.call("sync_dialogs").dialogs[0].draft == "Desktop draft"
        print("Android, CLI and desktop coexist. Desktop replacement and logout preserve the CLI session. CLI logout preserves Android.")


if __name__ == "__main__":
    main(suite)
