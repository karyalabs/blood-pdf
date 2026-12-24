#!/usr/bin/env python3
"""Scores the renderer against Poppler on the pdf.js and PDFBox test files.

    python3 tools/corpus.py fetch                     # into corpus/, which git ignores
    blood build cli.main -o blood-pdf
    python3 tools/corpus.py score --out after.json
    python3 tools/corpus.py score --out after.json --against before.json

    python3 tools/corpus.py text --out text.json      # words, against pdftotext

A page's score is the share of its pixels with any channel more than 32 levels from Poppler's.
A page's text score is the share of pdftotext's words that ours has.
Needs git, pdftoppm and pdftotext (Poppler) and numpy.
"""
import argparse, collections, concurrent.futures, json, os, pathlib, re, subprocess, sys, tempfile, unicodedata

import numpy as np

# Pinned, so that scores from different days compare.
SOURCES = {
    "pdfjs": ("https://github.com/mozilla/pdf.js", "8b034f23759af5fa3b9e6d86d46a109be2c72d13", "test/pdfs"),
    "pdfbox": ("https://github.com/apache/pdfbox", "a65601e338e67cd9fad5c436e5804cffece38b96", "pdfbox/src/test/resources"),
}
LEVELS = 32
BANDS = [0.001, 0.01, 0.05]


def fetch(root):
    for name, (url, commit, folder) in SOURCES.items():
        repo = root / name
        git = ["git", "-C", str(repo)]
        if not repo.exists():
            subprocess.run(["git", "init", "-q", str(repo)], check=True)
            subprocess.run([*git, "remote", "add", "origin", url], check=True)
            subprocess.run([*git, "sparse-checkout", "set", folder], check=True)
        subprocess.run([*git, "fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", commit], check=True)
        subprocess.run([*git, "checkout", "-q", "FETCH_HEAD"], check=True)
        print(name, len(list(repo.rglob("*.pdf"))), "files")


def read_ppm(path):
    data = path.read_bytes()
    magic, width, height, _ = data.split(maxsplit=4)[:4]
    assert magic == b"P6"
    w, h = int(width), int(height)
    return np.frombuffer(data, np.uint8, w * h * 3, len(data) - w * h * 3).reshape(h, w, 3)


def run(cmd, timeout):
    """Returns (exit code or None on timeout, last line of stderr)."""
    try:
        r = subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, timeout=timeout)
    except subprocess.TimeoutExpired:
        return None, "timeout"
    lines = r.stderr.decode("utf-8", "replace").strip().splitlines()
    return r.returncode, lines[-1] if lines else ""


def score_page(binary, pdf, page, scale, timeout):
    with tempfile.TemporaryDirectory() as tmp:
        ours, ref = pathlib.Path(tmp, "ours.ppm"), pathlib.Path(tmp, "ref")
        poppler = ["pdftoppm", "-cropbox", "-r", str(72 * scale), "-f", str(page), "-l", str(page), "-singlefile"]
        run([*poppler, str(pdf), str(ref)], timeout)
        ref = ref.with_suffix(".ppm")
        code, note = run([binary, str(pdf), str(page), str(scale), str(ours)], timeout)
        if not ref.exists():
            # Poppler has no page to compare with; ours may still not crash.
            return {"status": "no reference" if code in (0, 1) else "crash", "note": note}
        if code is None:
            return {"status": "timeout"}
        if code == 1:
            return {"status": "refused", "note": note}
        if code != 0:
            return {"status": "crash", "note": note}
        a, b = read_ppm(ours), read_ppm(ref)
        # The two may round a page's size differently by a pixel.
        if abs(a.shape[0] - b.shape[0]) > 1 or abs(a.shape[1] - b.shape[1]) > 1:
            return {"status": "wrong size", "note": f"{a.shape[1]}x{a.shape[0]}, not {b.shape[1]}x{b.shape[0]}"}
        h, w = min(a.shape[0], b.shape[0]), min(a.shape[1], b.shape[1])
        a, b = a[:h, :w], b[:h, :w]
        off = (np.maximum(a, b) - np.minimum(a, b)).max(axis=2) > LEVELS
        return {"status": "drawn", "off": round(float(off.mean()), 6)}


