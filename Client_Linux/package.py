"""Package prebuilt Linux CLI or desktop releases without invoking Cargo."""

import argparse
import gzip
import hashlib
import io
import os
from pathlib import Path
import struct
import tarfile
import tempfile


ROOT = Path(__file__).resolve().parents[1]
TARGET = "x86_64-unknown-linux-musl"
OUTPUT = ROOT / "dist/Ripple-CLI-Linux-x86_64.tar.gz"
DESKTOP_OUTPUT = ROOT / "dist/Ripple-Desktop-Linux-x86_64.tar.gz"
DESKTOP = ROOT / "Client_Linux/desktop"

ELF_HEADER = struct.Struct("<16sHHIQQQIHHHHHH")
PROGRAM_HEADER = struct.Struct("<IIQQQQQQ")
DYNAMIC_ENTRY = struct.Struct("<qQ")
ET_EXEC, ET_DYN = 2, 3
EM_X86_64 = 62
PT_LOAD, PT_DYNAMIC, PT_INTERP = 1, 2, 3
PF_X = 1
DT_NULL, DT_NEEDED = 0, 1


def check_executable(path: Path, data: bytes) -> None:
    if len(data) < ELF_HEADER.size:
        raise ValueError(f"{path}: missing ELF header")
    header = ELF_HEADER.unpack_from(data)
    ident, kind, machine, version, entry, start, _, _, size, stride, count, *_ = header
    if (
        ident[:7] != b"\x7fELF\x02\x01\x01"
        or ident[7] not in (0, 3)
        or kind not in (ET_EXEC, ET_DYN)
        or machine != EM_X86_64
        or version != 1
    ):
        raise ValueError(f"{path}: expected a Linux x86_64 ELF executable")
    end = start + stride * count
    if size != ELF_HEADER.size or stride != PROGRAM_HEADER.size or start < size or end > len(data):
        raise ValueError(f"{path}: invalid ELF program headers")

    executable = False
    for offset in range(start, end, stride):
        segment, flags, pos, address, _, length, _, _ = PROGRAM_HEADER.unpack_from(data, offset)
        if pos + length > len(data):
            raise ValueError(f"{path}: truncated ELF segment")
        if segment == PT_LOAD and flags & PF_X and address <= entry < address + length:
            executable = True
        if segment == PT_INTERP:
            raise ValueError(f"{path}: requires a dynamic loader")
        if segment == PT_DYNAMIC:
            # Static PIEs can have relocation tables, but must not require shared libraries.
            if length % DYNAMIC_ENTRY.size:
                raise ValueError(f"{path}: invalid ELF dynamic table")
            for tag, _ in DYNAMIC_ENTRY.iter_unpack(memoryview(data)[pos:pos + length]):
                if tag == DT_NULL:
                    break
                if tag == DT_NEEDED:
                    raise ValueError(f"{path}: requires a shared library")
            else:
                raise ValueError(f"{path}: unterminated ELF dynamic table")
    if not entry or not executable:
        raise ValueError(f"{path}: missing executable entry point")


def entries(binaries: Path, desktop: bool):
    yield "LICENSE", ROOT / "LICENSE", 0o644
    if not desktop:
        yield "Release.txt", ROOT / "Client_Linux/Release.txt", 0o644
        yield "ripple-cli", binaries / "ripple-cli", 0o755
        yield "ripple-email", binaries / "ripple-email", 0o755
        return
    yield "Release.txt", DESKTOP / "Release.txt", 0o644
    yield "install.py", DESKTOP / "install.py", 0o644
    yield "ripple-desktop", DESKTOP / "ripple-desktop", 0o755
    yield "ripple-desktop-linux", binaries / "ripple-desktop-linux", 0o755
    yield "ui/ripple.svg", ROOT / "Website/ripple/ripple.svg", 0o644
    for name in ("auth.py", "bridge.py", "chat.py", "dialogs.py", "home.py", "main.py", "security.py", "style.css", "widgets.py"):
        yield f"ui/{name}", DESKTOP / "ui" / name, 0o644


def write_archive(stream, binaries: Path, desktop: bool = False) -> None:
    folder = "Ripple-Desktop" if desktop else "Ripple-CLI"
    # Keep host paths, ownership and timestamps out of both archive headers.
    with gzip.GzipFile(filename="", mode="wb", fileobj=stream, mtime=0, compresslevel=9) as compressed:
        with tarfile.open(fileobj=compressed, mode="w", format=tarfile.USTAR_FORMAT) as archive:
            for name, path, mode in entries(binaries, desktop):
                if path.is_symlink() or not path.is_file():
                    raise ValueError(f"{path}: expected a regular file")
                data = path.read_bytes()
                if name == "ripple-desktop":
                    data = data.replace(b"\r\n", b"\n")
                    if not data.startswith(b"#!/bin/sh\n"):
                        raise ValueError("Missing desktop shell launcher")
                elif mode & 0o111:
                    check_executable(path, data)
                member = tarfile.TarInfo(f"{folder}/{name}")
                member.mode = mode
                member.size = len(data)
                archive.addfile(member, io.BytesIO(data))


def main() -> None:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.ArgumentDefaultsHelpFormatter
    )
    target = Path(os.environ.get("CARGO_TARGET_DIR") or ROOT / "target")
    parser.add_argument(
        "--binaries", type=Path, default=target / TARGET / "release", help="Release binary directory"
    )
    parser.add_argument("--desktop", action="store_true", help="Package the GTK desktop application")
    parser.add_argument("--output", type=Path, help="Output .tar.gz file")
    args = parser.parse_args()
    output = args.output or (DESKTOP_OUTPUT if args.desktop else OUTPUT)
    if not output.name.endswith(".tar.gz"):
        parser.error("--output must end in .tar.gz")
    try:
        output.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=output.parent) as staging:
            temporary = Path(staging) / output.name
            with temporary.open("wb") as stream:
                write_archive(stream, args.binaries, args.desktop)
            digest = hashlib.sha256(temporary.read_bytes()).hexdigest()
            temporary.replace(output)
        print(f"{output}  {output.stat().st_size} bytes  SHA-256 {digest}")
    except (OSError, ValueError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
