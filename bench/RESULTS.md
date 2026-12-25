# Benchmark results

> **Preliminary: a cloud virtual machine, 72 files, 3 rounds.** Don't quote these numbers. They show us where we stand until the run on a real Mac.
>
> - In a new process we now open a file and draw page 1 faster than every engine here on average, and in 28 of the 67 files that we draw right someone is still faster.
>   PDFium and hayro are the closest. In the run before, at bf7d6e9, both were ahead of us.
> - Opening alone is slower than in PDFium, MuPDF, Poppler's Splash backend, hayro and pdfboss.
> - On Linux x86-64 our program is the smallest here, also beside the others without the fonts they carry, where pdfboss comes close. Ours carries none.
>   On a Mac with Apple silicon that is not so: there pdfboss without its fonts is smaller, 2.01 MB against our 2.59. The sizes below are from commit
>   7f0dadd and newer than the times.
> - The machine was about a quarter slower for all the others than in the run before, and the rounds lie further apart. Each of the three rounds alone gives
>   the same order, with PDFium between 1.24 and 1.34 and hayro at 1.29 for the first draw, all files.

Written by `bench/run.py`. 2026-12-25, Intel(R) Xeon(R) Processor @ 2.10GHz, 4 cores, Linux-6.18.44-fc-v5705-x86_64-with-glibc2.39, a virtual machine. 72 files, 2.0 pixels per point, 3 rounds. The machine's load just before was 0.7. Engine versions: blood-pdf da819a63c3, PDFium 8230, MuPDF 1.28.7, Poppler (Splash) 26.12.0, Poppler (Cairo) 26.12.0, hayro 0.10.0, pdfboss 2.18.0, pdf.js 6.5.438 in Chromium 159.0.8154.112.

How it is measured, and what is wrong with it, is in [README.md](README.md). Every ratio below is the other engine's time divided by ours: above 1 we are faster, below 1 we are slower.

## Files we never tuned on (60)

Geometric mean of the ratios over the files that both engines draw right, with a 95% interval, and in how many files we are faster.

| Against | Open the file | First draw of page 1 | Open and first draw together | Draw page 1 again | Whole document, one worker | Whole document, all workers |
| --- | --- | --- | --- | --- | --- | --- |
| PDFium | 0.79 (0.71–0.87), 14 of 52 | 1.28 (1.17–1.40), 37 of 52 | 1.26 (1.16–1.38), 37 of 52 | 2.54 (2.05–3.30), 50 of 52 | 1.34 (1.22–1.49), 40 of 51 | 1.27 (1.11–1.45), 14 of 18 |
| MuPDF | 0.87 (0.77–0.98), 15 of 52 | 2.66 (2.23–3.19), 49 of 52 | 2.73 (2.32–3.23), 50 of 52 | 2.65 (2.05–3.47), 44 of 52 | 2.95 (2.48–3.51), 49 of 51 | 3.29 (2.28–4.73), 16 of 17 |
| Poppler (Splash) | 0.83 (0.75–0.91), 12 of 53 | 3.42 (3.01–3.90), 53 of 53 | 3.39 (2.99–3.84), 53 of 53 | 9.32 (7.63–11.75), 53 of 53 | 4.20 (3.63–4.85), 53 of 53 | 4.14 (3.25–5.38), 19 of 20 |
| Poppler (Cairo) | 3.54 (3.34–3.75), 54 of 54 | 1.99 (1.74–2.35), 51 of 54 | 2.09 (1.83–2.45), 51 of 54 | 2.90 (2.17–4.14), 49 of 54 | 2.23 (1.94–2.60), 50 of 54 | 2.60 (2.02–3.62), 19 of 20 |
| hayro | 0.48 (0.44–0.52), 2 of 53 | 1.31 (1.14–1.49), 40 of 53 | 1.25 (1.09–1.41), 37 of 53 | 2.51 (2.06–3.12), 50 of 53 | 1.28 (1.11–1.47), 36 of 52 | 1.45 (1.23–1.68), 16 of 18 |
| pdfboss | 0.67 (0.60–0.77), 6 of 49 | 1.88 (1.62–2.15), 44 of 49 | 1.80 (1.55–2.08), 43 of 49 | 5.58 (4.31–7.52), 48 of 49 | 2.23 (1.86–2.65), 41 of 48 | 2.21 (1.68–2.75), 16 of 17 |
| pdf.js | 8.80 (8.11–9.54), 53 of 53 | 6.27 (5.26–7.33), 53 of 53 | 6.37 (5.42–7.37), 53 of 53 | 9.66 (7.45–12.96), 52 of 53 | 6.53 (5.65–7.60), 53 of 53 | – |

Times in ms on the files that every engine draws right: middle file / slowest tenth starts at / sum.

