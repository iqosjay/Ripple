"""Reproduce Ripple's offline Unicode emoji catalog from a pinned Telegram Android tree."""

import argparse
import hashlib
import json
import re
import struct
from pathlib import Path


REVISION = "4a0740dc2a41e53bbb563eee9dafdcf3999bb8d7"
ROOT = Path(__file__).resolve().parents[1]
APP = ROOT / "Client_Android/app/src/main"
TARGET = APP / "assets/emoji"
JAVA = APP / "java/com/roy/android/ripple/modules/chat/emoji/telegram/EmojiPack.java"
MODIFIER = re.compile("[🏻-🏿]")
COUPLES = {
    "👩‍🤝‍👨": "👫", "👩‍🤝‍👩": "👭", "👨‍🤝‍👨": "👬",
    "🧑‍❤‍🧑": "💑", "🧑‍❤‍💋‍🧑": "💏",
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read_source(path, expected):
    data = path.read_bytes()
    if path.suffix != ".pack":
        data = data.replace(b"\r\n", b"\n")
    require(hashlib.sha256(data).hexdigest() == expected, f"Expected Telegram {REVISION} for {path}")
    return data


def adapt_decoder(source):
    # Keep EPK3's dependency checks, palette predictors and mask decoder as vendored.
    header = f"""// Vendored from Telegram for Android, {REVISION}.
// GNU GPL v2 or later. See assets/emoji/LICENSE and assets/emoji/NOTICE.txt.
// Ripple changed the package, asset path and construction on 2026-12-24.
package com.roy.android.ripple.modules.chat.emoji.telegram;

import android.content.res.AssetManager;"""
    source = source.replace("package org.telegram.messenger;", header)
    source = source.replace('"emoji.pack";', '"emoji/emoji.pack";')
    begin = source.index("    private static final class Holder")
    end = source.index("        // The mapping remains valid")
    source = source[:begin] + "    public EmojiPack(final AssetManager assets) throws IOException {\n" + source[end:]
    return source.replace("ApplicationLoader.applicationContext\n                .getAssets().openFd", "assets.openFd")


def catalog(source, pack):
    def array(name):
        return source.split(f" {name} = ", 1)[1].split("};", 1)[0]

    def strings(text):
        return [json.loads(value) for value in re.findall(r'"[^"]*"', text)]

    def normalize(symbol):
        return symbol.replace("\ufe0f", "")

    def group(symbol):
        name = MODIFIER.sub("", normalize(symbol))
        return COUPLES.get(name, name)

    # Follow Emoji.fixEmoji for presentation on other devices. Ignore VS16 during lookup.
    selectors = {int(x, 16) for x in re.findall(r"0x[0-9A-F]+", array("emojiToFE0F"))}
    selectors.update((0x1F22F, 0x1F004, 0x1F21A, 0x1F17F, 0x2640, 0x2642))

    def present(symbol):
        if symbol.endswith("\u20e3"):
            return symbol[0] + "\ufe0f\u20e3"
        result = ""
        for index, char in enumerate(symbol):
            result += char
            following = symbol[index + 1:index + 2]
            if ord(char) in selectors and "\ufe0f" != following and not MODIFIER.match(following):
                result += "\ufe0f"
        return result

    categories = [strings(text) for text in array("data").split("new String[]{")[1:]]
    require(8 == len(categories), "Unexpected number of emoji categories")
    magic, version, stride, w, h, records, count, size, reserved = struct.unpack_from("<4sHH6I", pack)
    require((magic, version, stride, w, h, size, reserved) == (b"EPK3", 3, 20, 64, 64, len(pack), 0), "Bad EPK3 header")
    ids = [struct.unpack_from("<H", pack, 32 + i * stride)[0] for i in range(records)]
    require(ids[:count] == [category * 4096 + i for category, row in enumerate(categories) for i in range(len(row))], "Image IDs differ")
    masks = set(ids[count:])
    for i in range(records):
        mask, offset, length = struct.unpack_from("<HIH", pack, 34 + i * stride)
        require(mask == 0xFFFF or mask in masks, "Unknown EPK3 mask")
        require(32 + stride * records <= offset < offset + length <= size, "Invalid EPK3 offset")
    keys = {normalize(symbol) for row in categories for symbol in row}
    require(len(keys) == count, "Duplicate image keys")
    require(all(normalize(s) in keys for s in strings(array("aliasOld"))), "Missing legacy alias")

    mirrored = {normalize(s[:-2]) for s in strings(array("dataColored")) if s.endswith("\u200d➡")}
    lines = []
    seen = set()
    for category, row in enumerate(categories):
        groups = {}
        for index, symbol in enumerate(row):
            groups.setdefault(group(symbol), []).append((symbol, (category << 12) + index))
        for base, variants in groups.items():
            variants.sort(key=lambda v: normalize(v[0]) != base)
            if "🤝" == base:
                # Negative IDs combine two of Telegram's six handshake layers per side.
                for left, a in enumerate("🏻🏼🏽🏾🏿", 1):
                    for right, b in enumerate("🏻🏼🏽🏾🏿", 1):
                        symbol = "🤝" + a if left == right else "🫱" + a + "\u200d🫲" + b
                        variants.append((symbol, -(left * 6 + right) - 1))
            for flipped in ([False, True] if base in mirrored else [False]):
                line = [str(category)]
                for text, key in variants:
                    if flipped:
                        text += "\u200d➡"
                        key |= 0x10000
                    symbol = present(text)
                    require(normalize(symbol) not in seen, "Duplicate catalog key")
                    seen.add(normalize(symbol))
                    line.extend((symbol, str(key)))
                lines.append("\t".join(line))
    require(keys <= seen and keys.issuperset(mirrored), "Missing standard or mirrored emoji")
    print(f"{count} packed images, {records - count} masks, {len(lines)} groups, {len(seen)} selectable emoji")
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=ROOT / ".local/telegram-emoji")
    parser.add_argument("--check", action="store_true", help="Verify the checked-in files without changing them")
    args = parser.parse_args()
    main_dir = args.source / "TMessagesProj/src/main"
    assets = main_dir / "assets"
    java = main_dir / "java/org/telegram/messenger"
    pack = read_source(assets / "emoji.pack", "c4200fd8b0efbf2267297c084f23f8f490d03a1c55d76c87ea2f844328769652")
    data = read_source(java / "EmojiData.java", "39033f1ba0b2f27b106b685083944c00e0ac3aba684be858279a51baa3b610d1")
    decoder = read_source(java / "EmojiPack.java", "9675a48f36f24f6917ab2b1040673f27ec6aa20a377b6652976ca47c920a0457")
    outputs = {
        TARGET / "emoji.pack": pack,
        TARGET / "index.tsv": catalog(data.decode(), pack).encode(),
        JAVA: adapt_decoder(decoder.decode()).encode(),
        TARGET / "LICENSE": read_source(args.source / "LICENSE", "8177f97513213526df2cf6184d8ff986c675afb514d4e68a404010521b880643"),
    }
    layers = hashlib.sha256()
    for tone in range(-1, 5):
        for side in (0, 1):
            relative = Path(f"compound/0_{tone}_{side}.png")
            outputs[TARGET / relative] = (assets / "emoji" / relative).read_bytes()
            layers.update(outputs[TARGET / relative])
    require(layers.hexdigest() == "6c4f0dc753c1fba4ebfdeacffdf5736ee10e6ef5794b12e3b61e485692592a41", "Unexpected handshake images")
    for path, data in outputs.items():
        if args.check:
            current = path.read_bytes()
            if path.suffix not in (".pack", ".png"):
                current = current.replace(b"\r\n", b"\n")
            require(current == data, f"Unexpected contents of {path.relative_to(ROOT)}")
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)


if __name__ == "__main__":
    main()
