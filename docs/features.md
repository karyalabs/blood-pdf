# Features next to the richest PDF viewers

What the most complete PDF programs can do, and what we do today. Checked on 2026-12-25. Cloud accounts, AI services and converting to
or from Office formats are left out. Update the last columns in the pull request that changes them.

Programs: **A** Adobe Acrobat Reader, **X** PDF-XChange Editor, **F** Foxit PDF Reader, **O** Okular, **J** pdf.js (Firefox). Engines, where
the row is something an engine offers: **P** PDFium, **M** MuPDF. A letter in brackets is from general knowledge and was not found in
the pages listed under "Sources". A missing letter means "not found", not "certainly absent". X lists features of all its editions; some need a license.

Ours: **yes**, **part**, **no**. "Engine" is `render/` with its C and Rust calls, "Viewer" the Blood window, "GPUI" the view in `rust/gpui`.
Order: 1 is built first. The numbers in the last column are the build order further down.

## Reading

| Feature | Who has it | Engine | Viewer | GPUI | Order |
| --- | --- | --- | --- | --- | --- |
| Continuous scrolling, zoom, fit width, fit page | A X F O J | yes | yes | yes | |
| Select and copy text | A X F O J P M | yes | yes | yes | |
| Outline (bookmarks) | A X F O J P M | yes | yes | yes | |
| Links, and going back | A X F O J P M | yes | yes | yes | |
| Password prompt | A X F O J P M | yes | yes | yes | |
| Page labels, go to page | A X F (O) J | yes | yes | yes | |
| Page thumbnails | A X F (O) J | yes | yes | yes | 1 |
| Two pages, with or without a cover page | (A) X F (O) (J) | n/a | yes | yes | 1 |
| One page at a time | (A) X F (O) (J) | n/a | yes | yes | 1 |
| Turn the view | (A) F (O) J | yes | yes | yes | 1 |
| Dark pages, own paper and text colors | A F (O) | yes | yes | yes | 1 |
| Layer switch | (A) X F (O) (J) P M | yes | yes | yes | 1 |
| Full screen presentation | (A) X F O J | n/a | yes | yes | 1 |
| Open the way the file asks (layout, page, panel) | (A X F O J) | yes | yes | yes | 1 |
| Print | A X F (O) J | yes | yes, not on Windows | yes, not on Windows | 1 |
| Document properties | A X F (O J) | yes | yes, not its fonts | yes, fonts for the page shown | 2 |
| Find with match case, whole word, accents | (A X F J) | yes | case and words | yes | 2 |
| List of all hits | (A) X F | yes | no | yes | 2 |
| Zoom to a box (marquee), magnifier | X F (A O) | n/a | no | yes | 2 |
| Hand tool | (A X) F (O) J | n/a | no | yes | 2 |
| Copy part of a page as an image | X F (A O) | yes | no | yes | 2 |
| Remember the last page of a file | (A X F O J) | n/a | yes | the host keeps it | 2 |
| Page transitions, timed advance | X F (O) | times | no | timed only, also by the file | 3 |
| Automatic scrolling | X F (A O) | n/a | no | yes | 3 |
| Several files in tabs | X F (A O) | n/a | no | yes | 3 |
| Split window | X F (A O) | n/a | no | no | 3 |
| Reflow into one column | A (F M) | yes | yes | yes | 3 |
| Rulers, guides, grid, line weights | X F | n/a | no | no | 3 |
| Measure distance, perimeter, area | X (A F) | its scale | no | yes | 3 |
| Named destinations panel, article threads | X F | part | no | no | 3 |
| Portfolios | A X F | no | no | no | 3 |
| Sound and video | A X F (O) | no | no | no | 4 |
| 3D models | F X (A) | no | no | no | 4 |

## Comments and markup

| Feature | Who has it | Ours | Order |
| --- | --- | --- | --- |
| Show every kind of annotation, also without its own drawing | A X F O J P M | yes | |
| Highlight, underline, strike out | (A) X (F) O J P M | yes | 1 |
| Notes, text on the page, ink | (A) X (F) O J P M | yes | 1 |
| Shapes, lines, arrows, stamps, callouts | (A) X (F O) P M | yes; callouts show only | 1 |
| Move, restyle, delete, undo | (A) X (F) O J | yes | 1 |
| List of comments, replies | (A) X (F) J | yes | 2 |
| Bring in and write out comments (FDF, XFDF) | X F (A) | XFDF: GPUI view and Rust; no FDF | 3 |
| Compare two documents: words, looks, drawings, pages | X | yes: Rust, GPUI view | 4 |

## Forms