| Engine | Open the file (45 files) | First draw of page 1 (45 files) | Open and first draw together (45 files) | Draw page 1 again (45 files) | Whole document, one worker (43 files) | Whole document, all workers (14 files) |
| --- | --- | --- | --- | --- | --- | --- |
| **blood-pdf** | 0.33 / 0.56 / 16.6 | 8.07 / 17.0 / 764 | 8.60 / 17.3 / 783 | 1.80 / 4.77 / 430 | 9.83 / 40.7 / 1,306 | 14.6 / 41.0 / 324 |
| PDFium | 0.24 / 0.60 / 13.6 | 10.4 / 21.3 / 1,082 | 10.9 / 21.6 / 1,100 | 4.74 / 11.3 / 775 | 14.2 / 47.1 / 1,879 | 18.5 / 76.0 / 389 |
| MuPDF | 0.24 / 0.76 / 17.4 | 19.3 / 54.5 / 2,387 | 21.2 / 55.4 / 2,440 | 3.49 / 23.2 / 1,428 | 29.4 / 85.5 / 5,075 | 31.3 / 157 / 1,135 |
| Poppler (Splash) | 0.25 / 0.59 / 15.4 | 29.8 / 60.2 / 2,517 | 31.0 / 61.7 / 2,569 | 19.6 / 46.5 / 2,209 | 45.8 / 193 / 6,539 | 53.5 / 175 / 1,486 |
| Poppler (Cairo) | 1.15 / 1.68 / 58.4 | 16.2 / 41.9 / 1,398 | 17.4 / 43.6 / 1,457 | 5.54 / 18.2 / 831 | 25.8 / 106 / 2,681 | 35.9 / 116 / 877 |
| hayro | 0.14 / 0.29 / 8.25 | 12.1 / 22.0 / 807 | 12.3 / 22.1 / 815 | 5.67 / 10.2 / 469 | 14.4 / 49.7 / 1,740 | 20.1 / 92.6 / 463 |
| pdfboss | 0.19 / 0.45 / 12.6 | 15.6 / 34.2 / 1,731 | 16.2 / 34.9 / 1,746 | 11.9 / 28.0 / 1,530 | 25.0 / 95.5 / 4,246 | 27.8 / 138 / 883 |
| pdf.js | 2.83 / 6.58 / 151 | 53.4 / 119 / 3,204 | 55.7 / 122 / 3,361 | 16.4 / 16.8 / 978 | 72.5 / 246 / 5,687 | – |

## Files we did tune on (12)

Geometric mean of the ratios over the files that both engines draw right, with a 95% interval, and in how many files we are faster.

| Against | Open the file | First draw of page 1 | Open and first draw together | Draw page 1 again | Whole document, one worker | Whole document, all workers |
| --- | --- | --- | --- | --- | --- | --- |
| PDFium | 0.96 (0.67–1.36), 6 of 12 | 1.34 (1.08–1.64), 9 of 12 | 1.33 (1.09–1.62), 9 of 12 | 2.16 (1.50–2.97), 11 of 12 | 1.54 (1.21–1.88), 10 of 12 | – |
| MuPDF | 1.17 (0.85–1.81), 5 of 12 | 2.42 (1.82–3.39), 11 of 12 | 2.44 (1.90–3.23), 11 of 12 | 1.78 (1.23–2.63), 10 of 12 | 3.10 (2.41–4.07), 12 of 12 | – |
| Poppler (Splash) | 0.91 (0.71–1.22), 3 of 12 | 3.85 (3.07–5.15), 12 of 12 | 3.84 (3.07–5.11), 12 of 12 | 11.05 (8.27–14.65), 12 of 12 | 5.03 (3.99–6.64), 12 of 12 | – |
| Poppler (Cairo) | 3.69 (3.22–4.09), 12 of 12 | 1.87 (1.33–2.89), 10 of 12 | 2.01 (1.48–3.00), 11 of 12 | 2.01 (1.39–2.89), 10 of 12 | 2.47 (1.90–3.44), 12 of 12 | – |
| hayro | 0.46 (0.38–0.54), 0 of 12 | 1.42 (1.12–1.78), 9 of 12 | 1.35 (1.07–1.66), 9 of 12 | 2.05 (1.48–2.73), 10 of 12 | 1.43 (1.10–1.80), 9 of 12 | – |
| pdfboss | 0.61 (0.53–0.72), 1 of 12 | 2.06 (1.68–2.56), 12 of 12 | 1.96 (1.58–2.47), 12 of 12 | 5.47 (3.86–7.66), 12 of 12 | 2.13 (1.67–2.78), 11 of 12 | – |
| pdf.js | 9.39 (7.78–11.57), 12 of 12 | 6.29 (4.33–9.67), 12 of 12 | 6.43 (4.70–9.17), 12 of 12 | 12.06 (6.81–27.17), 12 of 12 | 7.00 (5.24–9.90), 12 of 12 | – |

