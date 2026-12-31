"""Chat timeline, visible-only read receipts and per-room drafts."""
from datetime import datetime
from time import monotonic

from dialogs import choose, detail
from widgets import Gdk, GLib, Gtk, box, button, clear, clock, column, icon, label, notify_later, portrait, scroll


ACTION_TEXT = {1: "正在输入", 2: "正在录音", 3: "正在录制视频", 4: "Thinking"}


class Chat:
    def build_chat(self):
        self.room = 0
        self.messages = {}
        self.visible_rows = {}
        self.pending_reads = set()
        self.drafts = {}
        self.timer = 0
        self.feedback_timer = 0
        self.actions = {}
        self.typing_sent = self.last_edit = None
        self.default_subtitle = ""
        self.loading_older = False
        self.more = False
        self.sending = set()
        self.picture = box()
        self.title = label("", "section")
        self.subtitle = label("", "dim small", selectable=True)
        self.back = icon("go-previous", "返回", lambda: self.open(0))
        header = box(self.back, self.picture, column(self.title, self.subtitle, gap=2,
                     hexpand=True, valign=Gtk.Align.CENTER),
                     icon("view-more", "查看资料", lambda: detail(self)),
                     style="chat-head", gap=12)
        self.rows = column(style="timeline", gap=10)
        self.timeline = scroll(self.rows, vexpand=True, hexpand=True)
        self.adjustment = self.timeline.get_vadjustment()
        self.adjustment.connect("value-changed", lambda *_: self.read_visible())
        self.composer = Gtk.TextView(wrap_mode=Gtk.WrapMode.WORD_CHAR, accepts_tab=False,
                                     top_margin=8, bottom_margin=8, hexpand=True)
        self.composer.set_css_classes(["composer"])
        self.buffer = self.composer.get_buffer()
        self.setting = False
        self.buffer.connect("changed", self.modified)
        self.composer.connect("notify::has-focus", self.composer_focus)
        keys = Gtk.EventControllerKey()
        keys.connect("key-pressed", self.keypress)
        self.composer.add_controller(keys)
        self.send_button = button("发送", self.send_text, "primary", valign=Gtk.Align.END)
        emoji = Gtk.MenuButton(icon_name="face-smile-symbolic", tooltip_text="表情",
                               valign=Gtk.Align.END, css_classes=["flat", "circular"])
        chooser = Gtk.EmojiChooser()
        chooser.connect("emoji-picked", self.pick_emoji)
        emoji.set_popover(chooser)
        text = scroll(self.composer, min_content_height=38, max_content_height=144,
                      propagate_natural_height=True, hexpand=True)
        footer = box(emoji, text, icon("mail-attachment", "发送图片、音频或视频", self.attach,
                     valign=Gtk.Align.END), self.send_button, style="footer", gap=6)
        self.chat = column(header, self.timeline, footer, style="chat", hexpand=True, vexpand=True)

    def pick_emoji(self, _, text):
        self.composer.grab_focus()
        self.buffer.insert_at_cursor(text)

    def keypress(self, widget, key, code, state):
        if key in (Gdk.KEY_Return, Gdk.KEY_KP_Enter) and not state & Gdk.ModifierType.SHIFT_MASK:
            self.send_text()
            return True
        return False

    def update_title(self, fallback=""):
        uid = self.room
        if not uid:
            return
        info = self.rooms.get(uid) or self.contacts.get(uid, {})
        name = info.get("name") or fallback or self.title.get_text()
        self.title.set_label(name)
        caption = ("群号  " if uid < 0 else "ID  ") + str(abs(uid))
        caption += "    ·    端到端加密" if uid > 1 else "    ·    非端到端加密"
        if info.get("pending"):
            caption += f"    ·    {info['pending']} 条入群申请"
        self.default_subtitle = caption
        self.paint_action()
        clear(self.picture)
        self.picture.append(portrait(uid, name, self.pictures, 42))

    def open(self, uid, name=""):
        if self.room == uid:
            if uid:
                self.composer.grab_focus()
            return
        self.stop_typing()
        self.flush_draft()
        self.room = uid
        self.send_button.set_label("发送中" if uid in self.sending else "发送")
        self.messages.clear()
        self.pending_reads.clear()
        self.visible_rows.clear()
        self.more = self.loading_older = False
        clear(self.rows)
        self.content.set_visible_child(self.chat if uid else self.empty)
        self.layout()
        self.render_list()
        self.app.send("open", room=uid)
        if uid:
            self.rows.append(label("正在加载消息…", "dim", xalign=0.5))
            self.update_title(name)
            self.set_text(self.drafts.get(uid, self.rooms.get(uid, {}).get("draft", "")))
            self.composer.grab_focus()

    def composer_focus(self, widget, _property):
        if not widget.has_focus():
            self.stop_typing()

    def is_friend(self, uid):
        return uid > 1 and self.contacts.get(uid, {}).get("state") == "friend"

    def typing_allowed(self):
        return (self.app.ready and self.app.window.is_active() and self.composer.has_focus()
                and self.is_friend(self.room))

    def report_edit(self, nonempty):
        if not nonempty or not self.typing_allowed():
            self.stop_typing()
            return
        self.last_edit = monotonic()
        if self.typing_sent is None:
            self.send_typing(self.last_edit)
        self.start_feedback_timer()

    def send_typing(self, now):
        self.typing_sent = now
        self.app.send("typing", lambda _: None, room=self.room, active=True)

    def stop_typing(self):
        if self.typing_sent is not None:
            self.typing_sent = self.last_edit = None
            if self.app.ready:
                self.app.send("typing", lambda _: None, room=self.room, active=False)

    def clear_feedback(self):
        if self.feedback_timer:
            GLib.source_remove(self.feedback_timer)
            self.feedback_timer = 0
        self.typing_sent = self.last_edit = None
        self.actions.clear()
        self.paint_action()

    def receive_action(self, event):
        uid, action = event["room"], event["action"]
        now = monotonic()
        expiry = event.get("received", now) + event["remaining_ms"] / 1000
        if uid != 1 and not self.is_friend(uid):
            return
        if action not in ACTION_TEXT or expiry <= now:
            self.actions.pop(uid, None)
        else:
            old = self.actions.get(uid)
            started = old[1] if old and old[0] == action and old[2] > now else now
            self.actions[uid] = (action, started, expiry)
            self.start_feedback_timer()
        if self.room == uid:
            self.paint_action()

    def paint_action(self):
        item = self.actions.get(self.room)
        now = monotonic()
        if item and item[2] > now:
            action, started, _ = item
            dots = "." * (1 + int((now - started) / 0.32) % 3)
            self.subtitle.set_label(ACTION_TEXT[action] + dots)
            self.subtitle.set_css_classes(["small", "link"])
        else:
            self.subtitle.set_label(self.default_subtitle)
            self.subtitle.set_css_classes(["small", "dim"])

    def start_feedback_timer(self):
        if not self.feedback_timer:
            self.feedback_timer = GLib.timeout_add(320, self.feedback_tick)

    def feedback_tick(self):
        now = monotonic()
        repaint = self.room in self.actions
        self.actions = {uid: item for uid, item in self.actions.items() if item[2] > now}
        if self.typing_sent is not None:
            if not self.typing_allowed() or now - self.last_edit >= 4:
                self.stop_typing()
            elif self.last_edit > self.typing_sent and now - self.typing_sent >= 3:
                self.send_typing(now)
        if repaint:
            self.paint_action()
        if self.actions or self.typing_sent is not None:
            return GLib.SOURCE_CONTINUE
        self.feedback_timer = 0
        return GLib.SOURCE_REMOVE

    def text(self):
        return self.buffer.get_text(*self.buffer.get_bounds(), False)

    def set_text(self, text):
        self.setting = True
        self.buffer.set_text(text)
        self.setting = False
        self.send_button.set_sensitive(bool(text.strip()) and self.room not in self.sending)

    def modified(self, *_):
        if not self.room or self.setting:
            return
        text = self.text()
        self.report_edit(bool(text.strip()))
        self.send_button.set_sensitive(bool(text.strip()) and self.room not in self.sending)
        self.drafts[self.room] = text
        if self.timer:
            GLib.source_remove(self.timer)
        self.timer = notify_later(1050, self.flush_draft)

    def flush_draft(self):
        if not self.timer:
            return
        GLib.source_remove(self.timer)
        self.timer = 0
        self.save_draft(self.room, self.drafts[self.room])

    def save_draft(self, uid, text):
        if len(text.encode("utf-8")) > 4096:
            self.app.toast("草稿超过 4096 字节，暂未同步。")
            return
        def done(reply):
            if not reply["ok"]:
                self.app.toast(reply["error"])
        self.app.send("draft", done, room=uid, text=text)

    def send_text(self):
        uid, value = self.room, self.text()
        if not uid or not value.strip() or uid in self.sending:
            return
        if len(value.encode("utf-8")) > 4096:
            return self.app.toast("消息超过 4096 字节，请分段发送。")
        self.sending.add(uid)
        self.send_button.set_sensitive(False)
        self.send_button.set_label("发送中")
        self.composer.grab_focus()
        if self.timer:
            GLib.source_remove(self.timer)
            self.timer = 0
        self.drafts[uid] = value

        def done(reply):
            self.sending.discard(uid)
            if not reply["ok"]:
                self.app.toast(reply["error"])
            elif self.drafts.get(uid) == value:
                self.drafts[uid] = ""
                if uid == self.room:
                    self.set_text("")
                self.save_draft(uid, "")
            if uid == self.room:
                self.send_button.set_sensitive(bool(self.text().strip()))
                self.send_button.set_label("发送")
                if reply["ok"]:
                    self.scroll_to_end()
        self.app.send("send", done, room=uid, text=value)
        self.stop_typing()

    def attach(self):
        self.stop_typing()
        uid = self.room
        def picked(path):
            if uid == self.room:
                self.app.toast("正在发送附件…")
                receipt = "附件已加入发件箱" if uid > 1 else "附件已发送"
                self.app.send("attach", self.app.feedback(receipt), room=uid, path=path)
        choose(self.app.window, picked, "发送附件")

    def download(self, message):
        uid = self.room
        suffix = {"image/jpeg": "jpg", "image/png": "png", "image/webp": "webp", "video/mp4": "mp4",
                  "audio/ogg": "ogg", "audio/mp4": "m4a", "audio/wav": "wav", "audio/mpeg": "mp3",
                  "audio/x-wav": "wav"}.get(message["mime"], "bin")
        name = f"Ripple-{message['id']}.{suffix}"
        def save(path):
            if uid == self.room:
                self.app.send("download", self.app.feedback("附件已保存"), room=uid, id=message["id"], path=path)
        choose(self.app.window, save, "另存为新文件", save_name=name)

    def older(self):
        if not self.more or self.loading_older:
            return
        self.loading_older = True
        def done(reply):
            self.loading_older = False
            if not reply["ok"]:
                self.app.toast(reply["error"])
        self.app.send("older", done, room=self.room)

    def history(self, event):
        if not self.room or event["room"] != self.room:
            return
        older = event["older"]
        incoming = {row["id"]: row for row in event["messages"]}
        # The bridge merges every loaded page with the local outbox and
        # tombstones. Merging the old UI rows again would resurrect removals.
        if self.messages and self.messages == incoming and self.more == event["more"]:
            return
        first = not self.messages
        adj = self.adjustment
        pos, height = adj.get_value(), adj.get_upper()
        at_end = height - pos - adj.get_page_size() <= 40
        self.messages = incoming
        self.more = event["more"]
        clear(self.rows)
        self.visible_rows.clear()
        if self.more:
            self.rows.append(button("加载更早的消息", self.older, "flat link", halign=Gtk.Align.CENTER))
        if not self.messages:
            self.rows.append(label("暂无消息，和对方打个招呼吧", "dim", xalign=0.5))
        day = None
        for message in self.messages.values():
            date = datetime.fromtimestamp(message["time"] / 1000).date()
            if date != day:
                day = date
                self.rows.append(label("今天" if day == datetime.now().date() else day.isoformat(),
                                       "date dim", xalign=0.5))
            self.rows.append(self.bubble(message))

        def restore():
            if self.room != event["room"]:
                return
            if older:
                adj.set_value(pos + adj.get_upper() - height)
            elif first or at_end:
                adj.set_value(adj.get_upper())
            else:
                adj.set_value(pos)
            self.read_visible()
        notify_later(55, restore)

    def bubble(self, message):
        mine = message["sender"] == self.me["id"]
        if message.get("missing"):
            return button("此设备没有该消息的密钥 · 请求同步", lambda: self.notices.open(3), "flat link",
                          halign=Gtk.Align.CENTER)
        if message["kind"] == "system":
            return label(message["text"], "small dim", xalign=0.5)
        bubble = column(style="bubble outgoing" if mine else "bubble incoming", gap=4,
                        halign=Gtk.Align.END if mine else Gtk.Align.START)
        if self.room < 0 and not mine:
            bubble.append(label(message["name"], "caption link"))
        if message["kind"] == "text":
            body = label(message["text"], wrap=True, selectable=True)
            body.set_max_width_chars(46)
            bubble.append(body)
        elif message["kind"] in ("voice_call", "video_call"):
            symbol = "camera-video-symbolic" if message["kind"] == "video_call" else "call-start-symbolic"
            bubble.append(box(Gtk.Image(icon_name=symbol, pixel_size=20), label(message["text"]), gap=8))
        elif message.get("delivery"):
            bubble.append(label(message["text"]))
        else:
            bubble.append(button(message["text"] + "   保存", lambda: self.download(message), "flat link"))
        status = message.get("delivery", "")
        if mine and not status:
            status = "已读" if message["read"] else ("已发送" if self.room > 1 else "")
        style = "small error" if message.get("failed") else "small dim"
        suffix = "    " + status if status else ""
        bubble.append(label(clock(message["time"], True) + suffix, style, xalign=1, wrap=True))
        if not mine and not message["read"]:
            self.visible_rows[message["id"]] = bubble
        if self.room < 0 and not mine:
            return box(portrait(message["sender"], message["name"], self.pictures, 32), bubble, gap=8)
        return bubble

    def scroll_to_end(self):
        notify_later(60, lambda: self.adjustment.set_value(self.adjustment.get_upper()))

    def read_visible(self):
        if not self.room or not self.timeline.get_mapped() or not self.app.window.is_active():
            return
        top = self.adjustment.get_value()
        bottom = top + self.adjustment.get_page_size()
        ids = []
        for mid, row in self.visible_rows.items():
            if mid in self.pending_reads or not row.get_mapped():
                continue
            ok, rect = row.compute_bounds(self.rows)
            if ok and rect.get_height() > 0 and rect.get_y() < bottom and rect.get_y() + rect.get_height() > top:
                ids.append(mid)
        uid = self.room
        for offset in range(0, len(ids), 32):
            batch = ids[offset:offset + 32]
            self.pending_reads.update(batch)
            def complete(reply, sent=batch):
                if self.room == uid and not reply["ok"]:
                    self.pending_reads.difference_update(sent)
            self.app.send("read", complete, room=uid, ids=batch)
