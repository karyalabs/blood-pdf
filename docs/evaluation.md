# Evaluation: Blood as a PDF backend (2026-12-24)

Blood 0.0.22 can carry a small, fast-to-open PDF backend that Rust and GPUI call through a
static library. A 430-line spike parsed all 9 test files and drew vector pages that match
Poppler. Full write-up: https://claude.ai/artifact/AWEuN6GMwEbnXLcC1rsJwj

## What Blood ships

| Piece | Blood today | Where |
| --- | --- | --- |
| PDF parsing | xref tables and streams, object streams, `/Prev`, page tree, split/merge writer | `pkg/pdf` |
| Filters | Flate (with predictors), ASCIIHex. Not ASCII85, LZW, RunLength, DCT, JPX, JBIG2, CCITT | `pkg/pdf` |
| Text extraction | Raw single-byte only | `pkg/pdf` |
| Vector rasterizer | Anti-aliased fills, strokes, transforms, gradients | `pkg/svg` |
| Images | JPEG, PNG, GIF, WebP, BMP decoders | `pkg/image` |
| Fonts | None in pure Blood (`pkg/ui` uses CoreText/FreeType from C) | |

## Spike numbers (4-core x86-64 cloud VM, release builds, Rust harness)

| Measure | Blood spike | hayro 0.10 |
| --- | --- | --- |
| Added to a stripped Rust binary | 0.45 MB | 7.0 MB |
| Wasm module | 297 KB (116 KB gzip) | not measured |
| Open, 2.2 MB arXiv paper | 0.40 ms | 1.50 ms |
| Dense vector page (400 shapes), A4 at 1x / 2x / 4x | 27 / 57 / 144 ms | 12 / 26 / 64 ms |
| Pixels off by > 32 levels vs Poppler, dense vector page | 1.7% | not measured |
| 4 threads vs 1 | 3.9x | not measured |

Raster time scales with pixel count, so the gap is `pkg/svg`'s rasterizer, not the interpreter.

## Integration facts

- `blood build pdfrender --emit staticlib --emit-header` gives a `.a` and a C header.
  Slices cross as pointer plus length. A failure never unwinds into Rust: the call returns
  a sentinel and `blood_last_trap_code()` explains it.
- Each foreign thread calls `blood_thread_enter()` once.
- Targets: macOS 15+ arm64 (staticlib needs Apple `libtool`, so build on a Mac), iOS, Linux
  x86-64-v3 and arm64, wasm32. Windows and Android: shared library only.

## Corpus scores

`tools/corpus.py`: page 1 at 1x of all 1,274 PDFs in the pdf.js and PDFBox test folders. A page's
score is the share of its pixels more than 32 levels from Poppler's. White paper flatters
pages with parts missing.

| | Drawn | Refused | Wrong size | No reference | Within 0.1% / 1% / 5% |
| --- | --- | --- | --- | --- | --- |
| Scaffold | 990 | 181 | 67 | 36 | 152 / 380 / 562 |
| Phase 1 | 1,178 | 60 | 0 | 36 | 170 / 419 / 630 |
| Phase 2 | 1,178 | 60 | 0 | 36 | 238 / 541 / 758 |

Of the 60 refused, 17 are encrypted and 21 have a broken or missing xref table.

From phase 1 to 2, 608 pages came closer to Poppler and 90 moved away. Of the 24 that moved furthest,
most need a later phase (a transparent or hidden shape that is now drawn solid) or have text that
Poppler leaves out or draws with the wrong glyphs. Small text never matches to the pixel, because the
two smooth edges differently: averaged over 6-pixel blocks, 740 pages are within 1%.

`tools/corpus.py text`: of the 806 pages where `pdftotext -raw` finds words, 654 give at least 99% of
the same words and 675 at least 90%. Much of the rest is text that `pdftotext` breaks into
single letters, or codes it cannot map, which it prints as they are.

Speed, whole documents at 2x on a 4-core Linux VM: the 14 pages of `tracemonkey.pdf` (69,096 glyphs)
take 0.25 s, against 0.80 s for `pdftoppm`. Reading a page's text takes a few milliseconds.

Damage: 17,184 broken copies of the test files, each drawn and read, gave no trap and no hang.