Times in ms on the files that every engine draws right: middle file / slowest tenth starts at / sum.

| Engine | Open the file (12 files) | First draw of page 1 (12 files) | Open and first draw together (12 files) | Draw page 1 again (12 files) | Whole document, one worker (12 files) | Whole document, all workers (1 files) |
| --- | --- | --- | --- | --- | --- | --- |
| **blood-pdf** | 0.34 / 0.49 / 4.30 | 9.19 / 11.0 / 91.3 | 9.52 / 11.3 / 95.4 | 1.81 / 3.48 / 23.2 | 8.27 / 11.6 / 85.8 | 8.56 / 8.56 / 8.56 |
| PDFium | 0.40 / 0.59 / 4.66 | 10.1 / 24.3 / 135 | 10.5 / 24.9 / 141 | 5.05 / 7.07 / 54.3 | 12.5 / 21.0 / 147 | 13.2 / 13.2 / 13.2 |
| MuPDF | 0.31 / 1.25 / 6.73 | 15.4 / 28.6 / 208 | 17.3 / 29.5 / 223 | 3.29 / 10.1 / 58.6 | 20.6 / 28.7 / 246 | 10.6 / 10.6 / 10.6 |
| Poppler (Splash) | 0.25 / 0.72 / 4.86 | 27.5 / 83.5 / 426 | 28.7 / 84.4 / 440 | 21.9 / 45.5 / 302 | 33.0 / 91.7 / 508 | 30.7 / 30.7 / 30.7 |
| Poppler (Cairo) | 1.20 / 1.63 / 15.6 | 13.2 / 23.9 / 251 | 14.5 / 25.4 / 268 | 3.38 / 9.59 / 49.1 | 15.4 / 32.4 / 268 | 20.7 / 20.7 / 20.7 |
| hayro | 0.13 / 0.31 / 2.10 | 9.66 / 24.8 / 143 | 9.86 / 25.1 / 145 | 4.05 / 6.74 / 48.5 | 9.28 / 21.7 / 141 | 13.1 / 13.1 / 13.1 |
| pdfboss | 0.19 / 0.33 / 2.68 | 13.9 / 37.6 / 218 | 14.2 / 37.8 / 221 | 9.26 / 30.0 / 167 | 15.5 / 37.2 / 221 | 15.8 / 15.8 / 15.8 |
| pdf.js | 2.53 / 8.11 / 46.2 | 35.6 / 77.6 / 567 | 37.7 / 84.0 / 612 | 16.0 / 16.6 / 191 | 40.4 / 81.6 / 575 | – |

## Which engine draws what

A page is right when its picture agrees with that of at least two engines of other families. Up to four pages of each file are checked, 118 in all. On 4 of them no three families agree, so nobody is right there.

| Engine | Files opened | Pages right, new files | Pages right, seen files | Odd one out |
| --- | --- | --- | --- | --- |
| **blood-pdf** | 70 of 72 | 99 of 101 | 13 of 13 | 1 |
| PDFium | 69 of 72 | 92 of 101 | 13 of 13 | 0 |
| MuPDF | 70 of 72 | 93 of 101 | 13 of 13 | 0 |
| Poppler (Splash) | 69 of 72 | 98 of 101 | 13 of 13 | 0 |
| Poppler (Cairo) | 69 of 72 | 99 of 101 | 13 of 13 | 0 |
| hayro | 70 of 72 | 93 of 101 | 13 of 13 | 0 |
| pdfboss | 69 of 72 | 90 of 101 | 13 of 13 | 9 |
| pdf.js | 69 of 72 | 98 of 101 | 13 of 13 | 1 |

"Odd one out" counts the pages that every other engine draws right.

Does the limit matter? With pictures allowed to differ in 2.5%, 5% or 10% of their inked blocks, the ratios for open and first draw together, all files, are:

| Against | 2.5% | 5.0% | 10.0% | Not checked at all |
| --- | --- | --- | --- | --- |
| PDFium | 1.28 (63) | 1.28 (64) | 1.27 (67) | 1.27 (69) |
| MuPDF | 2.69 (63) | 2.67 (64) | 2.71 (66) | 2.70 (69) |
| Poppler (Splash) | 3.47 (65) | 3.47 (65) | 3.44 (67) | 3.40 (69) |
| Poppler (Cairo) | 2.08 (66) | 2.08 (66) | 2.09 (68) | 2.07 (69) |
| hayro | 1.27 (64) | 1.26 (65) | 1.27 (66) | 1.25 (70) |
| pdfboss | 1.82 (60) | 1.83 (61) | 1.83 (65) | 1.75 (69) |
| pdf.js | 6.38 (65) | 6.38 (65) | 6.34 (67) | 6.02 (69) |

