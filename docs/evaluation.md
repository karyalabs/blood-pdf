# Evaluation: Blood as a PDF backend (2026-12-24)

Blood 0.0.22 can carry a small, fast-to-open PDF backend that Rust and GPUI call through a
static library. A 430-line spike parsed all 9 test files and drew vector pages that match
Poppler.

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
| Phase 3 | 1,178 | 60 | 0 | 36 | 255 / 570 / 792 |
| Phase 4 | 1,192 | 44 | 2 | 36 | 294 / 644 / 875 |
| Phases 5 and 6 so far | 1,230 | 4 | 4 | 36 | 641 / 983 / 1,109 |

Of the 44 refused in phase 4, 21 had a broken or missing xref table. Of the 4 still refused, two need a password,
one has a damaged encryption dictionary and one a damaged Brotli stream. The 4 of the wrong size are files Poppler
cannot open.

From phase 1 to 2, 608 pages came closer to Poppler and 90 moved away. Of the 24 that moved furthest,
most need a later phase (a transparent or hidden shape that is now drawn solid) or have text that
Poppler leaves out or draws with the wrong glyphs. Small text never matches to the pixel, because the
two smooth edges differently: averaged over 6-pixel blocks, 740 pages are within 1%.

From phase 2 to 3, 107 pages came closer and 13 moved away. The three that moved furthest have an image that
should not show as it is: a hidden layer, a soft mask and a transfer function of the graphics state. The
others are one-bit glyphs whose edges the two smooth differently, and a page that needs transparency.
134 pages still left an image out: 102 needed JBIG2, 14 JPX and 8 CCITT, which phase 5 reads. The rest are damaged files,
and one uses Brotli.

From phase 3 to 4, 133 pages came closer and 13 moved away, and 16 encrypted files open. Of those that
moved away, some have fine tiling patterns that were blank before, which scores better than thin lines
that do not match to the pixel, and one has a hidden layer (phase 5). On most others Poppler is the one
that looks wrong: it misses a soft mask's value outside its group or the curves of a transfer function.
We compared several with PDFium as well. `crypt_filters.pdf` is a blank page in Poppler and whole in ours. So are
`issue19484_1.pdf` and `issue19484_2.pdf`, whose short keys Poppler does not read; they count as wrong size.

From phase 4 on, most of the gain is scans (JBIG2, CCITT, JPX), damaged files that now open, ICC profiles, layers, and
letters placed where Poppler places them. The Poppler we compare with has no East Asian encoding data. It leaves out
Chinese, Japanese and Korean text whose font is not embedded, on 18 pages where we draw it, and prints wrong
letters where a PDF gives glyph numbers of a font it does not carry.

Annotations and form fields without a stream of their own (phase 5) moved 19 pages closer to Poppler and 18 away,
and with them 639 / 982 / 1,108 pages are within 0.1% / 1% / 5%, against 632 / 978 / 1,102 just before. Those that moved away
mostly have borders, comb lines, check marks or letters that Poppler leaves out and PDFium draws. On 71 files we took the fields' own
streams away and drew them again: by eye they come out very close to the originals. 696 of 840 pages now give 99% of
the words of `pdftotext`, against 686. Page labels are the same as PDFium's on all 41 files that have them, and titles, authors and dates
on all but 3 of 1,240. 29,434 runs over broken copies of files with annotations, fields or labels gave no trap and no hang.

Filling in forms: we filled up to three fields of each kind in 132 test files and saved them. Every copy starts with the original's bytes,
gives no new complaints from qpdf, and reads back with the new values. Poppler and PDFium draw them as we do, apart from the smoothing of
letters and, in one file, an accented letter that Poppler does not find in a font without an encoding. 48,550 runs that listed or filled in broken
copies of 120 forms gave no trap and no hang. The same holds for a form encrypted in each of the six ways qpdf knows, revisions 2 to 6.

`tools/corpus.py text`: of the 818 pages where `pdftotext -raw` finds words, 663 give at least 99% of
the same words and 685 at least 90% (phase 4). Since damaged files open, it is 685 of 840. `pdftotext` puts direction marks around
Hebrew and Arabic words, so those never count as the same. Much of the rest is text that `pdftotext` breaks into
single letters, or codes it cannot map, which it prints as they are.

