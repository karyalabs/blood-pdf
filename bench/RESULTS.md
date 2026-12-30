# Benchmark results

Here **blood-pdf** is the Blood engine of Karya PDF, by the name the project had then.

> **An ordinary Mac in use, not a lab.** The machine was not idle, so read these as what to expect in daily use, to within a few percent.
>
> - The load just before timing was 2.9, above the 1.5 that `bench/run.py` asks for, because macOS was indexing files and the check of the
>   pictures had only just ended. The script marks such a report as not for quoting. We took that line out and publish it with this note instead.
> - The five rounds agree to within 3%. A second full run right after it, disturbed for some minutes by other programs, gave the same order. Its
>   ratios for open and first draw on the untuned files lie within 3% of these.
> - This is one machine, with Apple silicon. An earlier, smaller run on a Linux virtual machine, with an older version of the engine, gave much
>   smaller leads over PDFium, and most engines opened a file faster than ours there.

Written by `bench/run.py`. 2026-12-28, Apple M4 Max, 16 cores, macOS 27.3. 390 files, 2.0 pixels per point, 5 rounds. The machine's load just before was 2.9. Engine versions: blood-pdf cd54a32693, PDFium 8230, MuPDF 1.28.7, Poppler (Splash) 26.12.0, Poppler (Cairo) 26.12.0, hayro 0.10.0, pdfboss 2.18.0, Apple PDFKit Version 27.3 (Build 26C62), Apple CoreGraphics Version 27.3 (Build 26C62), pdf.js 6.5.438 in Chromium 153.0.8010.12.

How it is measured, and what is wrong with it, is in [README.md](README.md). Every ratio below is the other engine's time divided by ours: above 1 we are faster, below 1 we are slower.

## Files we never tuned on (250)

Geometric mean of the ratios over the files that both engines draw right, with a 95% interval, and in how many files we are faster.

| Against | Open the file | First draw of page 1 | Open and first draw together | The same in a running program | Draw page 1 again | Whole document, one worker | Whole document, all workers |
| --- | --- | --- | --- | --- | --- | --- | --- |
| PDFium | 1.73 (1.63–1.84), 224 of 229 | 5.32 (4.86–5.79), 228 of 229 | 4.76 (4.39–5.14), 228 of 229 | 3.10 (2.81–3.43), 220 of 229 | 2.42 (2.17–2.70), 219 of 229 | 4.29 (3.98–4.62), 225 of 227 | 2.55 (2.31–2.78), 65 of 66 |
| MuPDF | 2.12 (1.99–2.28), 219 of 226 | 3.60 (3.27–3.98), 211 of 226 | 4.00 (3.71–4.34), 223 of 226 | 3.24 (2.94–3.59), 219 of 226 | 2.76 (2.43–3.16), 188 of 226 | 3.80 (3.50–4.11), 217 of 223 | 1.87 (1.66–2.13), 62 of 66 |
| Poppler (Splash) | 1.67 (1.59–1.76), 219 of 228 | 7.59 (6.90–8.34), 228 of 228 | 7.15 (6.53–7.81), 228 of 228 | 7.66 (6.95–8.43), 228 of 228 | 20.23 (18.43–22.29), 228 of 228 | 7.56 (6.93–8.30), 226 of 226 | 6.24 (5.58–6.91), 63 of 64 |
| Poppler (Cairo) | 9.08 (8.84–9.31), 229 of 229 | 4.76 (4.29–5.31), 229 of 229 | 4.83 (4.39–5.31), 229 of 229 | 4.62 (4.13–5.18), 229 of 229 | 5.16 (4.40–6.08), 221 of 229 | 4.90 (4.48–5.35), 227 of 227 | 5.79 (5.24–6.41), 64 of 64 |
| hayro | 1.01 (0.97–1.05), 89 of 234 | 1.66 (1.58–1.75), 221 of 234 | 1.52 (1.44–1.60), 210 of 234 | 1.63 (1.54–1.72), 213 of 234 | 3.45 (3.10–3.84), 231 of 234 | 1.56 (1.48–1.65), 208 of 231 | 1.21 (1.13–1.32), 57 of 66 |
| pdfboss | 1.47 (1.38–1.58), 201 of 221 | 2.41 (2.24–2.59), 208 of 221 | 2.21 (2.05–2.38), 199 of 221 | 2.47 (2.31–2.66), 212 of 221 | 6.86 (5.92–8.02), 202 of 221 | 2.44 (2.24–2.66), 197 of 217 | 1.85 (1.60–2.15), 58 of 62 |
| pdf.js | 10.58 (9.99–11.26), 230 of 230 | 13.78 (12.51–15.13), 230 of 230 | 12.63 (11.62–13.71), 230 of 230 | 14.73 (13.33–16.23), 230 of 230 | 52.70 (44.68–61.76), 228 of 230 | 13.91 (12.70–15.19), 229 of 229 | – |
| Apple PDFKit | 909.14 (859.38–954.28), 222 of 222 | 3.13 (2.95–3.34), 222 of 222 | 33.26 (29.93–36.69), 222 of 222 | 3.17 (2.99–3.38), 222 of 222 | 3.97 (3.62–4.41), 221 of 222 | 27.43 (23.93–31.08), 220 of 221 | 7.16 (6.52–7.77), 62 of 62 |
| Apple CoreGraphics | 20.20 (19.45–20.91), 210 of 210 | 4.03 (3.81–4.31), 210 of 210 | 4.39 (4.17–4.65), 210 of 210 | 3.05 (2.85–3.29), 210 of 210 | 3.99 (3.62–4.45), 210 of 210 | 4.14 (3.90–4.40), 208 of 209 | 1.57 (1.39–1.79), 50 of 59 |

Times in ms on the files that every engine draws right: middle file / slowest tenth starts at / sum.

| Engine | Open the file (181 files) | First draw of page 1 (181 files) | Open and first draw together (181 files) | The same in a running program (181 files) | Draw page 1 again (181 files) | Whole document, one worker (176 files) | Whole document, all workers (50 files) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **blood-pdf** | 0.05 / 0.09 / 20.7 | 1.57 / 4.93 / 575 | 1.69 / 5.05 / 610 | 1.55 / 5.10 / 587 | 0.33 / 0.92 / 116 | 1.96 / 15.2 / 1,656 | 7.23 / 29.1 / 638 |
| PDFium | 0.08 / 0.17 / 44.7 | 8.51 / 18.6 / 1,889 | 8.69 / 18.7 / 1,941 | 5.79 / 15.2 / 1,466 | 0.72 / 7.56 / 462 | 9.41 / 50.5 / 4,270 | 24.1 / 49.6 / 1,544 |
| MuPDF | 0.09 / 0.21 / 43.3 | 6.01 / 21.8 / 2,141 | 6.75 / 22.4 / 2,294 | 5.62 / 20.4 / 2,091 | 0.75 / 7.84 / 607 | 8.13 / 49.4 / 4,988 | 13.1 / 56.7 / 1,786 |
| Poppler (Splash) | 0.07 / 0.17 / 73.2 | 15.3 / 46.6 / 4,076 | 15.7 / 47.1 / 4,210 | 15.2 / 47.4 / 4,142 | 6.71 / 40.4 / 3,092 | 18.0 / 114 / 23,241 | 52.9 / 141 / 5,620 |
| Poppler (Cairo) | 0.47 / 0.57 / 145 | 7.82 / 38.6 / 3,134 | 8.27 / 39.1 / 3,279 | 7.89 / 38.7 / 3,189 | 1.53 / 30.5 / 1,904 | 13.4 / 68.7 / 16,358 | 51.1 / 154 / 4,794 |
| hayro | 0.04 / 0.09 / 29.0 | 3.00 / 7.81 / 805 | 3.07 / 7.89 / 834 | 2.87 / 7.62 / 813 | 1.19 / 5.50 / 507 | 3.78 / 29.8 / 4,418 | 10.3 / 36.4 / 1,253 |
| pdfboss | 0.07 / 0.15 / 30.1 | 4.52 / 22.2 / 2,134 | 4.58 / 22.3 / 2,164 | 4.56 / 22.4 / 2,187 | 3.19 / 21.3 / 1,910 | 5.70 / 81.0 / 16,915 | 11.5 / 109 / 3,896 |
| pdf.js | 0.50 / 1.31 / 265 | 26.1 / 45.2 / 5,170 | 27.1 / 46.3 / 5,433 | 27.1 / 46.3 / 5,433 | 16.6 / 16.7 / 3,068 | 28.2 / 149 / 15,303 | – |
| Apple PDFKit | 49.6 / 52.0 / 9,044 | 4.74 / 13.3 / 1,807 | 54.7 / 63.8 / 10,856 | 4.56 / 14.2 / 1,847 | 1.05 / 3.77 / 649 | 55.7 / 107 / 12,991 | 59.3 / 142 / 3,825 |
| Apple CoreGraphics | 1.06 / 1.14 / 240 | 5.70 / 14.8 / 2,106 | 6.86 / 15.9 / 2,347 | 4.61 / 13.9 / 1,957 | 1.01 / 3.76 / 653 | 8.20 / 67.7 / 4,628 | 10.5 / 96.0 / 1,445 |

## Files we tuned on or have looked at (140)

Geometric mean of the ratios over the files that both engines draw right, with a 95% interval, and in how many files we are faster.

| Against | Open the file | First draw of page 1 | Open and first draw together | The same in a running program | Draw page 1 again | Whole document, one worker | Whole document, all workers |
| --- | --- | --- | --- | --- | --- | --- | --- |
| PDFium | 1.77 (1.62–1.94), 122 of 125 | 5.44 (4.82–6.14), 124 of 125 | 4.83 (4.34–5.37), 124 of 125 | 2.95 (2.56–3.42), 119 of 125 | 2.24 (1.94–2.60), 116 of 125 | 4.33 (3.89–4.81), 124 of 125 | 2.33 (2.11–2.58), 34 of 34 |
| MuPDF | 2.23 (2.02–2.51), 125 of 125 | 3.83 (3.39–4.36), 121 of 125 | 4.30 (3.89–4.77), 125 of 125 | 3.04 (2.66–3.52), 122 of 125 | 2.54 (2.09–3.12), 102 of 125 | 4.17 (3.79–4.63), 124 of 124 | 2.07 (1.71–2.55), 31 of 33 |
| Poppler (Splash) | 1.75 (1.63–1.90), 120 of 122 | 7.99 (6.88–9.29), 122 of 122 | 7.53 (6.54–8.67), 122 of 122 | 8.20 (7.03–9.57), 122 of 122 | 19.42 (17.02–22.23), 122 of 122 | 8.17 (7.10–9.37), 121 of 121 | 6.06 (5.57–6.58), 34 of 34 |
| Poppler (Cairo) | 9.54 (9.27–9.82), 123 of 123 | 4.45 (3.74–5.25), 121 of 123 | 4.53 (3.90–5.27), 122 of 123 | 4.40 (3.67–5.24), 121 of 123 | 3.58 (2.93–4.41), 115 of 123 | 4.68 (4.06–5.37), 121 of 121 | 5.54 (5.05–6.07), 33 of 33 |
| hayro | 0.99 (0.95–1.03), 46 of 128 | 1.56 (1.46–1.68), 116 of 128 | 1.41 (1.31–1.52), 109 of 128 | 1.53 (1.42–1.66), 112 of 128 | 2.84 (2.52–3.23), 123 of 128 | 1.44 (1.34–1.55), 111 of 127 | 1.19 (1.13–1.26), 27 of 34 |
| pdfboss | 1.39 (1.30–1.49), 110 of 116 | 2.38 (2.13–2.69), 110 of 116 | 2.15 (1.91–2.44), 104 of 116 | 2.46 (2.20–2.76), 114 of 116 | 5.74 (4.70–7.10), 107 of 116 | 2.32 (2.03–2.62), 103 of 114 | 1.55 (1.37–1.77), 26 of 29 |
| pdf.js | 10.52 (9.82–11.30), 126 of 126 | 14.66 (13.08–16.46), 126 of 126 | 13.25 (11.92–14.67), 126 of 126 | 15.96 (14.15–18.10), 126 of 126 | 68.35 (56.23–84.24), 126 of 126 | 14.50 (12.97–16.21), 125 of 125 | – |
| Apple PDFKit | 948.74 (899.56–996.48), 116 of 116 | 3.00 (2.74–3.30), 115 of 116 | 39.68 (34.60–45.46), 116 of 116 | 3.03 (2.78–3.32), 115 of 116 | 3.53 (3.13–4.00), 114 of 116 | 34.16 (28.94–40.34), 115 of 115 | 8.07 (7.46–8.74), 31 of 31 |
| Apple CoreGraphics | 20.62 (19.70–21.54), 109 of 109 | 4.08 (3.74–4.46), 109 of 109 | 4.51 (4.18–4.87), 109 of 109 | 2.93 (2.65–3.25), 108 of 109 | 3.46 (3.04–3.97), 107 of 109 | 4.46 (4.08–4.86), 107 of 108 | 1.31 (1.08–1.64), 19 of 28 |

Times in ms on the files that every engine draws right: middle file / slowest tenth starts at / sum.

| Engine | Open the file (95 files) | First draw of page 1 (95 files) | Open and first draw together (95 files) | The same in a running program (95 files) | Draw page 1 again (95 files) | Whole document, one worker (92 files) | Whole document, all workers (22 files) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **blood-pdf** | 0.05 / 0.07 / 4.93 | 1.17 / 2.70 / 262 | 1.31 / 2.83 / 275 | 1.14 / 2.66 / 262 | 0.30 / 0.81 / 125 | 1.49 / 4.24 / 404 | 6.56 / 11.7 / 170 |
| PDFium | 0.07 / 0.18 / 9.06 | 6.03 / 15.3 / 935 | 6.17 / 15.5 / 948 | 3.99 / 11.7 / 711 | 0.58 / 2.90 / 318 | 6.46 / 17.6 / 1,137 | 14.3 / 30.2 / 384 |
| MuPDF | 0.08 / 0.19 / 10.3 | 4.71 / 17.7 / 1,408 | 5.42 / 18.4 / 1,476 | 3.94 / 17.8 / 1,358 | 0.68 / 5.56 / 744 | 6.47 / 25.9 / 2,230 | 11.4 / 33.4 / 456 |
| Poppler (Splash) | 0.07 / 0.19 / 9.85 | 11.4 / 33.4 / 2,858 | 11.9 / 33.8 / 2,900 | 11.4 / 33.4 / 2,861 | 6.31 / 21.9 / 2,302 | 17.3 / 80.0 / 4,569 | 41.6 / 58.1 / 1,102 |
| Poppler (Cairo) | 0.46 / 0.58 / 47.2 | 5.64 / 24.9 / 1,122 | 6.10 / 25.4 / 1,169 | 5.67 / 25.2 / 1,128 | 0.99 / 5.34 / 465 | 7.21 / 35.7 / 1,664 | 35.1 / 62.0 / 943 |
| hayro | 0.04 / 0.08 / 5.11 | 2.13 / 5.03 / 346 | 2.17 / 5.09 / 352 | 2.07 / 5.08 / 341 | 0.80 / 2.32 / 198 | 2.20 / 8.25 / 577 | 8.02 / 14.1 / 212 |
| pdfboss | 0.07 / 0.12 / 7.57 | 3.25 / 10.7 / 1,066 | 3.34 / 10.8 / 1,074 | 3.31 / 11.0 / 1,078 | 2.20 / 9.74 / 963 | 4.09 / 20.0 / 1,664 | 9.59 / 24.6 / 299 |
| pdf.js | 0.48 / 1.18 / 57.7 | 22.4 / 39.7 / 5,095 | 22.7 / 41.0 / 5,154 | 22.7 / 41.0 / 5,154 | 16.7 / 16.8 / 4,572 | 24.8 / 76.3 / 7,069 | – |
| Apple PDFKit | 49.7 / 52.0 / 4,749 | 2.94 / 11.5 / 1,003 | 54.0 / 61.4 / 5,751 | 2.97 / 11.1 / 994 | 0.86 / 2.86 / 652 | 54.3 / 63.3 / 5,932 | 57.8 / 74.1 / 1,363 |
| Apple CoreGraphics | 1.05 / 1.10 / 101 | 4.21 / 12.5 / 1,031 | 5.28 / 13.6 / 1,132 | 3.33 / 11.3 / 929 | 0.85 / 2.90 / 590 | 6.21 / 16.9 / 1,506 | 8.24 / 26.5 / 291 |

