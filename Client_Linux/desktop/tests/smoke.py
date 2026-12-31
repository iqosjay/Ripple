"""Run the real GTK application in the disposable loopback.py Xvfb environment."""
import os
import sys
import time
import traceback
from pathlib import Path

os.environ["GSK_RENDERER"] = "cairo"
os.environ["GTK_A11Y"] = "none"
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "ui"))

from main import Ripple
from widgets import GLib
from dialogs import add_contact, detail, edit_profile, group_form


def exercise(app):
    peer = int(os.environ["RIPPLE_TEST_PEER"])
    group = -int(os.environ["RIPPLE_TEST_GROUP"])
    yield lambda: app.stack.get_visible_child() == app.auth.widget
    form = app.auth
    form.register.emit("clicked")
    assert form.verification.get_visible() and form.mode == "register"
    form.back.emit("clicked")
    form.reset.emit("clicked")
    assert form.confirm.get_visible() and form.mode == "reset"
    form.back.emit("clicked")
    form.email.set_text(os.environ["RIPPLE_TEST_EMAIL"])
    form.password.set_text(os.environ["RIPPLE_TEST_PASSWORD"])
    form.submit.emit("clicked")
    yield lambda: app.home and peer in app.home.contacts and group in app.home.rooms
    home = app.home
    assert home.me["id"] == int(os.environ["RIPPLE_TEST_UID"])
    assert not form.password.get_text()
    for show in (add_contact, edit_profile, lambda h: group_form(h, True), lambda h: group_form(h, False)):
        show(home)
        yield lambda: home.dialog and home.dialog.get_mapped()
        home.dialog.close()
    home.tabs[1].emit("clicked")
    home.search.set_text(str(peer))
    yield lambda: home.list.get_first_child() and not home.list.get_first_child().get_next_sibling()
    home.list.get_first_child().emit("clicked")
    yield lambda: home.room == peer and home.chat.get_mapped()
    home.search.set_text("")
    home.set_text("涟音桌面\nHello, GTK!")
    home.send_button.emit("clicked")
    yield lambda: any(m["text"] == "涟音桌面\nHello, GTK!" and isinstance(m["id"], int)
                      for m in home.messages.values())
    assert not home.text()
    home.open(group)
    yield lambda: home.room == group and home.chat.get_mapped()
    # The full fixture already synced a draft here, the standalone GUI fixture did not.
    assert home.text() in ("", "Desktop draft")
    home.set_text("")
    home.pick_emoji(None, "🌊")
    home.buffer.insert_at_cursor(" GTK group")
    home.send_button.emit("clicked")
    yield lambda: any(m["text"] == "🌊 GTK group" for m in home.messages.values())
    detail(home)
    yield lambda: home.dialog and home.dialog.get_mapped()
    home.dialog.close()
    home.tabs[0].emit("clicked")
    app.window.set_default_size(540, 630)
    yield lambda: home.compact and home.back.get_mapped()
    home.back.emit("clicked")
    yield lambda: home.sidebar.get_mapped() and not home.content.get_visible()
    app.send("logout")
    yield lambda: not app.home and app.stack.get_visible_child() == form.widget
    assert not form.password.get_text()


def main():
    assert os.environ["RIPPLE_TEST_EMAIL"].endswith("@example.test")
    assert int(os.environ["RIPPLE_TEST_PORT"]) > 0
    app = Ripple(Path(os.environ["RIPPLE_TEST_LINUX_DESKTOP"]))
    stages = exercise(app)
    condition = lambda: app.window is not None
    deadline = time.monotonic() + 15
    result = 1

    def failure(kind, error, tb):
        nonlocal result
        traceback.print_exception(kind, error, tb)
        result = 1
        app.window.close()
    sys.excepthook = failure

    def run():
        nonlocal condition, result, deadline
        if time.monotonic() > deadline:
            traceback.print_stack(stages.gi_frame)
            raise TimeoutError("UI did not reach its expected state")
        if not condition():
            return GLib.SOURCE_CONTINUE
        try:
            condition = next(stages)
            deadline = time.monotonic() + 15
        except StopIteration:
            result = 0
            app.window.close()
            return GLib.SOURCE_REMOVE
        return GLib.SOURCE_CONTINUE
    GLib.timeout_add(150, run)
    return app.run([]) or result


if __name__ == "__main__":
    sys.exit(main())