Speed, whole documents at 2x on a 4-core Linux VM: the 14 pages of `tracemonkey.pdf` (69,096 glyphs)
take 0.25 s, against 0.80 s for `pdftoppm`. Reading a page's text takes a few milliseconds.

Images, whole process, best of 3, against `pdftoppm`:

| Page | Scale | Ours | Poppler |
| --- | --- | --- | --- |
| 12-megapixel JPEG | 1x / 2x / 8x | 44 / 67 / 324 ms | 106 / 112 / 438 ms |
| 12-megapixel JPEG, slanted | 1x / 2x / 8x | 47 / 117 / 630 ms | 118 / 161 / 898 ms |
| 12-megapixel CMYK JPEG | 1x / 2x / 8x | 155 / 212 / 547 ms | 566 / 520 / 927 ms |
| 12-megapixel uncompressed RGB | 1x / 2x | 315 / 351 ms | 587 / 596 ms |
| One-bit scan | 2x | 95 ms | 59 ms |
| Older TeX paper (`issue918.pdf`) | 2x | 23 ms | 39 ms |

Images add 0.33 MB to the command line tool (0.89 to 1.22 MB).

Pages with transparency or patterns, whole process at 1x, best of 3:

| Page | Ours | Poppler |
| --- | --- | --- |
| Tiling patterns with images (`perf_patterns_tiling_images`) | 0.57 s | 0.58 s |
| Colored tiling patterns (`perf_patterns_tiling_colored`) | 0.30 s | 0.36 s |
| Architect's plan (`22060_A1_01_Plans`) | 0.25 s | 1.69 s |
| Stacked groups (`perf_transparency_group_stacks`) | 0.10 s | 0.25 s |
| Axial and radial shadings (`perf_shadings_axial_radial`) | 0.15 s | 0.07 s |

Encrypted files: see "Opening large files".
Transparency, patterns and encryption add 0.20 MB to the command line tool (1.22 to 1.42 MB).

Damage: 17,184 broken copies of the test files, each drawn and read, gave no trap and no hang. Another
51,200 broken copies of files with images and functions gave none either, nor did 31,000 of files with transparency, patterns
or encryption.

## Speed

`blood-pdf FILE PAGE SCALE time RUNS` prints the best time to open a file, to draw a page for the first time and to
draw it again. Drawn again on a 4-core Linux VM, before and after the rasterizer of our own, with hayro 0.10 on the
same VM:

| Page | Scale | Before | After | hayro |
| --- | --- | --- | --- | --- |
| Dense vector A4 page | 1x / 2x / 4x | 37 / 92 / 275 ms | 30 / 70 / 191 ms | 18 / 41 / 90 ms |
| `issue13447.pdf` (many clips) | 2x | 177 ms | 28 ms | |

Scores against Poppler did not change. Then letters were kept once drawn:

| Page | Scale | Before | After | hayro |
| --- | --- | --- | --- | --- |
| A page full of text | 1x / 2x | 10.2 / 13.5 ms | 0.9 / 2.3 ms | 5.2 / 7.8 ms |
| `tracemonkey.pdf`, page 1 | 2x | 14.5 ms | 2.8 ms | 8.1 ms |

Letters now start where Poppler starts them, which brings most text pages closer: of the 1,274 files, 636 / 979 / 1,099
are within 0.1 / 1 / 5% of Poppler, up from 301 / 757 / 999. 604 pages came closer and 21 moved away, by at most two
points in a hundred. One file more counts than before, since Poppler finished it in time this once.

Then patterns, shadings, blend modes and picture scaling took fewer steps per pixel, with scores unchanged:

| Page | Scale | Before | After |
| --- | --- | --- | --- |
| Tiling patterns with images (`perf_patterns_tiling_images`) | 2x | 1,629 ms | 727 ms |
| Colored tiling patterns (`perf_patterns_tiling_colored`) | 2x | 923 ms | 303 ms |
| Gradients (`issue20513`) | 2x | 318 ms | 78 ms |
| Knockout groups (`issue1905`) | 2x | 523 ms | 255 ms |
| Blend modes (`perf_transparency_blend_modes`) | 2x | 248 ms | 138 ms |

