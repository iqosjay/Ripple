"""Check six simultaneous platforms and consent-based recovery with isolated accounts."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
import os
import subprocess
from threading import Barrier

from check_calls import main
from check_drafts import operation
from check_email import register
from check_mysql import ROOT, expect_error, single_pixel_jpeg
from check_reset import platform_client
from sealed_fixture import devices, publish


def independent_platforms(port, connect, listener, folder):
    with connect(port) as phone, ExitStack() as stack:
        uid, address, password = register(phone, listener)
        fields = dict(email=address.decode(), password=password)
        error = phone.frames.errors
        slots = ["WINDOWS_CLI", "WINDOWS_DESKTOP", "LINUX_CLI", "LINUX_DESKTOP", "WEB"]
        clients = [stack.enter_context(platform_client(phone.frames, folder, port, "PLATFORM_" + name))
                   for name in slots]
        active = [phone, *clients[:3]]
        for client in active[1:]:
            client.call("password_login", **fields)
        for client in active:
            publish(client)
        barrier = Barrier(2, timeout=10)

        def simultaneous_login(client):
            barrier.wait()
            return client.call("password_login", **fields).session.session_id

        competitors = clients[-2:]
        with ThreadPoolExecutor(2) as pool:
            sessions = list(pool.map(simultaneous_login, competitors))
        assert len(set(sessions)) == 2
        for client in competitors:
            publish(client)
        active.extend(competitors)
        assert len(active) == 6
        assert {item.public_key for item in devices(phone, uid)} == {c.public_key for c in active}
        web = active.pop()
        replacement = stack.enter_context(platform_client(phone.frames, folder, port, "PLATFORM_WEB"))
        expect_error(replacement, "password_login", error.ERROR_CODE_UNAUTHENTICATED,
                     email=address.decode(), password=password + b"x")
        assert web.call("get_profile").account.profile.user_id == uid
        replacement.call("password_login", **fields)
        publish(replacement)
        expect_error(web, "get_profile", error.ERROR_CODE_SESSION_REPLACED)
        assert {item.public_key for item in devices(phone, uid)} == {c.public_key for c in [*active, replacement]}
        replacement.call("logout")
        assert {item.public_key for item in devices(phone, uid)} == {c.public_key for c in active}
        assert all(client.call("get_profile").account.profile.user_id == uid for client in active)
    print("Six simultaneous logins, failed password, same-platform replacement and independent logout passed.")


def suite(server, connect, listener, *, binaries, folder, tls):
    with server() as port, connect(port) as first, connect(port) as second:
        independent_platforms(port, connect, listener, folder)
        _, address_a, password_a = register(first, listener)
        uid_b, address_b, password_b = register(second, listener)
        request = first.call("request_contact", target_id=uid_b, operation_id=operation()).contact
        second.call("decide_contact", application_id=request.application_id, accept=True, operation_id=operation())
        path = folder / "pixel.jpg"
        path.write_bytes(single_pixel_jpeg())
        env = dict(os.environ, RIPPLE_TEST_PORT=str(port), RIPPLE_TEST_CA=str(tls / "ca.pem"),
                   RIPPLE_TEST_A_EMAIL=address_a.decode(), RIPPLE_TEST_A_PASSWORD=password_a.decode(),
                   RIPPLE_TEST_B_EMAIL=address_b.decode(), RIPPLE_TEST_B_PASSWORD=password_b.decode(),
                   RIPPLE_TEST_JPEG=str(path))
        subprocess.run(["cargo", "test", "--locked", "-p", "ripple-client-core", "--test", "private",
                        "--", "--ignored", "--exact", "private_messages"], cwd=ROOT, env=env, check=True, timeout=300)


if __name__ == "__main__":
    main(suite, __doc__)
