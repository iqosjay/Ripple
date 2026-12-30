"""Run under Xvfb without a server or credentials. The synthetic code never leaves this process."""
import os
import sys
from pathlib import Path

os.environ.update(GTK_A11Y="none", GDK_BACKEND="x11", GSK_RENDERER="cairo", GSETTINGS_BACKEND="memory")
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "ui"))

from home import Home
from widgets import GLib, Gtk


class FakeApp:
    def __init__(self):
        self.ready = True
        self.window = Gtk.Window(default_width=960, default_height=680)
        self.sent = []
        self.errors = []

    def toast(self, text):
        self.errors.append(text)

    def send(self, op, callback=None, **fields):
        self.sent.append((op, fields))
        if callback:
            callback({"ok": True})


def walk(widget):
    yield widget
    item = widget.get_first_child()
    while item:
        yield from walk(item)
        item = item.get_next_sibling()


def button(widget, text):
    return next(w for w in walk(widget) if isinstance(w, Gtk.Button) and w.get_label() == text)


def run():
    Gtk.init()
    app = FakeApp()
    home = Home(app)
    app.window.set_child(home.widget)
    app.window.present()
    home.contacts[11] = dict(id=11, name="Peer", state="incoming", application=315)
    home.rooms[-9] = dict(room=-9, name="Team", owner=True,
                          applications=[dict(id=315, user=dict(id=12, name="Guest"))])
    center = home.notices
    snapshot = dict(available=True, platform=5, tickets=[], devices=[
        dict(platform=5, login=10230), dict(platform=3, login=30102)])
    center.changed(snapshot)
    assert center.offer.get_reveal_child()
    center.dismiss_offer()
    center.changed(snapshot)
    assert not center.offer.get_reveal_child()
    ticket = dict(id="test", source=5, target=3, state=1, code="TEST TEST TEST",
                  active=False, created=30456, expires=204.5e12, count=0)
    center.changed(dict(snapshot, tickets=[ticket]))
    assert len(app.errors) == 1
    assert center.badge.get_label() == "4"
    center.open()
    context = GLib.MainContext.default()
    while context.pending():
        context.iteration(False)
    assert center.badge.get_label() == "•"
    button(center.rows, "查看详情").emit("clicked")
    check = next(w for w in walk(center.rows) if isinstance(w, Gtk.CheckButton))
    grant = button(center.rows, "允许同步")
    assert not grant.get_sensitive()
    check.set_active(True)
    assert grant.get_sensitive()
    grant.emit("clicked")
    assert app.sent[-1] == ("history_review", dict(ticket="test", approve=True, code=ticket["code"]))
    center.changed(dict(snapshot, tickets=[dict(ticket, state=2, active=True, count=3)]))
    assert not any(isinstance(w, Gtk.CheckButton) for w in walk(center.rows))
    center.changed(dict(snapshot, tickets=[dict(ticket, source=3, target=5)]))
    assert not any(isinstance(w, Gtk.CheckButton) for w in walk(center.rows))
    button(center.rows, "取消同步").emit("clicked")
    assert app.sent[-1] == ("history_review", dict(ticket="test", approve=False, code=""))
    center.changed(snapshot)
    button(center.rows, "请求同步").emit("clicked")
    assert app.sent[-1] == ("history_request", dict(source=3))
    center.change_tab(1)
    button(center.rows, "同意").emit("clicked")
    assert app.sent[-1] == ("decide", dict(id=315, accept=True))
    center.change_tab(2)
    button(center.rows, "拒绝").emit("clicked")
    assert app.sent[-1] == ("approve", dict(id=315, room=-9, accept=False))
    home.dispose()
    app.window.close()
    print("Security and notification center UI passed")


if __name__ == "__main__":
    run()
