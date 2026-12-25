#!/usr/bin/env python3
"""Checks changing pictures on real pages: python3 tools/check_pictures.py FOLDER

A picture on page 1 of each PDF in FOLDER moves, is replaced by a pink one, and is deleted. Each saved copy is drawn in MuPDF and PDFium. Nothing may
differ from the original but where the picture was and is. Where it went it must look as before, and the pink one must show. What lies over a picture
stays behind when that moves, so the looks are compared by most of the pixels, and "looks otherwise" is for a person to look at. Prints
a line for each fault, then counts. Needs pymupdf, pypdfium2, numpy and `cargo build --release --example edit_pictures` in rust/.
"""
import collections, concurrent.futures, glob, multiprocessing, os, subprocess, sys, tempfile

import numpy
import pymupdf
import pypdfium2

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EDIT = os.path.join(ROOT, "rust/target/release/examples/edit_pictures")
pymupdf.TOOLS.mupdf_display_errors(False)


def by_mupdf(path):
    p = pymupdf.open(path)[0].get_pixmap(alpha=False)
    return numpy.frombuffer(p.samples, numpy.uint8).reshape(p.height, p.stride)[:, : p.width * 3].reshape(p.height, p.width, 3).astype(int)


def by_pdfium(path):
    return pypdfium2.PdfDocument(path)[0].render(scale=1, rev_byteorder=True).to_numpy()[:, :, :3].astype(int)


def inside(a, r, more):
    x0, y0, x1, y1 = r
    return slice(max(0, int(y0 - more)), max(0, int(y1 + more + 1))), slice(max(0, int(x0 - more)), max(0, int(x1 + more + 1)))


def check(path):
    out, name = [], os.path.basename(path)
    try:
        doc = pymupdf.open(path)
        if doc.xref_get_key(doc[0].xref, "UserUnit")[0] != "null":
            return [("other units", None)]
    except Exception:
        pass
    with tempfile.TemporaryDirectory() as folder:
        for what in ("move", "replace", "delete"):
            copy = os.path.join(folder, what + ".pdf")
            try:
                r = subprocess.run([EDIT, path, copy, "0", what], capture_output=True, text=True, timeout=120)
            except subprocess.TimeoutExpired:
                return out + [("fault", f"{name}: took too long")]
            if r.returncode:
                return out + [("fault", f"{name}: {r.stderr.strip()[-200:]}")]
            rows = [l.split("\t") for l in r.stdout.split("\n") if l]
            if rows[0][0] == "closed":
                return [("file not opened", None)]
            if what == "move":
                free, shared = int(rows[0][1]), int(rows[0][2])
                out += [("picture free", None)] * free + [("picture shared", None)] * shared + [("file with pictures", None)] * bool(free + shared) + [("file with shared ones only", None)] * bool(shared and not free)
            if len(rows) < 2:
                return out
            if rows[1][1] != "Ok(())":
                out.append(("change refused", f"{name}: {what}: {rows[1][1]}"))
                continue
            out.append((what + " made", None))
            if rows[1][2] != "true":
                out.append(("fault", f"{name}: {what}: the picture is not where it should be"))
            if not os.path.exists(copy):
                out.append(("fault", f"{name}: not saved: {rows[-1]}"))
                continue
            old, new = ([float(v) for v in t.split()] for t in rows[1][3:5])
            for draw in (by_mupdf, by_pdfium):
                try:
                    a = draw(path)
                except Exception:
                    continue
                try:
                    b = draw(copy)
                except Exception as e:
                    out.append(("fault", f"{name}: {what}: {draw.__name__} cannot open the copy: {e}"))
                    continue
                if a.shape != b.shape:
                    out.append(("fault", f"{name}: {what}: {draw.__name__}: another size"))
                    continue
                wrong = abs(a - b).max(axis=2) > 24
                for r in (old, new):
                    wrong[inside(a, r, 2)] = False
                n = int(wrong.sum())
                out.append(("fault", f"{name}: {what}: {draw.__name__}: {n} other pixels differ") if n > 4 else ("same outside", None))
                if what == "replace" and min(new[2] - new[0], new[3] - new[1]) > 6:
                    part = b[inside(b, new, -2)]
                    pink = (abs(part - [255, 0, 255]).max(axis=2) < 24).mean() if part.size else 1
                    out.append(("pink shows", None) if pink > 0.5 else ("looks otherwise", f"{name}: replace: {draw.__name__}: {pink:.0%} pink"))
                if what == "move" and min(new[2] - new[0], new[3] - new[1]) > 6:
                    p, q = a[inside(a, old, -2)], b[inside(b, new, -2)]
                    h, w = min(p.shape[0], q.shape[0]), min(p.shape[1], q.shape[1])
                    same = (abs(p[:h, :w] - q[:h, :w]).max(axis=2) < 40).mean() if h and w else 1
                    out.append(("same looks", None) if same > 0.9 else ("looks otherwise", f"{name}: move: {draw.__name__}: {same:.0%} the same"))
    return out


def apart(path):
    """A reader may crash, which must not end the whole run."""
    ours, theirs = multiprocessing.Pipe()
    child = multiprocessing.Process(target=lambda: theirs.send(check(path)))
    child.start()
    theirs.close()
    try:
        out = ours.recv()
    except EOFError:
        out = [("crash", f"{os.path.basename(path)}: MuPDF or PDFium crashed")]
    child.join()
    return out


def main():
    files = sorted(glob.glob(os.path.join(sys.argv[1], "*.pdf")))
    counts = collections.Counter()
    with concurrent.futures.ThreadPoolExecutor(os.cpu_count()) as pool:
        for answers in pool.map(apart, files):
            for kind, what in answers:
                counts[kind] += 1
                if what:
                    print(f"{kind}: {what}")
    print(dict(counts))


multiprocessing.set_start_method("fork")
main()
