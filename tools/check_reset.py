"""Exercise password resets with disposable MySQL, loopback TLS and an offline mail sink."""

from concurrent.futures import ThreadPoolExecutor
from contextlib import closing, contextmanager, ExitStack
import os
import secrets
import select
import subprocess
import threading
import uuid

from check_calls import main
from check_email import receive, register, take_notice
from check_mysql import Sender, expect_error
from sealed_fixture import devices, publish


def operation():
    return uuid.uuid4().bytes


def wrong(code):
    return f"{(int(code) + 1) % 1000000:06d}"


def no_mail(listener):
    assert not select.select([listener], [], [], 0.3)[0], "Unexpected reset email"


def request_reset(client, email):
    request = dict(email=email.upper(), operation_id=operation())
    result = client.call("password_reset_code", **request)
    assert set(vars(result)) == {"challenge_id", "expires_at", "resend_after_ms"}
    assert uuid.UUID(bytes=result.challenge_id).version == 4
    assert 0 < result.resend_after_ms <= 60000 and result.expires_at > 0
    retry = client.call("password_reset_code", **dict(request, email=email))
    assert (retry.challenge_id, retry.expires_at) == (result.challenge_id, result.expires_at)
    expect_error(client, "password_reset_code", client.frames.errors.ERROR_CODE_RATE_LIMITED,
                 email=email, operation_id=operation())
    return result.challenge_id


def invalid_challenges(port, connect, listener):
    with connect(port) as client:
        error = client.frames.errors
        expect_error(client, "password_reset_code", error.ERROR_CODE_INVALID_ARGUMENT,
                     email="invalid\nheader@example.test", operation_id=operation())
        address = f"{uuid.uuid4().hex}@example.test"
        expect_error(client, "password_reset_code", error.ERROR_CODE_INVALID_ARGUMENT,
                     email=address, operation_id=b"invalid")
        unknown = request_reset(client, address)
        password = secrets.token_urlsafe(24).encode()
        expect_error(client, "reset_password", error.ERROR_CODE_INVALID_CODE, email=address,
                     operation_id=operation(), challenge_id=unknown, password=password, code="000000")
        expect_error(client, "password_login", error.ERROR_CODE_UNAUTHENTICATED,
                     email=address, password=password)
        no_mail(listener)

    with connect(port) as client:
        # Even a matching code cannot reset a password if the provider failed to acknowledge it.
        address = f"unconfirmed-{uuid.uuid4().hex}@example.test"
        old = secrets.token_urlsafe(24).encode()
        signup = client.call("registration_code", email=address, operation_id=operation())
        client.call("register", email=address, operation_id=operation(), password=old,
                    challenge_id=signup.challenge_id, code=receive(listener))
        pending = request_reset(client, address)
        expect_error(client, "reset_password", error.ERROR_CODE_INVALID_CODE, email=address,
                     operation_id=operation(), challenge_id=pending, password=password, code=receive(listener))
        assert client.call("password_login", email=address, password=old).session.account.email == address

    with connect(port) as current, connect(port) as client:
        uid, email, old = register(current, listener)
        email = email.decode()
        challenge = request_reset(client, email)
        code = receive(listener)
        no_mail(listener)
        # Five failed attempts exhaust this challenge even if the sixth submission is correct.
        for value in [wrong(code)] * 5 + [code]:
            expect_error(client, "reset_password", error.ERROR_CODE_INVALID_CODE, email=email,
                         operation_id=operation(), challenge_id=challenge, password=password, code=value)
        assert current.call("get_profile").account.profile.user_id == uid
        assert client.call("password_login", email=email, password=old).session.account.profile.user_id == uid
    print("Unknown accounts, failed delivery, request retries, cooldown and reset limits passed.")


class PlatformSender(Sender):
    def call(self, method, **fields):
        if method == "hello":
            fields["device"]["platform"] = self.platform
        return super().call(method, **fields)