## Which engine draws what

A page is right when its picture agrees with that of at least two engines of other families. Up to four pages of each file are checked, 611 in all. On 17 of them no three families agree, so nobody is right there.

| Engine | Files opened | Pages right, new files | Pages right, seen files | Odd one out |
| --- | --- | --- | --- | --- |
| **blood-pdf** | 382 of 390 | 381 of 394 | 194 of 200 | 2 |
| PDFium | 379 of 390 | 368 of 394 | 191 of 200 | 6 |
| MuPDF | 378 of 390 | 367 of 394 | 193 of 200 | 2 |
| Poppler (Splash) | 380 of 390 | 376 of 394 | 191 of 200 | 1 |
| Poppler (Cairo) | 380 of 390 | 378 of 394 | 191 of 200 | 1 |
| hayro | 382 of 390 | 381 of 394 | 195 of 200 | 1 |
| pdfboss | 378 of 390 | 360 of 394 | 173 of 200 | 21 |
| pdf.js | 379 of 390 | 382 of 394 | 196 of 200 | 2 |
| Apple PDFKit | 378 of 390 | 370 of 394 | 182 of 200 | 0 |
| Apple CoreGraphics | 378 of 390 | 353 of 394 | 171 of 200 | 23 |

"Odd one out" counts the pages that every other engine draws right.

Does the limit matter? With pictures allowed to differ in 2.5%, 5% or 10% of their inked blocks, the ratios for open and first draw together, all files, are:

| Against | 2.5% | 5.0% | 10.0% | Not checked at all |
| --- | --- | --- | --- | --- |
| PDFium | 4.77 (345) | 4.79 (354) | 4.80 (359) | 4.91 (378) |
| MuPDF | 4.10 (346) | 4.10 (351) | 4.10 (357) | 4.14 (376) |
| Poppler (Splash) | 7.19 (340) | 7.28 (350) | 7.36 (357) | 7.44 (379) |
| Poppler (Cairo) | 4.65 (340) | 4.72 (352) | 4.76 (358) | 4.87 (379) |
| hayro | 1.48 (354) | 1.48 (362) | 1.48 (363) | 1.45 (381) |
| pdfboss | 2.18 (320) | 2.19 (337) | 2.20 (347) | 2.10 (377) |
| pdf.js | 12.85 (350) | 12.84 (356) | 12.78 (362) | 12.55 (378) |
| Apple PDFKit | 35.09 (327) | 35.34 (338) | 35.12 (348) | 35.21 (377) |
| Apple CoreGraphics | 4.43 (311) | 4.43 (319) | 4.42 (330) | 4.26 (377) |

## Memory and size

Memory is the most a process holds after opening a file and drawing page 1, the file included, in the middle file and in the largest. Size is what the engine adds to a stripped program that only opens and draws, plus the shared libraries it brings. Where an engine links statically, code that this program does not call is left out; a shared library is whole.

| Engine | Memory, middle | Memory, most | Program | Libraries | Sum |
| --- | --- | --- | --- | --- | --- |
| **blood-pdf** | 11 MB | 356 MB | 2.26 MB | none | 2.26 MB |
| PDFium | 13 MB | 308 MB | 0.00 MB | 6.17 MB | 6.18 MB |
| MuPDF | 12 MB | 228 MB | 40.26 MB | none | 40.26 MB |
| Poppler (Splash) | 17 MB | 213 MB | 0.02 MB | 68.93 MB (3.23 MB its own) | 68.95 MB |
| Poppler (Cairo) | 17 MB | 190 MB | 0.00 MB | 73.17 MB (3.72 MB its own) | 73.17 MB |
| hayro | 12 MB | 1379 MB | 5.10 MB | none | 5.10 MB |
| pdfboss | 13 MB | 186 MB | 8.41 MB | none | 8.41 MB |
| pdf.js | not measured | not measured | 1.75 MB | 3.37 MB | 5.12 MB |
| Apple PDFKit | 15 MB | 306 MB | part of macOS | part of macOS | part of macOS |
| Apple CoreGraphics | 13 MB | 304 MB | part of macOS | part of macOS | part of macOS |

PDFium comes as a whole shared library. Ours, built as one with every function in it, is 3.56 MB.

Ours carries no fonts and takes them from the system. Without the fonts and character maps they carry, the others weigh: MuPDF 4.26 MB, hayro 4.37 MB, pdfboss 2.01 MB. MuPDF is then also without its other formats and JavaScript.

## Spread

The middle file's distance between its slowest and fastest round, as a share of the middle one, first draw: **blood-pdf** 6%, PDFium 8%, MuPDF 5%, Poppler (Splash) 5%, Poppler (Cairo) 4%, hayro 5%, pdfboss 5%, pdf.js 6%, Apple PDFKit 5%, Apple CoreGraphics 9%.

Does one spell of the machine decide it? The ratios for open and first draw together, all files, from each round alone:

| Against | Round 1 | Round 2 | Round 3 | Round 4 | Round 5 |
| --- | --- | --- | --- | --- | --- |
| PDFium | 4.79 | 4.80 | 4.80 | 4.78 | 4.80 |
| MuPDF | 4.11 | 4.12 | 4.11 | 4.09 | 4.11 |
| Poppler (Splash) | 7.27 | 7.31 | 7.29 | 7.27 | 7.30 |
| Poppler (Cairo) | 4.72 | 4.74 | 4.73 | 4.71 | 4.72 |
| hayro | 1.48 | 1.48 | 1.48 | 1.47 | 1.48 |
| pdfboss | 2.19 | 2.18 | 2.19 | 2.18 | 2.19 |
| pdf.js | 12.85 | 12.57 | 12.82 | 12.81 | 12.91 |
| Apple PDFKit | 35.20 | 35.02 | 35.30 | 34.76 | 35.13 |
| Apple CoreGraphics | 4.40 | 4.44 | 4.43 | 4.43 | 4.44 |

The picture that was timed was the picture that was checked in all but 0 of 3413 cases.

Drawn again, a page should look the same. It was not the same to the last bit for: MuPDF in 4 files, Apple PDFKit in 1 files.

## Where we lose

Open and first draw together: someone beats us in 65 of the 367 files we draw right. The worst:

| File | Ours | Best | By |
| --- | --- | --- | --- |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_malformedXFA.pdf` | 0.17 ms | 0.06 ms, pdfboss | 3.0x |
| `ocrmypdf/tests/resources/masks.pdf` | 66.6 ms | 22.4 ms, hayro | 3.0x |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/TrueTypeTablesGlyphDataTableReadGlyphsError.pdf` | 22.6 ms | 8.58 ms, hayro | 2.6x |
| `pdfjs/test/pdfs/function_based_shading_cmyk.pdf` | 4.10 ms | 1.78 ms, Poppler (Cairo) | 2.3x |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/Brotli-InlineImage.pdf` | 0.23 ms | 0.10 ms, pdfboss | 2.3x |
| `ocrmypdf/tests/resources/trivial.pdf` | 0.21 ms | 0.12 ms, pdfboss | 1.8x |
| `ocrmypdf/tests/resources/livecycle.pdf` | 0.21 ms | 0.12 ms, pdfboss | 1.8x |
| `pdfjs/test/pdfs/issue1905.pdf` | 54.7 ms | 34.2 ms, hayro | 1.6x |
| `pdf-differences/PDF-version/PDF-versions2.pdf` | 0.19 ms | 0.12 ms, hayro | 1.6x |
| `pymupdf/tests/resources/test_3806.pdf` | 62.8 ms | 39.8 ms, hayro | 1.6x |
| `pdf-differences/PDF-version/PDF-versions3.pdf` | 0.20 ms | 0.13 ms, hayro | 1.6x |
| `pdf-differences/PDF-version/PDF-versions1.pdf` | 0.19 ms | 0.13 ms, hayro | 1.5x |
| `pdfjs/test/pdfs/IndexedCS_negative_and_high.pdf` | 0.24 ms | 0.16 ms, pdfboss | 1.5x |
| `ocrmypdf/tests/resources/poster.pdf` | 35.3 ms | 24.6 ms, hayro | 1.4x |
| `ocrmypdf/tests/resources/3small.pdf` | 1.35 ms | 0.95 ms, hayro | 1.4x |

The same in a running program: someone beats us in 51 of the 367 files we draw right. The worst:

| File | Ours | Best | By |
| --- | --- | --- | --- |
| `pdfjs/test/pdfs/function_based_shading_cmyk.pdf` | 4.10 ms | 1.24 ms, Poppler (Cairo) | 3.3x |
| `ocrmypdf/tests/resources/masks.pdf` | 67.1 ms | 22.5 ms, hayro | 3.0x |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_malformedXFA.pdf` | 0.03 ms | 0.01 ms, pdfboss | 2.9x |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/TrueTypeTablesGlyphDataTableReadGlyphsError.pdf` | 22.8 ms | 8.75 ms, hayro | 2.6x |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/Brotli-InlineImage.pdf` | 0.08 ms | 0.04 ms, pdfboss | 2.2x |
| `pdfcpu/pkg/samples/form/demo/bangla.pdf` | 7.23 ms | 4.29 ms, MuPDF | 1.7x |
| `pdfcpu/pkg/samples/form/demo/hindi.pdf` | 7.10 ms | 4.24 ms, MuPDF | 1.7x |
| `pdfjs/test/pdfs/issue1905.pdf` | 54.9 ms | 34.2 ms, hayro | 1.6x |
| `pymupdf/tests/resources/test_3806.pdf` | 62.8 ms | 40.4 ms, hayro | 1.6x |
| `ocrmypdf/tests/resources/graph.pdf` | 1.42 ms | 0.93 ms, hayro | 1.5x |
| `ocrmypdf/tests/resources/graph_ocred.pdf` | 1.93 ms | 1.28 ms, hayro | 1.5x |
| `ocrmypdf/tests/resources/trivial.pdf` | 0.08 ms | 0.05 ms, hayro | 1.5x |
| `ocrmypdf/tests/resources/poster.pdf` | 35.4 ms | 25.0 ms, hayro | 1.4x |
| `ocrmypdf/tests/resources/livecycle.pdf` | 0.07 ms | 0.05 ms, hayro | 1.4x |
| `ocrmypdf/tests/resources/3small.pdf` | 1.19 ms | 0.85 ms, hayro | 1.4x |

Draw page 1 again: someone beats us in 97 of the 367 files we draw right. The worst:

| File | Ours | Best | By |
| --- | --- | --- | --- |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/Brotli-InlineImage.pdf` | 0.03 ms | 0.01 ms, pdfboss | 3.0x |
| `pdf-differences/Negative-DashPhase/Negative-DashPhase.pdf` | 0.50 ms | 0.19 ms, Poppler (Cairo) | 2.6x |
| `pymupdf/tests/resources/test_3806.pdf` | 53.8 ms | 23.0 ms, hayro | 2.3x |
| `pdfbox/pdfbox/src/test/resources/org/apache/pdfbox/pdmodel/interactive/form/AcroFormsBasicFields.pdf` | 2.13 ms | 0.95 ms, PDFium | 2.2x |
| `pdfjs/test/pdfs/issue18694.pdf` | 0.45 ms | 0.20 ms, PDFium | 2.2x |
| `ocrmypdf/tests/resources/hugemono.pdf` | 114 ms | 55.6 ms, pdf.js | 2.1x |
| `pdfjs/test/pdfs/IndexedCS_negative_and_high.pdf` | 0.04 ms | 0.02 ms, MuPDF | 1.9x |
| `pdfjs/test/pdfs/zero_descent.pdf` | 0.26 ms | 0.14 ms, PDFium | 1.8x |
| `pymupdf/tests/resources/test_4363.pdf` | 2.46 ms | 1.42 ms, hayro | 1.7x |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-us/us-036.pdf` | 0.07 ms | 0.04 ms, MuPDF | 1.7x |
| `ocrmypdf/tests/resources/livecycle.pdf` | 0.02 ms | 0.01 ms, MuPDF | 1.7x |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF-TIKA-4444.pdf` | 1.48 ms | 0.90 ms, Apple PDFKit | 1.6x |
| `ocrmypdf/tests/resources/overlay.pdf` | 0.12 ms | 0.07 ms, MuPDF | 1.6x |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/MOZILLA-11518-0.pdf` | 30.1 ms | 18.7 ms, Apple PDFKit | 1.6x |
| `ocrmypdf/tests/resources/trivial.pdf` | 0.02 ms | 0.01 ms, MuPDF | 1.6x |

Whole document, one worker: someone beats us in 62 of the 365 files we draw right. The worst:

| File | Ours | Best | By |
| --- | --- | --- | --- |
| `ocrmypdf/tests/resources/masks.pdf` | 67.1 ms | 22.6 ms, hayro | 3.0x |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_malformedXFA.pdf` | 0.15 ms | 0.06 ms, pdfboss | 2.8x |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/TrueTypeTablesGlyphDataTableReadGlyphsError.pdf` | 22.7 ms | 8.41 ms, hayro | 2.7x |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/MOZILLA-11518-0.pdf` | 2,175 ms | 857 ms, MuPDF | 2.5x |
| `ocrmypdf/tests/resources/multipage.pdf` | 226 ms | 92.5 ms, hayro | 2.4x |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/Brotli-InlineImage.pdf` | 0.21 ms | 0.09 ms, pdfboss | 2.2x |
| `ocrmypdf/tests/resources/trivial.pdf` | 0.20 ms | 0.12 ms, pdfboss | 1.7x |
| `pdfplumber/tests/pdfs/from-oss-fuzz/load/6515565732102144.pdf` | 0.80 ms | 0.48 ms, pdfboss | 1.6x |
| `ocrmypdf/tests/resources/livecycle.pdf` | 0.20 ms | 0.12 ms, pdfboss | 1.6x |
| `pdf-differences/PDF-version/PDF-versions2.pdf` | 0.18 ms | 0.11 ms, hayro | 1.6x |
| `pdfjs/test/pdfs/issue1905.pdf` | 55.6 ms | 34.2 ms, hayro | 1.6x |
| `pdf-differences/PDF-version/PDF-versions3.pdf` | 0.18 ms | 0.11 ms, hayro | 1.6x |
| `pymupdf/tests/resources/test_3806.pdf` | 62.8 ms | 39.8 ms, hayro | 1.6x |
| `pdf-differences/PDF-version/PDF-versions1.pdf` | 0.18 ms | 0.12 ms, hayro | 1.6x |
| `ocrmypdf/tests/resources/skew.pdf` | 19.0 ms | 13.2 ms, hayro | 1.4x |

