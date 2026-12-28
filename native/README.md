# The engine in Rust, an experiment

Can this engine be as fast in Rust as in Blood? This crate is a first answer. [hayro](https://github.com/LaurenzV/hayro)'s crates read the
file, its fonts and its images. Everything from "draw this shape" to the pixels is this project's way of drawing (`render/raster.blood`,
`stroke.blood`, `letters.blood`, clips, groups, blend modes, patterns and scaling), written again in Rust. Nothing uses it: the Rust crate and the
viewers still run the Blood engine.

## What it showed

A cloud VM with 4 cores, 2026-12-28, page 1 at 2 pixels per point, one thread, 3 rounds with the engines in random order, 206 files from ten test
suites we never tuned the Blood engine on. We did tune `native/` on these files, which favors it. The time of each over the time of the Blood engine, as a geometric mean
with a 95% interval; below 1 is faster:

| | native | hayro 0.10.0 |
| --- | --- | --- |
| Open the file | 0.89 (0.86 to 0.93) | 0.88 (0.85 to 0.91) |
| First draw of page 1 | 1.06 (1.02 to 1.10) | 1.53 (1.45 to 1.61) |
| Draw page 1 again | 0.81 (0.77 to 0.87) | 2.39 (2.18 to 2.63) |
| The first 20 pages | 1.03 (0.98 to 1.07) | 1.50 (1.41 to 1.57) |
| Peak memory | 1.06 (1.04 to 1.08) | 1.14 (1.11 to 1.17) |

- **Drawing** is as fast in Rust: a page drawn again takes less time. The first draw also reads fonts and pictures, which is hayro's code here, and
  a page of text loses under a millisecond there.
- **The slowest files** are worse than the mean says: the first draws of all files together take 3.3 s against 2.8 s. Two files, `hugemono.pdf` with a scan of 35,000 by
  35,000 pixels and `test_5001.pdf` with many wide pictures, are over 80% of that gap.
- **Size** of a stripped program that opens and draws: 5.5 MB, against 2.5 with the Blood engine. About 0.8 of it is fonts and character maps, which the Blood engine does without.
- **Pictures**: 190 of 210 first pages are within the benchmark's limit of the Blood engine's, against 184 for hayro. By its rule for a right page (two
  others agree) this gets 183, the Blood engine 184, hayro 179 and PDFium 193, with only these engines to compare.
- **Text** of 169 first pages that have any: 94.6% of the words are those of Poppler's `pdftotext -raw` in the mean file, against 93.4% with the Blood
  engine. Reading it takes the same time in both.

These are numbers from a virtual machine, for a decision and not for quoting.

## What is missing

Forms, annotations, editing, signatures, redaction and the rest of what `render/` does besides drawing and reading text; drawing on
several threads; system fonts for text without one (hayro brings its own); overprint; knockout groups. In the text, right-to-left lines stay in the
order they are drawn in, accents drawn apart from their letter stay apart, and boxes have the same height in every font.

## Try it

```sh
python3 native/prepare.py            # fetches hayro-interpret and applies hayro-interpret.patch
cargo test --manifest-path native/Cargo.toml
python3 bench/run.py --engines blood,hayro,pdfium,native --per-source 5 --rounds 3
```

`cargo run --release --example said -- 1 FILE` in `native/` prints the text of a page.

The patch blends CMYK from the 16 full mixes of ink, as `render/color.blood` does, works out a few colors of a CMYK profile without preparing a table for all,
leaves sRGB pictures as they are, makes very large scans smaller while they are still single bits, and passes on how far each letter moves the pen.
