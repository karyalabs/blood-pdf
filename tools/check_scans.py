#!/usr/bin/env python3
"""Checks reading scans on this system: turns pages whose text is known into pictures, has `read_scan` read them, and compares words and places.

    python3 tools/check_scans.py PDF... [--turn 90] [--tilt 1.5]     # needs pymupdf, pillow; and Tesseract on Linux

For each first page: how many of its words were found, how many of those lie where they should (their middles inside of the word they are), and
the time. The pictures are 200 dots per inch in shades of gray, as JPEG, which is what many scanners write."""
import argparse, collections, io, math, os, pathlib, re, subprocess, sys, tempfile, unicodedata
from concurrent.futures import ThreadPoolExecutor

import pymupdf
from PIL import Image

ROOT = pathlib.Path(__file__).resolve().parent.parent
pymupdf.TOOLS.mupdf_display_errors(False)


def plain(word): return re.sub(r"\W", "", unicodedata.normalize("NFKC", word)).lower()


def scan(path, to, turn, tilt):
    """Writes the picture of the first page as a PDF, and answers the page's words with their middles."""
    page = pymupdf.open(path)[0]
    pix = page.get_pixmap(dpi=200, colorspace=pymupdf.csGRAY, annots=False)
    picture = Image.frombytes("L", (pix.width, pix.height), pix.samples)
    w, h = page.rect.width, page.rect.height
    words = [((x0 + x1) / 2, (y0 + y1) / 2, t) for x0, y0, x1, y1, t, *_ in page.get_text("words")]
    if tilt: picture = picture.rotate(tilt, Image.BICUBIC, fillcolor=255)
    if tilt:
        # The middle of the picture stays, and y grows downward.
        c, s = math.cos(math.radians(tilt)), math.sin(math.radians(tilt))
        words = [(w / 2 + (x - w / 2) * c + (y - h / 2) * s, h / 2 - (x - w / 2) * s + (y - h / 2) * c, t) for x, y, t in words]
    if turn:
        picture = picture.rotate(-turn, expand=True)
        for _ in range(turn % 360 // 90):
            words = [(h - y, x, t) for x, y, t in words]
            w, h = h, w
    out = pymupdf.open()
    new = out.new_page(width=w, height=h)
    data = io.BytesIO()
    picture.save(data, "JPEG", quality=80)
    new.insert_image(new.rect, stream=data.getvalue())
    out.save(to)
    return words


def check(path, args, folder):
    name = pathlib.Path(path).name
    to = os.path.join(folder, name)
    words = scan(path, to, args.turn, args.tilt)
    said = subprocess.run([str(ROOT / "rust/target/release/examples/read_scan"), to, "0", "--boxes"], capture_output=True, text=True).stdout.splitlines()
    took = next((l.split("all in ")[1] for l in said if "all in " in l), said[:1])
    found = collections.defaultdict(list)
    for line in said:
        if line.startswith("word\t"):
            _, text, area = line.split("\t")
            found[plain(text)].append([float(v) for v in area.split()])
    wanted = [w for w in words if plain(w[2])]
    # Each word that was found counts once.
    left = {k: list(v) for k, v in found.items()}
    hits = placed = 0
    for x, y, text in wanted:
        boxes = left.get(plain(text))
        if not boxes: continue
        hits += 1
        inside = next((b for b in boxes if b[0] <= x <= b[2] and b[1] - 1 <= y <= b[3] + 1), None)
        if inside: placed += 1
        boxes.remove(inside or boxes[0])
    return name, len(wanted), hits, placed, sum(len(v) for v in found.values()), took


def main():
    ask = argparse.ArgumentParser()
    ask.add_argument("files", nargs="+")
    ask.add_argument("--turn", type=int, default=0)
    ask.add_argument("--tilt", type=float, default=0)
    args = ask.parse_args()
    subprocess.run(["cargo", "build", "--release", "--features", "scans", "--example", "read_scan"], cwd=ROOT / "rust", check=True, stderr=subprocess.DEVNULL)
    with tempfile.TemporaryDirectory() as folder, ThreadPoolExecutor(max(1, (os.cpu_count() or 2) - 1)) as pool:
        rows = list(pool.map(lambda f: check(f, args, folder), args.files))
    for name, wanted, hits, placed, all_found, took in rows:
        print(f"{name:44} {wanted:5} words, {hits:5} found, {placed:5} in place, {all_found:5} read, {took}")
    wanted, hits, placed = (sum(r[i] for r in rows) for i in (1, 2, 3))
    print(f"{len(rows)} pages: {hits / max(wanted, 1):.1%} of {wanted} words found, {placed / max(hits, 1):.1%} of those in place")


if __name__ == "__main__": sys.exit(main())
