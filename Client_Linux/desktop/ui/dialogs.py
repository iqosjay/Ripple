"""Transient forms never run a nested GTK loop."""
from widgets import Gtk, box, button, clear, column, icon, label, portrait, scroll


def choose(parent, handler, title, *, save_name=None, photo=False):
    action = Gtk.FileChooserAction.SAVE if save_name else Gtk.FileChooserAction.OPEN
    dialog = Gtk.FileChooserNative.new(title, parent, action, "保存" if save_name else "选择", "取消")
    if save_name:
        dialog.set_current_name(save_name)
    else:
        formats = Gtk.FileFilter()
        formats.set_name("图片" if photo else "图片、音频和视频")
        for mime in ("image/jpeg", "image/png", "image/webp"):
            formats.add_mime_type(mime)
        if not photo:
            for mime in ("audio/*", "video/mp4"):
                formats.add_mime_type(mime)
        dialog.add_filter(formats)

    def response(view, result):
        file = view.get_file() if result == Gtk.ResponseType.ACCEPT else None
        view.destroy()
        if file and file.get_path():
            handler(file.get_path())
    dialog.connect("response", response)
    dialog.show()


class Form(Gtk.Window):
    def __init__(self, home, title):
        super().__init__(transient_for=home.app.window, title=title, modal=True,
                         default_width=386, resizable=False, destroy_with_parent=True)
        self.home = home
        self.add_css_class("ripple")
        self.content = column(gap=12, style="form")
        self.error = label("", "error", wrap=True, visible=False)
        self.actions = box(gap=8, halign=Gtk.Align.END)
        self.actions.append(button("取消", self.close))
        self.set_child(column(self.content, self.error, self.actions, style="sheet", gap=18))
        self.connect("close-request", self.closing)
        home.dialog = self

    def closing(self, *_):
        if self.home.dialog is self:
            self.home.dialog = None
        return False

    def field(self, title, value="", limit=128):
        entry = Gtk.Entry(text=value, max_length=limit, hexpand=True)
        self.content.append(column(label(title, "caption"), entry, gap=5))
        return entry

    def action(self, text, callback):
        submit = button(text, callback, "primary")
        self.actions.append(submit)
        self.set_default_widget(submit)
        return submit

    def message(self, text):
        self.error.set_label(text)
        self.error.set_visible(True)

    def send(self, op, callback=None, **fields):
        self.error.set_visible(False)
        self.get_child().set_sensitive(False)

        def done(reply):
            if self.home.dialog is not self:
                return
            self.get_child().set_sensitive(True)
            if not reply["ok"]:
                return self.message(reply["error"])
            if callback:
                callback(reply)
            else:
                self.close()
        self.home.app.send(op, done, **fields)


def edit_profile(home):
    me = home.me
    form = Form(home, "个人资料")
    path = [None]
    def selected(value):
        path[0] = value
        pick.set_label("已选择新头像")
    pick = button("更换头像", lambda: choose(form, selected, "选择头像", photo=True), "flat link")
    form.content.append(box(portrait(me["id"], me["name"], home.pictures, 54),
                            column(label(f"ID  {me['id']}", "dim"), pick), gap=12))
    name = form.field("昵称", me["name"], 32)
    gender = form.field("性别", me.get("gender", ""), 32)
    bio = form.field("个性签名", me.get("bio", ""), 140)
    form.action("保存", lambda: form.send("profile", name=name.get_text(), bio=bio.get_text(),
                                          gender=gender.get_text(), path=path[0]))
    form.present()


def add_contact(home):
    form = Form(home, "添加联系人")
    query = form.field("用户 ID 或完整邮箱")
    result = column(gap=8)
    form.content.append(result)

    def show(reply):
        clear(result)
        user = reply["user"]
        uid = user["id"]
        result.append(box(portrait(uid, user["name"], home.pictures),
                          column(label(user["name"], "bold"), label(f"ID  {uid}", "dim")), gap=10))
        if uid == home.me["id"]:
            result.append(label("这是你自己的账号。", "dim"))
        elif home.contacts.get(uid, {}).get("state") == "friend":
            result.append(button("发送消息", lambda: (form.close(), home.open(uid)), "secondary"))
        else:
            result.append(button("发送好友申请", lambda: form.send("request", id=uid), "secondary"))

    def submit():
        clear(result)
        form.send("search", show, query=query.get_text().strip())
    query.connect("activate", lambda *_: submit())
    query.connect("changed", lambda *_: clear(result))
    form.action("搜索", submit)
    form.present()


def group_form(home, create):
    title = "创建群聊" if create else "加入群聊"
    form = Form(home, title)
    name = form.field("群名称" if create else "群号", limit=64 if create else 10)
    if create:
        description = form.field("群介绍（可选）", limit=256)
    else:
        name.set_input_purpose(Gtk.InputPurpose.DIGITS)

    def completed(reply):
        form.close()
        if reply["room"]:
            home.open(reply["room"], name.get_text().strip())
        else:
            home.app.toast("入群申请已发送，请等待审批。")

    def submit():
        value = name.get_text().strip()
        if create:
            if not value:
                return form.message("请输入群名称。")
            form.send("create", completed, name=value, description=description.get_text().strip())
        elif value.isascii() and value.isdigit() and 0 < int(value) < 2 ** 31:
            form.send("join", completed, id=int(value))
        else:
            form.message("请输入有效的数字群号。")
    form.action(title, submit)
    form.present()


def detail(home):
    room = home.room
    item = home.rooms.get(room, {}) if room < 0 else home.contacts.get(room, {})
    form = Form(home, "群资料" if room < 0 else "个人资料")
    form.content.append(box(portrait(room, home.title.get_text(), home.pictures, 52),
                            column(label(home.title.get_text(), "bold"),
                                   label(("群号  " if room < 0 else "ID  ") + str(abs(room)), "dim",
                                         selectable=True), gap=4), gap=12))
    for text in (item.get("gender"), item.get("bio"), item.get("description")):
        if text:
            form.content.append(label(text, wrap=True, selectable=True))
    if item.get("owner"):
        pending = column(gap=6)
        form.content.append(scroll(pending, propagate_natural_height=True, max_content_height=220))
        def show(reply):
            clear(pending)
            pending.append(label("入群申请" if reply["applications"] else "暂无入群申请", "dim"))
            for row in reply["applications"]:
                def decide(accept, ident=row["id"]):
                    form.send("approve", lambda _: load(), room=room, id=ident, accept=accept)
                pending.append(box(label(row["user"]["name"], hexpand=True),
                                   icon("window-close", "拒绝", lambda f=decide: f(False)),
                                   icon("object-select", "同意", lambda f=decide: f(True))))
        def load():
            form.send("applications", show, room=room)
        load()
    clear(form.actions)
    form.action("完成", form.close)
    form.present()


def sign_out(home):
    form = Form(home, "退出登录")
    form.content.append(label("确定要退出这台电脑上的涟音账号吗？", wrap=True))
    def confirm():
        home.flush_draft()
        form.send("logout")
    form.action("退出登录", confirm)
    form.present()