The rasterizer now works an edge out for eight rows at once, and on pages past 10 MB of pixels plain shapes are gathered
and drawn strip by strip. The dense vector page went from 65 to 57 ms at 2x and from 198 to 142 ms at 4x, where hayro
takes 41 and 86 ms.

`Document::render_tile_parallel` in the Rust crate cuts a page into strips for several threads. Drawn again at 2x with
`cargo run --release --example time -- FILE PAGE SCALE THREADS`, while hayro took 49 ms for the dense vector page:

| Page | 1 thread | 2 | 4 |
| --- | --- | --- | --- |
| Dense vector A4 page | 77 ms | 43 ms | 28 ms |
| `perf_patterns_tiling_images` | 847 ms | 359 ms | 164 ms |
| `perf_paths_curves` | 321 ms | 158 ms | 102 ms |
| 12-megapixel JPEG (`perf_images_jpeg_large`) | 32 ms | 17 ms | 10 ms |
| `tracemonkey.pdf`, page 1 | 3.1 ms | 3.2 ms | 2.6 ms |

The first time, every thread opens the file and decodes the page's fonts and images for itself, but of a large JPEG or JPEG 2000
image only the lines its strip shows. First drawing with 4 threads at 2.7 pixels per point, on the 4-core VM, median of 3:

| Page | Before | After |
| --- | --- | --- |
| `issue5481` (JPEG 2000) | 166 ms | 71 ms |
| `issue5567` (JPEG 2000) | 421 ms | 220 ms |
| `perf_codecs_jpx` | 186 ms | 70 ms |
| `perf_images_jpeg_large` | 78 ms | 46 ms |

The tiles of patterns are now kept once drawn, and a pattern that comes back is laid only where a shape needs it. On one
thread at 2x, with hayro on the same VM, and the mean difference from Poppler at 1x:

| Page | Before | After | hayro | Off Poppler before | After |
| --- | --- | --- | --- | --- | --- |
| `perf_patterns_tiling_images` | 677 ms | 31 ms | 62 ms | 2.06% | 1.97% |
| `perf_patterns_tiling_colored` | 304 ms | 37 ms | 29 ms | 4.57% | 4.56% |

Strokes are now outlined by `render/stroke.blood`. Along a curve the sides of a line just meet, where `pkg/svg` goes to the
middle of the line and back at each step, so there is about a third of the edges. The dense vector page at 2x went from 47 to
36 ms on one thread, where hayro takes 36. Edges no longer lie over each other there, so partly covered pixels are truer: where
nine test pages changed, they are closer to the same page drawn at 6x and averaged than before, in all nine.

This VM is slower than the one of the trial, where the dense page took
57 ms and hayro 26 ms.

### Against the other engines, 25 December

Page 1 of the test files at 2x, one thread, on the 4-core Linux VM, after PR 162. All engines ran in one pass, three files at a time, so
that they met the same machine: its speed drifts by tens of percent within an hour, and times from different runs cannot be
compared. Each time is the best of 8. "First" is opening the file and drawing the page, "again" the second draw. Every engine, ours too, draws into a new
bitmap each time. Files count where both engines gave a time. hayro was timed in steps of 0.01 ms, the others finer.

| Files where ours is at least as fast | First | Again | Our time over theirs, median, first / again |
| --- | --- | --- | --- |
| PDFium 161 | 1,212 of 1,233 | 1,222 of 1,233 | 0.31 / 0.20 |
| MuPDF 1.28 | 1,218 of 1,228 | 1,157 of 1,228 | 0.18 / 0.28 |
| hayro 0.10 | 1,126 of 1,241 | 1,209 of 1,241 | 0.53 / 0.27 |

The fastest of the three beats us on 105 of 1,246 files again, 12 of them by more than 1 ms, and on 126 the first time, 32 by more
than 1 ms. After PR 95 these were 495, 73, 534 and 211. On about half of the files left, drawn again, the engines are within a tenth of each other, mostly on nearly empty pages.
Many of the test files were used to find what to speed up, so these counts flatter us. For a claim, use `bench/`, which also has files that were not.

