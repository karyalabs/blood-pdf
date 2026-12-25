#!/usr/bin/env python3
"""Checks the comparison of two files on real ones: python3 tools/check_compare.py FOLDER

Each PDF in FOLDER is compared with itself, with a smaller copy that `blood-pdf edit` makes, which looks the same, with a copy that has a box
drawn on page 1, and with one that has a word taken out there. Prints a line for each answer that is not as expected, and the counts.
Needs pymupdf, the command line (`blood build cli.main -o blood-pdf`, its path in BLOOD_PDF) and
`cargo build --release --example compare` in rust/.
"""
import collections, concurrent.futures, glob, os, subprocess, sys, tempfile

import pymupdf

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
COMPARE = os.path.join(ROOT, "rust/target/release/examples/compare")
EDIT = os.environ.get("BLOOD_PDF", "blood-pdf")
pymupdf.TOOLS.mupdf_display_errors(False)


def compare(old, new):
    r = subprocess.run([COMPARE, old, new], capture_output=True, text=True, timeout=120)
    return r.returncode, r.stdout.splitlines()


def picture(path):
    return pymupdf.open(path)[0].get_pixmap().samples


def check(path):
    """Each check that was made, with what is wrong or None."""
    out = []
    name = os.path.basename(path)
    code, lines = compare(path, path)
    if code == 2:
        return [("not opened", None)]
    out.append(("with itself", None if code == 0 else f"{name}: differs from itself: {lines[:2]}"))
    with tempfile.TemporaryDirectory() as folder:
        copy = os.path.join(folder, "copy.pdf")
        if subprocess.run([EDIT, "edit", copy, "smaller", path], capture_output=True).returncode == 0:
            code, lines = compare(path, copy)
            out.append(("smaller copy", None if code == 0 else f"{name}: smaller copy: {len(lines)} differences: {lines[:3]}"))
        try:
            doc = pymupdf.open(path)
            if doc.needs_pass:
                return out
            page = doc[0]
            x, y = page.rect.width / 2, page.rect.height / 2
            page.draw_rect(pymupdf.Rect(x, y, x + 30, y + 20) * page.derotation_matrix, color=(1, 0, 0), fill=(0, 0.6, 0.2))
            doc.save(copy)
            code, lines = compare(path, copy)
            there = any(l.startswith("page 1:") and ("drawn" in l or "looks" in l) for l in lines)
            # Something else may lie over it.
            if there or picture(copy) != picture(path):
                out.append(("box drawn", None if there else f"{name}: a box was not seen"))
                out.append(("only the box", None if len(lines) <= 1 else f"{name}: {len(lines)} differences for a box: {lines[:4]}"))
            doc = pymupdf.open(path)
            page = doc[0]
            words = [w for w in page.get_text("words") if len(w[4]) > 3 and w[4].isascii()]
            if words:
                x0, y0, x1, y1, word = words[len(words) // 2][:5]
                before = page.get_text()
                page.add_redact_annot(pymupdf.Rect(x0 + 0.5, y0 + 2, x1 - 0.5, y1 - 2), fill=False)
                page.apply_redactions(images=0, graphics=0)
                doc.save(copy)
                # It takes nothing out of annotations and fields.
                if pymupdf.open(copy)[0].get_text() != before:
                    code, lines = compare(path, copy)
                    out.append(("word gone", None if code == 1 else f"{name}: {word!r} was not missed"))
        except Exception as e:
            out.append(("not edited", None))
    return out


def main():
    files = sorted(glob.glob(os.path.join(sys.argv[1], "*.pdf")))
    made, wrong = collections.Counter(), collections.Counter()
    with concurrent.futures.ProcessPoolExecutor() as pool:
        for checks in pool.map(check, files):
            for kind, fault in checks:
                made[kind] += 1
                if fault:
                    wrong[kind] += 1
                    print(fault[:300])
    print(", ".join(f"{kind}: {n - wrong[kind]} of {n}" for kind, n in made.items()))


if __name__ == "__main__":
    main()
