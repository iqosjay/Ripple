"""Run the shared Rust client against an offline email server and disposable MySQL schema through 0014."""

import os
import subprocess
from contextlib import closing

from check_email import main, register
from check_mysql import ROOT, Sender, expect_error, single_pixel_jpeg


class CliSlot(Sender):
    def call(self, method, **fields):
        if method == "hello":
            fields["device"]["platform"] = "PLATFORM_WINDOWS_CLI"
        return super().call(method, **fields)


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
        subprocess.run(["cargo", "test", "--locked", "-p", "ripple-client-core", "--test", "loopback",
                        "--", "--ignored", "--exact", "independent_sessions"], cwd=ROOT, env=env, check=True, timeout=240)
        # The test binary also includes opt-in WebView2 tests, which need a different runtime.
        subprocess.run(["cargo", "test", "--locked", "-p", "ripple-desktop", "--test", "desktop_storage",
                        "--", "--ignored", "--exact", "restore_encrypted_session"], cwd=ROOT, env=env, check=True, timeout=240)
        for client in (phone, cli):
            assert client.call("get_profile").account.profile.user_id == uid
            assert client.call("sync_dialogs").dialogs[0].draft == "Desktop draft"
        print("Android, CLI and desktop coexist. Desktop replacement and logout preserve both original sessions.")


if __name__ == "__main__":
    main(suite)
