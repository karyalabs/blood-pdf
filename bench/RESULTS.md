# Benchmark results

> **Preliminary: a cloud virtual machine, 72 files, 3 rounds.** Don't quote these numbers. They show us where we stand until the run on a real Mac.
>
> - We are not the fastest. In a new process, PDFium and hayro open a file and draw page 1 in about nine tenths of our time, though for hayro and PDFium the interval reaches 1.
>   Opening alone is where we are furthest behind: all but Poppler's Cairo backend and pdf.js do it faster.
> - We are ahead of MuPDF, both Poppler backends, pdfboss and pdf.js in first draws and whole documents, and ahead of everyone when a page is drawn again, on the geometric mean.
> - Our program is the smallest as each engine ships. Without the fonts it carries, pdfboss is smaller than ours, which carries none.
> - Our memory is among the highest of the native engines.
>
> A compiler ran beside the last file of the last round (`pymupdf/tests/resources/test_2548.pdf`); its middle round decides, so the numbers hold.

Written by `bench/run.py`. 2026-12-25, Intel(R) Xeon(R) Processor @ 2.10GHz, 4 cores, Linux-6.18.44-fc-v5705-x86_64-with-glibc2.39, a virtual machine. 72 files, 2.0 pixels per point, 3 rounds. The machine's load just before was 0.6. Engine versions: blood-pdf bf7d6e9f0b, PDFium 8230, MuPDF 1.28.7, Poppler (Splash) 26.12.0, Poppler (Cairo) 26.12.0, hayro 0.10.0, pdfboss 2.18.0, pdf.js 6.5.438 in Chromium 159.0.8154.112.

How it is measured, and what is wrong with it, is in [README.md](README.md). Every ratio below is the other engine's time divided by ours: above 1 we are faster, below 1 we are slower.

## Files we never tuned on (60)

Geometric mean of the ratios over the files that both engines draw right, with a 95% interval, and in how many files we are faster.

| Against | Open the file | First draw of page 1 | Open and first draw together | Draw page 1 again | Whole document, one worker | Whole document, all workers |
| --- | --- | --- | --- | --- | --- | --- |
| PDFium | 0.63 (0.57–0.69), 6 of 52 | 0.92 (0.84–1.01), 22 of 52 | 0.92 (0.84–1.00), 23 of 52 | 1.51 (1.22–1.99), 37 of 52 | 0.97 (0.87–1.09), 27 of 51 | 1.05 (0.87–1.26), 9 of 18 |
| MuPDF | 0.78 (0.70–0.87), 7 of 52 | 1.92 (1.64–2.29), 47 of 52 | 2.01 (1.73–2.35), 48 of 52 | 1.54 (1.18–2.02), 28 of 52 | 2.11 (1.75–2.57), 45 of 51 | 2.54 (1.75–3.72), 16 of 17 |
| Poppler (Splash) | 0.70 (0.64–0.77), 8 of 53 | 2.49 (2.22–2.81), 53 of 53 | 2.51 (2.24–2.81), 53 of 53 | 5.69 (4.62–7.34), 53 of 53 | 2.91 (2.55–3.31), 53 of 53 | 2.90 (2.36–3.62), 19 of 20 |
| Poppler (Cairo) | 3.06 (2.85–3.27), 54 of 54 | 1.46 (1.27–1.72), 41 of 54 | 1.55 (1.36–1.82), 45 of 54 | 1.71 (1.29–2.49), 38 of 54 | 1.67 (1.44–1.97), 46 of 54 | 1.97 (1.50–2.71), 17 of 20 |
| hayro | 0.38 (0.36–0.41), 0 of 53 | 0.92 (0.81–1.05), 23 of 53 | 0.89 (0.79–1.01), 21 of 53 | 1.46 (1.20–1.83), 34 of 53 | 0.93 (0.81–1.06), 23 of 52 | 1.13 (0.96–1.29), 14 of 18 |
| pdfboss | 0.60 (0.55–0.66), 4 of 49 | 1.40 (1.20–1.61), 41 of 49 | 1.35 (1.17–1.57), 39 of 49 | 3.40 (2.62–4.67), 47 of 49 | 1.61 (1.36–1.94), 39 of 48 | 1.68 (1.33–2.06), 16 of 17 |
| pdf.js | 6.71 (6.10–7.39), 53 of 53 | 4.70 (3.90–5.66), 53 of 53 | 4.76 (4.00–5.63), 53 of 53 | 7.37 (5.66–10.08), 52 of 53 | 4.99 (4.16–5.96), 53 of 53 | – |

