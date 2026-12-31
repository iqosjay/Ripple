"""Verify the universal and four standalone Release APKs without rebuilding, optionally staging them for distribution."""

from argparse import ArgumentParser
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import tempfile
from zipfile import ZIP_STORED, ZipFile


ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "app/build/outputs"
RELEASE = OUTPUT / "apk/release"
SIGNER = "bbb3ccb79e71ad1754d78de7340df80a79fd095924c59f1ffcdd8ff68a8a31e0"
CORE = "com/roy/android/ripple/core/"
JAVA = ROOT / "lib_core/src/main/java"
JAVA_TYPES = {
    "void": "V", "byte": "B", "float": "F", "CallEvent": f"L{CORE}RippleClient$CallEvent;", "int": "I", "long": "J", "boolean": "Z", "double": "D",
    "CallIce": f"L{CORE}RippleClient$CallIce;",
    "String": "Ljava/lang/String;", "Profile": f"L{CORE}RippleClient$Profile;",
    **{name: f"L{CORE}{name};" for name in ("ContactReply", "DialogReply", "DirectReply", "DeliveryReply", "GroupReply")},
}
RUST_TYPES = {
    "": "V", "i32": "I", "jint": "I", "i64": "J", "jlong": "J", "jboolean": "Z", "jdouble": "D", "f32": "F",
    "JString": "Ljava/lang/String;", "jstring": "Ljava/lang/String;",
    "JByteArray": "[B", "jbyteArray": "[B", "jintArray": "[I", "JLongArray": "[J", "jlongArray": "[J", "JObject": "L;", "jobject": "L;",
}
# (ELF class, machine) per Android ABI.
ABI_HEADERS = {"armeabi-v7a": (1, 40), "arm64-v8a": (2, 183), "x86": (1, 3), "x86_64": (2, 62)}
DEX_METHOD = re.compile(r"name\s*:\s*'([^']+)'\s+type\s*:\s*'([^']+)'\s+access\s*:\s*[^(\n]+\(([^)]*)\)")
GROUP_CALLBACKS = {
    "addGroup": "(II[BJ[B[B[BIII)V",
    "application": "(JI[BZ)V",
    "addMember": "(Lcom/roy/android/ripple/core/RippleClient$Profile;)V",
    "settings": "(Z[I)V",
    "addMessage": "(Lcom/roy/android/ripple/core/RippleClient$Message;)V",
    "next": "([BZ)V",
}
CONSTRUCTORS = {
    "RippleClient$CallIce": "([Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V",
    "RippleClient$CallEvent": "([BIIIJI[B[BI)V",
    "RippleClient$Profile": "(I[BJ[B[BI[B[B)V",
    "RippleClient$Message": "(JJI[B[BIIJJ[B[BZZ[BIIIII)V",
    "sqlite/SQLiteException": "(I)V",
}


def check(ok, reason):
    if not ok:
        raise SystemExit(reason)


def java_type(name):
    if name.endswith("[]"):
        return "[" + java_type(name[:-2])
    check(name in JAVA_TYPES, f"Unsupported Java bridge type: {name}")
    return JAVA_TYPES[name]


def check_constructor_rules(rules):
    # R8 can keep an overload used by Java but optimize away null checks required by native callers.
    rules = re.sub(r"#[^\n]*", "", rules)
    kept = set()
    for name, members in re.findall(r"-keep\s+class\s+([\w.$]+)\s*\{([^}]*)\}", rules):
        path = name.replace(".", "/")
        if not path.startswith(CORE):
            continue
        for params in re.findall(r"public\s+<init>\s*\(([^)]*)\)\s*;", members):
            types = "".join(java_type(t.strip().removeprefix("java.lang.")) for t in params.split(",") if t.strip())
            kept.add((path[len(CORE):], f"({types})V"))
    missing = CONSTRUCTORS.items() - kept
    check(not missing, f"Missing exact JNI constructor keep rules in lib_core/consumer-rules.pro: {sorted(missing)}")