| Page, drawn again, in ms | Ours | PDFium | MuPDF | hayro |
| --- | --- | --- | --- | --- |
| `issue16263` (one picture many times) | 1.8 | 1,337.6 | 6.6 | failed |
| `perf_text_labels` (1,984 sizes) | 4.0 | 18.0 | 44.2 | 29.4 |
| `perf_text_type3_vector` | 1.9 | 43.3 | 2.5 | 87.8 |
| `perf_patterns_tiling_colored` | 18.1 | 23.8 | 26.6 | 25.3 |
| `perf_patterns_tiling_images` | 21.2 | 37.6 | 20.7 | 52.3 |
| `perf_shadings_axial_radial` | 15.6 | 162.3 | 65.3 | 14.6 |
| `perf_shadings_mesh_patches` | 31.3 | 585.5 | 29.8 | 216.8 |
| `perf_transparency_blend_modes` | 33.3 | 411.1 | 215.8 | 39.2 |
| `perf_images_scan_gray` | 11.5 | 20.6 | 11.4 | 18.1 |
| `perf_text_transformed` (rotated text) | 8.0 | 85.4 | 120.7 | 44.0 |
| `issue12963` (full-page photo at 300 dpi) | 15.8 | 34.3 | 24.9 | 22.8 |
| `issue1905` (knockout groups) | 83.8 | 242.2 | 502.7 | 78.8 |
| `issue12810` | 88.9 | 120.9 | 197.6 | 83.1 |

Still behind on the first draw: `issue1905` (its pictures; the large group is level now), `bug1978317` (16,384 graphics states), `issue12810` and `issue12295`
(dense lines) and small files with AES-256 passwords, where other engines use the processor's AES instructions, which Blood does not offer. A fast time is
not always the same work: on `perf_text_cjk_nonembedded`, where hayro takes 4.7 ms and ours 17.9, hayro as called here leaves out all Chinese and Japanese
characters. It is counted as faster all the same. Tried without gain: memory pages of 2 MB, painting letters once without keeping them, coarser strokes, hashing for two
password checks at once.

A damaged file must not stop the engine. 232,000 copies of the test files with changed numbers and bytes, their streams unpacked first, were drawn on the code
of PR 155, and 44,500 on that of PR 162: none crashed and none took longer than 12 seconds.

From the third draw on, a scan or photo that fills the page comes from a kept copy, which takes about 4 ms and up to 8 MB.

A page must look the same every time it is drawn. Of the 1,251 test files that draw, page 1 is the same in the first and third
draw at 1x and 2x for all but `perf_transparency_group_stacks`, where a few values are one or two levels of 255 off.

### On a Mac

This is from before the tiles of patterns were kept and strokes got fewer edges.

2026-12-25, Apple M4 Max, macOS 27.3, Blood 0.0.22, with other programs open. Drawn again, best of 5 with the `time` example and best of 19
with hayro 0.10 on one thread:

| Page | Scale | 1 thread | 2 | 4 | hayro |
| --- | --- | --- | --- | --- | --- |
| Dense vector A4 page | 1x | 10.8 ms | 8.1 ms | 5.8 ms | 6.0 ms |
| Dense vector A4 page | 2x | 21.1 ms | 14.0 ms | 9.4 ms | 12.0 ms |
| Dense vector A4 page | 4x | 52.7 ms | 30.1 ms | 17.8 ms | 28.4 ms |
| A page full of text | 2x | 0.8 ms | 0.7 ms | 0.6 ms | 2.3 ms |
| `tracemonkey.pdf`, page 1 | 2x | 0.7 ms | 0.6 ms | 0.5 ms | 2.1 ms |
| `perf_patterns_tiling_images` | 2x | 272 ms | 87 ms | 44 ms | 13.5 ms |
| `perf_paths_curves` | 2x | 99 ms | 57 ms | 36 ms | 130 ms |
| `perf_images_jpeg_large` | 2x | 6.8 ms | 3.4 ms | 1.9 ms | 24.9 ms |
| `perf_transparency_blend_modes` | 2x | 41.5 ms | 23.7 ms | 12.9 ms | 20.1 ms |

Corpus against Poppler 26.10 with the Mac's own fonts: 1,233 drawn, 4 refused, 5 of the wrong size, 32 without a reference, and
578 / 947 / 1,104 within 0.1 / 1 / 5%. Both the version of Poppler and the fonts differ from the Linux runs, so compare Mac runs with Mac runs.