Times in ms on the files that every engine draws right: middle file / slowest tenth starts at / sum.

| Engine | Open the file (45 files) | First draw of page 1 (45 files) | Open and first draw together (45 files) | Draw page 1 again (45 files) | Whole document, one worker (43 files) | Whole document, all workers (14 files) |
| --- | --- | --- | --- | --- | --- | --- |
| **blood-pdf** | 0.28 / 0.45 / 15.2 | 8.93 / 17.9 / 842 | 9.21 / 18.4 / 857 | 2.47 / 5.55 / 403 | 10.4 / 33.2 / 1,319 | 10.1 / 46.9 / 306 |
| PDFium | 0.18 / 0.41 / 10.2 | 8.21 / 15.0 / 897 | 8.44 / 15.3 / 910 | 3.44 / 9.02 / 630 | 11.1 / 28.3 / 1,404 | 13.4 / 62.1 / 302 |
| MuPDF | 0.19 / 0.75 / 15.1 | 15.0 / 46.6 / 1,958 | 16.4 / 48.3 / 2,003 | 2.23 / 17.8 / 1,050 | 20.0 / 72.8 / 3,860 | 21.0 / 111 / 889 |
| Poppler (Splash) | 0.18 / 0.50 / 12.5 | 23.5 / 38.4 / 1,986 | 24.3 / 39.3 / 2,028 | 14.6 / 27.2 / 1,626 | 32.5 / 106 / 4,335 | 36.2 / 141 / 1,001 |
| Poppler (Cairo) | 0.93 / 1.29 / 47.6 | 13.4 / 28.1 / 1,032 | 14.2 / 29.1 / 1,080 | 3.67 / 14.6 / 592 | 18.1 / 78.5 / 1,946 | 26.1 / 96.8 / 625 |
| hayro | 0.10 / 0.23 / 6.35 | 8.63 / 18.7 / 644 | 8.84 / 18.8 / 651 | 3.85 / 7.63 / 378 | 10.3 / 29.6 / 1,232 | 13.6 / 68.1 / 340 |
| pdfboss | 0.15 / 0.39 / 10.4 | 11.9 / 29.6 / 1,405 | 12.0 / 29.9 / 1,415 | 8.98 / 25.8 / 1,251 | 19.8 / 65.3 / 3,138 | 18.5 / 110 / 646 |
| pdf.js | 2.04 / 4.59 / 110 | 44.6 / 103 / 2,574 | 46.1 / 106 / 2,681 | 16.5 / 16.8 / 929 | 56.3 / 214 / 4,615 | – |

## Files we did tune on (12)

Geometric mean of the ratios over the files that both engines draw right, with a 95% interval, and in how many files we are faster.

| Against | Open the file | First draw of page 1 | Open and first draw together | Draw page 1 again | Whole document, one worker | Whole document, all workers |
| --- | --- | --- | --- | --- | --- | --- |
| PDFium | 0.86 (0.65–1.14), 4 of 12 | 0.92 (0.66–1.28), 5 of 12 | 0.94 (0.71–1.26), 5 of 12 | 1.18 (0.86–1.62), 7 of 12 | 0.94 (0.68–1.30), 5 of 12 | – |
| MuPDF | 1.05 (0.76–1.56), 5 of 12 | 1.76 (1.25–2.64), 11 of 12 | 1.81 (1.34–2.59), 11 of 12 | 1.01 (0.67–1.55), 5 of 12 | 1.83 (1.37–2.60), 11 of 12 | – |
| Poppler (Splash) | 0.88 (0.67–1.17), 4 of 12 | 2.77 (2.17–3.78), 12 of 12 | 2.80 (2.22–3.78), 12 of 12 | 6.31 (4.64–8.41), 12 of 12 | 2.95 (2.30–4.09), 12 of 12 | – |
| Poppler (Cairo) | 3.36 (3.07–3.65), 12 of 12 | 1.38 (0.96–2.16), 7 of 12 | 1.48 (1.06–2.24), 7 of 12 | 1.15 (0.80–1.76), 6 of 12 | 1.53 (1.05–2.38), 8 of 12 | – |
| hayro | 0.39 (0.35–0.44), 0 of 12 | 0.98 (0.71–1.35), 6 of 12 | 0.94 (0.70–1.27), 6 of 12 | 1.19 (0.89–1.58), 7 of 12 | 0.91 (0.67–1.23), 5 of 12 | – |
| pdfboss | 0.52 (0.47–0.58), 0 of 12 | 1.51 (1.21–1.86), 10 of 12 | 1.44 (1.16–1.77), 10 of 12 | 3.13 (2.03–4.68), 11 of 12 | 1.40 (1.11–1.77), 10 of 12 | – |
| pdf.js | 7.54 (5.80–9.79), 12 of 12 | 4.37 (3.04–6.64), 12 of 12 | 4.48 (3.16–6.54), 12 of 12 | 8.77 (5.05–20.64), 12 of 12 | 4.87 (3.37–7.34), 12 of 12 | – |