def add_native(natives, clazz, method, signature):
    # The Rust bridge only provides short, non-overloaded JNI entry points.
    check(re.fullmatch(r"[A-Za-z0-9/]+", clazz) and re.fullmatch(r"[A-Za-z0-9]+", method),
          f"JNI name needs explicit mangling: {clazz}.{method}")
    symbol = "Java_" + (CORE + clazz).replace("/", "_") + "_" + method
    check(symbol not in natives, f"Duplicate or overloaded native method: {symbol}")
    natives[symbol] = signature


def java_natives():
    """Read the source contract independently of R8, Rust and any previously built APK."""
    expected = {}
    for path in (JAVA / CORE).rglob("*.java"):
        source = re.sub(r"/\*.*?\*/|//[^\n]*", "", path.read_text("utf-8"), flags=re.S)
        count = len(re.findall(r"\bnative\b", source))
        if not count:
            continue
        clazz = path.relative_to(JAVA / CORE).with_suffix("").as_posix()
        package = path.parent.relative_to(JAVA).as_posix().replace("/", ".")
        check(re.search(r"\bpackage\s+" + re.escape(package) + r"\s*;", source), f"Unexpected package in {path}")
        matches = re.findall(r"\bstatic\s+native\s+([\w\[\]]+)\s+(\w+)\s*\(([^()]*)\)\s*;", source)
        check(len(matches) == count, f"Unsupported native declaration in {path}")
        for result, method, parameters in matches:
            args = ""
            for parameter in parameters.split(",") if parameters.strip() else ():
                match = re.fullmatch(r"\s*(?:final\s+)?([\w\[\]]+)\s+\w+\s*", parameter)
                check(match, f"Unsupported parameter in {clazz}.{method}: {parameter}")
                args += java_type(match[1])
            add_native(expected, clazz, method, f"({args}){java_type(result)}")
    check(expected, f"No Java native declarations in {JAVA / CORE}")
    return expected


def check_rust(declarations):
    # Short JNI symbols carry no parameter types. Check the Rust ABI before inspecting ELF exports.
    exports = {}
    constructors = set()
    new_object = re.compile(r'\.new_object\(\s*"' + re.escape(CORE) + r'([^"]+)"\s*,\s*"([^"]+)"')
    declaration = re.compile(
        r'#\[export_name\s*=\s*"(Java_\w+)"\]\s*pub\s+extern\s+"system"\s+fn\s+\w+'
        r'\s*\(([^()]*)\)\s*(?:->\s*(\w+))?\s*\{'
    )
    for path in (ROOT / "lib_core/rust/src").rglob("*.rs"):
        source = path.read_text("utf-8")
        if path.name != "jvm_test.rs":
            constructors.update(new_object.findall(source))
        for symbol, args, result in declaration.findall(source):
            check(symbol not in exports, f"Duplicate Rust JNI export: {symbol}")
            types = [arg.partition(":")[2].strip() for arg in args.rstrip().rstrip(",").split(",")]
            check(types[:2] == ["JNIEnv", "JClass"], f"Invalid static JNI parameters: {symbol}")
            for name in types[2:] + [result]:
                check(name in RUST_TYPES, f"Unsupported Rust JNI type {name} in {symbol}")
            parameters = "".join(RUST_TYPES[name] for name in types[2:])
            exports[symbol] = f"({parameters}){RUST_TYPES[result]}"
    # JNI represents application classes as jobject. The DEX check still requires exact class names.
    expected = {name: re.sub(f"L{CORE}[^;]+;", "L;", sig) for name, sig in declarations.items()}
    check(exports == expected, f"Java / Rust JNI mismatch: {expected.items() ^ exports.items()}")
    # Overloads may leave an obsolete constructor in the DEX even when R8 strips the one Rust invokes.
    check(constructors == CONSTRUCTORS.items(), f"Rust / Release JNI constructor mismatch: {constructors ^ CONSTRUCTORS.items()}")


