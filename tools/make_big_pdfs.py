#!/usr/bin/env python3
"""Writes large PDFs to measure opening, late pages, text and memory: `make_big_pdfs.py OUT [CORPUS]`.

book.pdf     5,000 pages of text, a classic table and a balanced page tree
packed.pdf   the same pages in object streams, with a compressed table
flat.pdf     50,000 short pages under a single node
scans.pdf    1,500 pages of one JPEG each, about 700 MB
mixed.pdf    real pages: the files of CORPUS (tools/corpus.py fetch) joined, about 2,300 pages

MuPDF writes book, packed and mixed, and this script the others. No code in render/ knows any of them.
Needs pymupdf, numpy and Pillow.
"""
import concurrent.futures, io, multiprocessing, pathlib, queue, random, sys, zlib


def write(path, objects, root):
    """`objects` yields each body in turn, numbered from 1."""
    with open(path, "wb") as f:
        f.write(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n")
        at = []
        for n, body in enumerate(objects, 1):
            at.append(f.tell())
            f.write(b"%d 0 obj\n" % n + body + b"\nendobj\n")
        xref = f.tell()
        f.write(b"xref\n0 %d\n0000000000 65535 f \n" % (len(at) + 1))
        f.write(b"".join(b"%010d 00000 n \n" % a for a in at))
        f.write(b"trailer\n<</Size %d/Root %d 0 R>>\nstartxref\n%d\n%%%%EOF\n" % (len(at) + 1, root, xref))


def stream(data, extra=b"", pack=True):
    if pack:
        data, extra = zlib.compress(data), extra + b"/Filter/FlateDecode"
    return b"<<%s/Length %d>>\nstream\n" % (extra, len(data)) + data + b"\nendstream"


def flat(path, pages):
    def objects():
        yield b"<</Type/Catalog/Pages 2 0 R>>"
        yield b"<</Type/Pages/MediaBox[0 0 595 842]/Resources<</Font<</F 3 0 R>>>>/Count %d/Kids[%s]>>" % (
            pages, b" ".join(b"%d 0 R" % (4 + 2 * i) for i in range(pages)))
        yield b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>"
        for i in range(pages):
            yield b"<</Type/Page/Parent 2 0 R/Contents %d 0 R>>" % (5 + 2 * i)
            yield stream(b"BT /F 24 Tf 72 700 Td (Page %d of a long list) Tj ET" % (i + 1), pack=False)
    write(path, objects(), 1)


def scans(path, pages):
    import numpy as np
    from PIL import Image
    rng = np.random.default_rng(1)
    paper = []
    for _ in range(8):
        soft = Image.fromarray(rng.integers(0, 256, (440, 310, 3), np.uint8)).resize((1240, 1754), Image.BICUBIC)
        out = io.BytesIO()
        soft.save(out, "JPEG", quality=48)
        paper.append(out.getvalue())
    def objects():
        yield b"<</Type/Catalog/Pages 2 0 R>>"
        yield b"<</Type/Pages/MediaBox[0 0 595 842]/Count %d/Kids[%s]>>" % (pages, b" ".join(b"%d 0 R" % (3 + 3 * i) for i in range(pages)))
        for i in range(pages):
            yield b"<</Type/Page/Parent 2 0 R/Contents %d 0 R/Resources<</XObject<</I %d 0 R>>>>>>" % (4 + 3 * i, 5 + 3 * i)
            yield stream(b"595 0 0 842 0 0 cm /I Do")
            yield stream(paper[i % 8], b"/Type/XObject/Subtype/Image/Width 1240/Height 1754/BitsPerComponent 8/ColorSpace/DeviceRGB/Filter/DCTDecode", pack=False)
    write(path, objects(), 1)


def book(out, pages):
    import pymupdf
    random.seed(1)
    stems = "".join(random.choice("abcdefghilmnoprstuvw") for _ in range(9000))
    words = [stems[i:i + random.randint(2, 10)] for i in range(0, 8000, 2)]
    doc = pymupdf.open()
    for n in range(pages):
        page = doc.new_page()
        writer = {f: pymupdf.TextWriter(page.rect) for f in ("hebo", "tiro")}
        for line in range(52):
            text = " ".join(random.choice(words) for _ in range(12)) + f" {n + 1}.{line}"
            writer["hebo" if line % 13 == 0 else "tiro"].append((50, 60 + line * 14), text, font=FONTS["hebo" if line % 13 == 0 else "tiro"], fontsize=9.5)
        for w in writer.values():
            w.write_text(page)
    doc.set_toc([[1, f"Chapter {i + 1}", i * 20 + 1] for i in range(pages // 20)])
    doc.save(out / "book.pdf", garbage=1, deflate=True)
    doc.save(out / "packed.pdf", garbage=1, deflate=True, use_objstms=1)


def cleaned(f, out):
    import pymupdf
    pymupdf.TOOLS.mupdf_display_errors(False)
    try:
        with pymupdf.open(f) as one:
            if not one.needs_pass and 0 < len(one) <= 400:
                doc = pymupdf.open()
                doc.insert_pdf(one, annots=False, widgets=False)
                out.put(doc.tobytes(garbage=1, deflate=True))
    except Exception:
        pass


def clean_in_time(f):
    # MuPDF never comes back from a few of them.
    out = multiprocessing.Queue()
    work = multiprocessing.Process(target=cleaned, args=(f, out))
    work.start()
    try:
        return out.get(timeout=4)
    except queue.Empty:
        return None
    finally:
        work.kill()
        work.join()


def mixed(path, corpus, most):
    import pymupdf
    pymupdf.TOOLS.mupdf_display_errors(False)
    doc = pymupdf.open()
    files = [f for f in sorted(pathlib.Path(corpus).rglob("*.pdf")) if f.stat().st_size < 3_000_000]
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        for data in pool.map(clean_in_time, files):
            if data and len(doc) < most:
                doc.insert_pdf(pymupdf.open("pdf", data))
    doc.save(path, garbage=1, deflate=True, use_objstms=1)


if __name__ == "__main__":
    import pymupdf
    FONTS = {name: pymupdf.Font(name) for name in ("hebo", "tiro")}
    out = pathlib.Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    jobs = {"flat": lambda: flat(out / "flat.pdf", 50_000), "scans": lambda: scans(out / "scans.pdf", 1_500), "book": lambda: book(out, 5_000)}
    if len(sys.argv) > 2:
        jobs["mixed"] = lambda: mixed(out / "mixed.pdf", sys.argv[2], 6_000)
    made = [multiprocessing.get_context("fork").Process(target=j) for j in jobs.values()]
    [p.start() for p in made]
    [p.join() for p in made]