@contextmanager
def platform_client(frames, folder, port, platform, device=None):
    with closing(PlatformSender(frames, folder, port)) as client:
        client.platform = platform
        if device is not None:
            client.device = device
        client.connect()
        yield client


def reset_lifecycle(server, connect, listener, folder):
    with server() as port, connect(port) as client, connect(port) as other, ExitStack() as stack:
        error = client.frames.errors
        other_id, _, _ = register(other, listener)
        address = f"{uuid.uuid4().hex}@example.test"
        old = secrets.token_urlsafe(24).encode()
        password = secrets.token_urlsafe(24).encode()
        challenge = client.call("registration_code", email=address, operation_id=operation())
        registration = dict(email=address, operation_id=operation(), challenge_id=challenge.challenge_id,
                            password=old, code=receive(listener))
        expect_error(client, "reset_password", error.ERROR_CODE_INVALID_CODE, **registration)
        client.call("register", **registration)
        # A valid registration replay cannot double as a password reset for this account.
        expect_error(client, "reset_password", error.ERROR_CODE_INVALID_CODE, **registration)

        sessions = []
        platforms = ("PLATFORM_ANDROID", "PLATFORM_WINDOWS_CLI", "PLATFORM_WINDOWS_DESKTOP",
                     "PLATFORM_LINUX_CLI", "PLATFORM_LINUX_DESKTOP", "PLATFORM_WEB")
        for platform in platforms:
            active = stack.enter_context(platform_client(client.frames, folder, port, platform))
            session = active.call("password_login", email=address, password=old).session
            publish(active)
            rotate = dict(refresh_token=session.refresh_token, operation_id=operation())
            current = active.call("refresh_session", **rotate).session
            sessions.append((active, current, rotate))
        assert len({current.session_id for _, current, _ in sessions}) == len(platforms)
        profile = sessions[0][0].call("update_profile", operation_id=operation(), nickname="Reset test").profile
        assert len(devices(sessions[0][0], profile.user_id)) == len(platforms)
        assert all(active.call("get_profile").account.profile == profile for active, _, _ in sessions)

        device = client.device
        challenge = request_reset(client, address)
        reset = dict(email=address, operation_id=operation(), challenge_id=challenge,
                     password=password, code=receive(listener))
        no_mail(listener)
        expect_error(client, "register", error.ERROR_CODE_INVALID_CODE, **reset)
        expect_error(client, "reset_password", error.ERROR_CODE_INVALID_ARGUMENT, **dict(reset, password=b"short"))
        expect_error(client, "reset_password", error.ERROR_CODE_INVALID_CODE, **dict(reset, email="other@example.test"))
        expect_error(client, "reset_password", error.ERROR_CODE_INVALID_CODE, **dict(reset, code=wrong(reset["code"])))
        with connect(port) as stranger, platform_client(client.frames, folder, port,
                                                       "PLATFORM_WINDOWS_CLI", device) as wrong_platform:
            for wrong_client in stranger, wrong_platform:
                expect_error(wrong_client, "reset_password", error.ERROR_CODE_INVALID_CODE, **reset)
        assert all(active.call("get_profile").account.profile == profile for active, _, _ in sessions)

        # Both callers represent the same operation after a transient transport failure.
        with connect(port, device) as retry:
            barrier = threading.Barrier(2, timeout=10)

            def submit(caller):
                barrier.wait()
                return caller.call("reset_password", **reset)

            with ThreadPoolExecutor(max_workers=2) as pool:
                a, b = pool.map(submit, (client, retry))
            assert not vars(a) and a == b
        expect_error(client, "get_profile", error.ERROR_CODE_UNAUTHENTICATED)
        for secret in (old, password):
            expect_error(client, "register", error.ERROR_CODE_INVALID_CODE, **dict(registration, password=secret))
        for active, current, rotate in sessions:
            notice = take_notice(active, "revoked")
            assert notice.session_id == current.session_id and not notice.replaced
            expect_error(active, "get_profile", error.ERROR_CODE_SESSION_REPLACED)
            with platform_client(client.frames, folder, port, active.platform, active.device) as revoked:
                expect_error(revoked, "resume_session", error.ERROR_CODE_UNAUTHENTICATED,
                             access_token=current.access_token)
                expect_error(revoked, "refresh_session", error.ERROR_CODE_UNAUTHENTICATED,
                             operation_id=operation(), refresh_token=current.refresh_token)
                expect_error(revoked, "refresh_session", error.ERROR_CODE_UNAUTHENTICATED, **rotate)
        assert other.call("get_profile").account.profile.user_id == other_id
        expect_error(client, "password_login", error.ERROR_CODE_UNAUTHENTICATED, email=address, password=old)
        fresh = client.call("password_login", email=address, password=password).session
        assert fresh.account.email == address and fresh.account.profile == profile
        fresh_key = publish(client)
        assert [slot.public_key for slot in devices(client, profile.user_id)] == [fresh_key]
    print("Challenge purpose and device binding, concurrent reset, six-platform revocation and profile retention passed.")

    with server() as port, connect(port, device) as signed_in, connect(port, device) as retry:
        assert signed_in.call("resume_session", access_token=fresh.access_token).session_id == fresh.session_id
        assert not vars(retry.call("reset_password", **reset))
        expect_error(retry, "get_profile", error.ERROR_CODE_UNAUTHENTICATED)
        expect_error(retry, "reset_password", error.ERROR_CODE_INVALID_CODE, **dict(reset, operation_id=operation()))
        expect_error(retry, "reset_password", error.ERROR_CODE_IDEMPOTENCY_MISMATCH, **dict(reset, password=old))
        assert signed_in.call("get_profile").account == fresh.account
        assert signed_in.call("refresh_session", operation_id=operation(),
                              refresh_token=fresh.refresh_token).session.session_id == fresh.session_id
        signed_in.public_key = fresh_key
        assert [slot.public_key for slot in devices(signed_in, profile.user_id)] == [fresh_key]
    print("A verified retry across restart cannot reset twice or revoke a newer session.")


