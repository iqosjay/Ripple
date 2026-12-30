"""Exercise the live Chrome UI with an isolated RPC peer and a gated mock Bot."""

import re

from playwright.sync_api import Error as BrowserError, expect, sync_playwright

from interop import WEB, available_origin, gateway, launch
from check_actions import AUDIO, IDLE, TYPING, VIDEO, no_actions, notice
from check_bot import LABELED, MOCK, requests, wait_for
from check_calls import main
from check_drafts import history, operation
from check_email import register
from check_groups import send as send_group
from sealed_fixture import publish


def select(page, peer):
    row = page.locator(f'#dialogs [data-peer="{peer}"]')
    row.click()
    expect(row).to_have_attribute("aria-current", "true")
    expect(page.locator("#composer")).to_be_visible()


def send(page, text):
    composer = page.locator("#composer")
    composer.fill(text)
    page.locator("#send").click()
    expect(composer).to_have_value("", timeout=12_000)


def activity(page, label):
    status = page.locator("#activity")
    subtitle = page.locator("#subtitle")
    if label:
        expect(status).to_have_text(label)
        expect(status.locator(".dots i")).to_have_count(3)
        expect(subtitle).to_be_hidden()
    else:
        expect(status).to_be_empty()
        expect(subtitle).to_be_visible()


def private_activity(page, owner, peer, other):
    select(page, peer)
    for action, label in [(TYPING, r"正在输入|Typing"), (AUDIO, r"录音|语音|audio"),
                          (VIDEO, r"视频|video")]:
        other.call("set_chat_action", peer_id=owner, action=action)
        activity(page, re.compile(label, re.I))
    other.call("set_chat_action", peer_id=owner, action=IDLE)
    activity(page, None)

    composer = page.locator("#composer")
    composer.focus()
    composer.fill("unsent draft")
    notice(other, owner, TYPING)
    composer.fill("")
    notice(other, owner, IDLE)
    room = (max(owner, peer) << 32) | min(owner, peer)
    assert not other.call("get_history", conversation_id=room).messages


def group_chat(page, group_id, other):
    select(page, -group_id)
    expect(page.locator("#thread-title")).to_have_text("Web loopback")
    messages = page.locator("#messages [data-message] .body")
    outgoing = "Web → group 🌊\nsecond line"
    incoming = "Group → Web <b>plain text</b>"
    send(page, outgoing)
    wait_for(lambda: history(other, group_id) == [outgoing])
    send_group(other, group_id, incoming)
    expect(messages).to_have_text([outgoing, incoming], timeout=12_000)
    expect(messages.last.locator("b")).to_have_count(0)
    expect(page.locator("#messages .author")).to_have_count(1)
    no_actions(other)


def notifications(page, phone, other, owner, peer):
    page.locator("#notifications").click()
    center = page.locator("#center")
    expect(center).to_be_visible()
    expect(center.locator(".event").filter(has_text="请求添加你为好友")).to_have_count(1)
    expect(page.locator("#notifications span")).to_have_text("")
    expect(page.locator("#notifications span")).to_be_visible()
    center.get_by_text("好友", exact=True).click()
    center.get_by_text("同意", exact=True).click()
    expect(center.get_by_text("发送消息")).to_be_visible()
    center.get_by_text("群聊", exact=True).click()
    center.get_by_text("同意", exact=True).click()
    expect(center).to_contain_text("已同意加入")
    page.locator("#center-close").click()
    expect(page.locator("#notifications span")).to_be_hidden()
    assert any(row.target_id == owner and row.applicant_id == peer for row in other.call("list_contacts").contacts)
    assert other.call("list_groups").groups
    page.locator("#profile").click()
    page.locator("#security").click()
    page.locator("#center-content .event-actions button").first.click()
    expect(page.locator(".fingerprint")).to_be_visible()
    page.get_by_text("取消请求", exact=True).click()
    expect(center).to_contain_text("已拒绝或取消")
    assert phone.call("security_center").center.tickets[0].state == 4
    page.locator("#center-close").click()


def bot_chat(page, folder):
    select(page, 1)
    replies = page.locator("#messages .message:not(.own) .body")
    send(page, "before consent")
    expect(replies.last).to_contain_text("/agree")
    assert not requests(folder)
    send(page, "/agree")
    expect(replies.last).to_contain_text("已开启")
    assert not requests(folder)

    # The provider blocks on this specific synthetic prompt until the UI has rendered.
    prompt = "slow\n🌊"
    try:
        send(page, prompt)
        activity(page, re.compile(r"思考|Thinking", re.I))
        wait_for(lambda: requests(folder), timeout=5)
        assert requests(folder) == [[{"role": "user", "content": prompt}]]
    finally:
        (folder / "release").touch()
    expect(replies.last).to_have_text(LABELED, timeout=12_000)
    activity(page, None)
    send(page, "/echo local only")
    expect(replies.last).to_have_text("local only")
    activity(page, None)
    assert len(requests(folder)) == 1


def suite(server, connect, listener, *, binaries, folder, tls):
    if not (WEB / "dist/app.js").is_file():
        raise RuntimeError("Build the browser client first")
    (folder / "mock_ai.py").write_text(MOCK, encoding="utf-8")
    (folder / "fake.key").touch()
    origin = available_origin()
    with server(mock_ai=True, web_origin=origin) as port, gateway(port, tls, origin), sync_playwright() as playwright:
        browser = launch(playwright, tls)
        try:
            with connect(port) as phone, connect(port) as other:
                owner, address, password = register(phone, listener)
                peer, _, _ = register(other, listener)
                publish(phone)
                publish(other)
                other.call("request_contact", target_id=owner, operation_id=operation())
                group = phone.call("create_group", name="Web loopback",
                                   operation_id=operation()).group.group_id
                other.call("join_group", group_id=group, operation_id=operation())
                page = browser.new_page(service_workers="block")
                page.set_default_timeout(12_000)
                page.route("**/*", lambda route: route.continue_() if route.request.url.startswith(origin + "/")
                           else route.abort())
                page.goto(origin)
                page.locator("#email").fill(address.decode())
                page.locator("#password").fill(password.decode())
                page.locator("#login").click()
                page.locator("#workspace").wait_for()
                expect(page.locator("#notifications span")).to_have_text("2")
                notifications(page, phone, other, owner, peer)
                private_activity(page, owner, peer, other)
                group_chat(page, group, other)
                bot_chat(page, folder)
        except BrowserError as exc:
            raise AssertionError("Web activity test failed: " + type(exc).__name__) from None
        finally:
            browser.close()
    print("Chrome private activity, group round trip, Bot consent, Thinking/Idle and local echo passed.")


if __name__ == "__main__":
    main(suite, __doc__)
