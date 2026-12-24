# blood-pdf

A PDF engine written in [Blood](https://github.com/anomalyco/blood): a font engine, a page
renderer, a standalone viewer, and a Rust crate so GPUI apps (such as Matty) can show PDFs.

Status: early. Pages render their text, images, vector content and transparency, and have a text layer for
selection and search. Encrypted files open with their password. Rarer image formats and damaged files are next. See [`docs/plan.md`](docs/plan.md).

| Folder | Package | What it is |
| --- | --- | --- |
| `font/` | `font` | Pure-Blood font engine: TrueType, CFF and Type1 outlines |
| `render/` | `pdfrender` | Pages to pixels and a text layer, with a C ABI (`pdfr_*`) |
| `viewer/` | `viewer` | The standalone viewer: a `pkg/ui` window that scrolls and zooms |
| `cli/` | `cli` | Draws one page to a PPM file or prints its text; needs no display |
| `hostfonts/` | `hostfonts` | Finds system fonts for text whose font a PDF does not carry |
| `rust/` | `blood-pdf` crate | Safe Rust API that links `pdfrender` as a static library |

## Build

Needs Blood 0.0.22 (`blood --version`), Clang 16+, and Rust for `rust/`.

```sh
blood pkg lock && blood check && blood test
blood build cli.main -o blood-pdf           # blood-pdf FILE PAGE SCALE OUT.ppm | FILE PAGE text|links|outline
python3 tools/make_test_pdfs.py /tmp/pdfs   # test PDFs are generated, never committed
python3 tools/check_fonts.py /usr/share/fonts   # every glyph against FreeType
cd rust && cargo run --release --example render -- /tmp/pdfs/vector.pdf
```

### Viewer

```sh
blood build viewer.main -o blood-pdf-viewer
./blood-pdf-viewer /tmp/pdfs/vector.pdf
```

On Linux, Blood 0.0.22 can't build `pkg/ui` as a dependency of another project, so use
`tools/linux-viewer.sh BLOOD_CHECKOUT blood-pdf-viewer`. It needs Clang 19 (`BLOOD_CC=clang-19`),
wgpu-native v29 in `/usr/local`, a Vulkan driver, and the packages
[`pkg/ui` lists](https://github.com/anomalyco/blood/blob/v0.0.22/pkg/ui/README.md).

| Keys | |
| --- | --- |
| Wheel, arrows up and down, Page Up and Down, Space | Scroll |
| Ctrl or Cmd with the wheel, `+` or `-` | Zoom |
| Ctrl or Cmd with `0` / `9` | Actual size / fit width |
| Left, Right, Home, End | Previous, next, first, last page |

The password of an encrypted file comes from the environment variable `BLOOD_PDF_PASSWORD`.

### Corpus score

`python3 tools/corpus.py fetch`, then `score` for pixels or `text` for words: page 1 of every pdf.js
and PDFBox test file against Poppler. The latest numbers are in [`docs/evaluation.md`](docs/evaluation.md).

Another Blood project can use one package from this repository:
`Dep { name: "font", source: .Git { url: "https://github.com/karyalabs/blood-pdf.git", tag: "v0.1.0", path: "font" } }`.
