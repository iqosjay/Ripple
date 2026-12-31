"""Synthetic GTK chat actions. Run with xvfb-run -a python3 -B tests/feedback.py."""
import os
import sys
from pathlib import Path
from unittest.mock import patch

os.environ.update(GTK_A11Y="none", GDK_BACKEND="x11", GSK_RENDERER="cairo", GSETTINGS_BACKEND="memory")
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "ui"))

from home import Home
from widgets import GLib, Gtk


class TestApp:
    def __init__(self):
        self.ready = True
        self.sent = []
        self.window = Gtk.Window(default_width=960, default_height=660)

    def send(self, op, callback=None, **fields):
        if op == "typing":
            self.sent.append((fields["room"], fields["active"]))


def run():
    Gtk.init()
    app = TestApp()
    home = Home(app)
    app.window.set_child(home.widget)
    app.window.present()
    home.contacts[2] = dict(id=2, name="Peer", state="friend")
    home.contacts[3] = dict(id=3, name="Unknown", state="incoming")
    home.open(2)
    context = GLib.MainContext.default()
    while context.pending():
        context.iteration(False)
    assert home.typing_allowed()
    with patch("chat.monotonic") as clock:
        clock.return_value = 1
        home.set_text("Restored draft")
        assert not app.sent
        home.buffer.insert_at_cursor("!")
        clock.return_value = 2
        home.buffer.insert_at_cursor("!")
        assert app.sent == [(2, True)]
        clock.return_value = 4
        home.feedback_tick()
        assert app.sent[-2:] == [(2, True), (2, True)]
        default = home.subtitle.get_text()
        home.receive_action(dict(room=2, action=2, remaining_ms=5000))
        assert home.subtitle.get_text() == "正在录音."
        clock.return_value = 4.4
        home.feedback_tick()
        assert home.subtitle.get_text() == "正在录音.."
        home.receive_action(dict(room=2, action=3, remaining_ms=1500))
        assert home.subtitle.get_text() == "正在录制视频."
        home.receive_action(dict(room=1, action=4, remaining_ms=8000))
        clock.return_value = 6
        home.feedback_tick()
        assert app.sent[-1] == (2, False) and home.subtitle.get_text() == default
        home.buffer.insert_at_cursor("!")
        home.search.grab_focus()
        assert app.sent[-2:] == [(2, True), (2, False)]
        home.composer.grab_focus()
        home.buffer.insert_at_cursor("!")
        home.send_text()
        assert app.sent[-2:] == [(2, True), (2, False)]
        home.buffer.insert_at_cursor("!")
        home.open(1, "Ripple Bot")
        assert app.sent[-2:] == [(2, True), (2, False)]
        assert home.subtitle.get_text().startswith("Thinking")
        home.receive_action(dict(room=1, action=0, remaining_ms=0))
        assert home.subtitle.get_text() == home.default_subtitle
        app.sent.clear()
        for uid in (1, 3, -1):
            home.open(uid)
            home.buffer.insert_at_cursor("!")
        assert not app.sent
        home.open(2)
        home.receive_action(dict(room=2, action=1, remaining_ms=2000, received=1))
        assert home.subtitle.get_text() == default
        home.receive_action(dict(room=2, action=1, remaining_ms=2000))
        assert home.subtitle.get_text() == "正在输入."
        home.clear_feedback()
        assert home.subtitle.get_text() == default and not home.feedback_timer
    home.me = {"id": 9}
    outgoing = dict(id="pending", kind="audio", time=1000, sender=9, text="[音频]", read=False)
    home.history(dict(room=2, messages=[dict(outgoing, delivery="已受理")], older=False, more=False))
    bubble = home.rows.get_last_child()
    assert not isinstance(bubble.get_first_child(), Gtk.Button)
    assert bubble.get_last_child().get_text().endswith("已受理")
    home.history(dict(room=2, messages=[dict(outgoing, delivery="发送失败", failed=True)], older=False, more=False))
    assert home.rows.get_last_child().get_last_child().has_css_class("error")
    home.history(dict(room=2, messages=[], older=True, more=False))
    assert not home.messages
    home.dispose()
    app.window.destroy()
    print("GTK feedback checks passed.")


if __name__ == "__main__":
    run()