| Feature | Who has it | Ours | Order |
| --- | --- | --- | --- |
| Fill in and save | A X F O J P M | yes | |
| Sums, formats and checks by the file's scripts | (A) X (F O J) P (M) | yes: engine, Rust, C, GPUI view | 1 |
| Push buttons: reset, print, submit, show and hide | (A) X (F J) P | yes: engine, Rust, C, GPUI view; the host sends what is submitted | 1 |
| Rich text in fields | (A X F) | no | 3 |
| Date picker, bar codes | X (A F) | no | 3 |
| XFA forms | (A F J P) | no, the plain copy shows | 4 |
| Make and change form fields | X (P) M | no | 4 |

## Signatures and protection

| Feature | Who has it | Ours | Order |
| --- | --- | --- | --- |
| Check signatures, and what changed after signing | (A) X (F) O P M | yes | 1 |
| Sign with a certificate | (A) X (F) O M | part: Rust, command line | 2 |
| Draw, type or choose a picture of a signature | (A) X (F) J | yes: GPUI view and Rust; not in the Blood viewer. A drawing, and it says so | 2 |
| Show what the file permits | (A X F O) P | yes, in the properties | 2 |
| Set or remove a password | X (M) | yes, by calls and the command line | 3 |
| Take out content for good (redaction) | X M | yes: GPUI view, calls and the command line; not in the Blood viewer | 3 |

## Pages and files

| Feature | Who has it | Ours | Order |
| --- | --- | --- | --- |
| Reorder, turn, delete, insert pages | X J P M | yes, in both | 1 |
| Merge files, take pages out into a new one | X J P M | yes, in both and by the command line | 1 |
| Attached files: list, save, add | A X F O P M | yes, in both | 1 |
| Save without changing the original's bytes | X (A) M | yes | |
| Page as a picture, text as a file | X (F O) P M | yes, by calls | |
| Change words on the page | X P M | in their own font: GPUI view and calls; not in the Blood viewer | 4 |
| Move, resize, replace and delete pictures on the page | X P M | yes, except pictures inside shared drawings: GPUI view and calls; not in the Blood viewer | 4 |
| Text that flows on to the next line | X P M | within a paragraph, and the text below moves down: GPUI view and calls; not in the Blood viewer | 4 |
| Headers, watermarks, page numbers | X | yes, also padded numbers for courts; adding only, taking out by undo: GPUI view and Rust; not in the Blood viewer | 4 |
| Read scans as text (OCR): search, select, copy, read aloud, redact | X M | GPUI view and Rust, with the system's own reader (see `plan.md`); not in the Blood viewer | 4 |
| Save scans with the text found in them | X M | yes: GPUI view and Rust; not in the Blood viewer | 4 |

## Access

| Feature | Who has it | Ours | Order |
| --- | --- | --- | --- |
| Tagged text and reading order | A X F P M | yes | 1 |
| Screen readers | A F (J) | GPUI view; text and its kinds in the Blood viewer on a Mac; neither tried with a real one | 1 |
| Links and fields by keyboard | A (X F O J) | yes | 2 |
| Read aloud | A F (X O) | GPUI view, with the system's voices; heard on Linux only | 3 |

## Drawing

An engine is measured by its pages first. Scores are in `evaluation.md`. All kinds of image, color, transparency and shading that
the format has are drawn, damaged and encrypted files open, and hidden layers stay hidden. Not yet: files locked to certificates,
packet headers apart in JPEG 2000, `/TK`.

## Build order

1. What people use every day: annotations, thumbnails and layouts, turning, dark pages, layers, presentation, printing, page editing, form
   scripts, checking signatures, tagged text.
2. What they miss next: search options and a list of hits, a magnifier, properties, signing, a list of comments.
3. Special uses: reflow, measuring, transitions, exchange of comments, passwords, redaction, read aloud.
4. Large, optional parts that few files or readers need: OCR, content editing, comparison, 3D, media, XFA. Each has to stay out of
   the engine's size for hosts that do not want it.

## Sources

- PDF-XChange Editor: <https://help.pdf-xchange.com/pdfxe11/features-overview.html>
- Foxit PDF Reader for Mac 2026.2: <https://help.foxit.com/manuals/pdf-reader/foxit-reader-for-mac/en-us/2026.2/View_PDF_Files.html>
  (the chapter on viewing only)
- Acrobat Reader: <https://helpx.adobe.com/reader/desktop/accessibility-features.html>
- Okular: contents of <https://docs.kde.org/trunk_kf6/en/okular/okular/index.html>
- pdf.js in Firefox: <https://support.mozilla.org/en-US/kb/view-pdf-files-firefox-or-choose-another-viewer>
- PDFium: its headers, <https://pdfium.googlesource.com/pdfium/+/HEAD/public/>
- MuPDF: <https://pymupdf.readthedocs.io/en/latest/about.html>