Times in ms on the files that every engine draws right: middle file / slowest tenth starts at / sum.

| Engine | Open the file (12 files) | First draw of page 1 (12 files) | Open and first draw together (12 files) | Draw page 1 again (12 files) | Whole document, one worker (12 files) | Whole document, all workers (1 files) |
| --- | --- | --- | --- | --- | --- | --- |
| **blood-pdf** | 0.32 / 0.43 / 4.00 | 10.1 / 13.2 / 109 | 10.5 / 13.5 / 113 | 2.62 / 3.40 / 32.6 | 9.60 / 14.4 / 113 | 12.4 / 12.4 / 12.4 |
| PDFium | 0.34 / 0.57 / 3.85 | 8.37 / 22.1 / 118 | 8.68 / 22.6 / 122 | 3.80 / 5.74 / 42.0 | 8.69 / 21.7 / 123 | 13.8 / 13.8 / 13.8 |
| MuPDF | 0.24 / 1.26 / 5.85 | 11.9 / 26.3 / 184 | 13.9 / 27.1 / 198 | 2.15 / 8.56 / 48.4 | 12.3 / 25.9 / 190 | 7.78 / 7.78 / 7.78 |
| Poppler (Splash) | 0.23 / 0.65 / 4.29 | 23.3 / 77.4 / 374 | 24.3 / 78.2 / 386 | 17.2 / 36.5 / 257 | 25.4 / 79.7 / 412 | 25.2 / 25.2 / 25.2 |
| Poppler (Cairo) | 0.98 / 1.41 / 13.4 | 12.4 / 20.2 / 205 | 13.4 / 21.6 / 218 | 2.70 / 6.36 / 39.3 | 11.7 / 25.1 / 221 | 15.9 / 15.9 / 15.9 |
| hayro | 0.12 / 0.20 / 1.64 | 7.69 / 18.3 / 117 | 7.81 / 18.5 / 119 | 3.40 / 5.38 / 39.2 | 8.18 / 18.0 / 113 | 11.8 / 11.8 / 11.8 |
| pdfboss | 0.15 / 0.24 / 2.16 | 12.2 / 30.3 / 186 | 12.4 / 30.6 / 188 | 8.77 / 23.6 / 137 | 13.3 / 31.1 / 182 | 14.0 / 14.0 / 14.0 |
| pdf.js | 1.93 / 6.32 / 35.4 | 30.2 / 66.9 / 447 | 32.1 / 75.1 / 484 | 16.6 / 16.7 / 198 | 34.7 / 71.6 / 500 | – |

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
| PDFium | 0.93 (63) | 0.92 (64) | 0.91 (67) | 0.90 (69) |
| MuPDF | 1.99 (63) | 1.97 (64) | 1.98 (66) | 1.95 (69) |
| Poppler (Splash) | 2.56 (65) | 2.56 (65) | 2.51 (67) | 2.48 (69) |
| Poppler (Cairo) | 1.54 (66) | 1.54 (66) | 1.52 (68) | 1.50 (69) |
| hayro | 0.91 (64) | 0.90 (65) | 0.90 (66) | 0.87 (70) |
| pdfboss | 1.36 (60) | 1.37 (61) | 1.36 (65) | 1.29 (69) |
| pdf.js | 4.71 (65) | 4.71 (65) | 4.60 (67) | 4.36 (69) |

## Memory and size

Memory is the most a process holds after opening a file and drawing page 1, the file included, in the middle file and in the largest. Size is what the engine adds to a stripped program, plus the shared libraries it brings.

