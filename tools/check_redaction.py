#!/usr/bin/env python3
"""Tries to get back what `karya-pdf edit ... redact=` took out, with other programs.

    blood build cli.main -o karya-pdf
    python3 tools/check_redaction.py [--every N] [--from K] FOLDER...

On page 1 of each PDF a stretch of text, or the middle of a page without any, is taken out and not painted over. Then MuPDF and PDFium
may find no letter in that area, whether it shows or not; words that stood only there may not be anywhere in the unpacked file; the area
has to be flat when drawn; and what lies around it has to look as before, to both of them, save
for letters that reach into it, which go as a whole. Needs pypdfium2, pymupdf and numpy.
"""
import argparse, collections, concurrent.futures, io, os, pathlib, random, re, subprocess, sys, tempfile

import numpy as np

SCALE = 1.5
# MuPDF takes minutes to draw the original.
TOO_SLOW = {"tiling-pattern-tiny-steps-large.pdf"}


def mupdf_letters(m, data, password=""):
    """Every letter on page 1 as shown, with its middle and height."""
    d = m.open(stream=data, filetype="pdf")
    if d.needs_pass and not d.authenticate(password): raise ValueError("password")
    page = d[0]
    out = []
    flags = m.TEXT_PRESERVE_WHITESPACE | m.TEXT_PRESERVE_LIGATURES
    for block in page.get_text("rawdict", flags=flags, clip=m.INFINITE_RECT())["blocks"]:
        for line in block.get("lines", []):
            for span in line["spans"]:
                for c in span["chars"]:
                    r = m.Rect(c["bbox"]) * page.rotation_matrix
                    r.normalize()
                    out.append((c["c"], r))
    return page, out


def pdfium_letters(p, data, area):
    d = p.PdfDocument(data)
    page = d[0]
    t = page.get_textpage()
    out = []
    w, h = page.get_size()
    if page.get_rotation() or page.get_cropbox() != (0, 0, w, h): return out
    for i in range(t.count_chars()):
        x0, y0, x1, y1 = t.get_charbox(i)
        x, y = (x0 + x1) / 2, h - (y0 + y1) / 2
        # The lower part of a letter does not count: areas may just touch it.
        if x1 > x0 and area[0] + 1 < x < area[2] - 1 and area[1] + 1 < y < area[3] - 1: out.append(t.get_text_range(i, 1))
    return [c for c in out if c.strip()]


def draw(m, data, password="", page=0):
    d = m.open(stream=data, filetype="pdf")
    if d.needs_pass: d.authenticate(password)
    if page >= len(d): return None
    s = d[page].get_pixmap(matrix=m.Matrix(SCALE, SCALE), annots=False)
    return np.frombuffer(s.samples, np.uint8).reshape(s.h, s.w, s.n).astype(np.int16)


def draw_pdfium(data):
    """Page 1 as PDFium draws it, in a process of its own, since some files crash it. None when they do."""
    run = subprocess.run([sys.executable, __file__, "--draw"], input=data, capture_output=True)
    if run.returncode: return None
    return np.load(io.BytesIO(run.stdout))


def draw_here():
    import pypdfium2 as p
    d = p.PdfDocument(sys.stdin.buffer.read())
    page = d[0]
    picture = page.render(scale=SCALE, may_draw_forms=False, draw_annots=False)
    out = picture.to_numpy()[:, :, :3].astype(np.int16)
    buffer = io.BytesIO()
    np.save(buffer, out)
    for x in (picture, page, d): x.close()
    sys.stdout.buffer.write(buffer.getvalue())


def unpacked(m, data):
    """All that the file holds, without what belongs to its fonts and color profiles, and without annotations, which stay where they show."""
    d = m.open(stream=data, filetype="pdf")
    out, skip = [], set()
    texts = []
    for x in range(1, d.xref_length()):
        # Not every number has to be in use.
        try: texts.append(d.xref_object(x))
        except Exception: texts.append("null")
    for t in texts: skip.update(int(x) for x in re.findall(r"/FontFile[23]? (\d+) 0 R|/ICCBased (\d+) 0 R", t) for x in x if x)
    for x, t in enumerate(texts, 1):
        if x in skip or "/Type/Font" in t.replace(" ", "") or "/Rect" in t: continue
        out.append(re.sub(r"/[^\s()<>\[\]{}/%]+", " ", t).encode("utf-8", "replace"))
        if d.xref_is_stream(x):
            try: out.append(d.xref_stream(x) or b"")
            except Exception: pass
    return b"\n".join(out)


def words_of(text): return set(re.findall(r"[A-Za-z0-9]{5,}", text))


