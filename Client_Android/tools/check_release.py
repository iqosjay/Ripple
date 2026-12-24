"""Check the ARM64 Release APK against the JNI lookup contract after R8, without rebuilding."""

from argparse import ArgumentParser
from pathlib import Path
import re
import subprocess
import tempfile
from zipfile import ZIP_STORED, ZipFile


ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "app/build/outputs"
CORE = "com/roy/android/ripple/core/"
CONSTRUCTORS = {
    "DemoClient$Profile": "(I[BJ[B[BI)V",
    "DemoClient$Message": "(JJI[B[BIIJJ[B[BZ)V",
    "DemoClient$Update": "(JLcom/roy/android/ripple/core/DemoClient$Message;JI[J)V",
    "sqlite/SQLiteException": "(I)V",
}


def check(ok, reason):
    if not ok:
        raise SystemExit(reason)


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--dexdump", default="dexdump")
    parser.add_argument("--nm", default="llvm-nm")
    args = parser.parse_args()
    mapping = (OUTPUT / "mapping/release/mapping.txt").read_text("utf-8")
    check("# compiler: R8" in mapping, "No R8 mapping")
    changed = sum(
        name != renamed
        for name, renamed in re.findall(r"^(com\.roy\.android\.ripple\.\S+) -> ([^:]+):$", mapping, re.M)
    )
    check(changed, "No obfuscated application classes")
    natives, constructors = set(), set()
    with ZipFile(OUTPUT / "apk/release/app-release.apk") as apk, tempfile.TemporaryDirectory() as temp:
        check(apk.getinfo("assets/emoji/emoji.pack").compress_type == ZIP_STORED, "Compressed emoji pack")
        ca = (ROOT / "app/src/main/res/raw/demo_ca.crt").read_bytes()
        check(any(apk.read(item) == ca for item in apk.infolist() if item.file_size == len(ca)), "Missing public CA")
        library = apk.extract("lib/arm64-v8a/libripple.so", temp)
        symbols = subprocess.check_output([args.nm, "-D", "--defined-only", library]).decode()
        exports = set(re.findall(r"\bJava_com_roy_android_ripple_core_\w+", symbols))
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
    check(natives and natives == exports, f"Java / native mismatch: {natives ^ exports}")
    check(constructors == CONSTRUCTORS.keys(), f"Missing JNI constructors: {CONSTRUCTORS.keys() - constructors}")
    print(f"R8 renamed {changed} classes, verified {len(natives)} JNI exports and {len(constructors)} constructors.")


if __name__ == "__main__":
    main()
