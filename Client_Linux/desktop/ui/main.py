"""Ripple for Linux. GTK owns the window, the Rust child owns the session."""
import sys

from auth import Auth
from bridge import Bridge
from home import Home
from widgets import Gdk, Gio, GLib, Gtk, ROOT, column, label, logo, notify_later


class Ripple(Gtk.Application):
    def __init__(self, binary=None):
        super().__init__(application_id="com.roy.ripple.desktop", flags=Gio.ApplicationFlags.DEFAULT_FLAGS)
        self.binary = binary or ROOT.parent / "ripple-desktop-linux"
        self.window = self.bridge = self.home = None
        self.toast_timer = 0
        self.ready = False
        self.connect("activate", self.start)

    def start(self, _):
        if self.window:
            self.window.present()
            return
        GLib.set_application_name("涟音 Ripple")
        theme = Gtk.CssProvider()
        theme.load_from_path(str(ROOT / "style.css"))
        Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), theme, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
        self.window = Gtk.ApplicationWindow(application=self, title="涟音 Ripple",
                                            default_width=1040, default_height=704)
        self.window.add_css_class("ripple")
        self.window.set_size_request(420, 500)
        self.window.set_icon_name("com.roy.ripple.desktop")
        self.window.connect("close-request", self.closing)
        self.window.connect("notify::is-active", self.focus)
        self.window.connect("notify::default-width", self.check_width)
        keys = Gtk.EventControllerKey()
        keys.connect("key-pressed", self.keypress)
        self.window.add_controller(keys)
        self.stack = Gtk.Stack(transition_type=Gtk.StackTransitionType.CROSSFADE,
                               transition_duration=150, hhomogeneous=False, vhomogeneous=False)
        self.wait = label("正在恢复登录…", "dim")
        self.splash = column(logo(68), self.wait, gap=18, halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER)
        self.stack.add_child(self.splash)
        self.auth = Auth(self)
        self.stack.add_child(self.auth.widget)
        outer = Gtk.Overlay(child=self.stack)
        self.notice = label("", "toast", halign=Gtk.Align.CENTER, valign=Gtk.Align.END,
                            visible=False, wrap=True, max_width_chars=40)
        outer.add_overlay(self.notice)
        self.window.set_child(outer)
        self.window.present()
        try:
            self.bridge = Bridge(self.binary, self.receive)
        except OSError:
            self.wait.set_label("无法启动连接进程，请重新安装涟音。")

    def check_width(self, widget, _property):
        if self.home:
            GLib.idle_add(self.home.layout)

    def focus(self, window, _spec):
        if self.home and window.is_active():
            self.home.read_visible()
        elif self.home:
            self.home.stop_typing()

    def keypress(self, controller, key, code, state):
        if not self.home:
            return False
        if key == Gdk.KEY_Escape and self.home.room:
            self.home.open(0)
        elif key == Gdk.KEY_f and state & Gdk.ModifierType.CONTROL_MASK:
            if self.home.compact:
                self.home.open(0)
            self.home.search.grab_focus()
        else:
            return False
        return True

    def send(self, op, callback=None, **fields):
        self.bridge.send(op, callback, **fields)

    def toast(self, text):
        if self.toast_timer:
            GLib.source_remove(self.toast_timer)
        self.notice.set_label(text)
        self.notice.set_visible(True)
        def hide():
            self.toast_timer = 0
            self.notice.set_visible(False)
        self.toast_timer = notify_later(3200, hide)

    def feedback(self, success):
        def done(reply):
            self.toast(success if reply["ok"] else reply["error"])
        return done

    def receive(self, data):
        kind = data["event"]
        if kind == "auth":
            state = data["state"]
            self.ready = state == "ready"
            if state == "login":
                if self.home:
                    self.home.dispose()
                    self.stack.remove(self.home.widget)
                    self.home = None
                self.auth.wait(False)
                self.auth.switch("login")
                self.auth.message(data.get("error", ""))
                self.stack.set_visible_child(self.auth.widget)
                self.auth.email.grab_focus()
            elif self.home:
                if not self.ready:
                    self.home.clear_feedback()
                    self.home.notices.changed({})
                self.home.status.set_label("已连接" if self.ready else "连接中断，正在重试…")
            elif state in ("ready", "resuming"):
                self.wait.set_label("正在同步会话…" if self.ready else "正在恢复登录…")
                self.stack.set_visible_child(self.splash)
            elif state == "offline":
                self.wait.set_label(data.get("error") or "连接中断，正在重试…")
                self.auth.message(self.wait.get_text())
        elif kind == "home" and self.ready:
            if not self.home:
                self.home = Home(self)
                self.stack.add_child(self.home.widget)
                self.stack.set_visible_child(self.home.widget)
                self.home.layout()
            self.home.refresh(data)
        elif kind == "security" and self.ready and self.home:
            self.home.notices.changed(data)
        elif kind == "chat_action" and self.ready and self.home:
            self.home.receive_action(data)
        elif kind == "history" and self.home:
            self.home.history(data)
        elif kind == "avatar" and self.home:
            self.home.avatar(data)
        elif kind == "closed" and self.home and self.home.room == data["room"]:
            self.home.open(0)
        elif data.get("error"):
            self.toast(data["error"])

    def closing(self, *_):
        if self.home:
            self.home.stop_typing()
            self.home.clear_feedback()
            self.home.flush_draft()
        if self.bridge:
            self.bridge.close()
        return False


if __name__ == "__main__":
    sys.exit(Ripple().run(sys.argv))