def score(args):
    files = sorted(args.root.rglob("*.pdf"))
    if not files:
        sys.exit(f"no PDFs under {args.root}; run `tools/corpus.py fetch` first")
    binary = str(pathlib.Path(args.bin).resolve())
    with concurrent.futures.ThreadPoolExecutor(os.cpu_count()) as pool:
        jobs = {str(f.relative_to(args.root)): pool.submit(score_page, binary, f, args.page, args.scale, args.timeout) for f in files}
        results = {name: job.result() for name, job in jobs.items()}
    report = {"page": args.page, "scale": args.scale, "files": results}
    if args.out:
        pathlib.Path(args.out).write_text(json.dumps(report, indent=1) + "\n")

    counts = collections.Counter(r["status"] for r in results.values())
    print(f"{len(results)} files, page {args.page} at {args.scale}x")
    for status, n in counts.most_common():
        print(f"  {n:5} {status}")
    drawn = [r["off"] for r in results.values() if r["status"] == "drawn"]
    for band in BANDS:
        print(f"  {sum(o <= band for o in drawn):5} within {band:.1%} of Poppler")
    reasons = collections.Counter(re.sub(r"\d+", "N", r["note"]) for r in results.values() if r["status"] == "refused")
    for note, n in reasons.most_common(12):
        print(f"  {n:5} refused: {note}")

    if args.against:
        before = json.loads(pathlib.Path(args.against).read_text())
        if (before["page"], before["scale"]) != (args.page, args.scale):
            sys.exit(f"{args.against} scored another page or scale")
        rank = lambda r: r["off"] if r["status"] == "drawn" else 2.0
        both = [(rank(results[n]) - rank(before["files"][n]), n) for n in results if n in before["files"]]
        worse = sorted((m for m in both if m[0] > 0.0005), reverse=True)
        print(f"against {args.against}: {sum(d < -0.0005 for d, _ in both)} better, {len(worse)} worse")
        for _, n in worse[:20]:
            print(f"  worse: {n}: {before['files'][n]} -> {results[n]}")


def words(text):
    # Ligatures and other compatibility forms count as the letters they stand for.
    return collections.Counter(unicodedata.normalize("NFKC", text).split())


def read_text(cmd, timeout):
    try:
        r = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=timeout)
    except subprocess.TimeoutExpired:
        return None, ""
    return r.returncode, r.stdout.decode("utf-8", "replace")


def text_page(binary, pdf, page, timeout):
    code, theirs = read_text(["pdftotext", "-raw", "-nopgbrk", "-f", str(page), "-l", str(page), str(pdf), "-"], timeout)
    ours_code, ours = read_text([binary, str(pdf), str(page), "text"], timeout)
    if ours_code not in (0, 1):
        return {"status": "timeout" if ours_code is None else "crash"}
    if code != 0 or ours_code != 0:
        return {"status": "refused"}
    want, got = words(theirs), words(ours)
    return {"status": "read", "words": want.total(), "ours": got.total(), "both": (want & got).total()}


def text(args):
    files = sorted(args.root.rglob("*.pdf"))
    if not files:
        sys.exit(f"no PDFs under {args.root}; run `tools/corpus.py fetch` first")
    binary = str(pathlib.Path(args.bin).resolve())
    with concurrent.futures.ThreadPoolExecutor(os.cpu_count()) as pool:
        jobs = {str(f.relative_to(args.root)): pool.submit(text_page, binary, f, args.page, args.timeout) for f in files}
        results = {name: job.result() for name, job in jobs.items()}
    if args.out:
        pathlib.Path(args.out).write_text(json.dumps({"page": args.page, "files": results}, indent=1) + "\n")
    for status, n in collections.Counter(r["status"] for r in results.values()).most_common():
        print(f"  {n:5} {status}")
    share = {n: r["both"] / r["words"] for n, r in results.items() if r.get("words")}
    print(f"  {len(share):5} with text; {sum(s >= 0.99 for s in share.values())} have 99% of its words, {sum(s >= 0.9 for s in share.values())} have 90%")
    for n in sorted(share, key=lambda n: results[n]["both"] - results[n]["words"])[:20]:
        print(f"  missing: {n}: {results[n]['words'] - results[n]['both']} of {results[n]['words']} words")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--root", type=pathlib.Path, default=pathlib.Path(__file__).resolve().parent.parent / "corpus")
    sub = p.add_subparsers(dest="cmd", required=True)
    sub.add_parser("fetch")
    for name in ("score", "text"):
        s = sub.add_parser(name)
        s.add_argument("--bin", default="./blood-pdf")
        s.add_argument("--out")
        s.add_argument("--page", type=int, default=1)
        s.add_argument("--timeout", type=float, default=20)
        if name == "score":
            s.add_argument("--against")
            s.add_argument("--scale", type=float, default=1.0)
    args = p.parse_args()
    {"fetch": lambda a: fetch(a.root), "score": score, "text": text}[args.cmd](args)


if __name__ == "__main__":
    main()