| Engine | Memory, middle | Memory, most | Program | Libraries | Sum |
| --- | --- | --- | --- | --- | --- |
| **blood-pdf** | 22 MB | 282 MB | 2.93 MB | none | 2.93 MB |
| PDFium | 13 MB | 155 MB | 0.00 MB | 7.14 MB | 7.14 MB |
| MuPDF | 16 MB | 221 MB | 40.93 MB | none | 40.93 MB |
| Poppler (Splash) | 26 MB | 190 MB | 0.01 MB | 72.73 MB (4.80 MB its own) | 72.74 MB |
| Poppler (Cairo) | 28 MB | 143 MB | 0.00 MB | 79.90 MB (5.45 MB its own) | 79.90 MB |
| hayro | 16 MB | 195 MB | 6.39 MB | none | 6.39 MB |
| pdfboss | 14 MB | 156 MB | 9.10 MB | none | 9.10 MB |
| pdf.js | not measured | not measured | 1.75 MB | 3.37 MB | 5.12 MB |

Ours carries no fonts and takes them from the system. Without the fonts and character maps they carry, the others weigh: MuPDF 4.76 MB, hayro 5.63 MB, pdfboss 2.73 MB. MuPDF is then also without its other formats and JavaScript.

## Spread

The middle file's distance between its slowest and fastest round, as a share of the middle one, first draw: **blood-pdf** 19%, PDFium 19%, MuPDF 12%, Poppler (Splash) 10%, Poppler (Cairo) 12%, hayro 19%, pdfboss 16%, pdf.js 19%.

The picture that was timed was the picture that was checked in all but 0 of 485 cases.

Drawn again, a page should look the same. It was not the same to the last bit for: nobody.

## Where we lose

Open and first draw together: someone beats us in 48 of the 67 files we draw right. The worst:

| File | Ours | Best | By |
| --- | --- | --- | --- |
| `pdfcpu/pkg/samples/form/reset/ukrainian-reset.pdf` | 29.0 ms | 9.44 ms, pdfboss | 3.1x |
| `pdfjs/test/pdfs/shading_extend.pdf` | 17.4 ms | 6.22 ms, hayro | 2.8x |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/TrueTypeTablesGlyphDataTableReadGlyphsError.pdf` | 61.2 ms | 24.4 ms, hayro | 2.5x |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_no_extract_no_accessibility_owner_empty.pdf` | 6.85 ms | 2.74 ms, hayro | 2.5x |
| `tika/tika-serialization/src/test/resources/test-documents/testOverlappingText.pdf` | 6.53 ms | 2.76 ms, pdfboss | 2.4x |
| `pdfjs/test/pdfs/issue18694.pdf` | 6.25 ms | 2.67 ms, PDFium | 2.3x |
| `pymupdf/tests/resources/test_4712_b.pdf` | 7.74 ms | 3.70 ms, hayro | 2.1x |
| `pdf-differences/Inline-Image-Abbreviations/InlineAbbreviations.pdf` | 15.0 ms | 7.37 ms, PDFium | 2.0x |
| `ocrmypdf/tests/resources/negzero.pdf` | 9.22 ms | 4.72 ms, hayro | 2.0x |
| `ocrmypdf/tests/resources/poster.pdf` | 180 ms | 92.9 ms, Poppler (Cairo) | 1.9x |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/custom-properties.pdf` | 4.79 ms | 2.47 ms, PDFium | 1.9x |
| `pymupdf/tests/resources/test_4363.pdf` | 22.2 ms | 11.8 ms, hayro | 1.9x |
| `pdf-differences/Negative-DashPhase/Negative-DashPhase.pdf` | 10.1 ms | 5.36 ms, hayro | 1.9x |
| `pymupdf/tests/resources/test_5001.pdf` | 428 ms | 236 ms, hayro | 1.8x |
| `ocrmypdf/tests/resources/truetype_font_nomapping.pdf` | 5.44 ms | 3.07 ms, PDFium | 1.8x |

Draw page 1 again: someone beats us in 50 of the 67 files we draw right. The worst:

| File | Ours | Best | By |
| --- | --- | --- | --- |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_no_extract_no_accessibility_owner_empty.pdf` | 1.60 ms | 0.38 ms, MuPDF | 4.2x |
| `pdfjs/test/pdfs/bug1937438_af_from_latex.pdf` | 2.09 ms | 0.52 ms, MuPDF | 4.0x |
| `tika/tika-serialization/src/test/resources/test-documents/testOverlappingText.pdf` | 1.72 ms | 0.48 ms, MuPDF | 3.6x |
| `pdf-differences/Negative-DashPhase/Negative-DashPhase.pdf` | 3.10 ms | 1.09 ms, MuPDF | 2.8x |
| `pymupdf/tests/resources/test_4363.pdf` | 9.21 ms | 3.59 ms, Poppler (Cairo) | 2.6x |
| `pdfjs/test/pdfs/issue18694.pdf` | 2.69 ms | 1.12 ms, PDFium | 2.4x |
| `pdf-differences/PDF-version/PDF-versions2.pdf` | 0.04 ms | 0.02 ms, Poppler (Cairo) | 2.3x |
| `pdfplumber/tests/pdfs/test-punkt.pdf` | 2.46 ms | 1.13 ms, PDFium | 2.2x |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-us/us-031a.pdf` | 2.40 ms | 1.13 ms, MuPDF | 2.1x |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/custom-properties.pdf` | 1.82 ms | 0.87 ms, PDFium | 2.1x |
| `pymupdf/tests/resources/test_4712_b.pdf` | 2.00 ms | 1.02 ms, Poppler (Cairo) | 2.0x |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/MOZILLA-2775-1.pdf` | 3.63 ms | 1.96 ms, MuPDF | 1.8x |
| `pdfbox/examples/src/test/resources/org/apache/pdfbox/examples/signature/sign_me.pdf` | 6.61 ms | 3.60 ms, Poppler (Cairo) | 1.8x |
| `camelot/docs/benchmark/stream/population_growth/population_growth.pdf` | 2.32 ms | 1.26 ms, MuPDF | 1.8x |
| `ocrmypdf/tests/resources/negzero.pdf` | 2.91 ms | 1.59 ms, Poppler (Cairo) | 1.8x |

Whole document, one worker: someone beats us in 44 of the 67 files we draw right. The worst:

| File | Ours | Best | By |
| --- | --- | --- | --- |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_no_extract_no_accessibility_owner_empty.pdf` | 7.71 ms | 2.16 ms, pdfboss | 3.6x |
| `pdfjs/test/pdfs/shading_extend.pdf` | 17.7 ms | 5.57 ms, hayro | 3.2x |
| `pdfjs/test/pdfs/issue18694.pdf` | 6.10 ms | 2.12 ms, PDFium | 2.9x |
| `tika/tika-serialization/src/test/resources/test-documents/testOverlappingText.pdf` | 6.64 ms | 2.46 ms, pdfboss | 2.7x |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/TrueTypeTablesGlyphDataTableReadGlyphsError.pdf` | 61.7 ms | 23.4 ms, hayro | 2.6x |
| `pdfcpu/pkg/samples/form/reset/ukrainian-reset.pdf` | 25.1 ms | 9.57 ms, pdfboss | 2.6x |
| `pdf-differences/Inline-Image-Abbreviations/InlineAbbreviations.pdf` | 17.8 ms | 7.34 ms, hayro | 2.4x |
| `pdf-differences/Negative-DashPhase/Negative-DashPhase.pdf` | 10.2 ms | 4.28 ms, hayro | 2.4x |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/custom-properties.pdf` | 4.27 ms | 1.99 ms, PDFium | 2.1x |
| `pymupdf/tests/resources/test_4363.pdf` | 19.3 ms | 9.07 ms, hayro | 2.1x |
| `ocrmypdf/tests/resources/poster.pdf` | 184 ms | 89.2 ms, Poppler (Cairo) | 2.1x |
| `pdfcpu/pkg/samples/form/multifill/csv/person_34.pdf` | 22.0 ms | 11.6 ms, PDFium | 1.9x |
| `pdfplumber/tests/pdfs/test-punkt.pdf` | 13.9 ms | 7.67 ms, PDFium | 1.8x |
| `pymupdf/tests/resources/test_5001.pdf` | 450 ms | 254 ms, hayro | 1.8x |
| `pdfjs/test/pdfs/bug1937438_af_from_latex.pdf` | 5.05 ms | 2.91 ms, pdfboss | 1.7x |

Pages that at least three families draw alike and we don't:

`pdfcpu/pkg/samples/annotations/CaretAnnotation.pdf` page 1, `pymupdf/tests/resources/test_4928.pdf` page 1.

## Every file

Open and first draw together, in ms. ✗ means a wrong picture, and a word means that there is no time.