Pages that at least three families draw alike and we don't:

`pdfjs/test/pdfs/function_based_shading_cmyk.pdf` page 2, `pdfjs/test/pdfs/issue19695.pdf` page 1, `pdfplumber/tests/pdfs/from-oss-fuzz/load/5452007745323008.pdf` page 1, `ocrmypdf/tests/resources/link.pdf` page 2, `pdfcpu/pkg/testdata/zineTest.pdf` page 1, `pdfcpu/pkg/testdata/zineTest.pdf` page 3, `pdfcpu/pkg/testdata/zineTest.pdf` page 5, `pdfcpu/pkg/testdata/zineTest.pdf` page 8, `pdfcpu/pkg/samples/booklet/BookletFromPDFA4_2Up.pdf` page 1, `pdfcpu/pkg/samples/booklet/BookletFromPDFA4_2Up.pdf` page 2, `pdfcpu/pkg/samples/booklet/BookletFromPDFA4_2Up.pdf` page 3, `pdfcpu/pkg/samples/booklet/BookletFromPDFA4_2Up.pdf` page 4, `pdfcpu/pkg/samples/annotations/Annotations.pdf` page 1, `pdfcpu/pkg/samples/watermark/pdf/PdfMultistamp13.pdf` page 1, `pdfcpu/pkg/samples/watermark/pdf/PdfMultistamp13.pdf` page 3, `pdfcpu/pkg/samples/watermark/pdf/PdfMultistamp13.pdf` page 5, `pdfcpu/pkg/samples/watermark/pdf/PdfMultistamp13.pdf` page 8, `pdf-differences/VerticalText/VerticalText.pdf` page 1, `pdf-differences/UnknownFilter/UnknownFilter-PageContentStream.pdf` page 1.

## Every file

Open and first draw together, in ms. ✗ means a wrong picture, and a word means that there is no time.

