"""Authentication keeps unsent passwords within the current window."""
import time

from widgets import Gtk, GLib, box, button, column, label, logo, scroll


class Auth:
    def __init__(self, app):
        self.app = app
        self.mode = "login"
        self.waiting = False
        self.deadlines = {}
        self.timer = 0
        self.title = label("", "headline", xalign=0.5)
        self.email = Gtk.Entry(placeholder_text="邮箱地址", input_purpose=Gtk.InputPurpose.EMAIL)
        self.password = Gtk.PasswordEntry(show_peek_icon=True, placeholder_text="密码")
        self.confirm = Gtk.PasswordEntry(show_peek_icon=True, placeholder_text="再次输入密码")
        self.code = Gtk.Entry(placeholder_text="6 位验证码", max_length=6,
                              input_purpose=Gtk.InputPurpose.DIGITS, hexpand=True)
        self.request = button("获取验证码", self.request_code, "secondary")
        self.verification = box(self.code, self.request, gap=10)
        self.hint = label("", "small dim", wrap=True)
        self.notice = label("", "error", wrap=True)
        self.submit = button("登录", self.authenticate, "primary")
        self.register = button("注册账号", lambda: self.switch("register"), "flat link")
        self.reset = button("重设密码", lambda: self.switch("reset"), "flat link")
        self.back = button("返回登录", lambda: self.switch("login"), "flat link")
        links = box(self.register, self.reset, self.back, gap=26, halign=Gtk.Align.CENTER)
        self.form = column(logo(64), self.title, self.email, self.verification, self.password,
                           self.confirm, self.hint, self.notice, self.submit, links, gap=12,
                           width_request=348, halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER,
                           style="auth")
        self.widget = scroll(self.form, vexpand=True, hexpand=True)
        self.email.connect("changed", self.email_changed)
        self.email.connect("activate", lambda _: (self.password if self.mode == "login" else self.code).grab_focus())
        self.code.connect("activate", lambda _: self.password.grab_focus())
        self.password.connect("activate", lambda _: self.authenticate() if self.mode == "login"
                              else self.confirm.grab_focus())
        self.confirm.connect("activate", lambda _: self.authenticate())
        self.switch("login")

    def email_changed(self, *_):
        self.code.set_text("")
        self.update_timer()

    def switch(self, mode, password=""):
        if self.waiting:
            return
        self.mode = mode
        login = mode == "login"
        self.title.set_label({"login": "登录涟音", "register": "注册账号", "reset": "重设密码"}[mode])
        self.submit.set_label({"login": "登录", "register": "注册", "reset": "重设密码"}[mode])
        self.register.set_visible(login)
        self.reset.set_visible(login)
        for item in (self.verification, self.confirm, self.hint, self.back):
            item.set_visible(not login)
        self.hint.set_label("密码为 15 至 128 个字符。重设后各端都需重新登录。" if mode == "reset"
                            else "密码为 15 至 128 个字符，不能包含控制字符。")
        self.password.set_property("placeholder-text", "新密码" if mode == "reset" else "密码")
        self.code.set_text("")
        self.password.set_text(password)
        self.confirm.set_text("")
        self.message("")
        self.update_timer()

    def message(self, text, error=True):
        self.notice.set_label(text)
        self.notice.set_visible(bool(text))
        self.notice.set_css_classes(["error" if error else "success"])

    def wait(self, busy):
        self.waiting = busy
        self.form.set_sensitive(not busy)

    def update_timer(self):
        if self.timer:
            GLib.source_remove(self.timer)
            self.timer = 0
        key = (self.mode, self.email.get_text().strip().lower())
        remaining = max(0, int(self.deadlines.get(key, 0) - time.monotonic() + 0.99))
        self.request.set_label(f"{remaining} 秒" if remaining else "获取验证码")
        self.request.set_sensitive(not remaining)
        if remaining:
            def tick():
                self.timer = 0
                self.update_timer()
            self.timer = GLib.timeout_add(1000, tick)

    def request_code(self):
        email = self.email.get_text().strip()
        if "@" not in email:
            return self.message("请输入有效的邮箱地址。")
        self.wait(True)
        self.message("正在申请验证码…", False)

        def done(reply):
            self.wait(False)
            if not reply["ok"]:
                return self.message(reply["error"])
            self.deadlines[(self.mode, email.lower())] = time.monotonic() + reply["retry"]
            self.update_timer()
            self.message("请查收邮件，填写验证码。", False)
            self.code.grab_focus()
        self.app.send("code", done, email=email, purpose=self.mode)

    def authenticate(self):
        if self.waiting:
            return
        email = self.email.get_text().strip()
        password = self.password.get_text()
        if "@" not in email or not password:
            return self.message("请输入邮箱地址和密码。")
        fields = dict(email=email, password=password)
        mode = self.mode
        if mode != "login":
            if not 15 <= len(password) <= 128 or not password.strip():
                return self.message("请输入 15 至 128 个字符的密码。")
            if password != self.confirm.get_text():
                return self.message("两次输入的密码不一致。")
            code = self.code.get_text().strip()
            if len(code) != 6 or not code.isascii() or not code.isdigit():
                return self.message("请填写 6 位数字验证码。")
            fields["code"] = code
        self.wait(True)
        self.message("正在连接…", False)

        def done(reply):
            self.wait(False)
            if not reply["ok"]:
                return self.message(reply["error"])
            self.switch("login", self.password.get_text() if mode == "register" else "")
            if mode != "login":
                self.message("注册成功，请登录。" if mode == "register" else "密码已重设，请重新登录。", False)
                self.submit.grab_focus()
        self.app.send(mode, done, **fields)
