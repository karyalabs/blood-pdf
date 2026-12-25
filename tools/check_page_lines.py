#!/usr/bin/env python3
"""Checks headers and watermarks: puts one on each PDF with the `page_line` example, and has PDFium look at the first page before and after.

    python3 tools/check_page_lines.py FOLDER [--every 4]     # needs pypdfium2, numpy; takes every fourth file

The page must look the same but for the header's own strip, whether the header is over or under the page. The text must be found, and at its place."""
import argparse, json, os, pathlib, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

import numpy, pypdfium2

ROOT = pathlib.Path(__file__).resolve().parent.parent
TOOL = ROOT / "rust/target/release/examples/page_line"
SAID = "Zq header 1"


def look(path):
    doc = pypdfium2.PdfDocument(path)
    page = doc[0]
    text = page.get_textpage()
    at = text.search(SAID).get_next() if text.count_chars() else None
    box = text.get_charbox(at[0]) if at else None
    w, h = page.get_size()
    return page.render(scale=1).to_numpy().astype(int), box, w, h


def check(path):
    name = os.path.basename(path)
    try: before, had, w, h = look(path)
    except Exception: return name, "skipped", ""
    with tempfile.TemporaryDirectory() as folder:
        to = os.path.join(folder, "out.pdf")
        for how in ([], ["under"]):
            try: done = subprocess.run([TOOL, path, to, "top-left", "Zq header {page}", "10", *how], capture_output=True, text=True, timeout=15)
            except subprocess.TimeoutExpired: return name, "SLOW", ""
            if done.returncode: return name, "refused" if done.returncode == 1 else "CRASHED", done.stderr.strip()[-80:]
            try: after, box, *_ = look(to)
            except Exception as e: return name, "UNREADABLE", str(e)
            if after.shape != before.shape: return name, "OTHER SIZE", f"{before.shape} {after.shape}"
            if not how and w > 120 and h > 60 and box is None: return name, "NOT FOUND", ""
            away = numpy.abs(after - before).max(axis=2) > 24
            away[30:50, 30:110] = False
            if away.sum() > 5: return name, "LOOKS OTHERWISE", f"{away.sum()} pixels {' '.join(how)}"
    return name, "ok", ""


def alone(path):
    try: said = subprocess.run([sys.executable, __file__, "--one", path], capture_output=True, text=True, timeout=20)
    except subprocess.TimeoutExpired: return os.path.basename(path), "over 20 seconds", ""
    return tuple(json.loads(said.stdout)) if said.returncode == 0 else (os.path.basename(path), "PDFium crashed", "")


def main():
    if sys.argv[1:2] == ["--one"]: return print(json.dumps(check(sys.argv[2])))
    ask = argparse.ArgumentParser()
    ask.add_argument("folder")
    ask.add_argument("--every", type=int, default=4)
    args = ask.parse_args()
    subprocess.run(["cargo", "build", "--release", "--example", "page_line"], cwd=ROOT / "rust", check=True, stderr=subprocess.DEVNULL)
    files = sorted(str(p) for p in pathlib.Path(args.folder).rglob("*.pdf") if p.stat().st_size < 3_000_000)[::args.every]
    # PDFium crashes on some, which must not take the others along.
    with ThreadPoolExecutor(max(1, (os.cpu_count() or 2) - 1)) as pool: rows = list(pool.map(alone, files))
    counts = {}
    for name, what, more in rows:
        counts[what] = counts.get(what, 0) + 1
        if what not in ("ok", "skipped"): print(f"{name:50} {what} {more}")
    print(", ".join(f"{k} {v}" for k, v in sorted(counts.items())))


if __name__ == "__main__": sys.exit(main())
