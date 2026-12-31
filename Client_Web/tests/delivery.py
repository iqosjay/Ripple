"""Check Web outbox and account cursor recovery using a real browser and a disposable database."""

import hashlib

from playwright.sync_api import expect, sync_playwright

from browser import select, send
from interop import available_origin, gateway, launch
from check_bot import wait_for
from check_calls import main
from check_drafts import operation
from check_email import register
from check_reset import platform_client
from sealed_fixture import publish


# Hold the actual send RPC after the browser vault commit, without forwarding the request.
HOLD = """signature => {
  const send = WebSocket.prototype.send;
  WebSocket.prototype.send = function(bytes) {
    if (signature.every((b, i) => bytes[i + 12] === b)) {
      WebSocket.prototype.send = send;
      window.release = () => send.call(this, bytes);
      window.held = crypto.subtle.digest('SHA-256', bytes.slice(12))
        .then(hash => Array.from(new Uint8Array(hash)));
      return;
    }
    return send.call(this, bytes);
  };
}"""

# Store only counts outside Chrome. A failed transaction must preserve the outbox and cursor.
INSPECT = """() => new Promise((resolve, reject) => {
  const open = indexedDB.open('ripple-web-delivery');
  open.onerror = reject;
  open.onsuccess = () => {
    const db = open.result;
    const tx = db.transaction('login');
    const table = tx.objectStore('login');
    const keys = table.getAllKeys();
    const cursor = table.get('cursor');
    const records = table.getAll(IDBKeyRange.bound('out/', 'out/\uffff'));
    tx.oncomplete = () => {
      db.close();
      const count = prefix => keys.result.filter(k => k.startsWith(prefix)).length;
      if (records.result.some(row => !(row.ciphertext instanceof ArrayBuffer) ||
          Object.keys(row).sort().join(',') !== 'ciphertext,id,iv')) return reject(Error('Unexpected outbox format'));
      resolve([Number(cursor.result || 0), count('message/'), count('gone/'), count('out/')]);
    };
  };
})"""

ABORT_PAGE = """const put = IDBObjectStore.prototype.put;
IDBObjectStore.prototype.put = function(value, key) {
  const result = put.call(this, value, key);
  if (sessionStorage.rejectCursor && key === 'cursor') {
    this.transaction.abort();
    window.aborted = true;
  }
  return result;
};"""


def exercise(page, origin, phone, peer, listener, folder, port):
    owner, email, password = register(phone, listener)
    partner, other_email, other_password = register(peer, listener)
    publish(phone)
    publish(peer)
    room = (max(owner, partner) << 32) | min(owner, partner)
    contact = phone.call("request_contact", target_id=partner, operation_id=operation()).contact
    peer.call("decide_contact", application_id=contact.application_id, accept=True, operation_id=operation())
    signature = list(phone.frames.encode("Frame", dict(request_id=1, request={"send_message": {}}))[12:20])
    methods = []
    sends = []

    def observe(data):
        packet = phone.frames.decode("Frame", data)
        if not packet.has("request"):
            return
        methods.extend(vars(packet.request))
        if packet.request.has("send_message"):
            assert packet.request.send_message.allow_pending and packet.request.send_message.body.has("sealed")
            sends.append(hashlib.sha256(data[12:]).digest())

    def history():
        return phone.call("get_history", conversation_id=room).messages

    page.add_init_script(ABORT_PAGE)
    page.on("websocket", lambda ws: ws.on("framesent", observe))
    page.route("**/*", lambda route: route.continue_() if route.request.url.startswith(origin + "/")
               else route.abort())
    page.goto(origin, wait_until="domcontentloaded")
    page.locator("#email").fill(email.decode())
    page.locator("#password").fill(password.decode())
    page.locator("#login").click()
    select(page, partner)
    page.evaluate(HOLD, signature)
    send(page, "Interrupted before admission")
    wait_for(lambda: page.evaluate("!!window.held"))
    original = bytes(page.evaluate("window.held"))
    assert not history() and page.evaluate(INSPECT) == [0, 0, 0, 1]
    page.evaluate("sessionStorage.rejectCursor = 'yes'")
    page.reload()
    wait_for(lambda: page.evaluate("!!window.aborted"))
    assert sends == [original] and methods.index("get_send_status") < methods.index("send_message")
    assert len(history()) == 1 and page.evaluate(INSPECT) == [0, 0, 0, 1]

    # The tombstone has no UUID. The status query must match the pending operation by key.
    phone.call("delete_messages", conversation_id=room, operation_id=operation(),
               message_ids=[history()[0].key.message_id], for_everyone=True)
    page.evaluate("sessionStorage.removeItem('rejectCursor')")
    page.reload()
    select(page, partner)
    wait_for(lambda: page.evaluate(INSPECT) == [2, 0, 1, 0])
    expect(page.locator("#messages .message")).to_have_count(0)
    assert sends == [original] and not history()

    # A changed recipient roster definitively rejects the first envelope. The user may retry.
    page.evaluate(HOLD, signature)
    send(page, "One retry")
    wait_for(lambda: page.evaluate("!!window.held"))
    with platform_client(peer.frames, folder, port, "PLATFORM_LINUX_DESKTOP") as desktop:
        desktop.call("password_login", email=other_email.decode(), password=other_password)
        publish(desktop)
        page.evaluate("window.release()")
        expect(page.locator(".retry-send")).to_be_visible()
        page.reload()
        select(page, partner)
        page.locator(".retry-send").click()
        wait_for(lambda: page.evaluate(INSPECT) == [3, 1, 1, 0])
        expect(page.locator("#messages .body")).to_have_text(["One retry"])
        expect(page.locator(".retry-send,.send-stage")).to_have_count(0)
        assert len(set(sends)) == len(sends) == 3 and len(history()) == 1


def suite(server, connect, listener, *, binaries, folder, tls):
    origin = available_origin()
    with server(web_origin=origin) as port, gateway(port, tls, origin), sync_playwright() as playwright:
        browser = launch(playwright, tls)
        try:
            with connect(port) as phone, connect(port) as peer:
                page = browser.new_page(service_workers="block")
                page.set_default_timeout(12_000)
                page.set_default_navigation_timeout(45_000)
                exercise(page, origin, phone, peer, listener, folder, port)
        finally:
            browser.close()
    print("Chrome exact replay, transaction rollback, deletion before echo and explicit retry passed.")


if __name__ == "__main__":
    main(suite, __doc__)
