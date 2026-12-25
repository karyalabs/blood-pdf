#!/usr/bin/env python3
"""Writes render/cjk_data.blood: the characters of the East Asian encodings PDF names, from Python's codecs."""

import pathlib
import zlib


def char(codec, code):
    try:
        text = bytes(code).decode(codec)
    except UnicodeDecodeError:
        return 0
    return ord(text) if len(text) == 1 and ord(text) < 0x10000 else 0


def table(name, note, values):
    """The step from each character to the next, zigzag, seven bits to a byte, as raw deflate."""
    steps, last = bytearray(), 0
    for v in values:
        step = v - last
        step, last = (step << 1) ^ (step >> 31), v
        while step >= 128:
            steps.append(step & 127 | 128)
            step >>= 7
        steps.append(step)
    deflate = zlib.compressobj(9, zlib.DEFLATED, -15, 9)
    packed = deflate.compress(bytes(steps)) + deflate.flush()
    rows = [", ".join(map(str, packed[i:i + 32])) for i in range(0, len(packed), 32)]
    return f"/// {note} {len(values)} characters.\npriv const {name}: [u8; {len(packed)}] = [\n" + "".join(f"    {r},\n" for r in rows) + "]\n"


def euc(codec, rows):
    return [char(codec, (0xA0 + r, 0xA0 + c)) for r in range(1, rows + 1) for c in range(1, 95)]


def main():
    trails = [*range(0x40, 0x7F), *range(0xA1, 0xFF)]
    out = [
        "/// Characters by code in the character sets of China, Japan, Korea and Taiwan; 0 where a code is not used.",
        "/// `unpack_chars` in render/cjk.blood reads them.",
        "/// Written by tools/cjk_tables.py.",
        "namespace pdfrender",
        "",
        table("JIS_CHARS", "JIS X 0208, 94 cells to a row.", euc("euc_jp", 84)),
        table("GB_CHARS", "GB 2312, 94 cells to a row.", euc("gbk", 87)),
        table("KS_CHARS", "KS X 1001, 94 cells to a row.", euc("euc_kr", 93)),
        table("BIG5_CHARS", "Big5 from lead byte A1, 157 trail bytes to a lead byte.",
              [char("cp950", (lead, t)) for lead in range(0xA1, 0xFA) for t in trails]),
    ]
    path = pathlib.Path(__file__).resolve().parent.parent / "render" / "cjk_data.blood"
    path.write_text("\n".join(out))


main()