| File | blood-pdf | PDFium | MuPDF | Poppler (Splash) | Poppler (Cairo) | hayro | pdfboss | pdf.js |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `pdfjs/test/pdfs/bug1669099.pdf` | 12.0 | 23.1 | 16.1 | 28.1 | 21.0 | 17.2 | 21.2 | 104 |
| `pdfjs/test/pdfs/issue18694.pdf` | 6.25 | 2.67 | 11.6 | 20.4 | 4.02 | 3.28 | 8.88 | 17.0 |
| `pdfjs/test/pdfs/issue4800.pdf` | 0.76 | 0.99 | 6.18 | 2.33 | 2.45 | 1.35 | 1.10 | 14.0 |
| `pdfjs/test/pdfs/shading_extend.pdf` | 17.4 | 8.45 | 27.1 | 44.5 | 16.6 | 6.22 | 35.7 | 23.9 |
| `pdfjs/test/pdfs/bug1937438_af_from_latex.pdf` | 5.19 | 4.09 | 8.36 | 6.61 | 5.00 | 3.53 | 3.37 | 31.8 |
| `pdfjs/test/pdfs/bitmap-template3-customat-tpgdon.pdf` | 5.21 | 3.13 | 7.82 | 15.4 | 4.02 | 3.01 | 9.72 | 30.3 |
| `pdfbox/pdfbox-layout-fop/src/test/resources/pdf/GlyphLayoutDIN91379Form.pdf` | 13.5 | 22.6 | 40.5 | 103 | 86.0 | 21.4 | 30.6 | 75.1 |
| `pdfbox/pdfbox-layout-fop/src/test/resources/pdf/GlyphLayoutDIN91379_ActualText.pdf` | 11.0 | 16.8 | 24.2 | 25.1 | 21.6 | 18.5 | 17.1 | 47.3 |
| `pdfbox/pdfbox-layout-awt/src/test/resources/pdf/GlyphLayoutDIN91379_ActualText.pdf` | 9.94 | 16.0 | 22.2 | 24.6 | 20.8 | 18.5 | 12.6 | 44.4 |
| `pdfbox/examples/src/test/resources/org/apache/pdfbox/examples/signature/sign_me.pdf` | 13.5 | 8.92 | 18.3 | 78.2 | 13.3 | 9.40 | 29.1 | 38.5 |
| `pdfbox/tools/src/test/resources/input/ImageIOUtil/png_demo.pdf` | 7.01 | 5.41 | 8.83 | 13.7 | 10.0 | 5.05 | 5.98 | 32.4 |
| `pdfbox/pdfbox/src/test/resources/input/merge/PDFBox.GlobalResourceMergeTest.Doc02.decoded.pdf` | 11.3 | 10.2 | 7.23 | 24.1 | 13.6 | 12.0 | 12.1 | 24.9 |
| `opendataloader/pdfs/01030000000107.pdf` | 20.1 | 32.9 | 67.1 | 78.5 | 45.1 | 14.0 | 51.6 | 51.8 |
| `opendataloader/pdfs/01030000000056.pdf` | 15.6 | 12.8 | 28.5 | 37.6 | 28.0 | 11.4 | 20.9 | 64.5 |
| `opendataloader/pdfs/01030000000046.pdf` | 6.01 | 8.44 | 37.7 | 14.7 | 13.6 | 18.9 | 12.0 | 106 |
| `opendataloader/pdfs/01030000000017.pdf` | 8.51 | 8.95 | 16.9 | 21.6 | 17.0 | 10.4 | 17.3 | 48.6 |
| `opendataloader/pdfs/01030000000160.pdf` | 4.62 | 4.83 | 13.9 | 15.2 | 7.73 | 5.79 | 6.49 | 23.9 |
| `opendataloader/pdfs/01030000000161.pdf` | 4.23 | 4.82 | 14.0 | 16.0 | 7.70 | 6.42 | 6.59 | 20.5 |
| `pdfplumber/tests/pdfs/pr-88-example.pdf` | 9.21 | 6.31 | 20.1 | 16.2 | 14.1 | 8.55 | 6.56 | 62.1 |
| `pdfplumber/tests/pdfs/test-punkt.pdf` | 5.49 | 4.38 | 10.1 | 22.6 | 6.50 | 3.79 | 9.01 | 33.4 |
| `pdfplumber/tests/pdfs/from-oss-fuzz/load/4736668896133120.pdf` | 7.54 ✗ | open | 8.94 ✗ | open | open | 2.98 ✗ | open | open |
| `pdfplumber/tests/pdfs/issue-33-lorem-ipsum.pdf` | 8.71 | 10.8 | 16.0 | 35.7 | 24.9 | 12.2 | 16.2 | 39.5 |
| `pdfplumber/tests/pdfs/issue-466-example.pdf` | 4.49 | 4.27 | 11.7 | 8.49 | 6.45 | 6.06 | 8.30 | 17.5 |
| `pdfplumber/tests/pdfs/issue-140-example.pdf` | 11.0 | 8.01 | 12.7 | 24.3 | 14.2 | 6.56 | 8.59 | 33.0 |
| `camelot/tests/files/tabula/icdar2013-dataset/competition-dataset-us/us-022.pdf` | 10.3 | 10.3 | 38.2 | 26.0 | 19.2 | 18.8 | 14.2 | 95.2 |
| `camelot/docs/benchmark/lattice/background_lines_1/background_lines_1.pdf` | 9.45 | 13.4 | 10.7 | 31.2 | 15.6 | 12.9 | 24.7 | 54.7 |
| `camelot/tests/files/twotables_1.pdf` | 15.4 | 14.9 | 14.1 | 38.3 | 24.0 | 11.6 | 21.9 | 50.2 |
| `camelot/tests/files/health_protected.pdf` | open | open | open | open | open | open | open | open |
| `camelot/docs/benchmark/stream/population_growth/population_growth.pdf` | 8.53 | 6.50 | 34.2 | 13.9 | 10.9 | 21.6 | 9.44 | 66.2 |
| `camelot/docs/_static/pdf/column_separators.pdf` | 7.90 | 7.21 | 15.0 | 24.8 | 11.3 | 8.73 | 14.0 | 40.3 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-us/us-032.pdf` | 12.6 | 9.53 | 17.7 | 24.6 | 19.2 | 8.92 | 13.4 | 46.1 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-us/us-001.pdf` | 11.3 | 13.0 | 20.3 | 29.3 | 24.2 | 14.7 | 16.4 | 66.0 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-us/us-015.pdf` | 10.7 | 10.3 | 17.4 | 26.4 | 18.2 | 10.1 | 15.0 | 47.2 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-us/us-031a.pdf` | 6.20 | 6.70 | 9.44 | 17.0 | 9.85 | 8.84 | 12.0 | 19.3 |
| `tabula/src/test/resources/technology/tabula/Publication_of_award_of_Bids_for_Transport_Sector__August_2016.pdf` | 9.92 | 9.31 | 13.6 | 21.6 | 16.4 | 12.2 | 16.4 | 60.6 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-eu/eu-003.pdf` | 12.4 | 13.7 | 32.0 | 25.7 | 22.8 | 11.2 | 18.8 | 57.4 |
| `ocrmypdf/tests/resources/2400dpi.pdf` | 9.70 | 15.3 | 20.8 | 26.8 | 77.0 | 8.60 | 45.2 | 154 |
| `ocrmypdf/tests/resources/tagged.pdf` | 5.63 | 4.24 | 49.2 | 66.8 | 65.0 | 5.37 | 7.70 | 34.6 |
| `ocrmypdf/tests/resources/3small.pdf` | 3.37 | 3.40 | 5.22 | 8.85 | 12.1 | 2.21 | 9.85 | 31.3 |
| `ocrmypdf/tests/resources/truetype_font_nomapping.pdf` | 5.44 | 3.07 | 9.27 | 20.0 | 5.77 | 3.21 | 8.49 | 31.8 |
| `ocrmypdf/tests/resources/poster.pdf` | 180 | 117 | 305 | 434 | 92.9 | 95.3 | 250 | 43.9 ✗ |
| `ocrmypdf/tests/resources/negzero.pdf` | 9.22 | 6.05 | 11.6 | 19.7 | 9.03 | 4.72 | 20.6 | 18.4 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/GHOSTSCRIPT-698721-0.zip-6.pdf` | 33.1 | 47.4 | 143 | 81.2 | 77.3 | 45.0 | 83.5 ✗ | 297 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/custom-properties.pdf` | 4.79 | 2.47 | 9.85 | 5.62 | 3.83 | 2.83 | 5.99 | 15.2 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/0000301.pdf` | 3.28 | 6.64 | 12.4 | 12.3 | 8.11 | 4.17 | 9.57 ✗ | 32.3 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/TrueTypeTablesGlyphDataTableReadGlyphsError.pdf` | 61.2 | 62.8 | 113 | 72.2 | 68.3 | 24.4 | 7.71 ✗ | 188 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/MOZILLA-2775-1.pdf` | 11.5 | 9.62 | 38.6 | 22.9 | 22.4 | 16.5 | 23.1 | 106 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/DeviceN_CS_test.pdf` | 18.4 | 20.8 | 82.9 | 39.3 | 29.1 | 30.1 | 27.8 | 130 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_no_extract_no_accessibility_owner_empty.pdf` | 6.85 | 4.26 | 7.74 | 11.1 | 8.45 | 2.74 | 2.78 | 15.1 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_JBIG2.pdf` | 4.63 | 3.65 | 11.1 | 8.09 | 4.31 | 3.73 | 6.64 | 31.5 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF-TIKA-4444.pdf` | 14.3 | 9.62 | 16.5 | 28.5 | 11.8 | 12.0 | 29.9 | 41.2 |
| `tika/tika-eval/tika-eval-app/src/test/resources/test-dirs/raw_input/file1.pdf` | open | open | open | open | open | open | open | open |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_incrementalUpdates.pdf` | 10.9 | 7.95 | 35.5 | 35.6 | 15.2 | 8.39 | 13.2 | 53.9 |
| `tika/tika-serialization/src/test/resources/test-documents/testOverlappingText.pdf` | 6.53 | 4.06 | 8.23 | 10.5 | 8.46 | 2.88 | 2.76 | 16.6 |
| `pdfcpu/pkg/samples/form/reset/ukrainian-reset.pdf` | 29.0 | 14.0 | 18.2 | 31.9 | 28.0 | 11.9 | 9.44 | 60.3 |
| `pdfcpu/pkg/samples/form/multifill/csv/person_34.pdf` | 17.6 | 12.5 | 24.5 | 30.0 | 26.4 | 14.2 | 18.7 | 60.3 |
| `pdfcpu/pkg/samples/annotations/CaretAnnotation.pdf` | 6.66 ✗ | 4.17 | 13.2 | 6.05 | 4.82 | 3.84 | 4.07 | 13.7 |
| `pdfcpu/pkg/samples/form/demo/ukrainian.pdf` | 12.1 | 10.1 | 16.4 | 20.2 | 16.8 | 12.7 | 10.4 | 56.5 |
| `pdfcpu/pkg/samples/images/imageUpdatedByPageNrAndIdAnyGray.pdf` | 7.90 | 5.07 | 14.5 | 29.1 | 7.93 | 8.15 | 11.3 | 32.8 |
| `pdfcpu/pkg/samples/watermark/pdf/PdfMultistamp13.pdf` | 10.6 | 6.30 ✗ | 15.2 ✗ | 14.1 | 10.6 | 5.20 ✗ | 6.57 | 19.3 |
| `pdf-differences/PDF-version/PDF-versions2.pdf` | 0.49 | 0.51 | 1.04 | 1.66 | 1.27 | 0.44 | 0.36 | 9.46 |
| `pdf-differences/TextClipModeChanges/TextClippingModeChanges.pdf` | 9.14 | 8.10 ✗ | 12.3 ✗ | 34.3 | 14.3 | 5.53 ✗ | 9.04 | 20.1 ✗ |
| `pdf-differences/ColorBurn-ColorDodge/ColorBurn.pdf` | 7.71 | 14.5 | 17.2 | 31.3 | 20.0 | 5.36 | 9.36 | 25.6 |
| `pdf-differences/Negative-DashPhase/Negative-DashPhase.pdf` | 10.1 | 7.83 ✗ | 8.78 | 15.5 ✗ | 9.88 | 5.36 | 4.92 ✗ | 17.4 |
| `pdf-differences/Inline-Image-Abbreviations/InlineAbbreviations.pdf` | 15.0 | 7.37 | 8.31 | 26.8 ✗ | 11.5 ✗ | 8.24 | 14.9 ✗ | 34.7 |
| `pdf-differences/Atomic-Fill+Stroke/FillStrokeOrdering.pdf` | 0.79 | 0.70 | 1.61 | 1.95 | 1.52 | 0.60 | 0.55 | 14.2 |
| `pymupdf/tests/resources/test_4363.pdf` | 22.2 | 27.6 | 48.3 | 107 | 12.1 | 11.8 | 62.6 | 52.5 |
| `pymupdf/tests/resources/4.pdf` | 7.04 | 7.26 | 45.4 | 14.0 | 9.45 | 14.8 | 12.5 ✗ | 106 |
| `pymupdf/tests/resources/test_4712_b.pdf` | 7.74 | 4.94 | 10.2 | 19.6 | 8.18 | 3.70 | 8.71 | 16.8 |
| `pymupdf/tests/resources/test_4928.pdf` | 7.60 ✗ | 5.23 ✗ | 19.8 ✗ | 15.7 ✗ | 10.6 ✗ | 4.76 ✗ | 3.22 | 18.0 ✗ |
| `pymupdf/tests/resources/test_2548.pdf` | 9.62 | 10.7 | timeout | 35.6 | 13.7 | 10.4 | 14.9 | 61.7 |
| `pymupdf/tests/resources/test_5001.pdf` | 428 | 505 | 1,073 | 882 | 309 | 236 | 740 | 569 |
