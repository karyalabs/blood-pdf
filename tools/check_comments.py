#!/usr/bin/env python3
"""Checks comments as XFDF on real files: python3 tools/check_comments.py FOLDER

The comments of each PDF in FOLDER go out to a file. What Python's own XML reader finds there must lie where the PDF itself says, as MuPDF reads its objects.
Then they go into a copy of the PDF without any, and that copy must give the same file again. Prints a line for each fault, then counts.
Needs pymupdf and `cargo build --release --example comments` in rust/.
"""
import collections, concurrent.futures, glob, os, re, subprocess, sys, tempfile
import xml.etree.ElementTree as ET

import pymupdf

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RUN = os.path.join(ROOT, "rust/target/release/examples/comments")
NS = "{http://ns.adobe.com/xfdf/}"
SUBTYPES = {"Text": "text", "Square": "square", "Circle": "circle", "PolyLine": "polyline", "StrikeOut": "strikeout", "FreeText": "freetext"}
PLACES = {"QuadPoints": "coords", "L": "start end", "Vertices": "vertices"}
pymupdf.TOOLS.mupdf_display_errors(False)


def run(*args):
    r = subprocess.run([RUN, *args], capture_output=True, text=True, timeout=60)
    return r.stdout.strip().split("\t") if r.returncode == 0 else ["fault", r.stderr[-200:]]


def numbers(s):
    return [float(v) for v in re.findall(r"[-+]?(?:\d+\.?\d*|\.\d+)", s or "")]


def near(a, b, slack=0.02):
    return len(a) == len(b) and all(abs(x - y) <= slack for x, y in zip(a, b))


def places(path):
    """For each page, what each comment's own object says of its kind and place."""
    doc = pymupdf.open(path)
    out = []
    for page in doc:
        for xref, *_ in page.annot_xrefs():
            kind = doc.xref_get_key(xref, "Subtype")[1].lstrip("/")
            r = numbers(doc.xref_get_key(xref, "Rect")[1])
            if len(r) != 4:
                continue
            rect = [min(r[0], r[2]), min(r[1], r[3]), max(r[0], r[2]), max(r[1], r[3])]
            more = {k: numbers(doc.xref_get_key(xref, k)[1]) for k in PLACES}
            out.append((page.number, SUBTYPES.get(kind, kind.lower()), rect, more))
    return out


def wrong_places(path, xfdf):
    known = places(path)
    for e in ET.parse(xfdf).getroot().find(NS + "annots"):
        tag, page, rect = e.tag.removeprefix(NS), int(e.get("page")), numbers(e.get("rect"))
        same = [k for k in known if k[0] == page and k[1] == tag and near(k[2], rect)]
        if not same:
            yield f"{tag} on page {page + 1} at {rect}"
            continue
        said = {"QuadPoints": numbers(e.get("coords")), "L": numbers(e.get("start")) + numbers(e.get("end")), "Vertices": numbers(e.findtext(NS + "vertices"))}
        for key, v in said.items():
            if v and not any(near(k[3][key], v) for k in same):
                yield f"{tag} on page {page + 1}: {key} {v[:8]}"


def plain(xfdf):
    """The file without the names, which differ in each copy, and without the boxes that follow from other points."""
    names = {}
    text = open(xfdf, encoding="utf-8").read()
    text = re.sub(r'(<(?:highlight|underline|squiggly|strikeout|line|polygon|polyline|ink) page="\d+") rect="[^"]*"', r"\1", text)
    return re.sub(r"blood-pdf-\d+-\d+", lambda m: str(names.setdefault(m[0], len(names))), text).split("\n")


def check(path):
    name = os.path.basename(path)
    with tempfile.TemporaryDirectory() as folder:
        first, bare, copy, second = (os.path.join(folder, f) for f in ("a.xfdf", "bare.pdf", "copy.pdf", "b.xfdf"))
        w = run("export", path, first)
        if w[0] in ("closed", "fault"):
            return [("file not opened" if w[0] == "closed" else "fault", f"{name}: {w[1]}" if w[0] == "fault" else None)]
        if w[0] == "0":
            return [("without comments", None)]
        out = [("files", None)] + [("comments", None)] * int(w[0]) + [("left out", None)] * int(w[1])
        try:
            wrong = list(wrong_places(path, first))
        except ET.ParseError as e:
            return out + [("fault", f"{name}: no XML: {e}")]
        except Exception as e:
            wrong = []
            out.append(("MuPDF cannot say", None))
        out += [("place differs", f"{name}: {what}") for what in wrong]
        try:
            doc = pymupdf.open(path)
            if doc.needs_pass or doc.is_encrypted:
                return out
            for page in doc:
                doc.xref_set_key(page.xref, "Annots", "[]")
            doc.save(bare)
        except Exception:
            return out + [("no copy without comments", None)]
        if run("export", bare, second)[0] != "0":
            return out + [("no copy without comments", None)]
        got = run("import", bare, first, copy)
        if got[0] != w[0]:
            return out + [("not all came in", f"{name}: {w[0]} out, {got} in")]
        run("export", copy, second)
        a, b = plain(first), plain(second)
        same = a == b
        differ = next((f"{x[:300]}\n    {y[:300]}" for x, y in zip(a, b) if x != y), f"{len(a)} and {len(b)} lines")
        return out + [("same again", None) if same else ("differs after", f"{name}: {differ}")]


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
