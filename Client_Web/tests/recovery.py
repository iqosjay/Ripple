"""Check Web sign-in, refresh, push recovery, replacement and logout with isolated accounts."""

from contextlib import contextmanager, ExitStack
from http.server import BaseHTTPRequestHandler, HTTPServer
import ssl
from threading import Thread
from datetime import datetime, timedelta, timezone
import time
import traceback
from urllib.parse import urljoin

from playwright.sync_api import Error as BrowserError, expect, sync_playwright

from interop import available_origin, gateway, launch
from check_calls import main
from check_email import register
from check_groups import operation, send
from check_reset import platform_client


def rpc_url(origin):
    return urljoin(origin, "/ripple/web/rpc").replace("https://", "wss://")


@contextmanager
def other_site(tls):
    # A real loopback connection lets Chrome classify both origins as local.
    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            self.send_response(200)
            self.send_header("Content-Type", "text/html")
            self.end_headers()
            self.wfile.write(b"<title>Test</title>")

        def log_message(self, *args):
            pass

    certs = tls / "gateway" / ".local/smoke-tls"
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(certs / "ca.pem", certs / "server.key")
    with HTTPServer(("127.0.0.1", 0), Handler) as site:
        site.socket = context.wrap_socket(site.socket, server_side=True)
        worker = Thread(target=site.serve_forever, daemon=True)
        worker.start()
        try:
            yield f"https://127.0.0.1:{site.server_port}"
        finally:
            site.shutdown()
            worker.join()


def reject_cross_origin(browser, origin, foreign):
    page = browser.new_page()
    try:
        page.goto(foreign)
        url = rpc_url(origin)
        cdp = page.context.new_cdp_session(page)
        cdp.send("Network.enable")
        origins = []

        def observe(event):
            origins.extend(value for key, value in event["request"]["headers"].items() if key.lower() == "origin")

        cdp.on("Network.webSocketWillSendHandshakeRequest", observe)
        result = page.evaluate("""url => new Promise(resolve => {
            const socket = new WebSocket(url, 'ripple.rl');
            socket.onopen = () => { socket.close(); resolve('accepted'); };
            socket.onerror = () => resolve('rejected');
            setTimeout(() => resolve('timeout'), 5000);
        })""", url)
        assert origins == [foreign] and result == "rejected", "Cross-origin WebSocket check failed"
    finally:
        page.close()


def submit(page, address, password):
    expect(page.locator("#login")).to_be_enabled()
    page.locator("#email").fill(address.decode())
    page.locator("#password").fill(password.decode())
    page.locator("#login").click()


def wait_resync(page, replies, method):
    deadline = time.monotonic() + 12
    while time.monotonic() < deadline:
        if method in replies:
            following = replies[replies.index(method) + 1:]
            if all(name in following for name in ("list_groups", "list_contacts", "get_history")):
                return
        page.wait_for_timeout(40)
    raise AssertionError(f"{method} did not complete with a fresh subscription and history")


def exercise(browser, origin, phone, other, listener):
    uid, address, password = register(phone, listener)
    register(other, listener)
    group = phone.call("create_group", name="Recovery", join_policy="JOIN_POLICY_OPEN",
                       operation_id=operation()).group.group_id
    other.call("join_group", group_id=group, operation_id=operation())
    page = browser.new_page()
    page.set_default_timeout(12_000)
    page.clock.install()
    # Keep the real socket and server. Trigger only the transport interruption from the test.
    page.add_init_script("""window.WebSocket = class extends WebSocket {
        constructor(...args) {
            super(...args);
            window.dropConnection = () => this.close();
        }
    }""")
    replies = []

    def received(data):
        # Keep only method names, never the token-bearing replies.
        frame = phone.frames.decode("Frame", data)
        if frame.has("response"):
            replies.extend(vars(frame.response))

    def observe(ws):
        assert ws.url == rpc_url(origin)
        ws.on("framereceived", received)

    page.on("websocket", observe)
    page.goto(origin)
    submit(page, address, password + b"x")
    expect(page.locator("#login-error")).to_contain_text("密码")
    expect(page.locator("#workspace")).to_be_hidden()
    submit(page, address, password)
    row = f'#dialogs [data-peer="{-group}"]'
    page.locator(row).click()
    wait_resync(page, replies, "password_login")
    messages = page.locator("#messages [data-message] .body")

    # Advance the browser timers across the 15-minute access lifetime. Align the
    # final wall clock with the unmodified server before it issues the next token.
    replies.clear()
    page.clock.set_system_time(datetime.now(timezone.utc) - timedelta(minutes=15))
    page.clock.fast_forward(15 * 60 * 1000)
    wait_resync(page, replies, "refresh_session")
    assert replies.count("refresh_session") == 1
    send(other, group, "After idle renewal")
    expect(messages).to_have_text(["After idle renewal"])

    replies.clear()
    page.evaluate("dropConnection()")
    wait_resync(page, replies, "resume_session")
    send(other, group, "After reconnect")
    expected = ["After idle renewal", "After reconnect"]
    expect(messages).to_have_text(expected)

    # A different browser profile owns the same Web platform slot after sign-in.
    replacement = browser.new_page()
    replacement.set_default_timeout(12_000)
    replacement.goto(origin)
    submit(replacement, address, password)
    replacement.locator(row).click()
    expect(replacement.locator("#messages [data-message] .body")).to_have_text(expected)
    # An idle old connection may only discover replacement during its next resume.
    page.evaluate("dropConnection()")
    expect(page.locator("#login-error")).to_contain_text("失效", timeout=12_000)
    expect(page.locator("#workspace")).to_be_hidden()
    assert phone.call("get_profile").account.profile.user_id == uid

    replacement.locator("#profile").click()
    replacement.locator("#logout").click()
    replacement.locator("#confirm-logout").click()
    expect(replacement.locator("#login")).to_be_visible()
    expect(replacement.locator("#login")).to_be_enabled()
    replacement.reload()
    expect(replacement.locator("#login")).to_be_visible()
    expect(replacement.locator("#login")).to_be_enabled()
    expect(replacement.locator("#login-error")).to_be_empty()
    assert phone.call("get_profile").account.profile.user_id == uid


