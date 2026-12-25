#!/usr/bin/env python3
"""Checks files that `blood-pdf edit` writes against the originals, in three other programs.

    blood build cli.main -o blood-pdf
    python3 tools/check_edits.py [--every N] FOLDER...

Each PDF goes through every edit below. PDFium and MuPDF then draw pages of the original and of the new file, which have to match,
and Poppler has to read the new file without more complaints than it had. Needs pypdfium2, pymupdf, numpy and Poppler's tools.
"""
import argparse, collections, concurrent.futures, os, pathlib, subprocess, sys, tempfile

import numpy as np

# Name, words for `edit` with F for the file, the pages of the original that the new one has, and its password.
EDITS = {
    "copy": (["F"], lambda n: range(n), ""),
    "reverse": (["F", "z-1"], lambda n: range(n)[::-1], ""),
    "extract": (["F", "2-3"], lambda n: [1, 2], ""),
    "delete": (["F", "!1"], lambda n: range(1, n), ""),
    "twice": (["F", "1,1"], lambda n: [0, 0], ""),
    "lock": (["user=\u017c\u00f3\u0142w", "owner=o", "F"], lambda n: range(n), "\u017c\u00f3\u0142w"),
    "smaller": (["smaller", "F"], lambda n: range(n), ""),
    "merge": (["F", "F"], lambda n: [*range(n), *range(n)], ""),
}
MOST_PAGES = 3


def draw(pdfium, mupdf, data, password, pages):
    """Pages drawn by PDFium and MuPDF, with the page count each finds and whether MuPDF had to mend the file."""
    out, counts = [], []
    d = pdfium.PdfDocument(data, password=password or None)
    d.init_forms()
    counts.append(len(d))
    shots = []
    for p in pages(len(d)):
        # Opened again for each, since PDFium draws some pages differently the second time.
        d = pdfium.PdfDocument(data, password=password or None)
        d.init_forms()
        shots.append(d[p].render(scale=0.5, may_draw_forms=True).to_numpy().copy())
    out.append(shots)
    m = mupdf.open(stream=data, filetype="pdf")
    if m.needs_pass:
        assert m.authenticate(password), "MuPDF: password"
    counts.append(m.page_count)
    shots = []
    for p in pages(m.page_count):
        s = m[p].get_pixmap(matrix=mupdf.Matrix(0.5, 0.5))
        shots.append(np.frombuffer(s.samples, np.uint8).reshape(s.h, s.w, s.n).copy())
    return out + [shots], counts, m.is_repaired


def complaints(path, password):
    r = subprocess.run(["pdfinfo", "-upw", password, path], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, timeout=60)
    return r.returncode, r.stderr.decode("utf-8", "replace").count("rror")


def check(binary, path):
    import pymupdf, pypdfium2
    pymupdf.TOOLS.mupdf_display_errors(False)
    pymupdf.TOOLS.mupdf_display_warnings(False)
    data = path.read_bytes()
    found = []
    try:
        # Each has to open and draw it to be asked about the new file.
        _, (count, other), _ = draw(pypdfium2, pymupdf, data, "", lambda n: range(min(n, MOST_PAGES)))
        assert count == other > 0
    except Exception:
        return [(str(path), "all", "skipped", "PDFium and MuPDF do not both open the original, or count its pages differently")]
    before = complaints(path, "")
    with tempfile.TemporaryDirectory() as tmp:
        out = os.path.join(tmp, "out.pdf")
        for name, (words, pages, password) in EDITS.items():
            if count < 3 and name in ("extract", "delete"):
                continue
            wanted = list(pages(count))
            try:
                r = subprocess.run([binary, "edit", out, *[str(path) if w == "F" else w for w in words]], stderr=subprocess.PIPE, timeout=60)
            except subprocess.TimeoutExpired:
                found.append((str(path), name, "failed", "timeout"))
                continue
            if r.returncode:
                found.append((str(path), name, "refused" if r.returncode == 1 else "failed", r.stderr.decode("utf-8", "replace").strip()[-160:]))
                continue
            try:
                new = pathlib.Path(out).read_bytes()
                shots, counts, mended = draw(pypdfium2, pymupdf, new, password, lambda n: range(min(n, MOST_PAGES)))
                old, _, _ = draw(pypdfium2, pymupdf, data, "", lambda n: wanted[:MOST_PAGES])
                if counts != [len(wanted)] * 2:
                    found.append((str(path), name, "failed", f"{counts} pages, not {len(wanted)}"))
                    continue
                if mended:
                    found.append((str(path), name, "failed", "MuPDF had to mend it"))
                    continue
                bad = ""
                for program, a, b in zip(("PDFium", "MuPDF"), old, shots):
                    for i, (x, y) in enumerate(zip(a, b)):
                        if x.shape != y.shape:
                            bad = f"{program} page {i + 1}: {x.shape} became {y.shape}"
                        elif (np.abs(x.astype(int) - y).max(axis=2) > 32).mean() > 0.0005:
                            bad = f"{program} page {i + 1}: {(np.abs(x.astype(int) - y).max(axis=2) > 32).mean():.2%} of it differs"
                after = complaints(out, password)
                if not bad and (after[0] > before[0] or after[1] > before[1] * (2 if name == "merge" else 1)):
                    bad = f"Poppler: {after}, was {before}"
                # Without its value MuPDF marks the field as one to sign.
                if bad.startswith("MuPDF") and b"/ByteRange" in data:
                    bad = "signed, " + bad
                found.append((str(path), name, "differs" if bad else "good", bad or str(len(new) / len(data))))
            except Exception as e:
                found.append((str(path), name, "failed", f"{type(e).__name__} {e}"[:160]))
    return found


def main():
    p = argparse.ArgumentParser()
    p.add_argument("folders", nargs="+", type=pathlib.Path)
    p.add_argument("--binary", default="./blood-pdf")
    p.add_argument("--every", type=int, default=1, help="take every Nth file")
    p.add_argument("--from", type=int, default=0, dest="first")
    a = p.parse_args()
    files = sorted(f for d in a.folders for f in ([d] if d.is_file() else d.rglob("*.pdf")))[a.first::a.every]
    tally = collections.defaultdict(collections.Counter)
    sizes = collections.defaultdict(list)
    # The programs these are checked with may crash, and take down all that is under way with them. What was, then runs again by itself.
    rest, alone = files, False
    while rest:
        lost = []
        with concurrent.futures.ProcessPoolExecutor(1 if alone else os.cpu_count(), max_tasks_per_child=20) as pool:
            batch, rest = (rest[:1], rest[1:]) if alone else (rest, [])
            for path, job in [(f, pool.submit(check, os.path.abspath(a.binary), f)) for f in batch]:
                try:
                    rows = job.result()
                except Exception as e:
                    if not alone:
                        lost.append(path)
                        continue
                    rows = [(str(path), "all", "crashed", str(e)[:80])]
                for path, name, state, why in rows:
                    tally[name][state] += 1
                    if state == "good":
                        sizes[name].append(float(why))
                    else:
                        print(f"{state:8} {name:8} {os.path.basename(path)}: {why}", flush=True)
        if alone:
            # After the file that crashes, the others can go together again.
            alone = not rows[0][2] == "crashed" and bool(rest)
        elif lost:
            rest, alone = lost, True
    for name, c in tally.items():
        print(f"{name:8}", dict(c), f"median size {np.median(sizes[name]):.2f}" if sizes[name] else "")


if __name__ == "__main__":
    sys.exit(main())