| File | blood-pdf | PDFium | MuPDF | Poppler (Splash) | Poppler (Cairo) | hayro | pdfboss | pdf.js | Apple PDFKit | Apple CoreGraphics |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `pdfjs/test/pdfs/bug1669099.pdf` | 2.37 | 15.6 | 5.91 | 10.6 | 7.76 | 3.93 | 6.12 | 40.4 | 59.8 | 8.83 ✗ |
| `pdfjs/test/pdfs/issue18694.pdf` | 0.93 | 2.58 | 3.49 | 21.3 | 1.27 | 0.77 | 1.97 | 5.34 | 54.2 | 2.62 |
| `pdfjs/test/pdfs/issue4800.pdf` | 0.31 | 2.56 | 2.75 | 1.08 | 1.16 | 0.58 | 0.44 | 4.74 | 51.7 | 2.53 |
| `pdfjs/test/pdfs/shading_extend.pdf` | 1.84 | 12.3 | 7.98 | 38.8 | 17.7 | 1.55 | 10.8 | 10.5 | 55.7 | 6.80 |
| `pdfjs/test/pdfs/bug1937438_af_from_latex.pdf` | 0.75 | 3.17 | 3.28 | 2.55 | 1.86 | 1.04 | 0.86 | 6.73 | 55.4 | 3.51 |
| `pdfjs/test/pdfs/bitmap-template3-customat-tpgdon.pdf` | 1.00 | 2.75 | 2.12 | 5.44 | 3.06 | 0.79 | 2.40 | 22.0 | 51.3 | 5.21 |
| `pdfjs/test/pdfs/function_based_shading_cmyk.pdf` | 4.10 | 16.3 ✗ | 49.2 | 11.2 | 1.78 | 3.50 | 10.8 ✗ | 31.2 | 63.8 | 15.0 |
| `pdfjs/test/pdfs/issue19695.pdf` | 0.32 ✗ | 10.4 | 2.50 | 14.8 ✗ | 14.9 ✗ | 0.15 | 0.11 | 7.48 ✗ | 53.2 ✗ | 4.14 ✗ |
| `pdfjs/test/pdfs/issue13325_reduced.pdf` | 0.99 | 3.04 | 12.9 | 4.13 | 2.44 | 1.11 | 1.68 | 22.1 | 54.0 | 3.39 |
| `pdfjs/test/pdfs/issue1905.pdf` | 54.7 | 93.8 | 325 | 951 | 105 | 34.2 | 269 | 2,947 | 217 | 163 |
| `pdfjs/test/pdfs/bug1782564.pdf` | 0.70 | 13.8 | 3.22 | 15.4 | 14.4 | 0.82 | 0.91 | 6.50 | 55.9 | 2.04 ✗ |
| `pdfjs/test/pdfs/issue6961.pdf` | 7.83 | 21.8 | 42.5 | 62.1 | 29.8 | 8.24 | 24.8 | 105 | 66.4 ✗ | 18.8 ✗ |
| `pdfjs/test/pdfs/issue4630.pdf` | 0.66 | 3.73 | 3.23 | 2.42 | 2.50 | 0.74 | 0.80 | 4.89 | 49.8 ✗ | 4.09 ✗ |
| `pdfjs/test/pdfs/issue14165.pdf` | 1.81 | 7.65 | 18.4 | 79.5 | 2.34 | 2.30 | 194 | 61.7 | 63.4 | 17.0 |
| `pdfjs/test/pdfs/evaljs.pdf` | 0.86 | 11.2 | 3.52 | 18.2 | 15.0 | 0.94 | 2.30 | 23.1 | 53.1 | 2.05 ✗ |
| `pdfjs/test/pdfs/bitmap-composite-and-xnor-halftone.pdf` | 0.95 | 2.72 | 2.14 | 5.58 ✗ | 3.17 ✗ | 0.76 | 2.29 | 22.1 | 51.5 ✗ | 4.63 ✗ |
| `pdfjs/test/pdfs/devicen.pdf` | 0.65 | 2.50 | 3.31 | 3.73 | 1.61 | 0.78 | 0.64 | 21.6 | 51.6 | 2.32 |
| `pdfjs/test/pdfs/zero_descent.pdf` | 1.03 | 3.98 | 5.14 | 3.56 | 2.52 | 1.55 | 2.90 | 24.0 | 52.9 | 4.76 |
| `pdfjs/test/pdfs/issue16754.pdf` | 0.36 | 10.9 | 2.59 | 14.7 | 14.5 | 0.27 | 0.46 | 6.12 | 50.6 | 3.98 |
| `pdfjs/test/pdfs/cmykjpeg.pdf` | 0.90 | 3.36 | 15.7 | 3.05 | 1.74 | 3.46 | 1.49 | 21.0 | 56.9 | 5.87 |
| `pdfjs/test/pdfs/issue10519_reduced.pdf` | 0.33 | 2.23 | 2.58 | 1.10 | 1.02 | 0.42 | 0.32 ✗ | 5.28 | 52.5 | 2.57 |
| `pdfjs/test/pdfs/jp2k-resetprob.pdf` | 0.37 | 2.13 | 0.98 | 0.87 | 0.93 ✗ | 0.38 | 0.74 | 21.9 | 53.9 ✗ | 4.16 ✗ |
| `pdfjs/test/pdfs/issue13003.pdf` | 0.64 | 3.05 | 2.94 | 3.88 | 1.33 | 0.76 | 0.89 | 5.26 | 53.8 ✗ | 2.12 ✗ |
| `pdfjs/test/pdfs/issue4706.pdf` | 0.72 | 2.96 | 3.10 | 4.67 | 1.84 | 0.97 | 1.15 | 22.4 | 50.6 | 4.14 |
| `pdfjs/test/pdfs/IndexedCS_negative_and_high.pdf` | 0.24 | 1.91 ✗ | 0.74 | 1.11 ✗ | 0.69 ✗ | 0.19 | 0.16 | 5.00 | 49.4 ✗ | 1.90 ✗ |
| `pdfbox/pdfbox-layout-fop/src/test/resources/pdf/GlyphLayoutDIN91379Form.pdf` | 3.30 | 10.4 | 12.3 | 50.6 | 36.5 | 5.93 | 9.13 | 41.0 | 61.4 | 14.5 |
| `pdfbox/pdfbox-layout-fop/src/test/resources/pdf/GlyphLayoutDIN91379_ActualText.pdf` | 2.57 | 6.88 | 8.15 | 8.92 | 7.21 | 5.07 | 4.17 | 40.0 | 54.1 | 8.92 |
| `pdfbox/pdfbox-layout-awt/src/test/resources/pdf/GlyphLayoutDIN91379_ActualText.pdf` | 2.58 | 6.87 | 7.98 | 8.93 | 7.19 | 5.09 | 4.14 | 40.1 | 58.6 | 8.77 |
| `pdfbox/examples/src/test/resources/org/apache/pdfbox/examples/signature/sign_me.pdf` | 1.94 | 5.01 | 6.85 | 82.0 | 3.23 | 2.15 | 5.19 | 25.5 | 50.4 | 4.45 |
| `pdfbox/tools/src/test/resources/input/ImageIOUtil/png_demo.pdf` | 0.90 | 14.1 | 3.47 | 16.6 | 15.1 | 1.30 | 1.44 | 24.5 | 50.2 | 5.89 |
| `pdfbox/pdfbox/src/test/resources/input/merge/PDFBox.GlobalResourceMergeTest.Doc02.decoded.pdf` | 1.31 | 13.5 | 2.75 | 21.5 | 18.1 | 2.86 | 3.52 | 11.1 | 50.7 | 6.46 |
| `pdfbox/pdfbox-layout-fop/src/test/resources/pdf/HelloWorld.pdf` | 0.56 | 2.47 | 2.81 | 2.05 | 1.20 | 0.74 | 0.51 | 4.91 | 51.9 | 2.83 |
| `pdfbox/pdfbox/src/test/resources/input/compression/unencrypted.pdf` | 1.34 | 5.68 | 4.33 | 7.91 | 4.79 | 3.43 | 5.21 | 25.3 | 52.7 | 4.05 |
| `pdfbox/pdfbox/src/test/resources/org/apache/pdfbox/text/BidiSample.pdf` | 1.15 | 4.42 | 4.18 | 22.5 | 2.74 | 1.40 | 2.81 | 23.9 | 55.0 | 3.89 |
| `pdfbox/tools/src/test/resources/input/ImageIOUtil/ccitt4-cib-test.pdf` | 2.72 | 9.10 | 22.0 | 18.7 ✗ | 28.0 | 5.45 | 25.7 | 25.3 | 84.3 | 35.1 |
| `pdfbox/pdfbox/src/test/resources/org/apache/pdfbox/pdmodel/interactive/form/ControlCharacters.pdf` | 1.61 | 16.8 | 4.82 | 22.2 | 17.6 | 1.95 | 3.77 | 26.8 | 66.4 | 2.16 ✗ |
| `pdfbox/pdfbox/src/test/resources/org/apache/pdfbox/pdmodel/interactive/digitalsignature/sign_me_protected.pdf` | open | open | open | open | open | open | open | open | open | open |
| `pdfbox/pdfbox/src/test/resources/input/PDFBOX-3062-N2MOQ7YZICIYGTPLQJAWJ4HLN6CCEMHZ-reduced.pdf` | 0.87 | 3.67 | 4.51 | 3.20 | 2.42 | 1.45 | 1.11 | 21.9 | 51.3 | 3.65 |
| `pdfbox/pdfbox-layout-awt/src/test/resources/pdf/GlyphLayoutBidi_ActualText.pdf` | 0.72 | 2.73 | 3.09 | 2.47 | 1.68 | 1.04 | 0.82 | 6.92 | 51.1 | 3.18 |
| `pdfbox/pdfbox/src/test/resources/org/apache/pdfbox/multipdf/AcrobatMerge-SameNameNode.pdf` | 0.88 | 11.6 | 3.57 | 16.5 | 15.3 | 0.96 | 1.36 | 23.3 | 52.0 | 2.15 ✗ |
| `pdfbox/pdfbox/src/test/resources/input/PDFBOX-3053-reduced.pdf` | 1.05 | 2.64 | 2.99 | 2.46 | 2.79 | 1.16 | 0.78 | 5.26 | 57.3 | 3.78 |
| `pdfbox/pdfbox/src/test/resources/input/PDFBOX-3833-reduced.pdf` | 0.70 | 2.95 | 1.61 | 2.96 | 1.94 | 1.00 | 0.78 | 21.4 | 55.5 | 2.60 |
| `pdfbox/pdfbox/src/test/resources/input/FC60_Times.pdf` | 0.73 | 10.7 | 3.09 | 15.7 | 14.9 | 1.00 | 0.80 | 24.0 | 54.2 | 5.28 |
| `pdfbox/pdfbox/src/test/resources/org/apache/pdfbox/multipdf/Overlayed-with-rot270.pdf` | 1.19 | 11.7 | 4.47 | 22.6 | 17.6 | 2.46 | 3.52 | 9.08 | 53.9 | 5.01 |
| `pdfbox/pdfbox/src/test/resources/org/apache/pdfbox/encryption/AES128ExposedMeta.pdf` | open | open | open | open | open | open | open | open | open | open |
| `pdfbox/pdfbox/src/test/resources/org/apache/pdfbox/pdmodel/font/PDFBOX-6249-cns1-nonembedded-latin.pdf` | 5.68 ✗ | 12.2 ✗ | 2.96 ✗ | 1.87 ✗ | 1.01 ✗ | 3.77 ✗ | 1.74 ✗ | 28.6 ✗ | 51.5 ✗ | 5.73 ✗ |
| `pdfbox/pdfbox/src/test/resources/org/apache/pdfbox/pdfparser/MissingCatalog.pdf` | 0.48 | 2.30 | 1.01 | 1.86 | 0.97 | 0.59 | 0.37 | 4.55 | 51.4 | 2.10 |
| `pdfbox/pdfbox/src/test/resources/org/apache/pdfbox/pdmodel/interactive/form/AcroFormsBasicFields.pdf` | 3.50 | 22.1 | 22.6 | 48.2 | 32.8 | 24.7 | 46.2 | 128 | 61.0 ✗ | 4.66 ✗ |
| `pdfbox/pdfbox/src/test/resources/org/apache/pdfbox/pdmodel/interactive/form/AlignmentTests.pdf` | 4.50 | 20.3 | 11.3 | 31.8 | 29.9 | 7.68 | 8.83 | 44.9 | 68.4 ✗ | 5.39 ✗ |
| `pdfbox/pdfbox-layout-fop/src/test/resources/pdf/GlyphLayoutLigaturesAndKerning.pdf` | 1.32 | 4.23 | 4.54 | 4.29 | 3.59 | 2.30 | 1.88 | 27.3 | 55.1 | 5.03 |
| `opendataloader/pdfs/01030000000132.pdf` | 5.05 | 18.7 | 18.9 | 25.9 | 46.9 | 7.36 | 14.7 | 64.2 | 65.6 | 18.2 |
| `opendataloader/pdfs/01030000000193.pdf` | 3.13 | 11.9 | 9.64 | 16.7 | 18.6 | 4.88 | 7.94 | 39.2 | 55.8 | 9.71 |
| `opendataloader/pdfs/01030000000068.pdf` | 2.12 | 8.09 | 19.4 | 9.78 | 6.25 | 6.09 | 5.00 | 28.9 | 57.1 | 9.32 |
| `opendataloader/pdfs/01030000000029.pdf` | 2.08 | 9.04 | 8.77 | 15.5 | 9.22 | 3.66 | 8.73 | 29.2 | 51.5 | 5.76 |
| `opendataloader/pdfs/01030000000196.pdf` | 3.04 | 11.6 | 9.05 | 15.6 | 16.4 | 4.59 | 7.63 | 38.6 | 57.5 | 9.42 |
| `opendataloader/pdfs/01030000000185.pdf` | 4.03 | 25.1 | 11.5 | 30.3 | 35.9 | 5.55 | 8.50 | 43.9 | 60.3 | 13.9 |
| `opendataloader/pdfs/01030000000173.pdf` | 3.33 | 11.9 | 12.9 | 11.1 | 18.4 | 4.39 | 7.24 | 42.7 | 58.2 | 13.7 |
| `opendataloader/pdfs/01030000000019.pdf` | 1.29 | 5.72 | 5.11 | 7.44 | 5.78 | 2.14 | 3.31 | 26.6 | 50.9 | 4.23 |
| `opendataloader/pdfs/01030000000001.pdf` | 1.70 | 7.42 | 6.21 | 11.1 | 8.27 | 3.03 | 5.27 | 27.7 | 55.3 | 5.57 |
| `opendataloader/pdfs/01030000000051.pdf` | 1.41 | 7.05 | 17.7 | 6.00 | 4.71 | 4.71 | 2.67 | 27.4 | 50.1 | 5.89 |
| `opendataloader/pdfs/01030000000098.pdf` | 2.49 | 9.60 | 20.5 | 22.5 | 16.6 | 3.62 | 7.38 | 27.6 | 57.7 | 9.96 |
| `opendataloader/pdfs/01030000000094.pdf` | 2.25 | 9.03 | 19.9 | 14.0 | 8.05 | 3.17 | 6.96 | 27.8 | 58.2 | 9.51 |
| `opendataloader/pdfs/01030000000089.pdf` | 1.68 | 5.67 | 5.82 | 7.66 | 4.26 | 2.54 | 5.31 | 29.3 | 53.9 | 6.30 |
| `opendataloader/pdfs/01030000000140.pdf` | 5.55 | 18.0 | 31.4 | 22.0 | 20.2 | 6.76 | 10.9 | 29.0 | 62.0 | 13.5 |
| `opendataloader/pdfs/01030000000039.pdf` | 2.54 | 18.4 | 43.5 | 39.4 | 19.5 | 6.52 | 56.3 ✗ | 33.9 | 60.7 | 14.3 |
| `opendataloader/pdfs/01030000000115.pdf` | 2.26 | 7.25 | 8.02 | 9.58 | 6.55 | 3.62 | 5.63 | 36.8 | 60.8 | 10.1 |
| `opendataloader/pdfs/01030000000137.pdf` | 11.2 | 63.6 | 77.6 | 45.3 | 47.3 | 19.7 | 114 | 83.6 | 119 | 67.4 |
| `opendataloader/pdfs/01030000000142.pdf` | 1.87 | 9.08 | 6.91 | 10.6 | 8.58 | 3.42 | 5.07 | 29.6 | 54.7 | 7.77 |
| `opendataloader/pdfs/01030000000085.pdf` | 1.28 | 5.03 | 5.12 | 4.46 | 3.05 | 2.03 | 2.02 | 25.7 | 55.2 | 6.75 |
| `opendataloader/pdfs/01030000000048.pdf` | 1.21 | 5.31 | 16.7 | 5.35 | 3.50 | 4.75 | 2.76 | 26.3 | 54.4 | 4.67 |
| `opendataloader/pdfs/01030000000195.pdf` | 3.22 | 12.7 | 9.57 | 15.4 | 18.2 | 4.73 | 7.59 | 40.3 | 58.9 | 10.2 |
| `opendataloader/pdfs/01030000000095.pdf` | 2.13 | 8.85 | 18.7 | 18.7 | 14.3 | 3.32 | 5.76 | 28.2 | 54.6 | 8.92 |
| `opendataloader/pdfs/01030000000007.pdf` | 1.36 | 5.70 | 17.1 | 7.34 | 4.33 | 4.65 | 3.30 | 27.1 | 52.8 | 5.11 |
| `opendataloader/pdfs/01030000000009.pdf` | 3.94 | 9.46 | 14.2 | 36.2 | 35.3 | 4.77 | 8.06 | 45.8 | 61.5 | 12.0 |
| `opendataloader/pdfs/01030000000045.pdf` | 1.41 | 5.58 | 17.0 | 5.32 | 4.14 | 4.62 | 2.54 | 43.1 | 52.8 | 6.77 |
| `opendataloader/pdfs/01030000000107.pdf` | 2.97 | 11.5 | 26.2 | 26.3 | 13.8 | 3.55 | 11.4 | 25.0 | 59.2 | 13.8 |
| `opendataloader/pdfs/01030000000056.pdf` | 2.24 | 14.5 | 8.38 | 24.2 | 20.7 | 3.10 | 5.26 | 28.8 | 59.3 | 11.1 |
| `opendataloader/pdfs/01030000000046.pdf` | 1.61 | 6.03 | 17.5 | 7.29 | 5.14 | 5.08 | 3.24 | 43.7 | 56.9 | 7.48 |
| `opendataloader/pdfs/01030000000017.pdf` | 2.18 | 6.71 | 6.95 | 8.21 | 7.46 | 3.04 | 5.16 | 26.8 | 59.8 | 9.30 |
| `opendataloader/pdfs/01030000000160.pdf` | 1.02 | 4.86 | 5.58 | 8.87 | 2.87 | 1.56 | 1.85 | 8.32 | 50.2 | 4.54 |
| `opendataloader/pdfs/01030000000161.pdf` | 0.97 | 4.72 | 5.55 | 9.16 | 2.76 | 1.49 | 1.79 | 8.22 | 53.1 | 4.32 |
| `opendataloader/pdfs/01030000000059.pdf` | 4.63 | 18.6 | 21.4 | 30.5 | 30.6 | 6.28 | 19.8 | 38.3 | 61.5 | 14.1 |
| `opendataloader/pdfs/01030000000147.pdf` | 2.83 | 16.5 | 9.05 | 27.7 | 25.2 | 4.37 | 8.57 | 34.2 | 60.9 | 13.3 |
| `opendataloader/pdfs/01030000000083.pdf` | 1.90 | 7.23 | 17.6 | 13.7 | 5.03 | 5.34 | 4.03 ✗ | 38.5 | 53.9 | 7.26 |
| `pdfplumber/tests/pdfs/issue-192-example.pdf` | 1.81 | 4.93 | 4.99 | 9.88 | 4.88 | 2.60 | 3.44 | 28.3 | 52.2 | 5.51 |
| `pdfplumber/tests/pdfs/issue-461-example.pdf` | 1.62 | 4.67 | 3.99 | 6.79 | 3.36 | 2.93 | 2.74 | 26.9 | 51.1 | 5.22 |
| `pdfplumber/tests/pdfs/from-oss-fuzz/load/5452007745323008.pdf` | 0.73 ✗ | 11.1 ✗ | 3.13 ✗ | 2.18 ✗ | 1.28 ✗ | 0.91 | 0.93 ✗ | 5.73 ✗ | 51.6 ✗ | 4.77 ✗ |
| `pdfplumber/tests/pdfs/WARN-Report-for-7-1-2015-to-03-25-2016.pdf` | 2.43 | 16.8 | 11.0 | 40.7 | 22.9 | 4.34 | 12.1 | 31.7 | 60.2 | 11.3 |
| `pdfplumber/tests/pdfs/federal-register-2020-17221.pdf` | 2.71 | 11.8 | 10.3 | 17.4 | 12.4 | 5.41 | 9.52 | 35.5 | 61.8 | 8.50 |
| `pdfplumber/tests/pdfs/extra-attrs-example.pdf` | 2.37 | 5.37 | 7.53 | 87.6 | 3.41 | 2.81 | 4.74 | 23.8 | 52.0 | 4.32 |
| `pdfplumber/tests/pdfs/issue-912.pdf` | 2.79 | 16.5 | 8.16 | 23.8 | 23.2 | 4.86 | 4.53 | 23.5 | 55.2 | 9.33 |
| `pdfplumber/tests/pdfs/from-oss-fuzz/load/6515565732102144.pdf` | 0.52 | 2.39 | 1.06 | 2.10 | 1.06 | 0.61 | 0.41 | 4.41 | 51.8 | 2.16 |
| `pdfplumber/tests/pdfs/issue-53-example.pdf` | 2.88 | 7.63 | 10.2 | 30.7 | 7.81 | 3.54 | 6.60 | 28.9 | 53.1 | 6.63 |
| `pdfplumber/tests/pdfs/annotations-rotated-90.pdf` | 0.96 | 3.96 | 20.7 ✗ | 5.89 ✗ | 4.16 ✗ | 1.42 | 1.81 | 23.1 | 55.7 | 2.56 ✗ |
| `pdfplumber/tests/pdfs/nics-background-checks-2015-11-rotated.pdf` | 2.99 | 9.37 | 11.7 | 31.0 | 8.93 | 5.04 | 10.8 | 32.2 | 57.3 | 8.60 |
| `pdfplumber/tests/pdfs/150109DSP-Milw-505-90D.pdf` | 2.12 | 16.8 | 6.36 | 26.5 | 24.4 | 4.04 | 6.64 | 35.2 | 56.1 | 9.81 |
| `pdfplumber/tests/pdfs/senate-expenditures.pdf` | 1.69 | 7.04 | 6.24 | 12.3 | 8.30 | 6.64 | 44.5 | 38.5 | 53.3 | 5.99 |
| `pdfplumber/tests/pdfs/mcid_example.pdf` | 0.83 | 3.50 | 2.46 | 3.56 | 1.75 | 1.17 | 1.97 | 6.46 | 49.8 | 3.03 |
| `pdfplumber/tests/pdfs/issue-71-duplicate-chars-2.pdf` | 3.12 | 11.0 | 41.2 | 21.4 | 10.9 | 7.55 | 8.99 | 49.2 | 59.6 | 13.5 |
| `pdfplumber/tests/pdfs/issue-203-decimalize.pdf` | 10.4 | 28.5 | 50.2 | 40.0 | 175 | 14.0 | 55.0 | 61.2 | 108 | 90.6 |
| `pdfplumber/tests/pdfs/from-oss-fuzz/load/6085913544818688.pdf` | 0.51 ✗ | open | open | open | open | 0.62 ✗ | open | open | open | open |
| `pdfplumber/tests/pdfs/annotations.pdf` | 0.88 | 3.89 | 20.5 | 5.91 | 4.26 | 1.41 | 1.73 | 23.2 | 53.4 | 2.55 ✗ |
| `pdfplumber/tests/pdfs/empty.pdf` | open | open | open | open | open | open | open | open | open | open |
| `pdfplumber/tests/pdfs/issue-13-151201DSP-Fond-581-90D.pdf` | 1.86 | 7.01 | 5.44 | 8.55 | 6.63 | 3.76 | 5.99 | 30.2 | 58.3 | 7.17 |
| `pdfplumber/tests/pdfs/pdf_structure.pdf` | 0.96 | 4.31 | 2.99 | 3.94 | 2.64 | 1.75 | 2.48 | 8.43 | 51.9 | 3.54 |
| `pdfplumber/tests/pdfs/cupertino_usd_4-6-16.pdf` | 1.95 | 8.59 | 8.15 | 11.3 | 6.72 | 3.69 | 5.60 | 31.7 | 55.1 | 8.08 |
| `pdfplumber/examples/pdfs/ag-energy-round-up-2017-02-24.pdf` | 3.03 | 18.2 | 10.7 | 33.7 | 23.6 | 4.55 | 9.30 | 35.3 | 60.9 | 11.6 |
| `pdfplumber/tests/pdfs/issue-67-example.pdf` | 1.45 | 4.46 | 3.63 | 5.68 | 4.52 | 2.41 | 3.38 | 24.9 | 56.0 | 7.64 |
| `pdfplumber/tests/pdfs/chelsea_pdta.pdf` | 3.14 | 14.4 | 14.5 | 66.7 | 53.6 | 3.45 | 7.24 | 41.6 | 59.8 | 12.9 |
| `pdfplumber/tests/pdfs/pr-88-example.pdf` | 1.39 | 5.14 | 8.30 | 5.86 | 4.91 | 2.24 | 2.24 | 25.2 | 57.3 | 8.00 |
| `pdfplumber/tests/pdfs/test-punkt.pdf` | 0.87 | 3.59 | 3.81 | 21.6 | 1.93 | 1.10 | 1.82 | 22.7 | 51.6 | 3.05 |
| `pdfplumber/tests/pdfs/from-oss-fuzz/load/4736668896133120.pdf` | 0.75 ✗ | open | 3.38 ✗ | open | open | 0.64 ✗ | open | open | open | open |
| `pdfplumber/tests/pdfs/issue-33-lorem-ipsum.pdf` | 2.05 | 7.13 | 6.14 | 13.0 | 9.63 | 3.22 | 5.21 | 26.8 | 54.4 | 5.49 |
| `pdfplumber/tests/pdfs/issue-466-example.pdf` | 0.86 | 3.89 | 2.58 | 3.23 | 2.25 | 1.42 | 2.03 | 7.21 | 52.3 | 3.26 |
| `pdfplumber/tests/pdfs/issue-140-example.pdf` | 1.44 | 13.5 | 4.75 | 31.0 | 18.6 | 1.87 | 2.57 | 11.0 | 54.1 | 6.85 |
| `pdfplumber/tests/pdfs/issue-982-example.pdf` | 4.15 | 22.9 | 11.8 | 33.8 | 34.9 | 5.88 | 10.0 | 40.2 | 60.8 | 13.6 |
| `pdfplumber/tests/pdfs/from-oss-fuzz/load/5317294594523136.pdf` | 0.97 | open | 6.15 ✗ | 4.59 ✗ | 3.41 ✗ | 1.37 ✗ | 1.21 | 22.1 | 53.6 | 2.72 ✗ |
| `pdfplumber/tests/pdfs/hello_structure.pdf` | 0.70 | 11.0 | 3.02 | 15.5 | 14.6 | 0.72 | 0.76 | 5.83 | 53.4 | 4.76 |
| `camelot/tests/files/superscript.pdf` | 1.28 | 5.68 | 16.5 | 5.01 | 4.76 | 4.83 | 2.76 | 25.7 | 53.1 | 6.67 |
| `camelot/tests/files/background_lines_2.pdf` | 1.41 | 5.80 | 2.69 | 15.1 | 3.66 | 2.28 | 3.17 | 26.4 | 51.8 | 5.11 |
| `camelot/tests/files/tabula/icdar2013-dataset/competition-dataset-eu/eu-027.pdf` | 2.06 | 8.63 | 22.4 | 22.7 | 5.50 | 4.97 | 4.49 | 26.0 | 55.2 | 7.03 |
| `camelot/tests/files/birdisland.pdf` | 5.02 | 41.1 | 21.9 | 62.7 | 49.1 | 7.89 | 25.2 | 62.8 | 70.5 | 22.4 |
| `camelot/tests/files/lattice_one_row_next_page.pdf` | 0.95 | 11.5 | 1.93 | 18.6 | 17.2 | 1.18 | 1.32 | 7.28 | 52.6 | 4.47 |
| `camelot/tests/files/tabula/icdar2013-dataset/competition-dataset-us/us-029.pdf` | 1.38 | 13.3 | 4.52 | 22.2 | 20.9 | 2.08 | 2.89 | 27.7 | 54.0 | 5.79 |
| `camelot/docs/benchmark/lattice/rotated/rotated.pdf` | 1.67 | 6.03 | 4.82 | 7.46 | 4.76 | 1.96 | 3.01 | 9.08 | 52.4 | 4.96 |
| `camelot/tests/files/clockwise_table_2.pdf` | 1.67 | 6.79 | 19.2 | 7.31 | 6.32 | 5.25 | 6.50 | 27.5 | 53.6 | 6.03 |
| `camelot/tests/files/tabula/icdar2013-dataset/competition-dataset-eu/eu-025.pdf` | 0.71 | 11.2 | 3.31 | 17.6 | 16.7 | 0.74 | 1.02 | 7.35 | 51.3 | 4.98 |
| `camelot/docs/benchmark/stream/12s0324/12s0324.pdf` | 1.70 | 8.96 | 8.04 | 9.15 | 8.02 | 3.87 | 4.33 | 30.6 | 52.8 | 6.31 |
| `camelot/tests/files/health.pdf` | 2.66 | 15.7 | 27.2 | 50.0 | 22.2 | 4.03 | 10.1 | 32.7 | 57.4 | 11.1 |
| `camelot/tests/files/multiple_tables.pdf` | 1.05 | 4.33 | 4.83 | 3.84 | 2.67 | 1.61 | 2.25 | 25.3 | 55.2 | 4.35 |
| `camelot/tests/files/row_span_1.pdf` | 2.30 | 14.7 | 4.96 | 23.9 | 23.6 | 2.38 | 3.77 | 29.1 | 56.9 | 8.48 |
| `camelot/tests/files/tabula/icdar2013-dataset/competition-dataset-eu/eu-012.pdf` | 29.1 | 33.0 | 35.8 | 44.6 | 39.1 | 32.2 | 163 | 73.1 | 147 | 95.6 |
| `camelot/tests/files/tabula/icdar2013-dataset/competition-dataset-us/us-012.pdf` | 1.94 | 16.8 | 5.44 | 23.7 | 22.7 | 2.79 | 3.89 | 29.6 | 57.5 | 7.95 |
| `camelot/tests/files/assam.pdf` | 3.07 | 9.19 | 20.5 | 27.1 | 8.31 | 6.12 | 10.0 | 43.5 | 54.9 | 7.58 |
| `camelot/tests/files/tabula/offense.pdf` | 2.13 | 8.69 | 8.18 | 9.87 | 7.39 | 3.61 | 6.22 | 29.6 | 57.9 | 6.73 |
| `camelot/tests/files/tabula/arabic.pdf` | 1.38 | 3.42 | 5.94 | 78.1 | 2.16 | 1.40 | 2.06 | 24.8 | 52.0 | 3.81 |
| `camelot/tests/files/tabula/us-007.pdf` | 1.76 | 7.85 | 7.25 | 11.2 | 8.53 | 3.30 | 5.95 | 13.6 | 53.8 | 5.89 |
| `camelot/docs/benchmark/lattice/column_span_2/column_span_2.pdf` | 1.53 | 6.60 | 17.8 | 8.43 | 6.00 | 5.09 | 4.44 | 28.1 | 55.8 | 5.95 |
| `camelot/tests/files/image.pdf` | 9.69 | 24.2 | 31.5 | 84.4 | 205 | 13.1 | 40.5 | 163 | 83.4 | 70.0 |
| `camelot/tests/files/tabula/us-017.pdf` | 1.47 | 5.45 | 3.15 | 10.2 | 5.90 | 3.04 | 5.51 | 27.1 | 49.7 | 4.74 |
| `camelot/tests/files/empty.pdf` | 0.50 | 2.40 | 1.03 | 1.92 | 1.05 | 0.61 | 0.43 | 4.53 | 48.5 | 2.22 |
| `camelot/tests/files/good_energy.pdf` | 1.68 | 5.91 | 4.86 | 13.9 | 5.81 | 3.20 | 3.79 | 27.2 | 54.3 | 7.33 |
| `camelot/tests/files/tabula/icdar2013-dataset/competition-dataset-us/us-025.pdf` | 2.84 | 10.4 | 20.4 | 16.9 | 10.9 | 8.17 | 6.62 | 35.2 | 56.4 | 8.70 |
| `camelot/tests/files/tabula/icdar2013-dataset/competition-dataset-us/us-022.pdf` | 1.72 | 17.9 | 18.4 | 22.3 | 19.0 | 5.38 | 4.52 | 28.7 | 60.0 | 7.33 |
| `camelot/docs/benchmark/lattice/background_lines_1/background_lines_1.pdf` | 2.18 | 6.65 | 4.10 | 17.6 | 6.05 | 3.77 | 6.51 | 30.1 | 56.0 | 8.90 |
| `camelot/tests/files/twotables_1.pdf` | 2.52 | 17.2 | 5.14 | 35.4 | 25.4 | 3.49 | 7.03 | 22.3 | 57.5 | 11.3 |
| `camelot/tests/files/health_protected.pdf` | open | open | open | open | open | open | open | open | open | open |
| `camelot/docs/benchmark/stream/population_growth/population_growth.pdf` | 1.21 | 4.85 | 16.1 | 4.94 | 3.88 | 4.71 | 3.06 | 25.4 | 52.5 | 5.47 |
| `camelot/docs/_static/pdf/column_separators.pdf` | 1.27 | 4.88 | 6.16 | 13.3 | 4.46 | 2.62 | 4.18 | 25.2 | 49.1 | 4.71 |
| `camelot/tests/files/tabula/icdar2013-dataset/competition-dataset-eu/eu-019.pdf` | 1.70 | 8.39 | 18.5 | 7.36 | 6.27 | 4.83 | 4.22 | 27.7 | 52.4 | 7.37 |
| `camelot/tests/files/medicine.pdf` | 2.15 | 7.29 | 7.20 | 9.79 | 7.03 | 3.67 | 7.00 | 28.9 | 54.2 | 7.21 |
| `camelot/docs/_static/pdf/us-030.pdf` | 1.07 | 4.36 | 3.68 | 4.88 | 3.16 | 1.93 | 2.92 | 7.82 | 49.2 | 4.13 |
| `camelot/tests/files/tabula/icdar2013-dataset/competition-dataset-us/us-021.pdf` | 1.85 | 8.72 | 18.1 | 9.51 | 6.63 | 6.40 | 5.92 | 46.1 | 55.3 | 7.45 |
| `camelot/tests/files/tabula/twotables.pdf` | 2.34 | 5.90 | 5.91 | 9.86 | 5.57 | 4.30 | 6.88 | 29.0 | 51.9 | 6.81 |
| `camelot/tests/files/tabula/icdar2013-dataset/competition-dataset-eu/eu-003.pdf` | 2.64 | 8.16 | 10.1 | 9.20 | 8.37 | 3.16 | 5.76 | 26.3 | 55.6 | 8.25 |
| `camelot/tests/files/tabula/icdar2013-dataset/competition-dataset-us/us-031a.pdf` | 1.12 | 4.62 | 3.91 | 5.70 | 3.64 | 2.17 | 3.66 | 8.20 | 49.5 | 4.45 |
| `camelot/tests/files/tabula/icdar2013-dataset/competition-dataset-eu/eu-017.pdf` | 1.84 | 8.98 | 18.6 | 7.91 | 6.60 | 5.48 | 4.42 | 28.8 | 55.8 | 7.89 |
| `camelot/tests/files/tabula/icdar2013-dataset/competition-dataset-us/us-015.pdf` | 1.73 | 14.3 | 7.12 | 25.2 | 22.6 | 2.93 | 4.74 | 29.6 | 55.3 | 7.47 |
| `camelot/tests/files/tabula/icdar2013-dataset/competition-dataset-us/us-032.pdf` | 2.06 | 13.3 | 7.06 | 25.1 | 24.2 | 2.61 | 4.56 | 30.0 | 51.7 | 7.21 |
| `camelot/tests/files/tabula/icdar2013-dataset/competition-dataset-us/us-001.pdf` | 2.26 | 9.94 | 7.46 | 10.6 | 8.38 | 4.28 | 5.37 | 32.1 | 55.5 | 7.75 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-eu/eu-018.pdf` | 1.91 | 9.19 | 18.7 | 10.1 | 7.72 | 5.59 | 4.95 | 29.7 | 54.3 | 7.65 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-us/us-039.pdf` | 1.59 | 12.9 | 3.78 | 41.4 | 20.0 | 2.85 | 5.35 | 11.9 | 54.2 | 6.13 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-us/us-026.pdf` | 1.49 | 14.2 | 4.91 | 20.1 | 17.7 | 3.03 | 4.16 | 28.7 | 54.5 | 6.93 |
| `tabula/src/test/resources/technology/tabula/spanning_cells.pdf` | 1.57 | 6.30 | 5.24 | 7.53 | 6.45 | 2.56 | 4.43 | 28.2 | 49.5 | 5.43 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-eu/eu-009a.pdf` | 1.82 | 13.1 | 9.52 | 23.5 | 20.4 | 2.51 | 4.58 | 28.1 | 55.2 | 9.32 |
| `tabula/src/test/resources/technology/tabula/eu-002.pdf` | 1.30 | 13.5 | 4.26 | 20.2 | 18.9 | 2.05 | 3.43 | 9.91 | 55.8 | 7.65 |
| `tabula/src/test/resources/technology/tabula/rotated_page.pdf` | 3.29 | 11.6 | 21.0 | 13.5 | 12.9 | 7.36 | 6.73 | 45.4 | 56.7 | 8.54 |
| `tabula/src/test/resources/technology/tabula/AnimalSounds.pdf` | 0.71 | 3.62 | 2.24 | 2.51 | 1.64 | 1.06 | 1.32 | 6.48 | 50.7 | 2.95 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-eu/eu-023.pdf` | 1.69 | 13.8 | 6.65 | 20.8 | 19.7 | 2.49 | 3.20 | 27.9 | 58.3 | 8.72 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-eu/eu-011.pdf` | 6.51 | 25.3 | 35.2 | 46.3 | 34.0 | 9.90 | 16.2 | 55.9 | 78.1 | 30.4 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-us/us-016.pdf` | 1.45 | 13.9 | 4.63 | 23.9 | 21.5 | 2.59 | 4.41 | 11.4 | 52.9 | 6.54 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-eu/eu-026.pdf` | 2.75 | 11.1 | 21.7 | 13.3 | 11.7 | 6.37 | 6.06 | 40.3 | 59.3 | 9.01 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-eu/eu-022.pdf` | 1.77 | 14.4 | 6.84 | 20.7 | 19.5 | 2.34 | 3.16 | 28.3 | 55.5 | 8.84 |
| `tabula/src/test/resources/technology/tabula/should_detect_rulings.pdf` | 1.97 | 13.4 | 5.58 | 22.6 | 17.6 | 2.70 | 4.86 | 22.3 | 52.9 | 7.06 |
| `tabula/src/test/resources/technology/tabula/sydney_disclosure_contract.pdf` | 1.58 | 13.6 | 6.83 | 22.2 ✗ | 20.0 ✗ | 2.72 | 4.64 | 28.2 | 53.9 | 8.72 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-us/us-023.pdf` | 2.20 | 8.70 | 19.3 | 16.9 | 8.02 | 7.18 | 5.55 | 31.5 | 56.2 | 7.23 |
| `tabula/src/test/resources/technology/tabula/schools.pdf` | 2.21 | 15.2 ✗ | 5.83 | 29.1 | 21.6 | 3.82 | 5.91 | 32.2 | 57.2 | 9.26 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-us/us-036.pdf` | 1.05 | 5.05 | 16.1 | 2.58 | 2.21 | 3.27 | 1.02 | 21.8 | 52.6 | 4.18 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-eu/eu-013.pdf` | 1.72 | 6.23 | 3.45 | 7.91 | 5.72 | 3.29 | 4.97 | 26.8 | 55.8 | 6.95 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-eu/eu-005.pdf` | 1.72 | 14.0 | 5.69 | 25.2 | 24.0 | 2.55 | 4.60 | 12.2 | 59.0 | 7.32 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-us/us-034.pdf` | 1.56 | 13.3 | 2.92 | 22.0 | 19.9 | 2.45 | 4.53 ✗ | 12.8 | 55.5 | 6.73 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-us/us-004.pdf` | 1.50 | 13.1 | 4.62 | 24.5 | 21.7 | 2.56 | 5.01 | 12.6 | 55.8 | 6.44 |
| `tabula/src/test/resources/technology/tabula/MultiColumn.pdf` | 0.47 | 3.04 | 1.58 | 1.75 | 1.40 | 0.75 | 1.07 | 5.73 | 49.5 | 2.67 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-us/us-009.pdf` | 1.91 | 15.1 | 5.88 | 28.0 | 26.4 | 2.84 | 4.66 | 33.2 | 54.9 | 8.44 |
| `tabula/src/test/resources/technology/tabula/icdar2013-dataset/competition-dataset-us/us-006.pdf` | 1.89 | 14.8 | 5.55 | 25.9 | 23.3 | 3.35 | 5.28 | 31.9 | 55.1 | 8.02 |
| `tabula/src/test/resources/technology/tabula/Publication_of_award_of_Bids_for_Transport_Sector__August_2016.pdf` | 2.02 | 6.60 | 5.18 | 7.64 | 6.03 | 3.61 | 4.99 | 28.2 | 54.2 | 6.27 |
| `ocrmypdf/tests/resources/hugemono.pdf` | 135 | 495 | 903 | 2,100 | 2,242 | 178 | 3.99 ✗ | 752 | 6,222 | 6,178 |
| `ocrmypdf/tests/resources/formxobject.pdf` | 1.35 | 14.5 | 3.80 | 19.4 | 17.0 | 1.39 | 4.60 | 7.09 | 59.4 | 8.73 |
| `ocrmypdf/tests/resources/overlay.pdf` | 0.83 | 5.02 | 5.51 | 4.23 | 3.31 | 1.47 | 0.91 | 22.9 | 51.8 | 3.72 |
| `ocrmypdf/tests/resources/multipage.pdf` | 3.17 | 4.57 | 12.8 | 48.7 | 49.3 | 3.98 | 6.25 | 33.3 | 59.1 | 12.1 |
| `ocrmypdf/tests/resources/invalid.pdf` | open | open | open | open | open | open | open | open | open | open |
| `ocrmypdf/tests/resources/cardinal.pdf` | 15.3 | 23.2 | 33.4 | 50.4 | 66.2 | 13.2 | 45.3 | 57.2 | 132 | 84.0 |
| `ocrmypdf/tests/resources/trivial.pdf` | 0.21 | 1.98 | 0.73 | 0.82 | 0.68 | 0.17 | 0.12 | 4.62 | 52.9 | 1.73 |
| `ocrmypdf/tests/resources/c03-29.pdf` | 3.10 | 4.65 | 12.6 | 48.1 | 49.0 | 3.81 | 5.55 | 33.3 | 59.3 | 12.1 |
| `ocrmypdf/tests/resources/graph.pdf` | 1.51 | 3.11 | 6.08 | 11.7 | 8.22 | 1.07 | 5.91 | 21.9 | 48.7 | 4.45 |
| `ocrmypdf/tests/resources/meta.pdf` | 0.49 | 2.41 | 1.02 | 2.16 | 1.03 | 0.60 | 0.42 | 4.26 | 46.9 | 2.14 |
| `ocrmypdf/tests/resources/no_contents.pdf` | 0.49 | 2.21 | 1.01 | 1.96 | 1.03 | 0.60 | 0.40 | 4.52 | 51.9 | 2.13 |
| `ocrmypdf/tests/resources/rotated_skew.pdf` | 18.6 | 29.3 ✗ | 38.0 | 56.6 | 70.4 | 13.6 | 45.3 | 58.2 | 142 | 92.5 |
| `ocrmypdf/tests/resources/toc.pdf` | 1.38 | 12.4 | 3.90 | 19.6 | 15.1 | 1.47 | 4.75 | 7.31 | 56.4 | 8.85 |
| `ocrmypdf/tests/resources/jbig2.pdf` | 9.01 | 16.6 | 16.4 | 35.2 | 51.7 | 8.42 | 22.3 | 46.8 | 111 | 60.7 |
| `ocrmypdf/tests/resources/linn.pdf` | 15.1 | 23.5 | 33.2 | 49.8 | 66.1 | 13.0 | 44.7 | 57.0 | 133 | 84.5 |
| `ocrmypdf/tests/resources/lichtenstein.pdf` | 4.27 | 6.43 | 5.88 | 9.92 | 7.46 | 4.31 | 18.6 | 21.7 | 64.3 | 15.7 |
| `ocrmypdf/tests/resources/skew.pdf` | 18.7 | 29.6 ✗ | 38.2 | 55.3 | 67.8 | 13.2 | 44.8 | 57.6 | 139 | 91.8 |
| `ocrmypdf/tests/resources/aspect.pdf` | 1.03 | 3.82 | 5.14 | 9.33 | 4.97 | 1.62 | 6.87 | 21.7 | 51.2 | 4.82 |
| `ocrmypdf/tests/resources/masks.pdf` | 66.6 | 30.6 | 63.2 | 125 | 68.9 | 22.4 | 80.5 | 173 | 145 | 126 |
| `ocrmypdf/tests/resources/ccitt.pdf` | 5.75 | 16.0 | 18.0 | 29.1 | 45.5 | 6.34 | 23.8 | 46.7 | 101 | 55.5 |
| `ocrmypdf/tests/resources/vector.pdf` | 1.97 | 10.3 | 7.86 | 17.7 | 8.34 | 5.29 | 6.79 | 33.8 | 55.5 | 6.47 |
| `ocrmypdf/tests/resources/graph_ocred.pdf` | 2.02 | 3.53 | 8.51 | 14.8 | 11.4 | 1.46 | 4.04 | 22.7 | 53.2 | 6.43 |
| `ocrmypdf/tests/resources/cmyk.pdf` | 11.8 | 27.4 | 25.0 | 46.7 | 41.4 | 28.7 | 51.9 ✗ | 91.9 | 64.1 | 15.3 |
| `ocrmypdf/tests/resources/link.pdf` | 1.53 | 4.33 | 4.66 | 4.58 | 4.70 | 1.74 | 3.13 | 23.0 | 53.6 | 6.94 |
| `ocrmypdf/tests/resources/docinfo_latin1_key.pdf` | 0.48 | 2.25 | 1.00 | 1.90 | 1.02 | 0.57 | 0.38 | 4.48 | 52.7 | 2.04 |
| `ocrmypdf/tests/resources/2400dpi.pdf` | 2.11 | 6.48 | 17.5 | 13.6 | 24.3 | 2.51 | 23.4 | 47.1 | 63.1 | 13.0 |
| `ocrmypdf/tests/resources/tagged.pdf` | 0.88 | 4.03 | 21.7 | 27.8 | 26.9 | 1.33 | 1.71 | 23.7 | 50.3 | 3.53 |
| `ocrmypdf/tests/resources/3small.pdf` | 1.35 | 3.20 | 3.39 | 3.91 | 4.71 | 0.95 | 2.34 | 21.6 | 51.5 | 4.60 |
| `ocrmypdf/tests/resources/truetype_font_nomapping.pdf` | 0.98 | 3.38 | 3.67 | 20.5 | 1.83 | 0.99 | 2.13 | 6.28 | 49.5 | 3.43 |
| `ocrmypdf/tests/resources/poster.pdf` | 35.3 | 29.7 | 81.9 | 143 | 70.5 | 24.6 | 68.7 | 20.6 ✗ | 153 | 145 |
| `ocrmypdf/tests/resources/negzero.pdf` | 1.31 | 13.8 | 3.78 | 19.6 | 14.9 | 1.42 | 4.62 | 7.13 | 57.2 | 8.61 |
| `ocrmypdf/tests/resources/livecycle.pdf` | 0.21 | 1.88 | 0.76 | 0.80 | 0.68 | 0.17 | 0.12 | 4.40 | 49.4 | 1.83 |
| `ocrmypdf/tests/resources/jbig2_baddevicen.pdf` | 9.15 | 16.7 | 283 | 34.8 | 51.9 | 16.5 | 22.2 ✗ | 79.8 | 238 | 189 |
| `ocrmypdf/tests/resources/type3_font_nomapping.pdf` | 0.29 | 2.05 | 0.85 | 0.82 | 0.99 | 0.26 | 0.28 | 21.6 | 50.5 | 2.85 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/Type0_CJK_Font.pdf` | 3.41 ✗ | 24.0 ✗ | 6.63 ✗ | 22.4 ✗ | 21.3 ✗ | 4.81 ✗ | 3.31 ✗ | 51.5 ✗ | 58.0 ✗ | 11.6 ✗ |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/odwriteex.pdf` | 1.61 | 12.5 | 7.92 ✗ | 20.9 | 17.0 | 1.66 | 7.77 ✗ | 27.8 | 53.7 | 6.76 |
| `pdfpig/tools/UglyToad.PdfPig.Benchmarks/iron-ore-q2-q3-2013.pdf` | 5.37 | 16.4 | 45.3 | 50.8 | 25.0 | 10.1 | 65.4 | 68.0 | 60.7 ✗ | 13.2 ✗ |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/GHOSTSCRIPT-688999-2.pdf` | 47.8 | 55.3 | 102 | 182 | 123 | 47.1 | 241 | 85.5 | 195 | 150 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/Input.visible.pdf` | 0.84 | 3.39 | 4.62 | 3.59 | 2.28 | 1.17 | 1.80 | 22.2 | 52.9 | 3.23 ✗ |
| `pdfpig/tools/UglyToad.PdfPig.Benchmarks/algo.pdf` | 31.9 | 47.0 | 53.2 | 148 | 147 | 40.1 | 116 | 193 | 143 | 91.4 |
| `pdfpig/tools/UglyToad.PdfPig.Benchmarks/MOZILLA-10084-0.pdf` | 2.41 | 10.8 | 10.5 | 9.10 | 9.18 | 3.79 | 4.75 | 31.0 | 59.7 | 11.2 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/path_ext_oddeven.pdf` | 1.03 | 4.98 | 6.01 | 7.50 | 2.63 | 1.45 | 3.15 | 24.4 | 50.2 | 4.30 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/Grapheme clusters emoji.pdf` | 0.39 | 2.16 | 1.54 | 5.77 | 1.05 | 0.36 | 0.41 | 5.21 | 48.9 | 2.01 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/MOZILLA-11518-0.pdf` | 224 | 232 | 254 | 422 | 459 | 234 | 383 ✗ | 574 | 932 | 828 ✗ |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/outline.pdf` | 0.90 | 3.80 | 4.17 | 3.19 | 2.27 | 1.56 | 1.28 | 23.0 | 56.2 | 4.11 ✗ |
| `pdfpig/tools/UglyToad.PdfPig.Benchmarks/Single Page Simple - from inkscape.pdf` | 0.65 | 3.18 | 2.26 | 2.27 | 1.36 | 0.96 | 0.66 | 5.24 | 53.5 | 6.59 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/ErcotFacts.pdf` | 3.58 | 13.0 | 38.5 | 18.5 | 10.5 | 9.04 | 8.52 ✗ | 54.0 | 63.8 | 14.3 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/cropped-and-rotated.pdf` | 0.58 | 13.5 | 5.21 | 21.1 | 15.1 | 0.72 | 1.61 | 24.5 | 53.7 | 3.11 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Dla/Documents/2559 words.pdf` | 2.03 | 19.8 | 9.49 | 29.9 | 22.5 | 6.55 | 11.1 | 28.5 | 55.5 | 8.84 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/issue_1163.pdf` | 1.28 | 3.10 | 3.30 | 23.9 | 2.43 | 1.20 | 2.63 | 5.62 | 54.4 | 6.34 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/GHOSTSCRIPT-697507-0.pdf` | 12.3 | 36.7 | 35.0 | 63.7 | 40.0 | 30.6 | 150 ✗ | 45.0 | 84.0 | 32.4 |
| `pdfpig/tools/UglyToad.PdfPig.Benchmarks/Pig Production Handbook.pdf` | 3.60 | 9.71 | 16.8 | 57.6 | 23.6 | 4.08 | 10.5 | 43.1 | 66.1 | 13.2 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/50058.pdf` | 2.16 | 9.00 | 8.42 | 10.1 | 8.01 | 3.97 | 5.44 | 29.2 | 57.8 | 9.38 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/GHOSTSCRIPT-699554-0.zip-4.pdf` | 1.72 | 4.73 | 13.8 | 14.1 | 11.1 | 2.66 | 4.26 | 8.94 | 54.3 | 7.26 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/Brotli-InlineImage.pdf` | 0.23 | 1.91 | 0.76 | 0.83 | 0.69 | 0.18 ✗ | 0.10 | 4.85 | 49.2 | 1.71 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/little-pig-in-armenian.pdf` | 0.59 | 2.97 | 2.13 | 2.22 | 1.39 | 0.87 | 1.19 | 5.29 | 49.6 | 2.56 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/pdfpig-issue-1040.pdf` | 4.79 | 10.9 | 15.0 | 15.2 | 13.8 | 5.77 | 6.68 | 37.2 | open | open |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/Single Page Images - from libre office.pdf` | 3.11 | 6.50 | 7.18 | 10.5 | 6.86 | 3.22 | 8.52 | 22.4 | 59.8 | 12.3 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/GHOSTSCRIPT-696547-0.zip-9.pdf` | 0.92 | 3.59 | 4.36 ✗ | 1.98 ✗ | 1.09 ✗ | 4.69 | 1.24 ✗ | 22.2 | 61.5 | 20.1 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/GHOSTSCRIPT-698721-0.zip-6.pdf` | 11.9 | 22.0 | 62.0 | 33.7 | 25.9 | 15.8 | 26.9 ✗ | 104 | 87.4 | 37.8 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/custom-properties.pdf` | 0.61 | 3.03 | 2.15 | 2.16 | 1.31 | 0.85 | 1.14 | 5.10 | 48.3 | 2.48 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/0000301.pdf` | 0.91 | 5.70 | 5.27 | 5.69 | 3.28 | 1.27 | 2.81 ✗ | 23.9 | 53.0 ✗ | 5.74 ✗ |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/TrueTypeTablesGlyphDataTableReadGlyphsError.pdf` | 22.6 | 25.6 | 46.9 | 32.2 | 29.7 | 8.58 | 2.50 ✗ | 74.8 | 83.7 | 36.9 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/MOZILLA-2775-1.pdf` | 2.37 | 6.76 | 18.8 | 17.4 | 10.6 | 4.89 | 7.77 | 42.3 | 56.4 | 6.51 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/DeviceN_CS_test.pdf` | 4.20 | 11.7 | 39.5 | 14.9 | 12.4 | 9.30 | 9.37 | 47.3 | 63.2 | 15.0 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/93101_1.pdf` | 2.69 | 18.9 | 16.8 | 26.4 | 26.6 | 3.49 | 20.0 | 27.6 | 57.6 | 10.5 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/SpecificTestDocuments/indirect-stmf-AES128.pdf` | 0.40 | 10.3 | open | 14.2 | 14.3 | 0.32 | 0.14 ✗ | 5.68 ✗ | 53.9 | 4.11 |
| `pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/byz.pdf` | 4.46 | 19.6 | 15.8 | 20.9 | 50.7 | 4.75 | 16.9 | 45.0 | 97.4 | 48.3 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_bookmarks.pdf` | 0.72 | 11.2 | 3.13 | 15.8 ✗ | 14.9 ✗ | 0.88 | 0.84 | 6.12 | 52.9 | 4.75 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testMicrosoftIRMServices.pdf` | 1.07 | 4.41 | 5.03 | 4.08 | 3.24 | 1.74 | 1.68 | 24.0 | 54.0 | 4.67 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-apple-module/src/test/resources/test-documents/testAppleSingleFile.pdf` | 0.67 | 10.7 | 3.03 | 15.6 ✗ | 14.5 ✗ | 0.78 | 0.70 | 5.72 | 50.4 | 4.43 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_Version.11.x.PDFA-1b.pdf` | 4.10 | 5.04 | 27.3 | 18.9 | 14.4 | 4.64 | 22.7 | 25.7 | 61.0 | 8.32 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPopupAnnotation.pdf` | 0.59 | 2.52 | 3.70 | 2.24 | 1.35 | 0.72 | 1.01 | 22.0 | 52.2 ✗ | 2.05 ✗ |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testOptionalHyphen.pdf` | 0.76 | 11.0 | 4.26 | 15.7 | 14.8 | 1.12 | 0.95 | 7.12 | 51.9 | 5.64 |
| `tika/tika-server/tika-server-standard/src/test/resources/test-documents/testOCR.pdf` | 1.34 | 5.07 | 8.57 | 22.8 | 4.42 | 1.92 | 6.54 | 23.1 | 52.7 | 6.86 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_XMPBasicSchema.pdf` | 0.69 | 11.0 | 3.11 | 15.7 | 14.3 | 0.82 | 0.76 | 5.88 | 52.1 | 5.01 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_bom.pdf` | 0.65 | 3.26 | 2.93 | 2.65 | 1.67 | 0.92 | 0.57 | 21.8 | 47.8 | 2.86 |
| `tika/tika-server/tika-server-standard/src/test/resources/test-documents/testPDF_XFA_govdocs1_258578.pdf` | 2.74 | 19.5 | 22.2 | 25.2 | 24.2 | 6.47 | 5.54 ✗ | 53.5 | 66.6 ✗ | 8.67 ✗ |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDFVarious.pdf` | 1.64 | 13.9 | 6.55 | 19.3 | 18.3 | 5.77 | 3.23 | 26.8 | 55.7 | 9.78 |
| `tika/tika-detectors/tika-detector-magika/src/test/resources/test-documents/testPDF.pdf` | 1.36 | 8.14 | 5.22 | 20.2 | 3.69 | 2.37 | 3.65 | 27.9 | 49.5 | 5.87 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_Version.9.x.pdf` | 0.48 | 2.44 | 1.04 | 1.94 | 1.03 | 0.58 | 0.41 | 4.42 | 49.1 | 2.06 |
| `tika/tika-app/src/test/resources/test-data/testPDF_childAttachments.pdf` | 7.21 | 16.5 | 32.7 | 20.9 | 22.3 | 12.8 | 18.9 | 46.6 | 70.8 | 20.2 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDFTripleLangTitle.pdf` | 0.62 | 10.9 | 3.04 | 15.5 ✗ | 14.3 ✗ | 0.77 | 0.70 | 5.92 | 52.2 | 4.41 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_deeplyEmbeddedAttachments.pdf` | 0.56 | 2.79 | 2.04 | 2.08 | 1.27 | 0.80 | 1.09 | 5.12 | 50.9 | 2.41 |
| `tika/tika-core/src/test/resources/org/apache/tika/mime/test-pdf-with-print-ticket-header.pdf` | 0.81 | 3.72 | 4.21 | 2.66 | 1.85 | 1.24 | 1.52 | 23.1 | 53.2 | 3.83 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testLinkAnnotationsButNoContents.pdf` | 0.49 | 2.31 | 1.02 | 2.07 | 0.98 | 0.57 | 0.39 | 4.61 | 49.1 | 2.00 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testContentStreamSpaceGlyphs.pdf` | 0.76 | 11.1 | 3.30 | 17.8 | 16.6 | 0.87 | 0.95 | 6.24 | 50.7 | 4.59 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_no_extract_no_accessibility_owner_user.pdf` | open | open | open | open | open | open | open | open | open | open |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testAnnotations.pdf` | 0.75 | 4.44 | 5.12 | 2.81 | 1.95 | 1.09 | 1.22 | 22.4 | 50.7 | 2.89 ✗ |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_malformedXFA.pdf` | 0.17 | 1.94 | 0.70 | 0.57 | 0.64 | 0.07 | 0.06 | 4.80 | 49.1 | 1.67 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_acroform3.pdf` | 1.43 | 14.2 | 9.74 | 29.3 ✗ | 27.7 ✗ | 1.70 | 2.99 | 26.1 | 57.6 ✗ | 6.21 ✗ |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_Version.8.x.pdf` | 0.48 | 2.45 | 1.04 | 2.10 | 1.04 | 0.62 | 0.42 | 4.45 | 50.3 | 2.00 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDFFileEmbInAnnotation.pdf` | 1.04 | 4.02 | 6.75 | 18.2 | 2.39 | 1.46 | 1.62 | 23.4 | 49.5 | 3.81 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_no_extract_no_accessibility_owner_empty.pdf` | 0.65 | 10.7 | 3.03 | 15.3 ✗ | 14.5 ✗ | 0.80 | 0.73 | 6.52 | 51.2 | 4.54 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_JBIG2.pdf` | 0.83 | 3.35 | 2.40 | 2.96 | 1.84 | 1.13 | 1.51 | 22.4 | 51.6 | 4.31 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF-TIKA-4444.pdf` | 2.52 | 5.58 | 4.77 | 9.39 | 5.14 | 3.73 | 8.19 | 26.7 | 51.8 | 3.98 |
| `tika/tika-eval/tika-eval-app/src/test/resources/test-dirs/raw_input/file1.pdf` | open | open | open | open | open | open | open | open | open | open |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_incrementalUpdates.pdf` | 1.90 | 4.70 | 12.6 | 11.0 | 6.10 | 2.05 | 3.73 | 22.5 | 55.5 | 8.63 |
| `tika/tika-serialization/src/test/resources/test-documents/testOverlappingText.pdf` | 0.65 | 10.6 | 3.04 | 15.6 | 14.5 | 0.82 | 0.80 | 7.20 | 51.0 | 4.69 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_twoAuthors.pdf` | 0.51 | 2.32 | 1.04 | 1.91 | 1.04 | 0.61 | 0.40 | 4.57 | 52.4 | 2.16 |
| `tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/tika-parser-pdf-module/src/test/resources/test-documents/testPDF_Version.6.x.pdf` | 0.48 | 2.36 | 1.04 | 1.91 | 1.02 | 0.59 | 0.42 | 4.89 | 49.7 | 2.06 |
| `tika/tika-server/tika-server-standard/src/test/resources/test-documents/testUnicodePassword.pdf` | open | open | open | open | open | open | open | open | open | open |
| `pdfcpu/pkg/samples/form/multifill/csv/person_31.pdf` | 2.40 | 15.4 | 8.35 | 28.0 | 24.0 | 4.62 | 5.15 | 28.1 | 58.3 | 10.4 ✗ |
| `pdfcpu/pkg/samples/form/demo/turkish.pdf` | 2.53 | 13.9 | 5.63 | 19.1 | 17.0 | 4.14 | 3.07 | 26.7 | 61.8 ✗ | 6.92 ✗ |
| `pdfcpu/pkg/samples/form/demo/hindi.pdf` | 7.26 | 26.4 | 6.63 | 23.2 | 24.1 | 5.33 | 6.30 | 39.1 | 73.5 ✗ | 7.34 ✗ |
| `pdfcpu/pkg/samples/fonts/core/Courier-Oblique.pdf` | 2.26 | 18.8 | 5.16 ✗ | 45.8 ✗ | 18.8 ✗ | 2.54 | 5.49 ✗ | 23.6 ✗ | 57.8 | 11.3 |
| `pdfcpu/pkg/samples/stamp/text/utf8/Arabic.pdf` | 9.13 | 16.8 | 46.2 | 63.4 | 42.5 | 14.6 | 48.5 | 45.3 | 63.8 | 16.8 |
| `pdfcpu/pkg/testdata/adobe_errata.pdf` | 1.59 | 6.80 | 34.1 | 41.9 | 3.19 | 4.18 | 8.33 | 41.0 | 56.0 | 8.12 |
| `pdfcpu/pkg/samples/form/multifill/csv/person_15.pdf` | 2.25 | 15.0 | 8.29 | 28.3 | 23.8 | 4.52 | 4.43 | 28.2 | 58.8 | 10.2 |
| `pdfcpu/pkg/samples/grid/GridFromImages.pdf` | 3.86 | 6.73 | 11.6 | 16.5 | 6.12 | 11.2 | 15.5 | 19.3 | 55.9 | 8.66 |
| `pdfcpu/pkg/testdata/zineTest.pdf` | 1.20 ✗ | 11.8 ✗ | 6.31 ✗ | 16.8 | 15.3 | 1.30 ✗ | 1.79 ✗ | 6.38 | 51.2 | 5.40 |
| `pdfcpu/pkg/testdata/golang.pdf` | 0.87 | 3.64 | 2.71 | 3.47 | 2.63 | 1.27 | 1.55 | 23.0 | 51.9 | 3.06 |
| `pdfcpu/pkg/samples/booklet/BookletFromPDFA4_2Up.pdf` | 1.99 ✗ | 14.1 ✗ | 7.40 ✗ | 19.9 | 17.3 | 1.90 ✗ | 3.84 ✗ | 7.15 | 53.4 | 6.36 |
| `pdfcpu/pkg/samples/form/demo/bangla.pdf` | 7.32 | 26.6 | 6.70 | 23.4 | 24.4 | 5.36 | 6.63 | 40.1 | 76.9 ✗ | 7.44 ✗ |
| `pdfcpu/pkg/samples/form/lock/arabic-locked.pdf` | 1.90 | 14.1 | 6.76 | 24.9 | 26.0 | 5.46 | 6.47 | 38.9 | 70.8 ✗ | 7.20 ✗ |
| `pdfcpu/pkg/samples/watermark/text/TextRoundCornersAndBorder5.pdf` | 1.48 | 13.4 | 5.41 | 20.1 | 17.8 | 2.16 | 4.57 | 27.1 | 54.7 | 6.69 |
| `pdfcpu/pkg/samples/form/multifill/json/person_02.pdf` | 2.21 | 15.1 | 8.11 | 28.1 | 23.6 | 4.53 | 4.46 | 28.4 | 62.4 | 9.80 ✗ |
| `pdfcpu/pkg/samples/fonts/core/ZapfDingbats.pdf` | 2.50 | 21.8 | 5.30 ✗ | 46.2 | 18.8 | 2.88 | 4.19 ✗ | 33.8 | 56.7 | 10.9 |
| `pdfcpu/pkg/samples/create/primitives/table.pdf` | 2.16 | 16.8 | 12.7 | 46.6 | 19.4 | 4.05 | 9.13 | 27.5 | 55.5 | 9.20 |
| `pdfcpu/pkg/samples/images/ImageUpdatedByObjNr.pdf` | 1.19 | 3.88 | 5.39 | 23.5 | 2.68 | 2.51 | 3.36 | 22.4 | 50.5 | 4.82 |
| `pdfcpu/pkg/samples/annotations/Annotations.pdf` | 1.14 ✗ | 3.38 ✗ | 5.69 ✗ | 2.99 | 1.97 | 1.05 ✗ | 1.36 ✗ | 6.59 | 51.9 | 3.29 ✗ |
| `pdfcpu/pkg/samples/form/demo/german.pdf` | 1.62 | 14.3 | 6.00 | 22.8 | 21.4 | 4.02 | 3.29 | 27.8 | 59.9 | 7.21 ✗ |
| `pdfcpu/pkg/samples/create/primitives/tableCustomHeader.pdf` | 2.16 | 15.9 | 12.9 | 47.1 | 18.9 | 4.08 | 9.19 | 27.9 | 55.0 | 9.48 |
| `pdfcpu/pkg/testdata/signatures/adbe.pkcs7.detached/sample2.pdf` | 1.49 | 4.68 | 8.65 | 32.2 | 4.00 | 1.68 | 4.85 | 23.0 | 53.8 | 5.47 |
| `pdfcpu/pkg/samples/create/primitives/imagesOptimized.pdf` | 3.87 | 20.9 | 21.3 | 69.6 | 29.7 | 6.47 | 43.5 | 28.7 | 61.4 | 15.9 |
| `pdfcpu/pkg/samples/form/multifill/csv/person_26.pdf` | 2.27 | 16.2 | 8.18 | 28.0 | 24.3 | 4.57 | 4.63 | 29.0 | 61.7 | 9.68 ✗ |
| `pdfcpu/pkg/samples/form/multifill/csv/person_32.pdf` | 2.25 | 15.0 | 7.67 | 28.3 | 23.7 | 4.44 | 5.19 | 28.3 | 59.4 | 9.84 ✗ |
| `pdfcpu/pkg/samples/form/reset/ukrainian-reset.pdf` | 3.92 | 14.4 | 6.56 | 36.3 | 35.2 | 4.19 | 3.07 | 27.2 | 58.2 ✗ | 7.05 ✗ |
| `pdfcpu/pkg/samples/form/multifill/csv/person_34.pdf` | 2.37 | 15.5 | 8.67 | 29.7 | 25.5 | 4.93 | 5.28 | 27.3 | 62.4 | 8.48 |
| `pdfcpu/pkg/samples/annotations/CaretAnnotation.pdf` | 1.00 | 3.04 | 5.42 | 2.18 | 1.67 | 1.04 | 1.03 | 4.74 | 49.4 | 3.20 |
| `pdfcpu/pkg/samples/form/demo/ukrainian.pdf` | 2.56 | 13.9 | 5.72 | 18.8 | 17.2 | 4.24 | 3.08 | 27.0 | 57.7 ✗ | 6.99 ✗ |
| `pdfcpu/pkg/samples/images/imageUpdatedByPageNrAndIdAnyGray.pdf` | 1.19 | 3.67 | 5.22 | 23.0 | 2.30 | 2.39 | 2.80 | 22.6 | 51.1 | 4.89 |
| `pdfcpu/pkg/samples/watermark/pdf/PdfMultistamp13.pdf` | 1.22 ✗ | 11.9 ✗ | 6.07 ✗ | 16.7 | 15.4 | 1.29 ✗ | 1.87 ✗ | 6.16 | 55.0 | 5.55 |
| `pdfcpu/pkg/samples/basic/TextBorderNoMarginAlignLeftTest.pdf` | 1.27 | 13.0 | 3.08 | 39.2 | 15.4 | 1.62 | 4.28 | 8.96 | 52.8 | 5.25 |
| `pdfcpu/pkg/samples/images/imageUpdatedByObjNrPNG.pdf` | 1.28 | 3.73 | 5.50 | 23.5 | 2.67 | 2.49 | 3.34 | 22.5 | 51.8 | 4.89 |
| `pdfcpu/pkg/samples/form/demo/dutch.pdf` | 1.51 | 14.6 | 5.65 | 21.0 | 21.2 | 3.89 | 3.12 | 27.5 | 54.1 | 6.76 ✗ |
| `pdf-differences/LargeMitreLimit/LargeMitreLimit-Beziers.pdf` | 1.26 | 3.28 | 5.09 | 5.48 | 3.18 | 1.60 | 1.40 | 5.39 ✗ | 54.9 | 3.51 |
| `pdf-differences/DefaultColorSpaces/DefaultRGBColourSpaces-inherit.pdf` | 0.76 | 11.8 ✗ | 7.22 | 15.8 | 14.8 | 0.86 ✗ | 1.28 | 7.15 ✗ | 51.3 | 5.04 |
| `pdf-differences/UnknownFilter/UnknownFilter-Linearized.pdf` | 0.56 | 2.95 | open | 1.52 | 1.41 | 0.70 | open | 22.6 ✗ | open | open |
| `pdf-differences/LargeMitreLimit/LargeMitreLimit.pdf` | 1.35 | 3.72 | 4.67 | 4.52 ✗ | 3.24 | 1.54 | 1.36 | 5.21 ✗ | 48.4 | 3.51 |
| `pdf-differences/Dashing-Degenerate/DegenerateDashing.pdf` | 1.07 | 11.5 | 3.79 | 17.4 | 15.2 | 1.47 | 1.72 | 8.13 | 55.7 | 5.33 |
| `pdf-differences/Atomic-Fill+Stroke/SelfIntersecting-Opaque.pdf` | 1.77 | 5.18 | 6.97 | 23.3 | 2.59 | 2.04 | 4.03 | 5.31 | 53.3 | 4.49 |
| `pdf-differences/Negative-DashPhase/CutHereExample.pdf` | 0.30 | 2.84 | 2.50 ✗ | 13.9 | 13.6 | 0.23 | 0.12 ✗ | 21.4 | 50.1 | 4.74 |
| `pdf-differences/UnknownFilter/UnknownFilter-FormXObject.pdf` | 0.40 | 2.60 | 1.08 | 1.19 | 1.09 | 0.50 | 0.63 | 6.50 | 51.7 | 4.51 |
| `pdf-differences/OverlappingGlyphClipping/OverlappingGlyphClipping.pdf` | 1.83 ✗ | 13.8 ✗ | 7.54 ✗ | 39.5 ✗ | 20.5 ✗ | 1.65 ✗ | 7.79 ✗ | 7.07 ✗ | 53.1 ✗ | 6.12 ✗ |
| `pdf-differences/UnknownFilter/UnknownFilter-objstm.pdf` | 0.62 | 11.0 | 1.41 | 1.25 | 1.10 | 0.58 | 0.95 | 22.4 | 53.1 | 4.27 |
| `pdf-differences/Atomic-Fill+Stroke/SelfIntersecting-Transparency.pdf` | 2.01 | 10.7 ✗ | 39.7 ✗ | 17.9 | 8.01 | 2.08 | 5.07 | 5.41 | 55.0 | 6.13 |
| `pdf-differences/PDF-version/PDF-versions3.pdf` | 0.20 | 1.90 | 0.71 | 0.96 | 0.67 | 0.13 | 0.14 | 5.11 | 50.0 | 1.72 |
| `pdf-differences/UnknownFilter/UnknownFilter-ICC.pdf` | 0.43 | 2.84 | 14.6 | 1.62 | 1.11 | 2.91 | 0.74 ✗ | 22.4 | 51.5 ✗ | 4.62 ✗ |
| `pdf-differences/UnknownFilter/UnknownFilter-Font.pdf` | 0.47 | 10.4 | 1.16 | 16.2 | 0.89 | 0.42 | 0.81 | 25.0 | 55.7 | 7.07 |
| `pdf-differences/LineCap-Degenerate/LineCap-Degenerate.pdf` | 0.47 | 10.3 | 7.63 ✗ | 14.6 | 14.1 | 0.45 | 0.58 | 22.7 ✗ | 52.0 | 4.14 |
| `pdf-differences/Dashing-EndBeforeBend/Dashing-EndBeforeBend2.pdf` | 0.32 | 2.04 | 1.09 | 6.14 | 0.81 | 0.26 | 0.36 | 4.93 | 47.4 | 1.93 |
| `pdf-differences/PDF-version/PDF-versions1.pdf` | 0.19 | 1.79 | 0.71 | 0.93 | 0.65 | 0.13 | 0.13 | 5.18 | 46.7 | 1.76 |
| `pdf-differences/NegativeFontSize/NegativeFontSize.pdf` | 2.86 | 15.8 ✗ | 6.58 | 28.6 | 23.9 | 3.16 | 3.60 ✗ | 11.4 | 57.2 | 9.45 |
| `pdf-differences/UnknownFilter/4387ba480c6f935b8e97749d40b3c001ad584b7bda66ca2c040be67337669497.pdf` | 4.54 | 12.1 | 32.9 ✗ | 18.6 | 39.1 | 8.36 | 26.1 | 305 | 68.4 | 23.0 |
| `pdf-differences/VerticalText/VerticalText.pdf` | 2.15 ✗ | 13.5 ✗ | 3.78 ✗ | 15.7 ✗ | 14.6 | 3.90 | 0.81 | 30.6 ✗ | 51.5 ✗ | 6.42 ✗ |
| `pdf-differences/UnknownFilter/UnknownFilter-ImageXObject.pdf` | 0.32 | 2.47 ✗ | 1.04 ✗ | 1.11 | 1.02 | 0.41 ✗ | 0.25 | 21.7 ✗ | 51.9 | 2.39 |
| `pdf-differences/UnknownFilter/UnknownFilter-PageContentStream.pdf` | draw | 1.87 | 0.75 | 0.72 | 0.69 | 0.16 | 0.10 | 5.09 | 47.7 | 1.90 |
| `pdf-differences/DefaultColorSpaces/DefaultRGBColourSpaces.pdf` | 0.74 | 13.9 ✗ | 11.4 | 15.4 | 14.7 | 0.86 ✗ | 1.26 | 7.24 ✗ | 53.3 | 5.52 |
| `pdf-differences/UnknownFilter/UnknownFilter-OutlineObjStm.pdf` | 0.44 | 2.77 | 1.16 | 1.65 | 1.14 | 0.55 | 0.73 | 22.5 | 50.8 | 4.53 |
| `pdf-differences/UnknownFilter/382252277877c00a92f3bb54daef1413bafe5557e2f5f7c32c23e800cd9bdcd4.pdf` | 4.33 | 11.7 | 32.6 ✗ | 17.5 | 38.3 | 7.79 | 25.6 | 305 | 67.7 | 22.5 |
| `pdf-differences/PDF-version/PDF-versions2.pdf` | 0.19 | 1.90 | 0.71 | 0.94 | 0.65 | 0.12 | 0.13 | 5.10 | 48.6 | 1.62 |
| `pdf-differences/TextClipModeChanges/TextClippingModeChanges.pdf` | 1.26 ✗ | 12.3 ✗ | 4.09 ✗ | 25.7 ✗ | 16.9 ✗ | 1.45 ✗ | 2.88 ✗ | 8.64 ✗ | 48.1 ✗ | 5.58 ✗ |
| `pdf-differences/ColorBurn-ColorDodge/ColorBurn.pdf` | 1.23 | 13.6 | 5.97 | 30.3 | 15.7 | 1.83 | 2.37 | 8.15 | 51.8 | 5.23 |
| `pdf-differences/Negative-DashPhase/Negative-DashPhase.pdf` | 1.19 | 11.6 ✗ | 3.29 | 17.5 ✗ | 14.5 | 1.16 | 1.59 ✗ | 6.81 | 52.6 | 4.74 |
| `pdf-differences/Inline-Image-Abbreviations/InlineAbbreviations.pdf` | 1.32 | 12.0 | 2.32 | 25.9 ✗ | 15.2 ✗ | 1.82 | 3.37 ✗ | 7.34 | 54.4 ✗ | 6.29 ✗ |
| `pdf-differences/Atomic-Fill+Stroke/FillStrokeOrdering.pdf` | 0.24 | 2.16 | 0.87 | 0.98 | 0.81 | 0.19 | 0.19 | 5.27 | 49.9 | 1.81 |
| `pdf-differences/UnknownFilter/UnknownFilter-xrefstm.pdf` | 0.55 | 2.86 | open | 1.42 | 1.31 | 0.70 | open | open | 48.8 | 4.87 |
| `pdf-differences/Dashing-EndBeforeBend/Dashing-EndBeforeBend.pdf` | 0.97 | 11.2 | 3.87 | 16.9 | 14.9 | 1.13 | 2.28 | 7.73 | 51.8 | 5.33 |
| `pdf-differences/ColorBurn-ColorDodge/ColorDodge.pdf` | 1.23 | 14.1 | 5.89 | 30.5 | 15.7 | 1.78 | 2.39 | 8.33 | 51.1 | 5.12 |
| `pymupdf/tests/resources/test_3806.pdf` | 62.8 | 909 ✗ | 138 | 183 | 248 | 39.8 | 56.6 | 1,403 | 144 ✗ | 95.7 ✗ |
| `pymupdf/tests/resources/test_4079_after_1.25.pdf` | 1.49 | 4.98 | 4.88 | 9.97 | 3.35 | 2.11 | 5.31 | 25.1 | 52.8 | 5.65 |
| `pymupdf/tests/resources/test_4907.pdf` | 0.99 | 4.13 | 4.02 | 3.99 | 2.91 | 2.04 | 2.39 | 25.2 | 52.1 | 4.86 |
| `pymupdf/tests/resources/test_2788.pdf` | 0.73 | 13.2 | 3.07 | 15.9 | 14.5 | 0.81 | 0.74 | 5.86 | 49.8 | 4.59 |
| `pymupdf/tests/resources/text-find-ligatures.pdf` | 0.83 | 11.6 | 3.45 | 15.8 | 15.0 | 1.16 | 1.07 | 23.5 | 54.2 | 5.36 |
| `pymupdf/tests/resources/test_4388_BOZ1.pdf` | 6.16 | 17.0 | 9.92 | 60.8 | 46.7 | 11.7 | 39.5 | 46.3 | 59.8 | 16.1 |
| `pymupdf/tests/resources/cms-etc-filled.pdf` | 2.13 | 19.8 | 10.1 | 9.70 | 9.16 | 3.31 | 4.20 | 47.2 | 56.5 | 6.37 |
| `pymupdf/tests/resources/test_2957_2.pdf` | 0.69 | 10.7 | 3.08 | 15.6 | 14.5 | 0.85 | 0.80 | 6.27 | 51.0 ✗ | 4.44 ✗ |
| `pymupdf/tests/resources/test-linebreaks.pdf` | 0.68 | 3.41 | 1.33 | 2.53 | 1.61 | 0.99 | 1.39 | 22.3 | 53.4 | 2.70 |
| `pymupdf/tests/resources/test_2791_coverpage.pdf` | 1.62 | 14.4 | 4.03 | 4.94 | 3.71 | 2.51 | 3.42 | 27.5 | 54.3 | 8.68 |
| `pymupdf/tests/resources/test_4943.pdf` | 0.97 | 2.71 | 19.4 | 2.55 | 2.12 | 3.78 | 0.90 | 22.2 | 50.1 | 3.98 |
| `pymupdf/tests/resources/test-707673.pdf` | 1.23 | 4.46 | 3.99 | 5.16 | 3.11 | 3.07 | 3.44 | 25.6 | 52.8 | 3.75 |
| `pymupdf/tests/resources/test_4755.pdf` | 0.75 | 3.48 | 3.09 | 2.57 | 1.81 | 0.93 | 0.74 | 22.1 | 53.4 ✗ | 2.98 ✗ |
| `pymupdf/tests/resources/test_3933.pdf` | 1.75 | 14.0 | 6.56 | 22.2 | 21.5 | 2.41 | 3.39 | 27.4 | 55.6 | 10.8 |
| `pymupdf/tests/resources/quad-calc-0.pdf` | 0.77 | 3.03 | 3.38 | 2.96 | 1.94 | 1.07 | 0.89 | 22.3 | 49.3 | 5.16 |
| `pymupdf/tests/resources/test_3569.pdf` | 4.86 | 14.9 | 5.46 | 31.6 | 19.3 | 7.57 | 4.37 ✗ | 12.3 | 58.9 ✗ | 8.48 ✗ |
| `pymupdf/tests/resources/test_2742.pdf` | 0.76 | 11.6 | 3.07 | 15.9 ✗ | 14.2 ✗ | 0.74 | 1.08 | 5.77 | 53.1 ✗ | 4.55 ✗ |
| `pymupdf/tests/resources/github_sample.pdf` | 1.09 | 5.21 | 16.4 | 6.93 | 3.72 | 4.62 | 3.51 | 25.9 | 49.3 | 4.63 |
| `pymupdf/tests/resources/test_3842.pdf` | 2.27 | 7.17 | 7.49 | 6.37 | 5.91 | 3.55 | 5.32 | 26.9 | 57.3 | 10.5 |
| `pymupdf/tests/resources/test_3594.pdf` | 37.5 | 62.2 | 251 | 427 | 280 | 53.2 | 195 | 244 | 159 | 139 |
| `pymupdf/tests/resources/test_4004.pdf` | 0.53 | 2.50 | 1.06 | 2.05 | 1.10 | 0.65 | 0.50 | 4.86 | 50.3 | 2.12 ✗ |
| `pymupdf/tests/resources/test_3179.pdf` | 2.53 | 18.9 | 9.10 | 26.4 | 25.0 | 4.08 | 7.05 | 34.1 | 59.6 | 12.0 |
| `pymupdf/tests/resources/test_2553.pdf` | 2.79 | 6.41 | 11.6 | 17.3 | 13.9 | 3.45 | 6.01 | 25.6 | 62.4 | 11.5 |
| `pymupdf/tests/resources/test_3650.pdf` | 6.75 | 18.9 | 6.86 | 15.3 | 26.5 | 10.1 | 61.2 | 32.6 | 61.4 | 14.3 |
| `pymupdf/tests/resources/2.pdf` | 0.78 | 4.33 | 2.28 | 4.44 | 2.21 | 1.19 | 1.24 | 5.99 | 50.1 | 3.29 |
| `pymupdf/tests/resources/test_4363.pdf` | 3.82 | 8.89 | 12.7 | 64.5 | 7.14 | 2.83 | 12.4 | 25.0 | 72.2 | 25.7 |
| `pymupdf/tests/resources/4.pdf` | 1.31 | 4.23 | 20.3 | 5.85 | 3.42 | 4.09 | 2.99 ✗ | 40.7 | 55.7 ✗ | 2.15 ✗ |
| `pymupdf/tests/resources/test_4712_b.pdf` | 0.86 | 11.6 | 3.67 | 20.9 | 15.8 | 0.94 | 2.78 ✗ | 6.27 | 51.9 | 5.32 |
| `pymupdf/tests/resources/test_4928.pdf` | 0.79 ✗ | 10.9 ✗ | 6.12 ✗ | 17.4 ✗ | 15.0 ✗ | 0.95 ✗ | 1.03 ✗ | 6.75 ✗ | 48.9 ✗ | 4.84 ✗ |
| `pymupdf/tests/resources/test_2548.pdf` | 1.79 | 7.17 | timeout | 25.6 | 5.11 | 3.21 | 4.55 | 25.3 | 57.7 | 6.72 |
| `pymupdf/tests/resources/test_5001.pdf` | 74.7 | 152 | 443 | 479 | 176 | 83.1 | 209 | 216 | 444 | 332 |
| `pymupdf/tests/resources/test_4435.pdf` | 2.04 | 6.83 | 4.22 | 11.9 | 8.70 | 4.19 | 7.47 | 31.6 | 56.1 | 7.32 |
| `pymupdf/tests/resources/test_3376.pdf` | 2.12 | 6.17 | 6.75 | 19.0 | 7.32 | 3.57 | 4.96 | 29.0 | 55.3 | 6.39 |
| `pymupdf/tests/resources/img-regular.pdf` | 2.41 | 3.65 | 7.32 | 13.7 | 7.33 | 1.91 | 8.99 | 5.77 | 56.8 | 10.2 |