def full_account(browser, origin, phone, port, folder, listener):
    uid, address, password = register(phone, listener)
    with ExitStack() as stack:
        clients = [stack.enter_context(platform_client(phone.frames, folder, port, "PLATFORM_" + platform))
                   for platform in ("WINDOWS_CLI", "WINDOWS_DESKTOP", "LINUX_CLI", "LINUX_DESKTOP")]
        for client in clients:
            client.call("password_login", email=address.decode(), password=password)
        context = stack.enter_context(browser.new_context())
        page = context.new_page()
        page.set_default_timeout(12_000)
        page.goto(origin)
        submit(page, address, password)
        expect(page.locator("#login-error")).to_contain_text("5 个平台")
        expect(page.locator("#workspace")).to_be_hidden()
        assert all(c.call("get_profile").account.profile.user_id == uid for c in [phone, *clients])
        clients.pop().call("logout")
        submit(page, address, password)
        expect(page.locator("#workspace")).to_be_visible()
        duplicate = page.context.new_page()
        duplicate.goto(origin)
        expect(duplicate.locator("#login-error")).to_contain_text("其他标签页")
        duplicate.close()
        expect(page.locator("#workspace")).to_be_visible()
        # A failed clear must keep sign-in disabled until a second deletion succeeds.
        page.evaluate("""() => {
          const clear = IDBObjectStore.prototype.clear;
          IDBObjectStore.prototype.clear = function() {
            IDBObjectStore.prototype.clear = clear;
            throw new DOMException('Synthetic error', 'AbortError');
          };
        }""")
        page.locator("#profile").click()
        page.locator("#logout").click()
        page.locator("#confirm-logout").click()
        expect(page.locator("#login-error")).to_contain_text("未能清除")
        expect(page.locator("#email")).to_be_disabled()
        page.locator("#login").click()
        expect(page.locator("#email")).to_be_enabled()
        page.reload()
        expect(page.locator("#login")).to_be_enabled()
        expect(page.locator("#workspace")).to_be_hidden()


def suite(server, connect, listener, *, tls, folder, **_):
    origin = available_origin()
    with server(web_origin=origin) as port, gateway(port, tls, origin), sync_playwright() as playwright:
        browser = launch(playwright, tls)
        try:
            with connect(port) as phone, connect(port) as other:
                exercise(browser, origin, phone, other, listener)
            with connect(port) as phone:
                full_account(browser, origin, phone, port, folder, listener)
            with other_site(tls) as foreign:
                reject_cross_origin(browser, origin, foreign)
        except BrowserError as exc:
            steps = [str(f.lineno) for f in traceback.extract_tb(exc.__traceback__) if f.filename == __file__]
            raise AssertionError(f"Browser session test failed ({type(exc).__name__}) on lines {steps}") from None
        finally:
            browser.close()
    print("Wrong password, idle refresh, live group pushes, reconnect, takeover, logout, slot reuse, tab lock and origin checks passed.")


if __name__ == "__main__":
    main(suite, __doc__)