def check_elf(stream, abi, name):
    label = f"{abi}/{name}"
    header = stream.read(64)
    check(len(header) == 64 and header[:4] == b"\x7fELF" and header[5] == 1, f"Invalid ELF: {label}")
    kind, machine = struct.unpack_from("<HH", header, 16)
    check(kind == 3 and (header[4], machine) == ABI_HEADERS[abi], f"Wrong ELF type or architecture: {label}")
    if header[4] == 2:
        # ELF64 PT_LOAD alignment is independent of the surrounding APK's zip alignment.
        offset = struct.unpack_from("<Q", header, 32)[0]
        size, count = struct.unpack_from("<HH", header, 54)
        check(size == 56 and count > 0, f"Invalid program headers: {label}")
        stream.seek(offset)
        loads = 0
        for _ in range(count):
            entry = stream.read(size)
            check(len(entry) == size, f"Truncated program header: {label}")
            segment, _, file_offset, address, _, _, _, alignment = struct.unpack("<IIQQQQQQ", entry)
            if segment == 1:
                loads += 1
                check(alignment >= 16384 and (address - file_offset) % 16384 == 0, f"Missing 16 KiB alignment: {label}")
        check(loads, f"Missing ELF load segments: {label}")


def release_outputs(metadata, subset):
    check(metadata["applicationId"] == "com.roy.android.ripple" and metadata["variantName"] == "release", "Wrong application or build type")
    outputs = {}
    versions = set()
    for item in metadata["elements"]:
        filters = item["filters"]
        check(not filters or (len(filters) == 1 and filters[0]["filterType"] == "ABI"), f"Unexpected filters: {filters}")
        abi = filters[0]["value"] if filters else None
        check(abi not in outputs, f"Duplicate APK for {abi or 'universal'}")
        filename = item["outputFile"]
        check(Path(filename).name == filename and filename.endswith(".apk"), f"Invalid APK filename: {filename}")
        outputs[abi] = RELEASE / filename
        versions.add((item["versionCode"], item["versionName"]))
    expected = {None} if subset else {None, *ABI_HEADERS}
    check(outputs.keys() == expected, f"Missing or unexpected APKs: {outputs.keys() ^ expected}")
    check(len(set(outputs.values())) == len(outputs), "Duplicate output filename")
    check(len(versions) == 1, "Different APK versions")
    return outputs, versions.pop()


def check_installable(apk, dexdump, version):
    directory = Path(shutil.which(dexdump) or dexdump).parent
    signer = directory / ("apksigner.bat" if os.name == "nt" else "apksigner")
    certs = subprocess.check_output([signer, "verify", "--print-certs", apk]).decode("utf-8", "replace")
    check(set(re.findall(r"certificate SHA-256 digest: ([0-9a-f]{64})", certs)) == {SIGNER}, f"Unexpected signing certificate: {apk}")
    subprocess.run([directory / "zipalign", "-c", "-P", "16", "4", apk], check=True)
    manifest = subprocess.check_output([directory / "aapt2", "dump", "badging", apk]).decode("utf-8", "replace").splitlines()[0]
    identity = f"package: name='com.roy.android.ripple' versionCode='{version[0]}' versionName='{version[1]}'"
    check(manifest.startswith(identity) and " split=" not in manifest, f"Expected standalone Ripple APK: {manifest}")


def payload(apk, abis):
    # Signature files are per-APK. Compare code, resources and native libraries with the universal build.
    with ZipFile(apk) as archive:
        return {
            name: hashlib.sha256(archive.read(name)).digest()
            for name in archive.namelist()
            if (name.startswith(("assets/", "res/")) or name == "resources.arsc" or name.endswith(".dex")
                or (name.startswith("lib/") and name.split("/")[1] in abis))
        }


