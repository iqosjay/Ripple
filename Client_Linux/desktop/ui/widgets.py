"""Small native GTK controls shared by the desktop screens."""
from datetime import datetime
from pathlib import Path
import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
from gi.repository import Gdk, Gio, GLib, Gtk, Pango

ROOT = Path(__file__).resolve().parent
LOGO = ROOT / "ripple.svg"
if not LOGO.exists():
    LOGO = ROOT.parents[2] / "Website/ripple/ripple.svg"


def box(*children, gap=0, vertical=False, style="", **opts):
    widget = Gtk.Box(orientation=Gtk.Orientation.VERTICAL if vertical else Gtk.Orientation.HORIZONTAL,
                     spacing=gap, **opts)
    for cls in style.split():
        widget.add_css_class(cls)
    for child in children:
        widget.append(child)
    return widget


def column(*children, **opts):
    return box(*children, vertical=True, **opts)


def label(text="", style="", wrap=False, **opts):
    opts.setdefault("xalign", 0)
    out = Gtk.Label(label=text, **opts)
    if wrap:
        out.set_wrap(True)
        out.set_wrap_mode(Pango.WrapMode.WORD_CHAR)
    else:
        out.set_ellipsize(Pango.EllipsizeMode.END)
    for cls in style.split():
        out.add_css_class(cls)
    return out


def button(text, handler, style="flat", icon="", **opts):
    widget = Gtk.Button(**opts)
    if icon:
        widget.set_icon_name(icon)
        widget.set_tooltip_text(text)
        widget.update_property([Gtk.AccessibleProperty.LABEL], [text])
    else:
        widget.set_label(text)
    for cls in style.split():
        widget.add_css_class(cls)
    if handler:
        widget.connect("clicked", lambda _: handler())
    return widget


def icon(name, tip, handler, **opts):
    opts.setdefault("valign", Gtk.Align.CENTER)
    return button(tip, handler, "flat circular", name + "-symbolic", **opts)


def clear(widget):
    while child := widget.get_first_child():
        widget.remove(child)


def scroll(child, **opts):
    return Gtk.ScrolledWindow(child=child, hscrollbar_policy=Gtk.PolicyType.NEVER, **opts)


def clock(ms, full=False):
    if not ms:
        return ""
    when = datetime.fromtimestamp(ms / 1000)
    today = datetime.now().date()
    return when.strftime("%H:%M" if full or when.date() == today else "%m/%d")


def logo(size):
    return Gtk.Image(file=str(LOGO), pixel_size=size, halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER)


def portrait(uid, name, pictures, size=40):
    holder = box(style=f"portrait tone{abs(uid) % 5}", width_request=size, height_request=size,
                 hexpand=False, valign=Gtk.Align.CENTER, halign=Gtk.Align.CENTER)
    holder.set_overflow(Gtk.Overflow.HIDDEN)
    if uid == 1:
        holder.append(logo(size))
    elif uid in pictures:
        image = Gtk.Picture(paintable=pictures[uid], can_shrink=True,
                            content_fit=Gtk.ContentFit.COVER)
        image.set_size_request(size, size)
        holder.append(image)
    else:
        initial = (name.strip()[:1] or "·").upper()
        holder.append(label(initial, "initial", hexpand=True, xalign=0.5))
    return holder


def notify_later(ms, callback):
    def run():
        callback()
        return GLib.SOURCE_REMOVE
    return GLib.timeout_add(ms, run)