def check(binary, path):
    import pymupdf as m, pypdfium2 as p
    m.TOOLS.mupdf_display_errors(False)
    m.TOOLS.mupdf_display_warnings(False)
    data = path.read_bytes()
    faults = []
    try:
        page, letters = mupdf_letters(m, data)
        before = draw(m, data)
        second = draw(m, data, page=1)
        w, h = page.rect.width, page.rect.height
    except Exception as e:
        return path.name, "skipped", str(e)[:60]
    dice = random.Random(path.name)
    seen = [(c, r) for c, r in letters if c.strip() and r.x0 > 2 and r.y0 > 2 and r.x1 < w - 2 and r.y1 < h - 2 and r.width > 1]
    if seen:
        _, r = dice.choice(seen)
        area = [r.x0 - dice.uniform(5, 120), r.y0 - dice.choice([0, 0, 30]), r.x1 + dice.uniform(5, 120), r.y1 + dice.choice([0, 0, 30])]
    else:
        area = [w * 0.35, h * 0.35, w * 0.65, h * 0.6]
    # MuPDF counts in the page's own unit, where it has one.
    unit = float(page.parent.xref_get_key(page.xref, "UserUnit")[1].replace("null", "1"))
    asked = [round(v / unit, 2) for v in area]
    with tempfile.TemporaryDirectory() as tmp:
        out = os.path.join(tmp, "out.pdf")
        try: run = subprocess.run([binary, "edit", out, "unlock", "cover=none", "redact=1:" + ",".join(map(str, asked)), str(path)], capture_output=True, text=True, timeout=60)
        except subprocess.TimeoutExpired: return path.name, "FAULT", "timeout"
        if run.returncode: return path.name, "refused", run.stderr.strip()[-90:]
        new = open(out, "rb").read()
        plain = unpacked(m, new)
    try:
        _, left = mupdf_letters(m, new)
        after = draw(m, new)
        if second is not None and (np.abs(draw(m, new, page=1) - second) > 40).sum() > 400: faults.append("page 2 changed")
        # Half a letter's height above and below its middle belongs to it.
        inside = [c for c, r in left if c.strip() and c != "\ufffd" and area[0] + 1 < (r.x0 + r.x1) / 2 < area[2] - 1 and area[1] + r.height * 0.3 < (r.y0 + r.y1) / 2 < area[3] - r.height * 0.3]
        if inside: faults.append("MuPDF reads " + "".join(inside)[:30])
        inside = pdfium_letters(p, new, area)
        if inside: faults.append("PDFium reads " + "".join(inside)[:30])
    except Exception as e:
        return path.name, "FAULT", "unreadable: " + str(e)[:60]
    was, now = "".join(c for c, _ in letters), "".join(c for c, _ in left)
    gone = words_of(was) - words_of(now)
    # Words of which a part stays are not gone.
    gone = {g for g in gone if g not in now}
    d = m.open(stream=data, filetype="pdf")
    others = "".join(d[i].get_text() for i in range(1, min(len(d), 200)))
    for word in sorted(gone):
        if word in others: continue
        for form in (word.encode(), word.encode("utf-16-be"), word.encode().hex().encode(), word.encode("utf-16-be").hex().encode()):
            if form in plain: faults.append(f"file holds {word}"); break
    if after.shape != before.shape: faults.append("other size")
    else:
        y0, y1, x0, x1 = [max(0, int(v * SCALE)) for v in (area[1], area[3], area[0], area[2])]
        mark = np.zeros(before.shape[:2], bool)
        mark[max(0, y0 - 3):y1 + 4, max(0, x0 - 3):x1 + 4] = True
        for _, r in letters:
            # Letters that reach into the area go as a whole.
            if r.x1 > area[0] and r.x0 < area[2] and r.y1 > area[1] and r.y0 < area[3]:
                mark[max(0, int(r.y0 * SCALE) - 4):max(0, int(r.y1 * SCALE) + 5), max(0, int(r.x0 * SCALE) - 4):max(0, int(r.x1 * SCALE) + 5)] = True
        diff = int(((np.abs(after - before).max(axis=2) > 40) & ~mark).sum())
        if diff > 400:
            # MuPDF may not have read the original as it should.
            a, b = draw_pdfium(data), draw_pdfium(new)
            if a is not None and b is not None and a.shape == b.shape == mark.shape + (3,): diff = min(diff, int(((np.abs(a - b).max(axis=2) > 40) & ~mark).sum()))
        if diff > 400: faults.append(f"{diff} pixels around it changed")
        core = after[y0 + 6:y1 - 5, x0 + 3:x1 - 2]
        if core.size:
            steps = (np.abs(np.diff(core, axis=1)).max(axis=2) > 24).sum()
            if steps > 6: faults.append(f"{steps} edges left in it")
    return path.name, "FAULT" if faults else "ok", "; ".join(faults) + (f"  {area}" if faults else "")


def main():
    a = argparse.ArgumentParser()
    a.add_argument("folders", nargs="+")
    a.add_argument("--binary", default="./karya-pdf")
    a.add_argument("--every", type=int, default=1)
    a.add_argument("--from", type=int, default=0, dest="start")
    a = a.parse_args()
    files = sorted(f for d in a.folders for f in ([pathlib.Path(d)] if os.path.isfile(d) else pathlib.Path(d).rglob("*.pdf")) if f.name not in TOO_SLOW)[a.start::a.every]
    tally = collections.Counter()
    with concurrent.futures.ProcessPoolExecutor() as pool:
        jobs = {pool.submit(check, a.binary, f): f for f in files}
        for job in concurrent.futures.as_completed(jobs):
            try: name, verdict, why = job.result()
            except Exception as e: name, verdict, why = jobs[job].name, "FAULT", repr(e)[:90]
            tally[verdict] += 1
            if verdict != "ok": print(f"{verdict:8} {name}: {why}")
    print(dict(tally))
    sys.exit(bool(tally["FAULT"]))


if __name__ == "__main__": draw_here() if sys.argv[1:] == ["--draw"] else main()