def stage_installers(installers):
    destination = ROOT.parent / "Builds/Android"
    destination.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination) as temp:
        for filename, apk in installers.items():
            shutil.copyfile(apk, Path(temp) / filename)
        for filename in installers:
            (Path(temp) / filename).replace(destination / filename)
            print(f"Staged {filename}")


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--dexdump", default="dexdump")
    parser.add_argument("--nm", default="llvm-nm")
    parser.add_argument("--sources-only", action="store_true", help="Check only Java and Rust JNI declarations without an APK")
    parser.add_argument("--abi", choices=ABI_HEADERS, action="append", help="Only for an explicit single-ABI or subset build")
    parser.add_argument("--stage", action="store_true", help="Copy all five verified APKs to Builds/Android")
    args = parser.parse_args()
    if args.stage and (args.abi or args.sources_only):
        parser.error("--stage requires a complete release check")
    declarations = java_natives()
    check_rust(declarations)
    check_constructor_rules((ROOT / "lib_core/consumer-rules.pro").read_text("utf-8"))
    print(f"Verified {len(declarations)} Java / Rust JNI declarations")
    if args.sources_only:
        return
    outputs, version = release_outputs(json.loads((RELEASE / "output-metadata.json").read_text("utf-8")), args.abi)
    mapping = (OUTPUT / "mapping/release/mapping.txt").read_text("utf-8")
    check("# compiler: R8" in mapping, "No R8 mapping")
    changed = sum(
        name != renamed
        for name, renamed in re.findall(r"^(com\.roy\.android\.ripple\.\S+) -> ([^:]+):$", mapping, re.M)
    )
    check(changed, "No obfuscated application classes")
    installers = {}
    for abi, path in outputs.items():
        expected = {abi} if abi else set(args.abi or ABI_HEADERS)
        print(f"Checking {path.name} ({path.stat().st_size / 1048576:.2f} MiB)")
        check_installable(path, args.dexdump, version)
        check_apk(path, expected, args, declarations, changed)
        if abi:
            check(payload(path, expected) == payload(outputs[None], expected), f"{abi} content differs from universal APK")
        installers[f"Ripple-{abi}.apk" if abi else "Ripple.apk"] = path
    if args.stage:
        stage_installers(installers)