def cli_reset(port, connect, listener, binaries, folder, tls):
    with connect(port) as phone:
        uid, address, old = register(phone, listener)
        new = secrets.token_urlsafe(24).encode()
        command = [binaries / "ripple-cli.exe", "login", "--server", f"127.0.0.1:{port}", "--ca", tls / "ca.pem"]
        env = dict(os.environ, LOCALAPPDATA=str(folder / "cli-reset"))
        with subprocess.Popen(command, cwd=folder, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE) as process:
            try:
                process.stdin.write(b"f\n"+address+b"\n"+new+b"\nwrong\n"+new+b"\n"+new+b"\n")
                process.stdin.flush()
                code = receive(listener)
                lines = [wrong(code).encode(), code.encode(), new, b"q", b""]
                output, errors = process.communicate(b"\n".join(lines), timeout=20)
            finally:
                if process.poll() is None:
                    process.kill()
            assert process.returncode == 0, (
                process.returncode, output.count(b"Verification code: "),
                errors.count(b"Invalid or expired reset code."), b"Password reset." in output,
                b"Signed in." in output,
            )
            assert b"do not match" in errors and b"Invalid or expired reset code." in errors
            assert b"Password reset." in output and f"Account #{uid}".encode() in output
            for secret in (old, new, code.encode(), wrong(code).encode()):
                assert secret not in output + errors
        expect_error(phone, "get_profile", phone.frames.errors.ERROR_CODE_SESSION_REPLACED)
        no_mail(listener)
    print("CLI password confirmation, incorrect code, reset and explicit sign-in passed.")


def suite(server, connect, listener, *, binaries, folder, tls):
    with server() as port:
        invalid_challenges(port, connect, listener)
    reset_lifecycle(server, connect, listener, folder)
    with server() as port:
        cli_reset(port, connect, listener, binaries, folder, tls)


if __name__ == "__main__":
    main(suite, __doc__)
