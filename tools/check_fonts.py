"""Checks the font engine against FreeType, glyph by glyph, or against damaged fonts.

Needs a C compiler, pkg-config and FreeType's headers.

usage: python3 tools/check_fonts.py FONT_OR_FOLDER...
       python3 tools/check_fonts.py --damage ROUNDS FONT_OR_FOLDER...

The first form compares every outline, advance and built-in code, lists the fonts that differ, and
exits 1 if there are any. The second changes random bytes, cuts fonts short, and exits 1 if the
engine traps or hangs on one; the font that did it is kept.
"""
import collections
import os
import pathlib
import random
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

ROOT = pathlib.Path(__file__).resolve().parent.parent
SUFFIXES = {".ttf", ".otf", ".ttc", ".pfb", ".pfa", ".cff"}
TIMEOUT = 60


def build(folder):
    dump, compare = folder / "fontdump", folder / "ft_compare"
    subprocess.run(["blood", "build", "fontdump.main", "-o", dump], cwd=ROOT, check=True, stdout=subprocess.DEVNULL)
    flags = subprocess.run(["pkg-config", "--cflags", "--libs", "freetype2"], check=True, capture_output=True, text=True)
    subprocess.run(["cc", "-O2", "-o", compare, ROOT / "tools/ft_compare.c", *flags.stdout.split(), "-lm"], check=True)
    return dump, compare


def font_files(args):
    for a in map(pathlib.Path, args):
        yield from (p for p in sorted(a.rglob("*")) if p.suffix.lower() in SUFFIXES) if a.is_dir() else [a]


def compare_all(fonts, dump, compare, folder):
    def one(font):
        listing = folder / f"{abs(hash(str(font)))}.txt"
        with open(listing, "wb") as out:
            code = subprocess.run([dump, font], stdout=out, stderr=subprocess.DEVNULL, timeout=TIMEOUT).returncode
        if code != 0:
            why = listing.read_text(errors="replace").split()[-1:] or [f"exit {code}"]
        result = subprocess.run([compare, font, "0", listing], capture_output=True, text=True).stdout.strip()
        listing.unlink()
        return font, (why[0] if code else None), result

    totals = collections.Counter()
    worst = 0.0
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        for font, refused, result in pool.map(one, fonts):
            theirs_refuses = result == "freetype-refuses"
            if refused or theirs_refuses:
                key = "refused by both" if refused and theirs_refuses else "refused by us" if refused else "refused by FreeType"
                totals[key] += 1
                if refused and not theirs_refuses:
                    print(f"{font.name}: {refused}")
                continue
            fields = result.split()
            note = fields.pop(0) + " " if fields[0].startswith("count") else ""
            glyphs, outline, advance, code = map(int, fields[:4])
            worst = max(worst, float(fields[4]))
            totals.update({"fonts": 1, "glyphs": glyphs, "outlines differ": outline, "advances differ": advance, "codes differ": code})
            if note or outline or advance or code:
                print(f"{font.name}: {note}outlines {outline}, advances {advance}, codes {code}, of {glyphs}: {' '.join(fields[5:])}")
    print(", ".join(f"{v} {k}" for k, v in totals.items()) + f", largest difference {worst:.2f} units")
    return totals["outlines differ"] + totals["advances differ"] + totals["codes differ"] + totals["refused by us"] == 0


def damage(data, rng):
    b = bytearray(data)
    for _ in range(rng.choice([1, 3, 10, 40])):
        # Headers and tables of offsets do the most harm, and sit at the front.
        limit = rng.choice([64, 1024, len(b)])
        b[rng.randrange(min(limit, len(b)))] = rng.choice([0, 1, 0x7F, 0x80, 0xFF, rng.randrange(256)])
    if rng.random() < 0.2:
        del b[rng.randrange(1, len(b) + 1):]
    return bytes(b)


def damage_all(fonts, rounds, dump, folder):
    keep = pathlib.Path(tempfile.gettempdir()) / "blood-pdf-bad-fonts"

    def one(job):
        seed, font = job
        data = font.read_bytes()
        rng = random.Random(f"{seed} {font.name}")
        batch = []
        for i in range(rounds):
            p = folder / f"{seed}-{i}{font.suffix}"
            p.write_bytes(damage(data, rng))
            batch.append(p)
        bad = 0
        if not survives(batch):
            for p in batch:
                if not survives([p]):
                    keep.mkdir(exist_ok=True)
                    p.rename(keep / f"{font.stem}-{p.name}")
                    bad += 1
        for p in batch:
            p.unlink(missing_ok=True)
        return bad

    def survives(paths):
        try:
            return subprocess.run([dump, "--quiet", *paths], capture_output=True, timeout=TIMEOUT).returncode == 0
        except subprocess.TimeoutExpired:
            return False

    with ThreadPoolExecutor(os.cpu_count()) as pool:
        bad = sum(pool.map(one, enumerate(fonts)))
    print(f"{len(fonts) * rounds} damaged fonts, {bad} traps or hangs" + (f", kept in {keep}" if bad else ""))
    return bad == 0


def main():
    args = sys.argv[1:]
    rounds = 0
    if args[:1] == ["--damage"]:
        rounds, args = int(args[1]), args[2:]
    fonts = [f for f in font_files(args) if f.stat().st_size > 0]
    if not fonts:
        sys.exit(__doc__)
    with tempfile.TemporaryDirectory() as t:
        folder = pathlib.Path(t)
        dump, compare = build(folder)
        ok = damage_all(fonts, rounds, dump, folder) if rounds else compare_all(fonts, dump, compare, folder)
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
