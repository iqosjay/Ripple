"""Check encrypted text in both directions between Chromium and the Windows CLI, locally."""

from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import base64
import hashlib
import os
import re
from pathlib import Path
import socket
import subprocess
import sys
import time
import uuid

from playwright.sync_api import Error as BrowserError, expect, sync_playwright

WEB = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(WEB.parent / "tools"))
from check_calls import main
from check_drafts import operation
from check_email import register
from check_mysql import prepare_tls, local_openssl
from sealed_fixture import publish


def available_origin():
    with socket.socket() as reservation:
        reservation.bind(("127.0.0.1", 0))
        local = reservation.getsockname()[1]
    return f"https://127.0.0.1:{local}"


def launch(playwright, tls, *, headless=True):
    # Pin just the ephemeral gateway certificate within this disposable Chrome profile.
    cert = tls / "gateway" / ".local/smoke-tls/ca.pem"
    public = subprocess.check_output([local_openssl(), "x509", "-in", cert, "-pubkey", "-noout"])
    der = subprocess.check_output([local_openssl(), "pkey", "-pubin", "-outform", "DER"], input=public)
    fingerprint = base64.b64encode(hashlib.sha256(der).digest()).decode("ascii")
    return playwright.chromium.launch(channel="chrome", headless=headless, args=[
        "--ignore-certificate-errors-spki-list=" + fingerprint
    ])


@contextmanager
def gateway(port, tls, origin):
    web = prepare_tls(tls / "gateway")
    env = dict(os.environ, RIPPLE_WEB_CA=str(tls / "ca.pem"), RIPPLE_WEB_SERVER_PORT=str(port),
               RIPPLE_WEB_PORT=origin.rsplit(":", 1)[1], RIPPLE_WEB_CERT=str(web / "ca.pem"),
               RIPPLE_WEB_KEY=str(web / "server.key"))
    with subprocess.Popen(["node", "gateway.mjs"], cwd=WEB, env=env, stdin=subprocess.DEVNULL,
                          stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                          creationflags=subprocess.CREATE_NO_WINDOW) as process, ThreadPoolExecutor(1) as worker:
        try:
            line = worker.submit(process.stdout.readline).result(timeout=12)
            assert line.strip() == f"Ripple Web ready at {origin}".encode(), "Local web gateway did not start"
            yield origin
        finally:
            if process.poll() is None:
                process.terminate()
                process.wait(timeout=10)


def cli(executable, port, tls, folder, account, commands=(), *, login=False, expected=()):
    uid, address, password = account
    args = [executable, "login", "--server", f"127.0.0.1:{port}", "--ca", tls / "ca.pem"]
    # Each simulated Windows user owns a separate DPAPI vault inside the temporary fixture.
    env = dict(os.environ, LOCALAPPDATA=str(folder / f"cli-{uid}"))
    data = ("\n".join([*commands, "q"]) + "\n").encode()
    if login:
        data = b"\n" + address + b"\n" + password + b"\n" + data
    result = subprocess.run(args, cwd=folder, env=env, input=data, capture_output=True, timeout=25,
                            creationflags=subprocess.CREATE_NO_WINDOW)
    assert result.returncode == 0, "Local Windows CLI failed"
    assert password not in result.stdout + result.stderr
    assert (b"Signed in." if login else b"Session restored.") in result.stdout
    assert f"Account #{uid}".encode() in result.stdout
    assert all(text.encode() in result.stdout for text in expected), "CLI could not read the expected text"
    return result.stdout


def sealed_history(phone, room, expected):
    deadline = time.monotonic() + 12
    while True:
        rows = phone.call("get_history", conversation_id=room).messages
        if len(rows) >= len(expected):
            break
        assert time.monotonic() < deadline, "Private send did not commit"
        time.sleep(0.08)
    rows = sorted(rows, key=lambda message: message.key.message_id)
    assert [row.sender_id for row in rows] == list(expected)
    for row, author in zip(rows, expected):
        assert row.body.has("sealed"), "Server received an unencrypted private message"
        sealed = row.body.sealed
        assert len(sealed.keys) == 5 and not sealed.file_id
        assert expected[author].encode() not in sealed.ciphertext


