"""Collect the locked native crates' license texts after fetching the target dependencies."""

import argparse
import collections
from pathlib import Path
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parents[1]
ANDROID = ROOT / "Client_Android/app/src/main/assets/licenses/rust.txt"


def notices(package, target):
    tree = subprocess.check_output(
        ["cargo", "tree", "--locked", "-p", package, "--target", target, "-e", "normal",
         "--prefix", "none", "--format", "{p}"], cwd=ROOT, encoding="utf-8")
    import json
    meta = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target],
        cwd=ROOT, encoding="utf-8"))
    packages = {(p["name"], "v" + p["version"]): Path(p["manifest_path"]).parent
                for p in meta["packages"] if p["source"]}
    sections = collections.defaultdict(list)
    for name, version in sorted({tuple(line.split()[:2]) for line in tree.splitlines()}):
        if (name, version) not in packages:
            continue
        path = packages[name, version]
        manifest = tomllib.loads((path / "Cargo.toml").read_text(encoding="utf-8"))
        license_id = manifest["package"].get("license", "")
        files = sorted(p for p in path.iterdir() if p.is_file() and p.name.lower().startswith(
            ("licen", "copying", "copyright", "notice", "unlicense")))
        label = f"{name} {version}    {license_id}"
        # The bindings publish only their Cargo license identifier. Use the upstream workspace license.
        if not files and name in {"webview2-com", "webview2-com-sys", "webview2-com-macros"} and license_id == "MIT":
            files = [ROOT / "Client_Windows/webview2-rs-LICENSE.txt"]
        if not files:
            if "Apache-2.0" not in license_id:
                raise RuntimeError(f"Review license text for {name}")
            files = [ANDROID.with_name("apache.txt")]
        for file in files:
            text = file.read_text(encoding="utf-8-sig")
            sections["\n".join(line.rstrip() for line in text.strip().splitlines())].append(label)
    return "\n\n".join("\n".join(names) + "\n\n" + body for body, names in sections.items()) + "\n"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--windows", type=Path, help="Write desktop notices to this path instead")
    args = parser.parse_args()
    if args.windows:
        dest, component, triple = args.windows, "ripple-desktop", "x86_64-pc-windows-msvc"
    else:
        dest, component, triple = ANDROID, "ripple-android", "aarch64-linux-android"
    result = notices(component, triple)
    if args.windows:
        result += "\n" + (ANDROID.parent / "ffmpeg.txt").read_text(encoding="utf-8")
        for name in ("NOTICE.txt", "LICENSE"):
            result += "\n" + (ANDROID.parent.parent / "emoji" / name).read_text(encoding="utf-8")
    dest.write_text(result, encoding="utf-8", newline="\n")
