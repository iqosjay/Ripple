"""Install an already-built desktop backend and GTK application for the current Linux user."""
import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent
ICON = "com.roy.ripple.desktop"


def publish(path, content, mode=0o644):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as out:
        staging = Path(out.name)
        try:
            out.write(content)
            out.flush()
            os.fsync(out.fileno())
            staging.chmod(mode)
            os.replace(staging, path)
        finally:
            staging.unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, nargs="?", default=ROOT / "ripple-desktop-linux",
                        help="Path to release/ripple-desktop-linux (default: bundled executable)")
    args = parser.parse_args()
    if sys.platform != "linux" or os.getuid() == 0:
        parser.error("Install from an unprivileged Linux account.")
    binary = args.binary.resolve(strict=True)
    if not os.access(binary, os.X_OK) or binary.name != "ripple-desktop-linux":
        parser.error("Expected an executable ripple-desktop-linux.")
    subprocess.run(["/usr/bin/python3", "-I", "-c",
                    "import gi; gi.require_version('Gtk','4.0'); from gi.repository import Gtk; "
                    "assert (Gtk.get_major_version(), Gtk.get_minor_version()) >= (4,8)"], check=True)
    data = Path.home() / ".local/share"
    dest = data / "ripple-desktop"
    launch = Path.home() / ".local/bin/ripple-desktop"
    bundled = ROOT / "ui/ripple.svg"
    svg = (bundled if bundled.exists() else ROOT.parents[1] / "Website/ripple/ripple.svg").read_bytes()
    publish(dest / binary.name, binary.read_bytes(), 0o755)
    for item in (ROOT / "ui").iterdir():
        if item.suffix in {".css", ".py"}:
            publish(dest / "ui" / item.name, item.read_bytes())
    publish(dest / "ui/ripple.svg", svg)
    publish(data / "icons/hicolor/scalable/apps" / (ICON + ".svg"), svg)
    publish(launch, b'#!/bin/sh\nexec /usr/bin/python3 -E -s -B "$HOME/.local/share/ripple-desktop/ui/main.py"\n',
            0o755)
    entry = f"""[Desktop Entry]
Type=Application
Name=Ripple
Name[zh_CN]=涟音 Ripple
Comment=Private and group messaging
Icon={ICON}
Exec="{launch}"
Terminal=false
Categories=Network;InstantMessaging;
StartupNotify=true
"""
    publish(data / "applications" / (ICON + ".desktop"), entry.encode("utf-8"))
    print(launch)


if __name__ == "__main__":
    main()
