# Plan

Backend in Blood, two front ends: a standalone Blood viewer on `pkg/ui`, and the Rust crate
for GPUI apps. Each phase ends with a corpus score: the pdf.js and PDFBox test PDFs, rendered
by Poppler as reference, pixel difference and text match per file.

1. **Skeleton** (done). Workspace, `font` stub, `pdfrender`, Rust crate, document handles
   (open once, render many), tiles, ASCII85/LZW/RunLength filters, clipping paths, the corpus
   script, and a `pkg/ui` window that scrolls and zooms. Left for later phases: dashed lines
   and Form XObjects (small, and worth doing with phase 2 since many files put their text in
   forms), Separation and ICC colors (phase 3), and repair of broken xref tables (phase 5).
2. **Text.** `font`: sfnt tables, `cmap`, `hmtx`, TrueType `glyf` outlines, CFF and Type1
   charstrings (done; see "Font engine" below). Next in `render`: glyphs as paths through the same rasterizer with a glyph cache. ToUnicode
   maps and a text layer (glyph boxes plus Unicode) for selection, search and copy. The 14
   standard fonts come from system fonts. Gate: glyphs match FreeType on a font set; arXiv
   papers and the IRS W-4 read correctly.
3. **Images.** Image XObjects, inline images, JPEG via `pkg/image`, masks and soft masks,
   Indexed, CMYK and Lab.
4. **Transparency and shading.** Groups, the 16 blend modes, shading types 1 to 7,
   encryption (RC4, AES).
5. **Long tail.** JPX, JBIG2, CCITT, CJK CMaps, Type3 fonts, annotations and forms.
   Gate: corpus pass rate at or above hayro's on the same files.
6. **Speed.** A sparse-strip or SIMD rasterizer, multi-threaded tiles. Gate: dense vector
   page at 2x at or under hayro's 26 ms.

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
