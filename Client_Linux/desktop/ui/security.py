"""Account notices and explicit device-to-device transfer approval."""
from datetime import datetime

from dialogs import Form
from widgets import Gtk, box, button, clear, column, icon, label, portrait, scroll


PLATFORMS = {1: "Android", 2: "Windows CLI", 3: "Windows 桌面版", 4: "Linux CLI",
             5: "Linux 桌面版", 6: "Web"}


def device(platform):
    return PLATFORMS.get(platform, "其他设备")


def timestamp(ms):
    try:
        return datetime.fromtimestamp(ms / 1000).strftime("%Y-%m-%d %H:%M")
    except (ValueError, OSError, OverflowError):
        return ""


def incoming(center, ticket):
    return ticket["source"] == center["platform"]


def can_approve(center, ticket):
    return (incoming(center, ticket) and ticket["state"] in (1, 2)
            and bool(ticket["code"]) and not ticket["active"])


class Notifications:
    def __init__(self, home):
        self.home = home
        self.security = {}
        self.seen = set()
        self.badge = label("", "badge", xalign=0.5, visible=False, valign=Gtk.Align.CENTER)
        self.button = icon("preferences-system-notifications", "通知中心", self.open)
        self.widget = box(self.button, self.badge, gap=1)
        self.dismissed = False
        self.offer = Gtk.Revealer(transition_type=Gtk.RevealerTransitionType.SLIDE_DOWN)
        self.offer.set_child(box(button("恢复加密聊天记录", lambda: self.open(3), "flat link", hexpand=True),
                                 icon("window-close", "稍后恢复", self.dismiss_offer)))
        self.form = None
        self.tab = 0
        self.detail_id = None
        self.recent = {}
        self.snapshot = None

    def dismiss_offer(self):
        self.dismissed = True
        self.offer.set_reveal_child(False)

    def changed(self, center):
        old = self.security
        self.security = center
        show = (center.get("available") and len(center["devices"]) > 1 and not self.dismissed
                and not any(not incoming(center, t) and t["state"] in (1, 2, 3) for t in center["tickets"]))
        self.offer.set_reveal_child(bool(show))
        if old.get("available") and center.get("available"):
            known = {t["id"]: t["state"] for t in old["tickets"]}
            if any(can_approve(center, t) and t["id"] not in known for t in center["tickets"]):
                self.home.app.toast("其他设备请求同步聊天记录，请在通知中心核对。")
            elif any(t["state"] == 3 and known.get(t["id"]) in (1, 2)
                     and not incoming(center, t) for t in center["tickets"]):
                self.home.app.toast("加密历史同步完成。")
        self.refresh()

    def events(self):
        for row in self.home.contacts.values():
            if row["state"] == "incoming":
                yield ("friend", row["application"]), 1, True
        for row in self.home.rooms.values():
            if row.get("owner"):
                for event in row.get("applications", ()):
                    yield ("group", row["room"], event["id"]), 2, True
        if self.security.get("available"):
            for ticket in self.security["tickets"]:
                yield ("request", ticket["id"], ticket["state"]), 3, can_approve(self.security, ticket)
            current = next((item["login"] for item in self.security["devices"]
                            if item["platform"] == self.security["platform"]), 0)
            for item in self.security["devices"]:
                if item["platform"] != self.security["platform"] and item["login"] > current:
                    yield ("device", item["platform"], item["login"]), 3, False

    def refresh(self):
        events = list(self.events())
        opened = self.form and self.home.dialog is self.form
        if opened:
            self.seen.update(key for key, tab, _ in events if not self.tab or self.tab == tab)
        keys = {key for key, _, _ in events}
        self.seen.intersection_update(keys)
        unread = len(keys - self.seen)
        pending = any(item[2] for item in events)
        self.badge.set_visible(bool(unread or pending))
        self.badge.set_label(("99+" if unread > 99 else str(unread)) if unread else "•")
        if opened:
            # Preserve scroll and a checked comparison while unrelated chat receipts arrive.
            content = (self.tab, self.detail_id, self.security,
                       [(x["id"], x["name"], x["state"], x.get("application")) for x in self.home.contacts.values()],
                       [(x["room"], x["name"], x.get("applications")) for x in self.home.rooms.values() if x.get("owner")],
                       tuple(self.recent))
            if content != self.snapshot:
                self.snapshot = content
                self.render()

    def open(self, tab=0):
        if self.home.dialog:
            self.home.dialog.present()
            return
        self.form = form = Form(self.home, "通知中心")
        form.set_resizable(True)
        form.set_default_size(526, 605)
        self.detail_id = self.snapshot = None
        self.tab = tab
        self.tabs = [button(text, lambda i=i: self.change_tab(i), "flat tab", hexpand=True)
                     for i, text in enumerate(("全部", "好友", "群聊", "安全"))]
        form.content.set_vexpand(True)
        form.content.append(box(*self.tabs, homogeneous=True, style="switches"))
        self.rows = column(gap=14, hexpand=True)
        form.content.append(scroll(self.rows, vexpand=True, min_content_height=190))
        clear(form.actions)
        form.actions.append(button("刷新", lambda: form.send("security_refresh", lambda _: None)))
        form.actions.append(button("完成", form.close))
        self.refresh()
        self.home.app.send("security_refresh")
        form.present()

    def change_tab(self, index, ticket=None):
        self.tab = index
        self.detail_id = ticket
        self.refresh()

    def social_action(self, op, row, text, **fields):
        def done(_):
            key = (op, fields.get("room"), fields["id"])
            self.recent[key] = (row, text)
            if len(self.recent) > 60:
                del self.recent[next(iter(self.recent))]
            self.refresh()
        self.form.send(op, done, **fields)

    def friend_row(self, row):
        ident = row["application"]
        uid = row["id"]
        actions = box(gap=6, halign=Gtk.Align.END)
        if row["state"] == "incoming":
            def decide(accept):
                self.social_action("decide", row, "已同意" if accept else "已拒绝", id=ident, accept=accept)
            actions.append(button("拒绝", lambda: decide(False)))
            actions.append(button("同意", lambda: decide(True), "secondary"))
            text = "请求添加你为好友"
        else:
            text = "等待对方同意"
        return box(portrait(uid, row["name"], self.home.pictures),
                   column(label(row["name"], "bold"), label(f"ID {uid} · {text}", "dim small"),
                          hexpand=True, gap=4), actions, gap=8)

    def group_row(self, room, row):
        user = row["user"]

        def decide(accept):
            status = "已同意加入" if accept else "已拒绝加入"
            self.social_action("approve", user, f"{status}「{room['name']}」", room=room["room"],
                               id=row["id"], accept=accept)

        return box(portrait(user["id"], user["name"], self.home.pictures),
                   column(label(user["name"], "bold"),
                          label(f"ID {user['id']} · 申请加入「{room['name']}」", "dim small", wrap=True),
                          hexpand=True, gap=4), button("拒绝", lambda: decide(False)),
                   button("同意", lambda: decide(True), "secondary"), gap=8)

    def ticket_row(self, ticket):
        ident = ticket["id"]
        state = ticket["state"]
        source = incoming(self.security, ticket)
        target = device(ticket["target"] if source else ticket["source"])
        title = f"{target} 请求同步聊天记录" if source else f"从 {target} 恢复聊天记录"
        status = {1: "请核对安全码" if source else "等待另一台设备授权",
                  2: f"正在同步 · 已授权 {ticket['count']} 条" if ticket["active"] or not source else "请重新核对安全码以继续",
                  3: f"同步完成 · 已授权 {ticket['count']} 条", 4: "已拒绝或取消", 5: "请求已过期"}
        summary = column(label(title, "bold", wrap=True),
                         label(status.get(state, "不可用") + " · " + timestamp(ticket["created"]), "dim small"),
                         hexpand=True, gap=4)
        if state not in (1, 2):
            return summary
        if self.detail_id != ident:
            return box(summary, button("查看详情", lambda: self.change_tab(3, ident), "secondary"), gap=8)
        details = column(summary, label("仅在两台设备上显示的安全码一致时允许同步。请勿通过聊天或电话告知他人。",
                                      "dim", wrap=True), label(ticket["code"], "security-code", xalign=0.5),
                         label("有效期至 " + timestamp(ticket["expires"]), "dim small"), gap=8,
                         style="verification")
        actions = box(gap=8, halign=Gtk.Align.END)
        actions.append(button("拒绝" if source and state == 1 else "取消同步", lambda: self.review(ticket, False)))
        if can_approve(self.security, ticket):
            check = Gtk.CheckButton(label="两台设备显示的安全码一致")
            confirm = button("允许同步", lambda: self.review(ticket, True), "primary", sensitive=False)
            check.connect("toggled", lambda item: confirm.set_sensitive(item.get_active()))
            details.append(check)
            actions.append(confirm)
        details.append(actions)
        return details

    def review(self, ticket, approve):
        if approve and (not can_approve(self.security, ticket) or self.detail_id != ticket["id"]):
            return
        self.form.send("history_review", lambda _: None, ticket=ticket["id"], approve=approve,
                       code=ticket["code"] if approve else "")

    def devices(self):
        center = self.security
        if not center.get("available"):
            self.rows.append(label("设备列表暂不可用，请刷新重试。", "dim", wrap=True))
            return
        self.rows.append(label("设备与安全", "caption link"))
        waiting = any(t["state"] in (1, 2) and not incoming(center, t) for t in center["tickets"])
        for row in center["devices"]:
            platform = row["platform"]
            current = platform == center["platform"]
            title = device(platform) + (" · 本机" if current else "")
            item = box(column(label(title, "bold"), label("登录于 " + timestamp(row["login"]), "small dim"),
                              hexpand=True, gap=4))
            if not current and not waiting:
                def request(source=platform):
                    def done(_):
                        active = next((t["id"] for t in self.security.get("tickets", ())
                                       if t["state"] in (1, 2) and t["source"] == source), None)
                        self.change_tab(3, active)
                    self.form.send("history_request", done, source=source)
                item.append(button("请求同步", request, "secondary"))
            self.rows.append(item)
        if len(center["devices"]) < 2:
            self.rows.append(label("当前没有其他已登录设备。恢复历史需要一台仍可解密这些私聊的设备。",
                                   "dim", wrap=True))

    def render(self):
        for i, tab in enumerate(self.tabs):
            (tab.add_css_class if i == self.tab else tab.remove_css_class)("chosen")
        clear(self.rows)
        active, recent = [], []
        if self.tab in (0, 3):
            for ticket in self.security.get("tickets", ()):
                (active if ticket["state"] in (1, 2) else recent).append(self.ticket_row(ticket))
        if self.tab in (0, 1):
            for row in self.home.contacts.values():
                if row["state"] == "friend" or ("decide", None, row["application"]) in self.recent:
                    continue
                (active if row["state"] == "incoming" else recent).append(self.friend_row(row))
        if self.tab in (0, 2):
            for room in self.home.rooms.values():
                if room.get("owner"):
                    for row in room.get("applications", ()):
                        if ("approve", room["room"], row["id"]) not in self.recent:
                            active.append(self.group_row(room, row))
        for (op, _, _), (user, outcome) in reversed(self.recent.items()):
            if self.tab not in (0, 1 if op == "decide" else 2):
                continue
            line = box(label(f"{user['name']} · {outcome}", "dim", wrap=True, hexpand=True), gap=8)
            if op == "decide" and self.home.is_friend(user["id"]):
                def chat(uid=user["id"], name=user["name"]):
                    self.form.close()
                    self.home.open(uid, name)
                line.append(button("发送消息", chat, "secondary"))
            recent.append(line)
        for heading, rows in (("待处理", active), ("最近的通知", recent)):
            if rows:
                self.rows.append(label(heading, "caption link"))
                for row in rows:
                    self.rows.append(row)
        if self.tab in (0, 3):
            self.devices()
        elif not active and not recent:
            self.rows.append(label("暂无新的好友申请" if self.tab == 1 else "暂无入群申请",
                                   "dim placeholder", xalign=0.5))

    def clear(self):
        self.security.clear()
        self.recent.clear()
        self.seen.clear()
        self.form = self.snapshot = None