## Opening large files

Milliseconds to open the file and then to draw the page at 1x for the first time, on the 4-core VM (2026-12-25), one thread. `tools/make_big_pdfs.py`
writes the files; only the pages of the last one are real.

| File | Ours | PDFium | MuPDF | hayro |
| --- | --- | --- | --- | --- |
| 5,000 pages of text, 24 MB, page 1 | 0.24 + 1.7 | 3.5 + 5.2 | 16.1 + 6.1 | 14.4 + 8.9 |
| the same, page 4,990 | 0.26 + 2.4 | 4.1 + 28.5 | 17.8 + 7.4 | 9.7 + 7.3 |
| the same in object streams, page 1 | 0.58 + 1.9 | 2.7 + 4.2 | 19.3 + 6.5 | 15.5 + 8.2 |
| the same, page 4,990 | 0.67 + 2.5 | 4.1 + 21.6 | 18.4 + 7.0 | 15.2 + 8.4 |
| 50,000 short pages, 11 MB, page 1 | 2.1 + 0.74 | 30.6 + 1.1 | 10.9 + 72.7 | 57.4 + 0.98 |
| the same, page 49,990 | 1.7 + 0.72 | 31.1 + 97.0 | 12.2 + 92.5 | 71.2 + 1.3 |
| 1,500 scans, 710 MB, page 1 | 0.13 + 10.7 | 0.92 + 26.7 | 0.78 + 22.0 | 2.5 + 12.6 |
| the same, page 1,490 | 0.13 + 10.2 | 0.69 + 26.0 | 0.76 + 21.0 | 2.9 + 13.0 |
| 2,272 real pages, 96 MB, page 1 | 0.72 + 2.2 | 3.5 + 0.78 | 4.5 + 71.4 | 12.5 + 1.5 |
| the same, page 2,000 | 0.60 + 36.3 | 3.5 + 231 | 4.8 + 167 | 13.7 + 65.7 |

| Peak memory, page 1 | Ours | PDFium | MuPDF | hayro |
| --- | --- | --- | --- | --- |
| 5,000 pages of text, 24 MB | 15 MB | 26 MB | 62 MB | 44 MB |
| the same in object streams | 17 MB | 26 MB | 63 MB | 45 MB |
| 50,000 short pages, 11 MB | 21 MB | 33 MB | 74 MB | 84 MB |
| 1,500 scans, 710 MB | 18 MB | 34 MB | 59 MB | 696 MB |
| 2,272 real pages, 96 MB | 18 MB | 26 MB | 81 MB | 111 MB |

How this was measured, and what to be careful about:

- Each number is the best of 5 runs in one process (3 for hayro), and that process ran twice. Files were in the system's cache, so no disk is in it.
- Ours is `blood-pdf FILE PAGE 1 time 5`, and opening includes mapping the file. PDFium (pypdfium2 5.15.2) and MuPDF (PyMuPDF 2.3) open the path
  themselves and are called through their Python packages, PDFium by its C functions. The Python process is part of their memory. hayro 0.10 is a Rust
  program that reads the whole file first, which is not in the time (4 ms for the first file, 250 for the scans) but is in the memory.
- MuPDF's cache is emptied between runs.
- PDFium draws page 1 of the mixed file faster than we do (0.8 ms against 2.2). The usual small file opens faster in all of them, see `bench/README.md`.
- A mapped file must not be cut short while it is open.

Opening alone, small files: middle of 142 test files picked at random, each time in a new process with the bytes in memory, best of 5, all engines in one
run on 2026-12-25 (Linux VM, `bench/engines/driver.c`):

| | Opening | with the library's own start |
|---|---|---|
| Ours | 0.099 ms | 0.156 ms |
| Ours, before | 0.117 ms | 0.211 ms |
| hayro | 0.090 ms | 0.092 ms |
| PDFium | 0.131 ms | 0.226 ms |
| MuPDF | 0.177 ms | 0.785 ms |

File by file we are as fast as hayro in the geometric mean (0.99), faster in 61 of the 142. With the start counted hayro stays ahead (0.66), as it has none to
speak of. We are furthest behind in damaged files, which are put together again when they are opened: up to 0.08 ms.

