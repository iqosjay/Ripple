"""Loopback TLS and assertion helpers for the MySQL integration suites."""

from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "Client_CLI/tests"))
from check_media import Sender, bindings


def local_openssl():
    openssl = shutil.which("openssl.exe")
    if not openssl:
        git = shutil.which("git.exe")
        if git:
            base = Path(git).parents[1]
            openssl = next((p for p in (base / "mingw64/bin/openssl.exe", base / "usr/bin/openssl.exe")
                            if p.is_file()), None)
    if not openssl:
        raise RuntimeError("Install OpenSSL 3 or Git for Windows")
    return openssl


def prepare_tls(directory):
    openssl = local_openssl()
    tls = directory / ".local/smoke-tls"
    tls.mkdir(parents=True)
    # The wire client trusts this disposable, self-signed loopback certificate directly.
    subprocess.run([openssl, "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1",
                    "-noenc", "-days", "1", "-subj", "/CN=Ripple MySQL test",
                    "-addext", "subjectAltName=IP:127.0.0.1", "-addext", "basicConstraints=critical,CA:false",
                    "-addext", "keyUsage=critical,digitalSignature", "-addext", "extendedKeyUsage=serverAuth",
                    "-keyout", "server.key", "-out", "ca.pem"], cwd=tls, check=True)
    return tls


def expect_error(client, method, expected_code, **fields):
    try:
        client.call(method, **fields)
    except AssertionError as error:
        # Sender.call reports a protocol rejection as (method, error code).
        if error.args != ((method, expected_code),):
            raise
        return
    raise AssertionError(f"{method} succeeded despite an expected rejection")


def single_pixel_jpeg():
    # The same complete grayscale JPEG as the server's avatar tests, with no private media.
    data = bytes.fromhex("ffd8 ffdb 0043 00") + bytes([1]) * 64
    data += bytes.fromhex("ffc0 000b 08 0001 0001 01 01 11 00")
    for table in (0, 16):
        data += bytes.fromhex("ffc4 0014") + bytes([table, 1]) + bytes(16)
    return data + bytes.fromhex("ffda 0008 01 01 00 00 3f 00 3f ffd9")
