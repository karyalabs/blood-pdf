# Plan

Backend in Blood, two front ends: a standalone Blood viewer on `pkg/ui`, and the Rust crate
for GPUI apps. Each phase ends with a corpus score: the pdf.js and PDFBox test PDFs, rendered
by Poppler as reference, pixel difference and text match per file.

1. **Skeleton** (done). Workspace, `font` stub, `pdfrender`, Rust crate, document handles
   (open once, render many), tiles, ASCII85/LZW/RunLength filters, clipping paths, the corpus
   script, and a `pkg/ui` window that scrolls and zooms. Left for later phases: Separation and
   ICC colors (phase 3), and repair of broken xref tables (phase 5).
2. **Text** (done). Fonts, glyphs, and a text layer with a box for every character. Also form
   XObjects, dashed lines, Type 3 fonts drawn with paths, and the appearances of annotations and
   form fields. See "Text" below for what is left out. Still to look at by eye: an arXiv paper of
   each kind and the IRS W-4, which the machine this was built on could not download.
3. **Images.** Image XObjects, inline images, JPEG via `pkg/image`, masks and soft masks,
   Separation, Indexed, CMYK and Lab. Start with one-bit masks: the Type 3 fonts of older TeX
   papers draw every glyph with one, so those papers have a text layer but blank pages today.
4. **Transparency and shading.** Groups, the 16 blend modes, shading types 1 to 7,
   encryption (RC4, AES).
5. **Long tail.** JPX, JBIG2, CCITT, CJK CMaps, right-to-left text order, hidden layers,
   form fields without an appearance.
   Gate: corpus pass rate at or above hayro's on the same files.
6. **Speed.** A sparse-strip or SIMD rasterizer, multi-threaded tiles. Gate: dense vector
   page at 2x at or under hayro's 26 ms.

## Text

`render/pdffont.blood` finds the glyph, width and text of each character code. Glyphs are paths,
built once for each font and filled by the same rasterizer as everything else.

A PDF may name a font without carrying it. `pdfrender` has no file access, so it stops and asks the
host for a stand-in by slot: sans, serif and fixed-width in four styles, Symbol, Dingbats. The host
supplies a system font and draws again. The Rust crate does this by itself, and `hostfonts` does it
for the viewer and the command line tool.

The text layer keeps the order the page draws its text in. It adds spaces and line ends where the
page leaves room, and drops text drawn twice in one place. `rust/src/text.rs` has search, highlight
boxes and hit testing on top.

Left out for now: the predefined CJK CMaps (except `Identity` and the UTF-16 ones), per-glyph vertical
metrics (`W2`), and reordering of right-to-left text that is stored in visual order. The viewer does
not select or search yet.

## Font engine

`font.Font.parse` takes the bytes of a TrueType, OpenType, CFF or Type1 font. A `Font` finds
glyphs by Unicode, name, built-in code or CID, and draws outlines in font units. The module also
has the PDF base encodings and glyph names to Unicode, which the text layer needs when a PDF has
no ToUnicode map.

`tools/check_fonts.py` compares it with FreeType, glyph by glyph. On 2026-12-24, over 1,154
fonts (the ones embedded in the pdf.js and PDFBox test PDFs, and a Linux machine's system
fonts), 2,615,064 of 2,615,065 glyph outlines matched. The other one differs because FreeType
rounds it to whole units. Its `--damage` mode feeds the engine broken fonts; none has trapped it.

Left out on purpose until a file needs it: hinting, `cmap` format 2, CFF2 and variable font
instances, bitmap and color glyphs, vertical metrics.

Upstream: Blood takes no outside pull requests. When `font` works, open an issue on
anomalyco/blood offering it, with tests and numbers.
