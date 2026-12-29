# Third-party notices

Blood PDF is under the [MIT license](LICENSE). These parts come from others and keep their own terms:

| Part | From | License |
| --- | --- | --- |
| `pdf/` | The reading half of `pkg/pdf` of [Blood](https://github.com/anomalyco/blood) 0.0.22, changed | MIT, in [`pdf/NOTICE.md`](pdf/NOTICE.md) |
| `render/raster.blood`, `render/stroke.blood` | How edges and strokes are built, from `pkg/svg` of Blood | MIT, in [`render/NOTICE.md`](render/NOTICE.md) |
| `render/brotli_data.blood` | The dictionary of [Brotli](https://github.com/google/brotli) | MIT, in [`render/NOTICE.md`](render/NOTICE.md) |
| `font/glyphlist_data.blood` | [Adobe Glyph List](https://github.com/adobe-type-tools/agl-aglfn) and the ZapfDingbats list | BSD 3-clause, in [`font/NOTICE.md`](font/NOTICE.md) |
| `native/`, the engine in Rust | [hayro](https://github.com/LaurenzV/hayro)'s crates, changed, with the fonts, character maps and color profiles in them; edges and strokes as above | Apache-2.0 or MIT, BSD 3-clause, CC0 1.0, and MIT, in [`native/NOTICE.md`](native/NOTICE.md) |

A program that contains the engine in Blood has to carry the first three notices, one with the engine in Rust that of `native/` alone and what `Cargo` says of its dependencies. Blood's standard library is compiled in as well, under Blood's MIT license.

The repository holds no PDF files and no fonts. Test files are generated, or fetched from the pdf.js and PDFBox projects into a folder that
Git ignores.
