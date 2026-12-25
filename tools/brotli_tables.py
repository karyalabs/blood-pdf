#!/usr/bin/env python3
"""Writes render/brotli_data.blood: the dictionary and word endings of RFC 7932, from a checkout of anomalyco/blood.

    python3 tools/brotli_tables.py BLOOD_CHECKOUT
"""
import ast, binascii, pathlib, re, sys, zlib

# The CRC-32 that the RFC prints.
CRC = 0x5136CB04
source = (pathlib.Path(sys.argv[1]) / "pkg/brotli/brotli/tables.blood").read_text()


def text(name):
    return ast.literal_eval(re.search(rf'const {name}: \[u8; \w+\] = (b".*")\n', source)[1])


def numbers(name):
    return [int(n) for n in re.findall(r"\d+", re.search(rf"const {name}: \[\w+; \d+\] = \[(.*?)\]", source, re.S)[1])]


def table(name, note, data):
    rows = [", ".join(map(str, data[i:i + 32])) for i in range(0, len(data), 32)]
    return f"/// {note}\npriv const {name}: [u8; {len(data)}] = [\n" + "".join(f"    {r},\n" for r in rows) + "]\n"


words, affixes = text("DICT"), text("TR_STR")
assert len(words) == 122784 and binascii.crc32(words) == CRC, "not the dictionary of RFC 7932"
deflate = zlib.compressobj(9, zlib.DEFLATED, -15, 9)
packed = deflate.compress(words) + deflate.flush()

transforms, end = [], 0
for spec in re.findall(r"TrSpec \{ kind: (\d+), prefix: (\d+), prefix_len: (\d+), suffix: (\d+), suffix_len: (\d+) \}", source):
    kind, prefix, prefix_len, suffix, suffix_len = map(int, spec)
    assert prefix == end and suffix == prefix + prefix_len, "the affixes stand in order"
    end = suffix + suffix_len
    transforms += [kind, prefix_len, suffix_len]
assert len(transforms) == 363 and end == len(affixes)

out = "\n".join([
    "/// Written by tools/brotli_tables.py. Do not edit.\nnamespace pdfrender\n",
    table("BROTLI_WORDS", "The 122,784 bytes of the dictionary (RFC 7932, appendix A), as raw deflate.", packed),
    table("BROTLI_LETTERS", "What an ASCII letter says about the next one (section 7.1, table 0).", numbers("LUT0")[:128]),
    table("BROTLI_ENDINGS", "What to do to a word (appendix B): the kind of change, and how many bytes go before and after it.", transforms),
    table("BROTLI_AFFIXES", "The bytes that go before and after words, one after another.", affixes),
])
(pathlib.Path(__file__).resolve().parent.parent / "render/brotli_data.blood").write_text(out)
