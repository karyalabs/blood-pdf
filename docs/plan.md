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
   charstrings. Glyphs as paths through the same rasterizer with a glyph cache. ToUnicode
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

Upstream: Blood takes no outside pull requests. When `font` works, open an issue on
anomalyco/blood offering it, with tests and numbers.
