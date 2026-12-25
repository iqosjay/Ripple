"""Package an already built Windows email client using an explicit file list."""

import hashlib
from pathlib import Path
import zipfile


ROOT = Path(__file__).resolve().parents[1]
FILES = {
    "Ripple.exe": ROOT / "target/release/ripple-email.exe",
    "README.txt": ROOT / "Client_Windows/Release.txt",
    "LICENSE": ROOT / "LICENSE",
}


def main():
    executable = FILES["Ripple.exe"].read_bytes()
    if executable[:2] != b"MZ" or len(executable) < 64:
        raise SystemExit("Build the Windows x64 email binary first")
    pe = int.from_bytes(executable[60:64], "little")
    if executable[pe:pe + 6] != b"PE\0\0\x64\x86":
        raise SystemExit("Expected a Windows x64 executable")
    output = ROOT / "dist/Ripple-Email-Windows-x64.zip"
    output.parent.mkdir(exist_ok=True)
    temporary = output.with_suffix(".zip.tmp")
    try:
        with zipfile.ZipFile(temporary, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
            for name, path in FILES.items():
                archive.write(path, name)
        with zipfile.ZipFile(temporary) as archive:
            assert archive.namelist() == list(FILES)
            for name, path in FILES.items():
                assert archive.read(name) == path.read_bytes()
        temporary.replace(output)
    finally:
        temporary.unlink(missing_ok=True)
    digest = hashlib.sha256(output.read_bytes()).hexdigest()
    output.with_suffix(".sha256").write_text(f"{digest}  {output.name}\n", encoding="ascii")
    print(f"{output.name}  {output.stat().st_size} bytes  SHA-256 {digest}")


if __name__ == "__main__":
    main()
