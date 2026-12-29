"""Independent, local-only RL codec for cross-language integration checks."""

from io import BytesIO
import json
from pathlib import Path
import re
import struct
import subprocess
from types import SimpleNamespace

SOURCE = Path(__file__).resolve().parents[1] / "ripple/v1"
NUMBERS = {"i32": "<i", "i64": "<q", "u32": "<I", "u64": "<Q", "bool": "<B"}
VARINT_BITS = {"varuint": 32, "varulong": 64}


def varint(value, bits):
    if not 0 <= value < 1 << bits:
        raise ValueError("Out-of-range unsigned integer")
    result = bytearray()
    while value >= 128:
        result.append((value & 127) | 128)
        value >>= 7
    result.append(value)
    return bytes(result)


def read_varint(take, bits):
    value = 0
    for shift in range(0, bits, 7):
        byte = take(1)[0]
        value |= (byte & 127) << shift
        if byte < 128:
            if value >= 1 << bits or (shift and byte == 0):
                raise ValueError("Invalid unsigned integer")
            return value
    raise ValueError("Oversized unsigned integer")


def flag_mask(members):
    return sum(1 << m["tag"] for m in members if m["optional"] or m["encoding"] == "flag")


def bindings(binaries):
    executable = binaries / "rlc.exe"
    if not executable.exists():
        executable = binaries / "rlc"
    if not executable.exists():
        raise RuntimeError("Build rl-compiler alongside the test binaries first")
    data = subprocess.check_output([executable.resolve(), "compile", SOURCE, "--target", "json"])
    return Schema(json.loads(data))


class Record(SimpleNamespace):
    def has(self, name):
        return getattr(self, name, None) is not None


class Schema:
    def __init__(self, schema):
        assert schema["format"] == "RL"
        self.layer = schema["layer"]
        self.constructors = schema["constructors"]
        self.types = schema["types"]
        self.enums = {}
        for name, definition in self.types.items():
            if definition["kind"] == "enum":
                prefix = re.sub(r"(?<!^)([A-Z])", r"_\1", name).upper() + "_"
                self.enums[name] = {prefix + m["name"].upper(): m["tag"] for m in definition["members"]}
        self.errors = SimpleNamespace(**self.enums["ErrorCode"])
        self.methods = {m["name"]: m["tag"] for m in self.types["Request"]["members"]}

    def encode(self, name, value, layer=None):
        layer = self.layer if layer is None else layer

        def word(n):
            return struct.pack("<I", n)

        def field(m, data):
            if m["encoding"] in VARINT_BITS:
                return varint(data or 0, VARINT_BITS[m["encoding"]])
            if not m["list"]:
                return write(m["type"], data)
            values = data or []
            return word(0x1cb5c415) + word(len(values)) + b"".join(write(m["type"], v) for v in values)

        def write(ty, item):
            if ty == "bool":
                return word(0x997275b5 if item else 0xbc799737)
            if ty in NUMBERS:
                return struct.pack(NUMBERS[ty], item or 0)
            if ty in ("bytes", "string"):
                raw = (item or "").encode("utf-8") if ty == "string" else (item or b"")
                size = len(raw)
                header = bytes([size]) if size < 254 else b"\xfe" + size.to_bytes(3, "little")
                return header + raw + bytes(-(size + len(header)) % 4)
            if ty in self.enums:
                code = self.enums[ty][item] if isinstance(item, str) else (item or 0)
                return struct.pack("<i", code)

            fields = dict(vars(item) if isinstance(item, Record) else item or {})
            decl = self.types[ty]
            if decl["kind"] == "choice":
                assert len(fields) == 1, (ty, list(fields))
                m = next(m for m in decl["members"] if m["name"] in fields)
                prefix = b"" if m["constructor"] else word(m["tag"])
                return prefix + field(m, fields[m["name"]])

            layout = next((l for l in reversed(decl["layouts"]) if l["since"] <= layer), None)
            if layout is None:
                raise ValueError(f"{ty} is unavailable at layer {layer}")
            members = layout["members"]
            flags = 0
            parts = []
            for m in members:
                nested = self.types.get(m["type"], {})
                if nested.get("kind") == "choice":
                    data = {v["name"]: fields.pop(v["name"]) for v in nested["members"] if v["name"] in fields}
                    data = data or None
                else:
                    data = fields.pop(m["name"], None)
                if m["encoding"] == "flag":
                    if data:
                        flags |= 1 << m["tag"]
                    continue
                if m["optional"]:
                    if data is None:
                        continue
                    flags |= 1 << m["tag"]
                parts.append(field(m, data))
            if fields:
                raise ValueError(f"Unknown fields of {ty}: {sorted(fields)}")
            mask = word(flags) if flag_mask(members) else b""
            return word(layout["id"]) + mask + b"".join(parts)

        return write(name, value)

    def decode(self, name, payload, layer=None):
        layer = self.layer if layer is None else layer
        source = BytesIO(payload)

        def take(size):
            data = source.read(size)
            if len(data) != size:
                raise ValueError("Truncated RL record")
            return data

        def field(m):
            if m["encoding"] in VARINT_BITS:
                return read_varint(take, VARINT_BITS[m["encoding"]])
            if m["list"]:
                if read("u32") != 0x1cb5c415:
                    raise ValueError("Unknown vector constructor")
                count = read("u32")
                if count > 262144:
                    raise ValueError("Oversized list")
                return [read(m["type"]) for _ in range(count)]
            return read(m["type"])

        def read(ty):
            if ty == "bool":
                return {0x997275b5: True, 0xbc799737: False}[read("u32")]
            if ty in NUMBERS:
                fmt = NUMBERS[ty]
                value, = struct.unpack(fmt, take(struct.calcsize(fmt)))
                return value
            if ty in ("bytes", "string"):
                size = take(1)[0]
                header = 1
                if size == 254:
                    size = int.from_bytes(take(3), "little")
                    header = 4
                    if size < 254:
                        raise ValueError("Noncanonical byte count")
                elif size == 255:
                    raise ValueError("Invalid byte count")
                data = take(size)
                if any(take(-(size + header) % 4)):
                    raise ValueError("Nonzero padding")
                return data.decode("utf-8") if ty == "string" else data
            decl = self.types[ty]
            if decl["kind"] == "enum":
                return read("i32")
            tag = read("u32")
            if decl["kind"] == "choice":
                for m in decl["members"]:
                    ids = [l["id"] for l in self.types[m["type"]]["layouts"]] if m["constructor"] else [m["tag"]]
                    if tag in ids:
                        if m["constructor"]:
                            source.seek(-4, 1)
                        return Record(**{m["name"]: field(m)})
                raise ValueError(f"Unknown {ty} constructor {tag:08x}")
            layout = next((l for l in decl["layouts"] if l["id"] == tag and l["since"] <= layer), None)
            if not layout:
                raise ValueError(f"Invalid {ty} constructor {tag:08x} for layer {layer}")
            members = layout["members"]
            mask = flag_mask(members)
            flags = read("u32") if mask else 0
            if flags & ~mask:
                raise ValueError("Unknown flags")
            result = Record()
            for m in members:
                if m["encoding"] == "flag":
                    setattr(result, m["name"], bool(flags & (1 << m["tag"])))
                    continue
                item = None if m["optional"] and not flags & (1 << m["tag"]) else field(m)
                if self.types.get(m["type"], {}).get("kind") == "choice":
                    if item is not None:
                        vars(result).update(vars(item))
                else:
                    setattr(result, m["name"], item)
            return result

        result = read(name)
        if source.read(1):
            raise ValueError("Trailing bytes in RL record")
        return result
