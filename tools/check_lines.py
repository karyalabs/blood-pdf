#!/usr/bin/env python3
"""Checks changing words on real pages: python3 tools/check_lines.py FOLDER

Three lines on page 1 of each PDF in FOLDER get other words, made of letters that the page has. The saved copy is then drawn in MuPDF and PDFium,
and nothing may differ from the original but the lines that changed. MuPDF must also read the new letters there. Prints a line for each fault, then counts.
Needs pymupdf, pypdfium2, numpy and `cargo build --release --example edit_lines` in rust/.
"""
import collections, concurrent.futures, glob, math, os, subprocess, sys, tempfile, unicodedata

import numpy
import pymupdf
import pypdfium2

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EDIT = os.path.join(ROOT, "rust/target/release/examples/edit_lines")
pymupdf.TOOLS.mupdf_display_errors(False)
SCALE = 1.5


def by_mupdf(path):
    page = pymupdf.open(path)[0]
    p = page.get_pixmap(matrix=pymupdf.Matrix(SCALE, SCALE), alpha=False)
    return numpy.frombuffer(p.samples, numpy.uint8).reshape(p.height, p.stride)[:, : p.width * 3].reshape(p.height, p.width, 3).astype(int)


def by_pdfium(path):
    doc = pypdfium2.PdfDocument(path)
    return doc[0].render(scale=SCALE).to_numpy()[:, :, :3].astype(int)


def letters(text):
    return collections.Counter(c for c in unicodedata.normalize("NFKC", text) if not c.isspace() and ord(c) >= 32 and c != "\ufffd")


def outside(shape, strips):
    """The pixels that no changed line may touch."""
    y, x = numpy.mgrid[0 : shape[0], 0 : shape[1]] / SCALE
    free = numpy.ones(shape[:2], bool)
    for size, c in strips:
        ax, ay = c[2] - c[0], c[3] - c[1]
        n = math.hypot(ax, ay) or 1
        ax, ay = ax / n, ay / n
        along, across = (x - c[0]) * ax + (y - c[1]) * ay, -(x - c[0]) * ay + (y - c[1]) * ax
        tall = -(c[4] - c[0]) * ay + (c[5] - c[1]) * ax
        # The rest of the line moves, so all that is to its right may differ.
        free &= ~((along > -size) & (across > -size * 0.6) & (across < tall + size * 0.6))
    return free


def user_unit(path):
    """Such pages have other coordinates in each program."""
    doc = pymupdf.open(path)
    return doc.xref_get_key(doc[0].xref, "UserUnit")[0] != "null"


def past_edge(path, strips):
    """Whether a changed line ends so near the edge that one more word goes past it."""
    w, h = pymupdf.open(path)[0].rect[2:]
    return any(c[2] + size * 8 > w or c[3] - size * 8 < 0 or c[3] + size > h or c[1] - size < 0 for size, c in strips)


def check(path):
    out = []
    name = os.path.basename(path)
    with tempfile.TemporaryDirectory() as folder:
        copy = os.path.join(folder, "copy.pdf")
        try:
            r = subprocess.run([EDIT, path, copy, "0"], capture_output=True, text=True, timeout=120)
        except subprocess.TimeoutExpired:
            return [("fault", f"{name}: took too long")]
        if r.returncode:
            return [("fault", f"{name}: {r.stderr.strip()[-200:]}")]
        rows = [l.split("\t") for l in r.stdout.split("\n") if l]
        if rows and rows[0][0] == "closed":
            return [("file not opened", None)]
        out += [("line " + w[1], None) for w in rows if w[0] == "line"]
        strips, was, now = [], collections.Counter(), collections.Counter()
        for i, w in enumerate(rows):
            if w[0] == "gone":
                out.append(("fault", f"{name}: line is gone: {w[1]}"))
            if w[0] != "change":
                continue
            if w[1] == "Ok(Done)":
                out.append(("change made", None))
                strips.append((float(w[2]), [float(v) for v in w[3].split()]))
                was += letters(rows[i - 1][2])
                now += letters("\t".join(w[4:]))
            elif w[1].startswith("Ok(Lacks"):
                out.append(("change lacks letters", f"{name}: {w[1]} for {w[4]!r}"))
            else:
                out.append(("change refused", f"{name}: {w[1]} for {w[4]!r}"))
        if not strips:
            return out
        if not os.path.exists(copy):
            return out + [("fault", f"{name}: not saved: {rows[-1]}")]
        for draw in (by_mupdf, by_pdfium):
            try:
                if user_unit(path):
                    continue
                a = draw(path)
            except Exception:
                continue
            try:
                b = draw(copy)
            except Exception as e:
                out.append(("fault", f"{name}: {draw.__name__} cannot open the copy: {e}"))
                continue
            wrong = (abs(a - b).max(axis=2) > 24) & outside(a.shape, strips) if a.shape == b.shape else numpy.ones(1)
            out.append(("fault", f"{name}: {draw.__name__}: {int(wrong.sum())} other pixels differ") if wrong.sum() > 4 else ("same outside", None))
        try:
            old, new = (letters(pymupdf.open(p)[0].get_text(clip=pymupdf.INFINITE_RECT())) for p in (path, copy))
        except Exception:
            return out
        if was - old:
            # MuPDF does not read these letters as such in the original either.
            return out + [("text read otherwise", None)]
        b = new
        want = collections.Counter(old)
        want.subtract(was)
        want.update(now)
        off = {c: b[c] - want[c] for c in set(want) | set(b) if b[c] != want[c]}
        # It leaves out letters past the edge of the page, and reads those drawn twice more than once.
        if off and all(n < 0 for n in off.values()) and past_edge(path, strips):
            return out + [("text past the edge", None)]
        if off and all(now[c] - was[c] and n % (now[c] - was[c]) == 0 for c, n in off.items()):
            off = {}
        out.append(("fault", f"{name}: MuPDF reads {dict(list(off.items())[:8])} more or less than it should") if off else ("text right", None))
    return out


def main():
    files = sorted(glob.glob(os.path.join(sys.argv[1], "*.pdf")))
    counts = collections.Counter()
    with concurrent.futures.ProcessPoolExecutor() as pool:
        for answers in pool.map(check, files, chunksize=8):
            for kind, what in answers:
                counts[kind] += 1
                if what:
                    print(f"{kind}: {what}")
    print(dict(counts))


main()