## Memory and size

Memory is the most a process holds after opening a file and drawing page 1, the file included, in the middle file and in the largest. Size is what the engine adds to a stripped program that only opens and draws, plus the shared libraries it brings. Where an engine links statically, code that this program does not call is left out; a shared library is whole.

| Engine | Memory, middle | Memory, most | Program | Libraries | Sum |
| --- | --- | --- | --- | --- | --- |
| **blood-pdf** | 14 MB | 207 MB | 2.59 MB | none | 2.59 MB |
| PDFium | 13 MB | 155 MB | 0.00 MB | 7.14 MB | 7.14 MB |
| MuPDF | 16 MB | 221 MB | 40.93 MB | none | 40.93 MB |
| Poppler (Splash) | 26 MB | 190 MB | 0.01 MB | 72.73 MB (4.80 MB its own) | 72.74 MB |
| Poppler (Cairo) | 28 MB | 143 MB | 0.00 MB | 79.90 MB (5.45 MB its own) | 79.90 MB |
| hayro | 16 MB | 195 MB | 6.39 MB | none | 6.39 MB |
| pdfboss | 14 MB | 156 MB | 9.10 MB | none | 9.10 MB |
| pdf.js | not measured | not measured | 1.75 MB | 3.37 MB | 5.12 MB |

PDFium comes as a whole shared library. Ours, built as one with every function in it, is 3.35 MB.

Ours carries no fonts and takes them from the system. Without the fonts and character maps they carry, the others weigh: MuPDF 4.76 MB, hayro 5.63 MB, pdfboss 2.73 MB. MuPDF is then also without its other formats and JavaScript.

## Spread

The middle file's distance between its slowest and fastest round, as a share of the middle one, first draw: **blood-pdf** 29%, PDFium 30%, MuPDF 32%, Poppler (Splash) 31%, Poppler (Cairo) 33%, hayro 23%, pdfboss 28%, pdf.js 20%.

The picture that was timed was the picture that was checked in all but 0 of 485 cases.

Drawn again, a page should look the same. It was not the same to the last bit for: nobody.

## Where we lose

Open and first draw together: someone beats us in 28 of the 67 files we draw right. The worst:

| File | Ours | Best | By |
| --- | --- | --- | --- |
| `pdfcpu/pkg/samples/form/reset/ukrainian-reset.pdf` | 27.8 ms | 10.5 ms, pdfboss | 2.7x |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/TrueTypeTablesGlyphDataTableReadGlyphsError.pdf` | 65.4 ms | 29.7 ms, hayro | 2.2x |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_no_extract_no_accessibility_owner_empty.pdf` | 5.24 ms | 2.51 ms, pdfboss | 2.1x |
| `pymupdf/tests/resources/test_4363.pdf` | 23.0 ms | 11.3 ms, hayro | 2.0x |
| `ocrmypdf/tests/resources/poster.pdf` | 214 ms | 106 ms, hayro | 2.0x |
| `pdfjs/test/pdfs/shading_extend.pdf` | 11.3 ms | 7.27 ms, hayro | 1.6x |
| `pdf-differences/PDF-version/PDF-versions2.pdf` | 0.62 ms | 0.41 ms, pdfboss | 1.5x |
| `pdf-differences/Negative-DashPhase/Negative-DashPhase.pdf` | 9.33 ms | 6.33 ms, hayro | 1.5x |
| `pymupdf/tests/resources/test_5001.pdf` | 371 ms | 275 ms, hayro | 1.3x |
| `ocrmypdf/tests/resources/3small.pdf` | 4.76 ms | 3.65 ms, hayro | 1.3x |
| `pdfjs/test/pdfs/issue18694.pdf` | 5.07 ms | 3.92 ms, PDFium | 1.3x |
| `pdfjs/test/pdfs/bitmap-template3-customat-tpgdon.pdf` | 4.79 ms | 3.72 ms, PDFium | 1.3x |
| `pdf-differences/Inline-Image-Abbreviations/InlineAbbreviations.pdf` | 10.1 ms | 7.96 ms, MuPDF | 1.3x |
| `pymupdf/tests/resources/test_4712_b.pdf` | 5.91 ms | 4.78 ms, hayro | 1.2x |
| `opendataloader/pdfs/01030000000107.pdf` | 18.8 ms | 15.2 ms, hayro | 1.2x |

Draw page 1 again: someone beats us in 19 of the 67 files we draw right. The worst:

