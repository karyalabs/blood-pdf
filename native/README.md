# The engine in Rust, an experiment

Can this engine be as fast in Rust as in Blood? This crate is a first answer. [hayro](https://github.com/LaurenzV/hayro)'s crates read the
file, its fonts and its images. Everything from "draw this shape" to the pixels is this project's way of drawing (`render/raster.blood`,
`stroke.blood`, `letters.blood`, clips, groups, blend modes, patterns and scaling), written again in Rust. Nothing uses it: the Rust crate and the
viewers still run the Blood engine.

## What it showed

A cloud VM with 4 cores, 2026-12-28, page 1 at 2 pixels per point, one thread, 3 rounds with the engines in random order, 206 files from ten test
suites we never tuned the Blood engine on. We did tune `native/` while looking at these files, which favors it. The time of each over the time of the Blood engine, as a geometric mean
with a 95% interval; below 1 is faster:

| | native | hayro 0.10.0 |
| --- | --- | --- |
| Open the file | 0.89 (0.85 to 0.92) | 0.87 (0.84 to 0.91) |
| First draw of page 1 | 1.08 (1.03 to 1.12) | 1.55 (1.47 to 1.63) |
| Draw page 1 again | 0.82 (0.77 to 0.88) | 2.44 (2.22 to 2.71) |
| The first 20 pages | 1.06 (1.00 to 1.11) | 1.49 (1.41 to 1.57) |
| Peak memory | 1.07 (1.04 to 1.10) | 1.14 (1.11 to 1.17) |

- **Drawing** is as fast in Rust: a page drawn again takes less time. The first draw also reads fonts and pictures, which is hayro's code here. It loses
  most on large scans, JBIG2 and files with a CMYK color profile (about 8 ms to prepare). Gradients are slower on every draw.
- **The slowest files** are worse than the mean says: page 1 of all files together takes 3.9 s against 2.7 s. One large scan, `hugemono.pdf`, is over half of that gap.
- **Size** of a stripped program that opens and draws: 5.5 MB, 4.7 without the fonts and character maps, against 2.5 with the Blood engine.
- **Pictures**: 190 of 210 first pages are within the benchmark's limit of the Blood engine's, against 184 for hayro. By its rule for a right page (two
  others agree) this gets 183, the Blood engine 184, hayro 179 and PDFium 193, with only these engines to compare.

These are numbers from a virtual machine, for a decision and not for quoting.

## What is missing

Text and search, forms, annotations, editing, signatures, redaction and the rest of what `render/` does besides drawing; drawing on
several threads; system fonts for text without one (hayro brings its own); overprint; knockout groups. It was not run on damaged files beyond those in the test suites.

## Try it

```sh
python3 native/prepare.py            # fetches hayro-interpret and applies hayro-interpret.patch
cargo test --manifest-path native/Cargo.toml
python3 bench/run.py --engines blood,hayro,pdfium,native --per-source 5 --rounds 3
```

The patch blends CMYK from the 16 full mixes of ink, as `render/color.blood` does, and leaves sRGB pictures as they are.