About 0.3 ms of the first call in a process is Blood's runtime starting. Most of that is reading the environment, which is 21 KB on this VM; with an empty one
it is under 0.1 ms.

All text of the 5,000 pages, one thread: ours 3.4 s, MuPDF 11.5 s, PDFium 13.9 s, `pdftotext` 24.02 13.9 s. Ours and `pdftotext` also put the text in reading
order; the others were asked for plain text. `Document::search` in Rust looks through those pages, opening included, in 3.5 to 4.0 s on one thread and 0.9 s on
four (`rust/examples/search.rs`).

Encrypted files are read where they are too. Opening and page 1 in the same way, best of two processes of 5 runs (3 for hayro):

| File | Ours, before | Ours | PDFium | MuPDF | hayro |
| --- | --- | --- | --- | --- | --- |
| 200 scans, 95 MB, AES-256 | 68 + 16 | 3.5 + 16.4 | 2.6 + 23.4 | 22.6 + 19.8 | 10.5 + 19.3 |
| 300 pages with a 40 MB attachment, AES-256 | 352 + 1.3 | 4.1 + 0.85 | 4.7 + 0.73 | 25.0 + 4.6 | 11.5 + 0.89 |
| the same, AES-128 | 217 + 1.0 | 0.12 + 0.66 | 0.23 + 0.46 | 0.54 + 4.3 | 0.56 + 0.54 |
| the same, RC4 | 190 + 1.0 | 0.11 + 0.61 | 0.23 + 0.49 | 0.42 + 3.4 | 0.55 + 0.52 |

Our process takes 13 to 14 MB for each, before 158 to 193. With AES-256 nearly all of the opening is the password's hash, which is made to be slow.
All 36 encrypted test files and 12 more draw and read as they did, and so do 240 randomly broken copies of them.

Text whose font the file does not carry needs one of the system's, and those for East Asian text are large. The host maps the file now and the engine copies
only the first font's tables that drawing needs. With a 17 MB font collection the first page of `issue3521` in a new process, through the Rust crate, went from 14 to 7 ms
and from 38 to 28 MB. The outlines, 11 MB of it, are still copied whole.

## Drawing in the host's buffer

A page is drawn in the buffer the host gives, not on a canvas of the engine's that is copied there after. On the Linux VM, page 1 at 2x through
the Rust crate, against the same commit with the copy, best of 2 runs in turns:

| | With the copy | Without |
| --- | --- | --- |
| Draw the first time, 1,252 files together | 6,778 ms | 5,847 ms |
| the same, typical file | | 27% less time |
| Draw again, together | 3,966 ms | 3,135 ms |
| the same, typical file | | 39% less time |
| Peak memory after opening and one draw, middle of 208 files | 20.0 MB | 12.2 MB |
| the same, most | 112.6 MB | 86.4 MB |

All 1,274 files give the same pixels as before, also in a buffer full of other bytes. The second draw is the same as the first in all but
`perf_transparency_group_stacks`, which differed before too.

## Size

`python3 tools/size.py` measures what the engine adds to a stripped Rust program, on Linux x86-64. No fonts are in it:
the engine asks its host for those a PDF does not carry. The linker leaves out what a program does not call, so there are three programs:

| 25 December | After PR 116 | Now | Now, without the optional parts |
| --- | --- | --- | --- |
| Every function of the engine | 3.33 MB | 3.08 MB | 2.58 MB |
| A reader: draws, reads text, links and the outline, fills in forms, saves | 3.10 MB | 2.50 MB | 2.00 MB |
| Opens and draws | 2.85 MB | 2.27 MB | 1.77 MB |

Nothing of the first is left out, such as editing annotations and pages. How the reader came to its size:

