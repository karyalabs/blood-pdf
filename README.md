# blood-pdf

A PDF engine written in [Blood](https://github.com/anomalyco/blood): a font engine, a page
renderer, a standalone viewer, and a Rust crate so GPUI apps (such as Matty) can show PDFs.

Status: early. Pages render their vector content (paths, fills, strokes, colors). Text,
images and transparency are next. See [`docs/plan.md`](docs/plan.md).

| Folder | Package | What it is |
| --- | --- | --- |
| `font/` | `font` | Pure-Blood font engine: TrueType, CFF and Type1 outlines |
| `render/` | `pdfrender` | Pages to pixels and a text layer, with a C ABI (`pdfr_*`) |
| `viewer/` | `viewer` | The standalone viewer (a command-line renderer today; a `pkg/ui` app next) |
| `rust/` | `blood-pdf` crate | Safe Rust API that links `pdfrender` as a static library |

## Build

Needs Blood 0.0.22 (`blood --version`), Clang 16+, and Rust for `rust/`.

```sh
blood pkg lock && blood check && blood test
blood build viewer.main -o blood-pdf        # blood-pdf FILE PAGE SCALE OUT.ppm
python3 tools/make_test_pdfs.py /tmp/pdfs   # test PDFs are generated, never committed
python3 tools/check_fonts.py /usr/share/fonts   # every glyph against FreeType
cd rust && cargo run --release --example render -- /tmp/pdfs/vector.pdf
```

Another Blood project can use one package from this repository:
`Dep { name: "font", source: .Git { url: "https://github.com/karyalabs/blood-pdf.git", tag: "v0.1.0", path: "font" } }`.
