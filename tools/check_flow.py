#!/usr/bin/env python3
"""Checks words that flow on to the next line on real pages: python3 tools/check_flow.py FOLDER

A line in the middle of page 1 of each PDF in FOLDER gets three more words. MuPDF and PDFium then read the saved copy: its letters must be those of the
original in the same order, with the new ones among them, and none may come to lie over others. Prints a line for each fault, then counts.
Needs pymupdf, pypdfium2 and `cargo build --release --example flow_line` in rust/.
"""
import collections, concurrent.futures, glob, os, subprocess, sys, tempfile, unicodedata

import pymupdf
import pypdfium2

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FLOW = os.path.join(ROOT, "rust/target/release/examples/flow_line")
pymupdf.TOOLS.mupdf_display_errors(False)


def plain(text):
    """Without blanks and hyphens, as a broken word may be whole now."""
    return "".join(c for c in unicodedata.normalize("NFKC", text) if ord(c) > 32 and c not in "-\u00ad\u2010\ufffe\ufffd" and not c.isspace())


def by_mupdf(path):
    page = pymupdf.open(path)[0]
    boxes = []
    for block in page.get_text("rawdict", clip=pymupdf.INFINITE_RECT())["blocks"]:
        for line in block.get("lines", []):
            for span in line["spans"]:
                boxes += [(c["origin"], span["size"]) for c in span["chars"] if c["c"].strip()]
    return plain(page.get_text(clip=pymupdf.INFINITE_RECT())), over(boxes)


def by_pdfium(path):
    text = pypdfium2.PdfDocument(path)[0].get_textpage()
    return plain(text.get_text_range()), 0


def over(boxes):
    """How many letters start where another does, give or take a tenth of their size."""
    at = collections.defaultdict(list)
    n = 0
    for (x, y), size in boxes:
        near = [b for i in (-1, 0, 1) for j in (-1, 0, 1) for b in at[int(x // 8) + i, int(y // 8) + j]]
        n += any(abs(a - x) < size * 0.1 and abs(b - y) < size * 0.3 for a, b in near)
        at[int(x // 8), int(y // 8)].append((x, y))
    return n


def has_new(old, now, new):
    if len(now) != len(old) + len(new):
        return False
    i = len(os.path.commonprefix([old, now]))
    j = len(os.path.commonprefix([old[::-1], now[::-1]]))
    return i + j >= len(old)


def check(path):
    name = os.path.basename(path)
    with tempfile.TemporaryDirectory() as folder:
        copy = os.path.join(folder, "copy.pdf")
        try:
            r = subprocess.run([FLOW, path, copy], capture_output=True, text=True, timeout=60)
        except subprocess.TimeoutExpired:
            return [("fault", f"{name}: took too long")]
        if r.returncode:
            return [("fault", f"{name}: {r.stderr.strip()[-200:]}")]
        w = r.stdout.strip("\n").split("\t")
        if w[0] in ("closed", "none"):
            return [("no such line", None)]
        if w[0] != "Ok(Done)":
            return [(w[0].split("(\"")[0], None)]
        out = [("one line changed" if w[1] in "01" else "flowed, lines added: " + w[2] if int(w[2]) < 2 else "flowed, more lines added", None)]
        for read in (by_mupdf, by_pdfium):
            try:
                old, before = read(path)
            except Exception:
                continue
            now, after = read(copy)
            if plain(w[4]) not in old:
                out.append((f"{read.__name__} reads the original otherwise", None))
                continue
            right = has_new(old, now, plain(w[3]))
            out.append((f"{read.__name__} right", None) if right else (f"{read.__name__} wrong", f"{name}: {len(old)} + {len(plain(w[3]))} letters, now {len(now)}"))
            if after > before and int(w[1]) > 1:
                out.append(("letters over others", f"{name}: {before} before, {after} now, {w[1]} lines moved"))
    return out


def main():
    counts = collections.Counter()
    with concurrent.futures.ProcessPoolExecutor() as pool:
        for answers in pool.map(check, sorted(glob.glob(os.path.join(sys.argv[1], "*.pdf"))), chunksize=8):
            for kind, what in answers:
                counts[kind] += 1
                if what:
                    print(f"{kind}: {what}")
    print(dict(counts))


if __name__ == "__main__":
    main()