| Step | Rust crate | Shared library |
| --- | --- | --- |
| 25 December, before | 2.52 MB | 2.48 MB |
| Without source positions in the messages of traps (`--strip-blame`) | 2.26 MB | 2.22 MB |
| Glyph names by hash (78 to 26 KB), East Asian characters packed (77 to 46 KB), a small SHA-2 (60 to 2 KB) | 2.12 MB | 2.07 MB |
| Work on forms, page views and JPEG 2000 that landed meanwhile | 2.31 MB | 2.27 MB |
| A small Brotli reader of our own with a packed dictionary (190 to 75 KB) | 2.20 MB | 2.15 MB |
| Without the optional parts (README, "Leaving parts out") | 1.92 MB | |
| Editing annotations and a lazy file reader landed (without the optional parts: 2.20 MB) | 2.48 MB | 2.47 MB |
| Tags, export, form scripts, page editing and more landed | 2.91 MB | 3.10 MB |
| Rarely run functions built for size (without the optional parts: 2.44 MB) | 2.71 MB | not done |
| Running form scripts and more landed | 3.10 MB | 3.53 MB |
| Jump tables split up, so that code no one calls is left out (without the optional parts: 2.13 MB) | 2.64 MB | 3.53 MB |
| A small sort in place of the standard library's, which was compiled anew for each of 20 calls | 2.50 MB | 3.35 MB |

Page 1 of all 1,274 corpus files draws the same pixels and reads the same text as before each step. Built for size throughout (`--opt s`)
the engine would be another 0.42 MB smaller, but draws up to 26% slower.

So on x86-64 Linux the Rust crate takes the functions that hardly ever run (434 then, 567 now) from a build for size, and the rest from one for speed.
`tools/cold.py` finds them by counting how often each block of code runs over the corpus. Compared with everything built for speed, page 1 of
all 1,274 files gives the same pixels at 1x and 2x, the same text, and the same file after filling in its form. Times for the 1,252 files that
open, one after the other, best of two runs:

| | All for speed | Mixed | Typical file |
| --- | --- | --- | --- |
| Open | 175 ms | 176 ms | 2.2% slower |
| Draw the first time | 7,248 ms | 7,238 ms | 0.1% slower |
| Draw again | 3,863 ms | 3,862 ms | 0.4% faster |
| Read the text | 210 ms | 211 ms | 2.3% slower |

The compiler puts the jump tables of all functions of an object file in one section. That names all of them, so a linker had to keep them all for the
sake of one. `rust/mix.rs` gives each table a section of its own. Pixels, text and saved files are again the same on all 1,274 files, and the
times are within 1.5% of those before.

On Apple Silicon only the first of the two is needed, since a Mac's linker leaves out functions one by one (`rust/mix_mac.rs`). On an M4 Max,
main before it against the branch with it, the crate with all default features:

| | Before | Now | Now, without the optional parts |
| --- | --- | --- | --- |
| Every function of the engine | 3.05 MB | 2.84 MB | 2.39 MB |
| A reader | 2.54 MB | 2.31 MB | 1.88 MB |
| Opens and draws | 2.32 MB | 2.13 MB | 1.68 MB |

`python3 tools/mixed.py` compares both builds. On the Mac all 1,274 files come out the same, and a typical file takes 1.4% longer to open, 0.3% to draw the first
time, 0.1% to draw again and 3.9% for its text.

The command line tool, the shared library and other systems do not have this yet.

The Brotli reader gives the same bytes as Blood's `pkg/brotli` on 3,990 streams of many settings. On 159,600 broken copies the two
agree on all but 889, which `pkg/brotli` refuses and ours reads. It is about five times slower on small streams, 0.2 ms each, most of it for
unpacking the dictionary.

## Reading order

2026-12-25, page 1 of the corpus, `tools/compare_text.py`. 419 of 1,274 files have at least 5 words in two or more of the four readers and
open in all of them. No reader is the truth here. "Words" is the share of the words two of the other readers agree on; "order" is
how alike the sequence of words is to each of the others', on average.

| Reader | Words | Order | Files with 99% of the words | Files with order above 95% |
| --- | --- | --- | --- | --- |
| MuPDF | 95.6% | 82.7% | 351 | 204 |
| Blood PDF | 94.5% | 82.1% | 360 | 202 |
| pdftotext | 91.1% | 78.9% | 301 | 187 |
| PDFium | 86.0% | 78.5% | 279 | 200 |

Read with care: the files are test cases for odd fonts and damage, not a sample of real documents; in some, the two readers that agree share the same wrong text; one paper is there several times over; PDFium's text comes through
`get_text_bounded` of pypdfium2, and separators differ between readers. All four export formats were run on every page of every file without a crash.
