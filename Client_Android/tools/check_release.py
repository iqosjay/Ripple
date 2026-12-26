"""Check all four ABIs in the universal Release APK against the JNI lookup contract after R8, without rebuilding."""

from argparse import ArgumentParser
from pathlib import Path
import re
import struct
import subprocess
import tempfile
from zipfile import ZIP_STORED, ZipFile


ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "app/build/outputs"
CORE = "com/roy/android/ripple/core/"
# (ELF class, machine) per Android ABI.
ABI_HEADERS = {"armeabi-v7a": (1, 40), "arm64-v8a": (2, 183), "x86": (1, 3), "x86_64": (2, 62)}
GROUP_CALLBACKS = {
    "addGroup": "(II[BJ[B[B[B)V",
    "addMember": "(I[B)V",
    "settings": "(Z[I)V",
    "addMessage": "(JJI[B[B)V",
    "next": "([BZ)V",
}
CONSTRUCTORS = {
    "RippleClient$Profile": "(I[BJ[B[BI)V",
    "RippleClient$Message": "(JJI[B[BIIJJ[B[BZZ[B)V",
    "sqlite/SQLiteException": "(I)V",
}


def check(ok, reason):
    if not ok:
        raise SystemExit(reason)


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--dexdump", default="dexdump")
    parser.add_argument("--nm", default="llvm-nm")
    parser.add_argument("--abi", choices=ABI_HEADERS, action="append", help="Only for an explicit single-ABI or subset build")
    args = parser.parse_args()
    expected = set(args.abi or ABI_HEADERS)
    mapping = (OUTPUT / "mapping/release/mapping.txt").read_text("utf-8")
    check("# compiler: R8" in mapping, "No R8 mapping")
    changed = sum(
        name != renamed
        for name, renamed in re.findall(r"^(com\.roy\.android\.ripple\.\S+) -> ([^:]+):$", mapping, re.M)
    )
    check(changed, "No obfuscated application classes")
    natives, constructors, callbacks = set(), set(), set()
    direct_callbacks = set()
    direct_signatures = {"add": "(IJILcom/roy/android/ripple/core/RippleClient$Message;)V", "next": "([BZ)V"}
    dialog_callback = False
    contact_callback = False
    with ZipFile(OUTPUT / "apk/release/app-release.apk") as apk, tempfile.TemporaryDirectory() as temp:
        check(apk.getinfo("assets/emoji/emoji.pack").compress_type == ZIP_STORED, "Compressed emoji pack")
        for certificate in ("email_ca.crt",):
            ca = (ROOT / "app/src/main/res/raw" / certificate).read_bytes()
            check(any(apk.read(item) == ca for item in apk.infolist() if item.file_size == len(ca)), f"Missing {certificate}")
        libraries = {}
        for path in apk.namelist():
            match = re.fullmatch(r"lib/([^/]+)/([^/]+\.so)", path)
            if match:
                abi, name = match.groups()
                libraries.setdefault(name, set()).add(abi)
        # CameraX contributes its own JNI libraries. The Ripple native core is a single ELF.
        allowed = {"libripple.so", "libimage_processing_util_jni.so", "libsurface_util_jni.so"}
        check("libripple.so" in libraries, "Missing libripple.so")
        check(libraries.keys() <= allowed, f"Unexpected native libraries: {libraries.keys() - allowed}")
        for name, abis in libraries.items():
            check(abis == expected, f"{name} ABI mismatch: {abis ^ expected}")
        for name in apk.namelist():
            if not re.fullmatch(r"classes\d*\.dex", name):
                continue
            dex = subprocess.check_output([args.dexdump, apk.extract(name, temp)]).decode("utf-8", "replace")
            for block in dex.split("Class descriptor  : 'L" + CORE)[1:]:
                clazz = block.split(";", 1)[0]
                body = block.split("Class descriptor  : ", 1)[0]
                for method, signature, flags in re.findall(
                    r"name\s*:\s*'([^']+)'\s+type\s*:\s*'([^']+)'\s+access\s*:\s*[^(\n]+\(([^)]*)\)", body
                ):
                    if "NATIVE" in flags:
                        natives.add("Java_" + (CORE + clazz).replace("/", "_") + "_" + method)
                    if method == "<init>" and CONSTRUCTORS.get(clazz) == signature:
                        constructors.add(clazz)
                    if clazz == "DirectReply" and direct_signatures.get(method) == signature:
                        direct_callbacks.add(method)
                    if clazz == "DialogReply" and method == "addDialog" and signature == "(IJ[BIJZZ)V":
                        dialog_callback = True
                    if clazz == "GroupReply" and GROUP_CALLBACKS.get(method) == signature:
                        callbacks.add(method)
                    if clazz == "ContactReply" and method == "add" and signature == "(JLcom/roy/android/ripple/core/RippleClient$Profile;ZZ)V":
                        contact_callback = True
        for abi in sorted(expected):
            for name in libraries:
                with apk.open(f"lib/{abi}/{name}") as stream:
                    header = stream.read(20)
                check(len(header) == 20 and header[:4] == b"\x7fELF" and header[5] == 1, f"Invalid ELF: {abi}/{name}")
                actual = (header[4], struct.unpack_from("<H", header, 18)[0])
                check(actual == ABI_HEADERS[abi], f"Wrong architecture for {abi}/{name}: {actual}")
            library = apk.extract(f"lib/{abi}/libripple.so", temp)
            symbols = subprocess.check_output([args.nm, "-D", "--defined-only", library]).decode()
            exports = set(re.findall(r"\bJava_com_roy_android_ripple_core_\w+", symbols))
            check(natives and natives == exports, f"{abi} Java / native mismatch: {natives ^ exports}")
            print(f"{abi}: {len(libraries)} ELF libraries, {len(exports)} JNI exports verified")
    check(constructors == CONSTRUCTORS.keys(), f"Missing JNI constructors: {CONSTRUCTORS.keys() - constructors}")
    check(direct_callbacks == direct_signatures.keys(), f"Missing private callbacks: {direct_signatures.keys() - direct_callbacks}")
    check(dialog_callback, "Missing dialog callback")
    check(callbacks == GROUP_CALLBACKS.keys(), f"Missing JNI callbacks: {GROUP_CALLBACKS.keys() - callbacks}")
    check(contact_callback, "Missing contact callback")
    print(f"R8 renamed {changed} classes, verified {len(natives)} JNI exports, {len(constructors)} constructors and {len(callbacks) + len(direct_callbacks) + 2} callbacks.")


if __name__ == "__main__":
    main()