def check_apk(filename, expected, args, declarations, changed):
    natives, constructors, callbacks = {}, set(), set()
    webrtc_init = False
    direct_callbacks = set()
    direct_signatures = {"add": "(IJILcom/roy/android/ripple/core/RippleClient$Message;)V", "next": "([BZ)V", "accept": "()V"}
    delivery_callbacks = set()
    delivery_signatures = {"add": "(III[BLcom/roy/android/ripple/core/RippleClient$Message;)V", "remove": "(I[J)V"}
    dialog_callback = False
    contact_callback = False
    with ZipFile(filename) as apk, tempfile.TemporaryDirectory() as temp:
        check(apk.getinfo("assets/emoji/emoji.pack").compress_type == ZIP_STORED, "Compressed emoji pack")
        for certificate in ("email_ca.crt",):
            ca = (ROOT / "app/src/main/res/raw" / certificate).read_bytes()
            check(any(apk.read(item) == ca for item in apk.infolist() if item.file_size == len(ca)), f"Missing {certificate}")
        libraries = {}
        for path in apk.namelist():
            match = re.fullmatch(r"lib/([^/]+)/([^/]+\.so)", path)
            if match:
                abi, name = match.groups()
                check(apk.getinfo(path).compress_type == ZIP_STORED, f"Compressed native library: {path}")
                abis = libraries.setdefault(name, set())
                check(abi not in abis, f"Duplicate native library: {path}")
                abis.add(abi)
        # CameraX and WebRTC contribute their own JNI libraries. The Ripple native core is a single ELF.
        allowed = {"libripple.so", "libimage_processing_util_jni.so", "libsurface_util_jni.so", "libjingle_peerconnection_so.so"}
        check("libripple.so" in libraries, "Missing libripple.so")
        check("libjingle_peerconnection_so.so" in libraries, "Missing WebRTC runtime")
        check(libraries.keys() <= allowed, f"Unexpected native libraries: {libraries.keys() - allowed}")
        for name, abis in libraries.items():
            check(abis == expected, f"{name} ABI mismatch: {abis ^ expected}")
        for name in apk.namelist():
            if not re.fullmatch(r"classes\d*\.dex", name):
                continue
            dex = subprocess.check_output([args.dexdump, apk.extract(name, temp)]).decode("utf-8", "replace")
            # WebRTC loads this method by name from JNI_OnLoad, before the first peer can be created.
            bootstrap = dex.partition("Class descriptor  : 'Lorg/jni_zero/JniZero;'")[2]
            if bootstrap:
                webrtc_init = any(
                    method == "init" and signature == "()[Ljava/lang/Object;" and "STATIC" in flags
                    for method, signature, flags in DEX_METHOD.findall(bootstrap.partition("Class descriptor  : ")[0])
                )
            for block in dex.split("Class descriptor  : 'L" + CORE)[1:]:
                clazz = block.split(";", 1)[0]
                body = block.split("Class descriptor  : ", 1)[0]
                for method, signature, flags in DEX_METHOD.findall(body):
                    if "NATIVE" in flags:
                        check("STATIC" in flags, f"Expected static JNI method: {clazz}.{method}")
                        add_native(natives, clazz, method, signature)
                    if method == "<init>" and CONSTRUCTORS.get(clazz) == signature:
                        constructors.add(clazz)
                    if clazz == "DirectReply" and direct_signatures.get(method) == signature:
                        direct_callbacks.add(method)
                    if clazz == "DeliveryReply" and delivery_signatures.get(method) == signature:
                        delivery_callbacks.add(method)
                    if clazz == "DialogReply" and method == "addDialog" and signature == "(IJ[BIJZZ)V":
                        dialog_callback = True
                    if clazz == "GroupReply" and GROUP_CALLBACKS.get(method) == signature:
                        callbacks.add(method)
                    if clazz == "ContactReply" and method == "add" and signature == "(JLcom/roy/android/ripple/core/RippleClient$Profile;ZZLjava/lang/String;)V":
                        contact_callback = True
        check(webrtc_init, "Missing WebRTC JNI bootstrap after R8: static org.jni_zero.JniZero.init()[Ljava/lang/Object;")
        print("Verified WebRTC JniZero.init after R8")
        check(natives == declarations, f"Java source / R8 DEX mismatch: {declarations.items() ^ natives.items()}")
        for abi in sorted(expected):
            for name in libraries:
                with apk.open(f"lib/{abi}/{name}") as stream:
                    check_elf(stream, abi, name)
            library = apk.extract(f"lib/{abi}/libripple.so", temp)
            symbols = subprocess.check_output([args.nm, "-D", "--defined-only", library]).decode()
            exports = set(re.findall(r"^[0-9a-fA-F]+\s+[TW]\s+(Java_\S+)$", symbols, re.M))
            check(natives.keys() == exports, f"{abi} DEX / JNI mismatch: {natives.keys() ^ exports}")
            print(f"{abi}: {len(libraries)} ELF libraries, {len(exports)} JNI exports verified")
    check(constructors == CONSTRUCTORS.keys(), f"Missing JNI constructors: {CONSTRUCTORS.keys() - constructors}")
    check(direct_callbacks == direct_signatures.keys(), f"Missing private callbacks: {direct_signatures.keys() - direct_callbacks}")
    check(delivery_callbacks == delivery_signatures.keys(), f"Missing delivery callbacks: {delivery_signatures.keys() - delivery_callbacks}")
    check(dialog_callback, "Missing dialog callback")
    check(callbacks == GROUP_CALLBACKS.keys(), f"Missing JNI callbacks: {GROUP_CALLBACKS.keys() - callbacks}")
    check(contact_callback, "Missing contact callback")
    callback_count = len(callbacks) + len(direct_callbacks) + len(delivery_callbacks) + 2
    print(f"R8 renamed {changed} classes, verified {len(natives)} JNI exports, {len(constructors)} constructors and {callback_count} callbacks.")


if __name__ == "__main__":
    main()