def exchange(page, origin, first, second, run_cli, phone, room):
    owner, address, password = first
    peer = second[0]
    # Check the actual browser transport in addition to the server's persisted projection.
    browser_text = "Web 到 CLI 🌊 " + uuid.uuid4().hex
    native_text = "CLI 到 Web 🎉 " + uuid.uuid4().hex
    observed = []

    def observe(frame):
        assert isinstance(frame, bytes)
        observed.append(all(body.encode() not in frame for body in (browser_text, native_text)))

    def monitor(connection):
        assert connection.url == origin.replace("https://", "wss://") + "/ripple/web/rpc"
        connection.on("framesent", observe)
        connection.on("framereceived", observe)

    page.on("websocket", monitor)
    page.route("**/*", lambda route: route.continue_() if route.request.url.startswith(origin + "/") else route.abort())
    page.goto(origin)
    page.locator("#email").fill(address.decode())
    page.locator("#password").fill(password.decode())
    page.locator("#login").click()
    page.locator("#workspace").wait_for()
    dialog = page.locator(f'#dialogs [data-peer="{peer}"]')
    dialog.click()
    page.locator("#composer").fill(browser_text)
    page.locator("#send").click()
    messages = page.locator("#messages [data-message] .body")
    expect(messages).to_have_text([browser_text], timeout=12_000)
    sealed_history(phone, room, {owner: browser_text})
    run_cli(second, [f"/chat {owner}", f"/send {native_text}"], expected=[browser_text])
    expect(messages).to_have_text([browser_text, native_text], timeout=12_000)
    sealed_history(phone, room, {owner: browser_text, peer: native_text})
    # Reload checks that the web vault kept the same key. Logging out must only end the web slot.
    page.reload()
    page.locator("#workspace").wait_for()
    dialog.click()
    expect(messages).to_have_text([browser_text, native_text], timeout=12_000)
    page.locator("#profile").click()
    page.locator("#logout").click()
    page.locator("#confirm-logout").click()
    page.locator("#email").wait_for()
    assert observed and all(observed), "Cleartext appeared in a private-chat WebSocket frame"
    run_cli(first, [f"/chat {peer}"], expected=[browser_text, native_text])
    restore(page, first, peer, run_cli, messages, browser_text, native_text)
    assert observed and all(observed), "Cleartext appeared during encrypted history sync"


def restore(page, first, peer, run_cli, messages, *texts):
    # A new browser key starts with unreadable history. The native CLI can authorize it.
    _, address, password = first
    page.locator("#email").fill(address.decode())
    page.locator("#password").fill(password.decode())
    page.locator("#login").click()
    page.locator(f'#dialogs [data-peer="{peer}"]').click()
    expect(page.locator(".recover-message")).to_have_count(len(texts))
    page.locator(".recover-message").first.click()
    page.locator('[data-row="platform-2"] button').click()
    code = page.locator(".fingerprint").inner_text()
    assert re.fullmatch(r"[0-9A-F]{4}(?: [0-9A-F]{4}){2}", code)
    listing = run_cli(first, ["/notifications"])
    assert code.encode() in listing, "CLI and Web fingerprints did not match"
    run_cli(first, ["/approve invalid"])
    expect(page.locator(".recover-message")).to_have_count(len(texts))
    run_cli(first, ["/approve " + code])
    expect(messages).to_have_text(list(texts), timeout=15_000)
    page.locator("#center-close").click()
    page.reload()
    page.locator(f'#dialogs [data-peer="{peer}"]').click()
    expect(messages).to_have_text(list(texts))

    # Replace the CLI. Web can now grant access to *previously restored* messages.
    run_cli(first, ["l"])
    output = run_cli(first, ["/sync 6"], login=True)
    page.locator("#notifications").click()
    page.get_by_text("请求同步加密聊天记录", exact=True).locator("..").get_by_role("button").click()
    code = page.locator(".fingerprint").inner_text()
    assert b"Code " + code.encode() in output, "Web and CLI fingerprints did not match"
    page.get_by_text("安全码一致，允许同步", exact=True).click()
    expect(page.locator("#center-content")).to_contain_text("已同步 2 条加密消息", timeout=15_000)
    run_cli(first, [f"/chat {peer}"], expected=texts)
    page.locator("#center-close").click()


def suite(server, connect, listener, *, binaries, folder, tls):
    executable = binaries / "ripple-cli.exe"
    if not executable.is_file() or not (WEB / "dist/app.js").is_file():
        raise RuntimeError("Build the Windows CLI and browser client first")
    origin = available_origin()
    with server(web_origin=origin) as port, gateway(port, tls, origin), sync_playwright() as playwright:
        browser = launch(playwright, tls)
        try:
            with connect(port) as phone, connect(port) as other:
                first, second = register(phone, listener), register(other, listener)
                owner, peer = first[0], second[0]
                publish(phone)
                publish(other)
                other.call("request_contact", target_id=owner, operation_id=operation())
                group = phone.call("create_group", name="CLI approvals", operation_id=operation()).group.group_id
                pending = other.call("join_group", group_id=group, operation_id=operation()).application
                room = (max(owner, peer) << 32) | min(owner, peer)

                def run_cli(*args, **kwargs):
                    return cli(executable, port, tls, folder, *args, **kwargs)

                run_cli(first, login=True)
                run_cli(second, login=True)
                run_cli(first, ["/notifications"], expected=[f"#{peer} ", f"Join {group} {pending.application_id} "])
                run_cli(first, [f"accept {peer}", f"/accept-join {group} {pending.application_id}"])
                assert any(g.group_id == group for g in other.call("list_groups").groups)
                page = browser.new_page()
                page.set_default_timeout(12_000)
                exchange(page, origin, first, second, run_cli, phone, room)
                assert phone.call("get_profile").account.profile.user_id == owner
                assert other.call("get_profile").account.profile.user_id == peer
        except BrowserError as exc:
            # Do not print form field values or the browser's credential-bearing call log.
            import traceback
            line = [f.lineno for f in traceback.extract_tb(exc.__traceback__) if f.filename == __file__]
            raise AssertionError(f"Web client interop failed at {line}: {type(exc).__name__}") from None
        finally:
            browser.close()
    print("Chromium and Windows CLI contact and group approvals, private round trip and both directions of history sync passed.")


if __name__ == "__main__":
    main(suite, __doc__)
