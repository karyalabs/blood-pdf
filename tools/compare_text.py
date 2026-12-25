#!/usr/bin/env python3
"""Compares the text of page 1 of every corpus file with what PDFium, MuPDF and pdftotext read.

    pip install pypdfium2 pymupdf rapidfuzz
    python3 tools/compare_text.py --bin ./blood-pdf --out text.json

No reader is taken for the truth. For each file and each reader it reports
- words: the share of the words that at least two of the OTHER readers have and this one has too
- order: how alike its sequence of words is to each of the others', on average (longest common
  subsequence, 1.0 when they are the same)
Files where fewer than two of the readers find 5 words are left out, and so are files a reader cannot open.
"""
import argparse, collections, concurrent.futures, json, os, pathlib, subprocess, sys, unicodedata

from rapidfuzz.distance import Indel

READERS = ["ours", "pdftotext", "pdfium", "mupdf"]


def words(text):
    text = unicodedata.normalize("NFKC", text.replace("\xad\n", "").replace("\ufffe", "-").replace("\x02", "-"))
    return text.split()


def child(reader, pdf, page):
    """Prints the page's text as the library reads it. Runs in a process of its own, as a library may crash."""
    if reader == "pdfium":
        import pypdfium2
        text = pypdfium2.PdfDocument(pdf)[page - 1].get_textpage().get_text_bounded()
    else:
        import pymupdf
        pymupdf.TOOLS.mupdf_display_errors(False)
        text = pymupdf.open(pdf)[page - 1].get_text("text")
    sys.stdout.buffer.write(text.encode("utf-8", "replace"))


def read(reader, binary, pdf, page, timeout):
    cmd = {
        "ours": [binary, pdf, str(page), "text"],
        "pdftotext": ["pdftotext", "-nopgbrk", "-f", str(page), "-l", str(page), pdf, "-"],
    }.get(reader, [sys.executable, __file__, "--child", reader, pdf, str(page)])
    try:
        r = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=timeout)
    except subprocess.TimeoutExpired:
        return None
    return words(r.stdout.decode("utf-8", "replace")) if r.returncode == 0 else None


def compare(binary, pdf, page, timeout, known):
    # The other readers do not change between runs.
    others = known or {r: read(r, binary, str(pdf), page, timeout) for r in READERS[1:]}
    got = {"ours": read("ours", binary, str(pdf), page, timeout), **others}
    return others, scores(got)


def scores(got):
    if any(v is None for v in got.values()) or sum(len(v) >= 5 for v in got.values()) < 2:
        return None
    bags = {r: collections.Counter(v) for r, v in got.items()}
    out = {}
    for r in READERS:
        others = [o for o in READERS if o != r]
        # Words that two or more of the others agree on.
        agreed = (bags[others[0]] & bags[others[1]]) | (bags[others[0]] & bags[others[2]]) | (bags[others[1]] & bags[others[2]])
        n = agreed.total()
        alike = [Indel.normalized_similarity(got[r], got[o]) for o in others]
        out[r] = {"words": (agreed & bags[r]).total() / n if n else 1.0, "order": sum(alike) / len(alike), "count": len(got[r])}
    return out


def main():
    if sys.argv[1:2] == ["--child"]:
        return child(sys.argv[2], sys.argv[3], int(sys.argv[4]))
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--root", type=pathlib.Path, default=pathlib.Path(__file__).resolve().parent.parent / "corpus")
    p.add_argument("--bin", default="./blood-pdf")
    p.add_argument("--page", type=int, default=1)
    p.add_argument("--timeout", type=float, default=20)
    p.add_argument("--out")
    p.add_argument("--cache", type=pathlib.Path, help="keeps what the other readers read, for the next run")
    a = p.parse_args()
    binary = str(pathlib.Path(a.bin).resolve())
    files = sorted(a.root.rglob("*.pdf"))
    known = json.loads(a.cache.read_text()) if a.cache and a.cache.exists() else {}
    with concurrent.futures.ThreadPoolExecutor(os.cpu_count()) as pool:
        jobs = {str(f.relative_to(a.root)): pool.submit(compare, binary, f, a.page, a.timeout, known.get(str(f.relative_to(a.root)))) for f in files}
        done = {n: j.result() for n, j in jobs.items()}
    results = {n: r for n, (_, r) in done.items() if r}
    if a.cache:
        a.cache.write_text(json.dumps({n: o for n, (o, _) in done.items()}))
    if a.out:
        pathlib.Path(a.out).write_text(json.dumps(results, indent=1) + "\n")
    print(f"{len(results)} of {len(files)} files compared, page {a.page}")
    print(f"{'':10} {'words':>7} {'order':>7}   files with 99% of the words, with order above 0.95")
    for r in READERS:
        ws, os_ = [f[r]["words"] for f in results.values()], [f[r]["order"] for f in results.values()]
        print(f"{r:10} {sum(ws) / len(ws):7.2%} {sum(os_) / len(os_):7.2%}   {sum(w >= 0.99 for w in ws)}, {sum(o > 0.95 for o in os_)}")


if __name__ == "__main__":
    main()
