"""Saves the font programs embedded in PDFs, one file for each distinct font.

Needs `pip install pikepdf`. Never commit what it writes.

usage: python3 tools/extract_fonts.py PDF_OR_FOLDER... OUT_FOLDER
"""
import hashlib
import pathlib
import sys
from concurrent.futures import ProcessPoolExecutor

import pikepdf

EXTENSIONS = {"/FontFile": "pfb", "/FontFile2": "ttf", "/FontFile3": "cff"}


def fonts_in(path):
    found = []
    try:
        with pikepdf.open(path) as pdf:
            for obj in pdf.objects:
                if not isinstance(obj, pikepdf.Dictionary):
                    continue
                for key, ext in EXTENSIONS.items():
                    if key in obj:
                        try:
                            found.append((ext, obj[key].read_bytes()))
                        except Exception:  # a damaged stream costs one font
                            pass
    except Exception as e:  # encrypted or broken test files
        print(f"skip {path.name}: {type(e).__name__}", file=sys.stderr)
    return path.stem, found


def main():
    *sources, out = map(pathlib.Path, sys.argv[1:])
    out.mkdir(parents=True, exist_ok=True)
    pdfs = [p for s in sources for p in (sorted(s.rglob("*.pdf")) if s.is_dir() else [s])]
    seen = set()
    with ProcessPoolExecutor() as pool:
        for stem, found in pool.map(fonts_in, pdfs, chunksize=8):
            for ext, data in found:
                digest = hashlib.sha256(data).hexdigest()[:12]
                if data and digest not in seen:
                    seen.add(digest)
                    (out / f"{stem[:40]}-{digest}.{ext}").write_bytes(data)
    print(f"{len(seen)} fonts from {len(pdfs)} PDFs")


if __name__ == "__main__":
    main()