| File | Ours | Best | By |
| --- | --- | --- | --- |
| `pdf-differences/PDF-version/PDF-versions2.pdf` | 0.06 ms | 0.02 ms, Poppler (Cairo) | 3.0x |
| `pymupdf/tests/resources/test_4363.pdf` | 9.64 ms | 4.62 ms, Poppler (Cairo) | 2.1x |
| `pdfjs/test/pdfs/issue18694.pdf` | 2.55 ms | 1.36 ms, PDFium | 1.9x |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_no_extract_no_accessibility_owner_empty.pdf` | 0.76 ms | 0.44 ms, MuPDF | 1.7x |
| `tika/tika-serialization/src/test/resources/test-documents/testOverlappingText.pdf` | 0.87 ms | 0.54 ms, MuPDF | 1.6x |
| `pdf-differences/Negative-DashPhase/Negative-DashPhase.pdf` | 1.98 ms | 1.31 ms, MuPDF | 1.5x |
| `pdfjs/test/pdfs/bug1937438_af_from_latex.pdf` | 0.88 ms | 0.59 ms, MuPDF | 1.5x |
| `pymupdf/tests/resources/test_5001.pdf` | 333 ms | 229 ms, hayro | 1.5x |
| `ocrmypdf/tests/resources/negzero.pdf` | 2.58 ms | 1.82 ms, MuPDF | 1.4x |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF-TIKA-4444.pdf` | 6.44 ms | 4.63 ms, Poppler (Cairo) | 1.4x |
| `pdfjs/test/pdfs/issue4800.pdf` | 0.03 ms | 0.02 ms, MuPDF | 1.3x |
| `ocrmypdf/tests/resources/poster.pdf` | 133 ms | 108 ms, hayro | 1.2x |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/MOZILLA-2775-1.pdf` | 3.21 ms | 2.68 ms, MuPDF | 1.2x |
| `pdfjs/test/pdfs/shading_extend.pdf` | 3.48 ms | 3.00 ms, Poppler (Cairo) | 1.2x |
| `opendataloader/pdfs/01030000000046.pdf` | 1.52 ms | 1.38 ms, MuPDF | 1.1x |

Whole document, one worker: someone beats us in 27 of the 67 files we draw right. The worst:

| File | Ours | Best | By |
| --- | --- | --- | --- |
| `pdfcpu/pkg/samples/form/reset/ukrainian-reset.pdf` | 32.0 ms | 12.2 ms, pdfboss | 2.6x |
| `pymupdf/tests/resources/test_4363.pdf` | 25.9 ms | 11.6 ms, hayro | 2.2x |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/TrueTypeTablesGlyphDataTableReadGlyphsError.pdf` | 61.0 ms | 28.8 ms, hayro | 2.1x |
| `ocrmypdf/tests/resources/poster.pdf` | 230 ms | 111 ms, hayro | 2.1x |
| `ocrmypdf/tests/resources/2400dpi.pdf` | 15.5 ms | 8.74 ms, hayro | 1.8x |
| `pdfjs/test/pdfs/bitmap-template3-customat-tpgdon.pdf` | 6.17 ms | 3.55 ms, hayro | 1.7x |
| `opendataloader/pdfs/01030000000056.pdf` | 18.6 ms | 11.8 ms, hayro | 1.6x |
| `pdfcpu/pkg/samples/form/demo/ukrainian.pdf` | 40.7 ms | 28.1 ms, pdfboss | 1.4x |
| `pdf-differences/PDF-version/PDF-versions2.pdf` | 0.57 ms | 0.41 ms, pdfboss | 1.4x |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_no_extract_no_accessibility_owner_empty.pdf` | 3.73 ms | 2.78 ms, pdfboss | 1.3x |
| `pdf-differences/Negative-DashPhase/Negative-DashPhase.pdf` | 7.92 ms | 6.05 ms, hayro | 1.3x |
| `pdfjs/test/pdfs/issue18694.pdf` | 3.77 ms | 3.05 ms, PDFium | 1.2x |
| `ocrmypdf/tests/resources/3small.pdf` | 18.9 ms | 15.4 ms, hayro | 1.2x |
| `pdfjs/test/pdfs/shading_extend.pdf` | 8.90 ms | 7.27 ms, hayro | 1.2x |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF-TIKA-4444.pdf` | 105 ms | 86.3 ms, Poppler (Cairo) | 1.2x |

Pages that at least three families draw alike and we don't:

`pdfcpu/pkg/samples/annotations/CaretAnnotation.pdf` page 1, `pymupdf/tests/resources/test_4928.pdf` page 1.

## Every file

Open and first draw together, in ms. ✗ means a wrong picture, and a word means that there is no time.

