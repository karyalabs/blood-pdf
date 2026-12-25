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

## Where the engines disagree

These pages do not match some or all of the others, and we looked at each. They are poor tests of who is right.

- Letters of fonts the file does not carry. Every engine picks its own stand-in, and few know the glyph numbers of Arial or
  Calibri. `standard_fonts.pdf`, `issue19550`, `issue15443`, `issue13916`, `issue12418`, `issue15441`, `issue11578`,
  `issue15977`, `issue11242`, `issue4722`, `issue7835`, `issue19695`.
- Chinese, Japanese and Korean text without its font: the Poppler used has no encoding data for it.
- Borders of links: we and Poppler draw them, the others leave them to the viewer. `bug766086`, `issue14802`, `file_url_link`,
  `issue7115`, `issue18030`, `issue18823`, `issue17056`.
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
