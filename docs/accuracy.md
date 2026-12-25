# Accuracy against four engines

Poppler alone is a poor judge: it is wrong on some pages too. So every page we differ on was also drawn with PDFium,
MuPDF and pdf.js. Same 1,274 files as `docs/evaluation.md`, at 1x, on 2026-12-25.

How it counts here: both pictures are averaged over 5 by 5 pixels, so that smoothing of edges does not matter, and a pixel is
off when any channel differs by more than 28 of 255. A page's distance is the share of pixels that are off, and we take the
engine that is nearest. That is kinder than the score against Poppler alone, so the two do not compare.

| | Compared | Within 0.1% / 1% / 5% of the nearest engine |
| --- | --- | --- |
| Page 1, before this round | 1,249 | 1,101 / 1,190 / 1,231 |
| Page 1, after | 1,250 | 1,107 / 1,198 / 1,233 |
| Page 2, after | 136 | 112 / 134 / 135 |

Later pages were compared without pdf.js. On pages 3, 5 and 10, 79 of 81, 44 of 46 and 25 of 26 are
within 1%.

## Files from elsewhere

To see how it does on files nobody tuned it for, we took every PDF that comes with the source packages of 23 other projects
(matplotlib, rst2pdf, pyHanko, PyMuPDF, pypdf, pikepdf, oxidize-pdf and more) and is not in the set above: 1,966 files. They found six more
causes, among them scans whose lines start with a line end, blend modes on pages with shared resources, masks inside
hidden layers, and images of more than 64 million pixels. Page 1 at 1x, against all four:

| | Compared | Within 0.1% / 1% / 5% of the nearest engine |
| --- | --- | --- |
| First run | 1,905 | 1,791 / 1,887 / 1,895 |
| After | 1,905 | 1,794 / 1,890 / 1,897 |

Pages 2, 3 and 6 of those that have them, without pdf.js: 430 of 439 are within 1%, and all within 5%.

Some of oxidize-pdf's files are JBIG2 images that come with the pixels they should give. Of the 61 whose page has a pixel for each of
the image's, ours has every pixel of all 61 right, PDFium and pdf.js (which uses PDFium's decoder) of 56, and MuPDF of 33.

Of the 60 we refuse, 50 need a password or a key. Of the other ten, MuPDF and pdf.js repair one and pdf.js one more. One has a
page of 8,400 by 8,400 points, too large to draw in one piece.

## Damaged files

We changed numbers, names, references and bytes in 1,134 of the corpus files, with their streams unpacked so that the damage gets past the
filters, and drew 142,205 copies with 8 seconds and 3 GB each. We also read text, fields, outlines and links from 27,621.
None crashed or ran out of time.

Then we took 698 small files with images and fonts as they are, and 98 encrypted ones, and drew 71,750 copies damaged mostly inside those
streams and keys. That found one crash, on an encrypted file whose keys are too short, and JBIG2 images of 2 KB that kept us busy for
6 seconds. Both are fixed: such an image now takes 0.01 seconds.

The parts that do not draw had their turn as well: checking signatures (29,989 damaged copies of 56 files), filling in forms (5,058),
exporting tagged text (12,377) and writing the file again, also smaller or encrypted (5,997). None crashed or ran out of time.
35 form scripts written to do harm, with endless loops, endless recursion, strings and lists without end, slow patterns and deep nesting,
all ended within 0.1 seconds, and the form was still filled in.

## Where the engines disagree

These pages do not match some or all of the others, and we looked at each. They are poor tests of who is right.

- Letters of fonts the file does not carry. Every engine picks its own stand-in, and few know the glyph numbers of Arial or
  Calibri. `standard_fonts.pdf`, `issue19550`, `issue15443`, `issue13916`, `issue12418`, `issue15441`, `issue11578`,
  `issue15977`, `issue11242`, `issue4722`, `issue7835`, `issue19695`.
- Chinese, Japanese and Korean text without its font: the Poppler used has no encoding data for it.
- Borders of links: we and Poppler draw them, the others leave them to the viewer. `bug766086`, `issue14802`, `file_url_link`,
  `issue7115`, `issue18030`, `issue18823`, `issue17056`.
- Icons of notes in a box too small to see (PyMuPDF's `test_4928`): we, Poppler, PDFium and MuPDF each draw our own icon, pdf.js none.
- Insertion marks (`Caret`) without a drawing of their own: we fill the box less its margins, MuPDF draws a small one, the others none.
- Icons of notes, borders of form fields and the color of a picked line: `rc_annotation`, `issue22720`,
  `scripting_user_activation`.
- Lines thinner than a pixel: we and PDFium draw them a pixel wide. `perf_structure_forms`,
  `perf_patterns_tiling_uncolored`.
- Knockout groups: `knockout_nested_group_alpha`, `knockout_isolated_overlap`, `knockout_groups_test` and
  `knockout_inner_backdrop` look the same in ours, MuPDF and pdf.js, and different in Poppler and PDFium. In
  `knockout_smask` we follow the specification and all four others do not.
- `transfer_maps.pdf` looks different in all five.
- An annotation that must not turn with the page (`bug2082236`, `pr20043`): pdf.js turns it, the other four do not.
- A layer whose use for viewing is off (`bug2099520`): Poppler shows it, the other four do not.
- `function_based_shading_cmyk.pdf`: PDFium draws other colors than the rest.

## Known to be wrong or open

- `bug2086012.pdf`: a function that takes more numbers than it has. All engines differ; ours stops at red.
- `tiling-pattern-tiny-steps-large.pdf`: a tile of 1,200 points repeated every 0.001. Ours leaves it blank; pdf.js fills it, and
  the others do not finish.
- `vertical_rotated_fallback_glyphs.pdf`: a dash that should be turned is not.