| File | blood-pdf | PDFium | MuPDF | Poppler (Splash) | Poppler (Cairo) | hayro | pdfboss | pdf.js |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `pdfjs/test/pdfs/bug1669099.pdf` | 11.2 | 24.9 | 21.1 | 32.1 | 25.4 | 17.9 | 31.4 | 147 |
| `pdfjs/test/pdfs/issue18694.pdf` | 5.07 | 3.92 | 13.6 | 23.9 | 5.62 | 4.68 | 9.46 | 13.7 |
| `pdfjs/test/pdfs/issue4800.pdf` | 0.96 | 1.22 | 7.59 | 3.61 | 3.47 | 1.53 | 1.34 | 24.4 |
| `pdfjs/test/pdfs/shading_extend.pdf` | 11.3 | 9.90 | 29.5 | 51.0 | 14.0 | 7.27 | 37.8 | 37.2 |
| `pdfjs/test/pdfs/bug1937438_af_from_latex.pdf` | 3.08 | 6.00 | 10.9 | 7.18 | 5.62 | 4.33 | 3.92 | 31.2 |
| `pdfjs/test/pdfs/bitmap-template3-customat-tpgdon.pdf` | 4.79 | 3.72 | 8.91 | 19.9 | 4.48 | 3.99 | 12.1 | 38.2 |
| `pdfbox/pdfbox-layout-fop/src/test/resources/pdf/GlyphLayoutDIN91379Form.pdf` | 12.4 | 24.9 | 37.5 | 115 | 119 | 25.1 | 34.5 | 84.0 |
| `pdfbox/pdfbox-layout-fop/src/test/resources/pdf/GlyphLayoutDIN91379_ActualText.pdf` | 10.9 | 17.8 | 27.1 | 29.6 | 25.1 | 26.0 | 15.2 | 57.9 |
| `pdfbox/pdfbox-layout-awt/src/test/resources/pdf/GlyphLayoutDIN91379_ActualText.pdf` | 10.3 | 17.2 | 26.8 | 29.8 | 25.4 | 22.4 | 15.6 | 59.7 |
| `pdfbox/examples/src/test/resources/org/apache/pdfbox/examples/signature/sign_me.pdf` | 10.3 | 12.7 | 21.9 | 84.4 | 15.0 | 13.2 | 39.1 | 52.8 |
| `pdfbox/tools/src/test/resources/input/ImageIOUtil/png_demo.pdf` | 6.27 | 7.62 | 9.84 | 15.5 | 10.4 | 6.56 | 7.52 | 34.8 |
| `pdfbox/pdfbox/src/test/resources/input/merge/PDFBox.GlobalResourceMergeTest.Doc02.decoded.pdf` | 8.78 | 11.2 | 8.55 | 27.7 | 15.1 | 12.4 | 13.2 | 30.8 |
| `opendataloader/pdfs/01030000000107.pdf` | 18.8 | 45.2 | 115 | 83.6 | 51.2 | 15.2 | 76.6 | 64.7 |
| `opendataloader/pdfs/01030000000056.pdf` | 13.9 | 15.9 | 35.2 | 61.7 | 41.1 | 14.9 | 22.7 | 86.8 |
| `opendataloader/pdfs/01030000000046.pdf` | 7.19 | 9.50 | 43.8 | 24.8 | 14.8 | 22.1 | 15.7 | 135 |
| `opendataloader/pdfs/01030000000017.pdf` | 9.01 | 11.5 | 18.7 | 23.3 | 28.1 | 12.3 | 17.9 | 54.1 |
| `opendataloader/pdfs/01030000000160.pdf` | 5.37 | 7.82 | 22.5 | 17.8 | 9.13 | 6.36 | 8.55 | 35.3 |
| `opendataloader/pdfs/01030000000161.pdf` | 4.92 | 6.15 | 16.1 | 25.6 | 10.3 | 6.92 | 8.70 | 27.9 |
| `pdfplumber/tests/pdfs/pr-88-example.pdf` | 8.15 | 7.99 | 24.1 | 26.0 | 15.0 | 10.8 | 7.50 | 83.1 |
| `pdfplumber/tests/pdfs/test-punkt.pdf` | 5.36 | 4.57 | 14.9 | 26.0 | 8.02 | 4.80 | 10.9 | 40.8 |
| `pdfplumber/tests/pdfs/from-oss-fuzz/load/4736668896133120.pdf` | 4.37 ✗ | open | 9.53 ✗ | open | open | 4.05 ✗ | open | open |
| `pdfplumber/tests/pdfs/issue-33-lorem-ipsum.pdf` | 11.2 | 18.0 | 22.8 | 41.1 | 43.6 | 15.2 | 19.9 | 46.5 |
| `pdfplumber/tests/pdfs/issue-466-example.pdf` | 3.86 | 5.38 | 14.0 | 10.3 | 7.08 | 8.64 | 12.4 | 25.1 |
| `pdfplumber/tests/pdfs/issue-140-example.pdf` | 10.8 | 10.6 | 16.3 | 33.1 | 17.4 | 10.4 | 11.8 | 45.0 |
| `camelot/tests/files/tabula/icdar2013-dataset/competition-dataset-us/us-022.pdf` | 8.37 | 17.6 | 55.4 | 30.0 | 35.4 | 25.8 | 24.0 | 101 |
| `camelot/docs/benchmark/lattice/background_lines_1/background_lines_1.pdf` | 11.8 | 15.5 | 18.0 | 54.9 | 20.9 | 16.3 | 30.6 | 67.6 |
| `camelot/tests/files/twotables_1.pdf` | 14.9 | 17.8 | 19.3 | 61.2 | 27.4 | 17.7 | 28.0 | 61.7 |
| `camelot/tests/files/health_protected.pdf` | open | open | open | open | open | open | open | open |
| `camelot/docs/benchmark/stream/population_growth/population_growth.pdf` | 6.71 | 10.7 | 54.9 | 18.3 | 13.6 | 27.4 | 11.5 | 86.9 |
| `camelot/docs/_static/pdf/column_separators.pdf` | 5.99 | 10.1 | 28.3 | 28.4 | 21.4 | 13.8 | 15.4 | 52.0 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-us/us-032.pdf` | 11.1 | 14.5 | 27.4 | 35.3 | 22.3 | 15.6 | 18.4 | 55.7 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-us/us-001.pdf` | 14.2 | 23.4 | 27.4 | 34.4 | 28.3 | 19.0 | 29.6 | 98.8 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-us/us-015.pdf` | 10.7 | 13.3 | 23.2 | 35.2 | 27.5 | 15.3 | 19.1 | 68.4 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-us/us-031a.pdf` | 4.98 | 10.9 | 11.9 | 20.3 | 12.1 | 11.2 | 18.5 | 40.6 |
| `tabula/src/test/resources/technology/tabula/Publication_of_award_of_Bids_for_Transport_Sector__August_2016.pdf` | 8.60 | 11.2 | 17.1 | 31.5 | 20.5 | 14.2 | 18.6 | 86.4 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-eu/eu-003.pdf` | 17.3 | 16.9 | 36.3 | 33.9 | 27.8 | 17.6 | 22.5 | 75.8 |
| `ocrmypdf/tests/resources/2400dpi.pdf` | 12.0 | 18.0 | 27.3 | 32.3 | 130 | 12.8 | 53.8 | 196 |
| `ocrmypdf/tests/resources/tagged.pdf` | 3.53 | 6.09 | 64.8 | 74.2 | 73.5 | 6.84 | 7.91 | 32.2 |
| `ocrmypdf/tests/resources/3small.pdf` | 4.76 | 5.36 | 6.51 | 9.37 | 14.6 | 3.65 | 10.1 | 35.1 |
| `ocrmypdf/tests/resources/truetype_font_nomapping.pdf` | 4.71 | 4.37 | 13.0 | 31.0 | 7.18 | 4.70 | 9.53 | 31.4 |
| `ocrmypdf/tests/resources/poster.pdf` | 214 | 136 | 501 | 478 | 106 | 106 | 341 | 68.1 ✗ |
| `ocrmypdf/tests/resources/negzero.pdf` | 9.15 | 7.73 | 15.5 | 31.6 | 15.8 | 7.75 | 24.3 | 34.1 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/GHOSTSCRIPT-698721-0.zip-6.pdf` | 50.2 | 55.5 | 182 | 114 | 96.6 | 55.1 | 108 ✗ | 380 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/custom-properties.pdf` | 3.32 | 3.92 | 12.0 | 7.25 | 4.39 | 4.31 | 6.54 | 18.8 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/0000301.pdf` | 2.85 | 8.04 | 14.8 | 21.9 | 9.75 | 4.66 | 11.2 ✗ | 32.0 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/TrueTypeTablesGlyphDataTableReadGlyphsError.pdf` | 65.4 | 67.3 | 154 | 77.2 | 90.1 | 29.7 | 11.1 ✗ | 253 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/MOZILLA-2775-1.pdf` | 9.50 | 12.9 | 45.6 | 39.4 | 26.2 | 20.9 | 26.4 | 122 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/DeviceN_CS_test.pdf` | 15.7 | 21.6 | 88.3 | 45.2 | 41.4 | 33.6 | 34.9 | 170 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_no_extract_no_accessibility_owner_empty.pdf` | 5.24 | 5.19 | 8.08 | 11.5 | 9.07 | 4.36 | 2.51 | 17.4 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_JBIG2.pdf` | 3.09 | 3.93 | 13.6 | 11.1 | 5.39 | 4.70 | 7.56 | 36.9 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF-TIKA-4444.pdf` | 12.5 | 11.2 | 19.2 | 29.7 | 12.4 | 16.0 | 34.5 | 57.9 |
| `tika/tika-eval/tika-eval-app/src/test/resources/test-dirs/raw_input/file1.pdf` | open | open | open | open | open | open | open | open |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_incrementalUpdates.pdf` | 10.1 | 9.05 | 46.4 | 47.0 | 17.3 | 10.4 | 15.6 | 67.4 |
| `tika/tika-serialization/src/test/resources/test-documents/testOverlappingText.pdf` | 3.90 | 5.14 | 9.30 | 11.8 | 8.62 | 4.32 | 3.53 | 16.6 |
| `pdfcpu/pkg/samples/form/reset/ukrainian-reset.pdf` | 27.8 | 21.0 | 24.8 | 38.5 | 35.0 | 14.4 | 10.5 | 66.2 |
| `pdfcpu/pkg/samples/form/multifill/csv/person_34.pdf` | 16.4 | 17.7 | 29.8 | 37.5 | 30.2 | 20.1 | 19.3 | 81.0 |
| `pdfcpu/pkg/samples/annotations/CaretAnnotation.pdf` | 3.65 ✗ | 4.95 | 14.9 | 6.64 | 7.52 | 5.24 | 4.73 | 13.8 |
| `pdfcpu/pkg/samples/form/demo/ukrainian.pdf` | 14.4 | 12.2 | 21.2 | 23.5 | 18.9 | 16.8 | 16.2 | 69.8 |
| `pdfcpu/pkg/samples/images/imageUpdatedByPageNrAndIdAnyGray.pdf` | 6.70 | 5.50 | 18.8 | 29.7 | 8.83 | 10.1 | 16.8 | 45.5 |
| `pdfcpu/pkg/samples/watermark/pdf/PdfMultistamp13.pdf` | 7.22 | 8.19 ✗ | 22.9 ✗ | 15.4 | 12.3 | 5.93 ✗ | 8.29 | 32.4 |
| `pdf-differences/PDF-version/PDF-versions2.pdf` | 0.62 | 0.65 | 1.15 | 1.78 | 1.62 | 0.53 | 0.41 | 6.84 |
| `pdf-differences/TextClipModeChanges/TextClippingModeChanges.pdf` | 6.32 | 9.63 ✗ | 14.3 ✗ | 37.5 | 17.2 | 6.35 ✗ | 11.8 | 21.4 ✗ |
| `pdf-differences/ColorBurn-ColorDodge/ColorBurn.pdf` | 5.76 | 19.0 | 18.4 | 35.5 | 18.3 | 6.12 | 10.3 | 23.6 |
| `pdf-differences/Negative-DashPhase/Negative-DashPhase.pdf` | 9.33 | 8.30 ✗ | 10.1 | 16.7 ✗ | 16.1 | 6.33 | 8.11 ✗ | 19.1 |
| `pdf-differences/Inline-Image-Abbreviations/InlineAbbreviations.pdf` | 10.1 | 9.36 | 7.96 | 30.8 ✗ | 11.7 ✗ | 11.2 | 17.1 ✗ | 33.9 |
| `pdf-differences/Atomic-Fill+Stroke/FillStrokeOrdering.pdf` | 0.75 | 0.80 | 1.74 | 2.78 | 1.68 | 0.66 | 0.61 | 15.1 |
| `pymupdf/tests/resources/test_4363.pdf` | 23.0 | 29.8 | 52.6 | 112 | 13.3 | 11.3 | 76.6 | 72.1 |
| `pymupdf/tests/resources/4.pdf` | 5.20 | 9.44 | 55.4 | 15.1 | 11.4 | 22.3 | 13.0 ✗ | 118 |
| `pymupdf/tests/resources/test_4712_b.pdf` | 5.91 | 5.83 | 11.1 | 22.4 | 11.0 | 4.78 | 8.55 | 18.8 |
| `pymupdf/tests/resources/test_4928.pdf` | 4.46 ✗ | 6.29 ✗ | 21.9 ✗ | 17.5 ✗ | 11.8 ✗ | 4.76 ✗ | 4.00 | 32.7 ✗ |
| `pymupdf/tests/resources/test_2548.pdf` | 6.84 | 13.3 | timeout | 36.5 | 16.9 | 15.2 | 20.2 | 81.7 |
| `pymupdf/tests/resources/test_5001.pdf` | 371 | 568 | 1,228 | 1,127 | 449 | 275 | 900 | 686 |
