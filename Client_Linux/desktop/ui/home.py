"""Two-column desktop layout and compact single-pane navigation."""
import base64

from chat import Chat
from security import Notifications
from dialogs import add_contact, detail, edit_profile, group_form, sign_out
from widgets import Gdk, GLib, Gtk, box, button, clear, clock, column, icon, label, logo, portrait, scroll


class Home(Chat):
    def __init__(self, app):
        self.app = app
        self.me = {}
        self.rooms = {}
        self.contacts = {}
        self.pictures = {}
        self.dialog = None
        self.tab = 0
        self.compact = False
        self.build_chat()
        self.content = Gtk.Stack(hexpand=True, vexpand=True)
        self.empty = column(logo(78), label("涟音 Ripple", "headline", xalign=0.5),
                            label("选择一个会话，开始聊天", "dim", xalign=0.5), gap=12,
                            style="empty", halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER)
        self.content.add_child(self.empty)
        self.content.add_child(self.chat)
        self.account = button("", lambda: edit_profile(self), "flat circular portrait-button")
        self.status = label("已连接", "small dim")
        add = Gtk.MenuButton(icon_name="list-add-symbolic", tooltip_text="添加", valign=Gtk.Align.CENTER,
                             css_classes=["primary", "circular"])
        popover = Gtk.Popover()
        actions = column(gap=4)
        for title, callback in (("添加联系人", lambda: add_contact(self)),
                                ("创建群聊", lambda: group_form(self, True)),
                                ("加入群聊", lambda: group_form(self, False))):
            actions.append(button(title, lambda f=callback: (popover.popdown(), f())))
        popover.set_child(actions)
        add.set_popover(popover)
        self.notices = Notifications(self)
        header = box(self.account, column(label("涟音", "section"), self.status, hexpand=True,
                     valign=Gtk.Align.CENTER), self.notices.widget, add, gap=8)
        self.search = Gtk.SearchEntry(placeholder_text="搜索昵称、群名或 ID", hexpand=True)
        self.search.connect("search-changed", lambda _: self.render_list())
        self.tabs = [button(text, lambda i=i: self.tab_changed(i), "flat tab", hexpand=True)
                     for i, text in enumerate(("消息", "联系人", "群聊"))]
        self.tabs[0].add_css_class("chosen")
        switches = box(*self.tabs, style="switches", homogeneous=True)
        self.list = column(gap=3, style="roster")
        bottom = box(icon("view-refresh", "同步", lambda: self.app.send("sync")),
                     label("我的资料", "dim small", hexpand=True),
                     icon("document-edit", "编辑资料", lambda: edit_profile(self)),
                     icon("system-log-out", "退出登录", lambda: sign_out(self)), style="bottom", gap=4)
        self.sidebar = column(column(header, self.search, switches, style="side-top", gap=12),
                              self.notices.offer, scroll(self.list, vexpand=True), bottom, width_request=302, style="side")
        self.widget = box(self.sidebar, self.content)
        self.back.set_visible(False)

    def layout(self):
        width = self.app.window.get_default_size()[0]
        self.compact = 0 < width < 760
        self.sidebar.set_hexpand(self.compact)
        self.sidebar.set_visible(not self.compact or not self.room)
        self.content.set_visible(not self.compact or bool(self.room))
        self.back.set_visible(self.compact)

    def tab_changed(self, index):
        self.tabs[self.tab].remove_css_class("chosen")
        self.tab = index
        self.tabs[index].add_css_class("chosen")
        self.render_list()

    def refresh(self, event):
        self.me = event["me"]
        self.rooms = {row["room"]: row for row in event["rooms"]}
        self.contacts = {row["id"]: row for row in event["contacts"]}
        self.actions = {uid: item for uid, item in self.actions.items() if uid == 1 or self.is_friend(uid)}
        if not self.is_friend(self.room):
            self.stop_typing()
        self.notices.refresh()
        for uid, row in self.rooms.items():
            if self.drafts.get(uid) == row.get("draft", "") and not (self.timer and uid == self.room):
                self.drafts.pop(uid, None)
            if uid == self.room and uid not in self.drafts and self.text() != row["draft"]:
                self.set_text(row["draft"])
        self.refresh_pictures()

    def refresh_pictures(self):
        if not self.me:
            return
        self.account.set_tooltip_text(self.me["name"] + " · 个人资料")
        self.account.set_child(portrait(self.me["id"], self.me["name"], self.pictures, 42))
        self.update_title()
        self.render_list()

    def avatar(self, event):
        uid = event["id"]
        if not event["data"]:
            self.pictures.pop(uid, None)
        else:
            try:
                data = base64.b64decode(event["data"], validate=True)
                self.pictures[uid] = Gdk.Texture.new_from_bytes(GLib.Bytes.new(data))
            except (ValueError, GLib.Error):
                return
        self.refresh_pictures()

    def render_list(self):
        clear(self.list)
        query = self.search.get_text().casefold().strip()
        count = 0
        if self.tab == 1:
            rows = sorted(self.contacts.values(), key=lambda x: (x["state"] != "incoming", x["name"]))
        else:
            rows = [r for r in self.rooms.values() if not r.get("hidden") and (self.tab == 0 or r["room"] < 0)]
        for item in rows:
            uid = item.get("room", item.get("id"))
            name = item["name"]
            if query and query not in name.casefold() and query not in str(abs(uid)):
                continue
            count += 1
            when = clock(item.get("time"))
            state = item.get("state", "friend")
            draft = self.drafts.get(uid, item.get("draft", ""))
            summary = item.get("preview") or item.get("bio") or (f"群号  {-uid}" if uid < 0 else f"ID  {uid}")
            if state == "incoming":
                summary = "请求成为你的好友"
            elif state == "outgoing":
                summary = "等待对方同意"
            elif draft and uid != self.room and self.tab != 1:
                summary = "[草稿] " + draft
            elif item.get("archived"):
                summary = "[归档] " + summary
            head = box(label(name, "bold", hexpand=True), label(when, "dim small"), gap=5)
            tail = box(label(" ".join(summary.splitlines()), "dim preview", hexpand=True), gap=4)
            unread = item.get("unread", 0)
            if unread:
                tail.append(label(str(unread) if unread < 100 else "99+", "badge", xalign=0.5))
            body = box(portrait(uid, name, self.pictures, 44), column(head, tail, gap=5,
                       valign=Gtk.Align.CENTER, hexpand=True), gap=10)
            if state == "incoming":
                def decide(accept, ident=item["application"]):
                    self.app.send("decide", id=ident, accept=accept)
                body.append(icon("window-close", "拒绝", lambda f=decide: f(False)))
                body.append(icon("object-select", "接受", lambda f=decide: f(True)))
            if state == "friend":
                row = button("", lambda key=uid, title=name: self.open(key, title), "flat contact")
                row.set_child(body)
                row.set_tooltip_text(name)
                if uid == self.room:
                    row.add_css_class("selected")
            else:
                row = body
                row.add_css_class("contact")
            self.list.append(row)
        if not count:
            title = "未找到匹配项" if query else ("暂无消息", "暂无联系人", "暂无群聊")[self.tab]
            self.list.append(column(Gtk.Image(icon_name="system-search-symbolic" if query else "mail-unread-symbolic",
                                              pixel_size=30), label(title, xalign=0.5), gap=10, style="dim placeholder"))

    def dispose(self):
        self.clear_feedback()
        if self.dialog:
            self.dialog.close()
        if self.timer:
            GLib.source_remove(self.timer)
            self.timer = 0
        self.notices.clear()
        self.pictures.clear()
        self.drafts.clear()
        self.messages.clear()
        self.set_text("")
        clear(self.rows)
        clear(self.list)
