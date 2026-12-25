# blood-pdf

A PDF engine written in [Blood](https://github.com/anomalyco/blood): a font engine, a page
renderer, a standalone viewer, and a Rust crate so GPUI apps (such as Matty) can show PDFs.

Status: early. Pages render their text, images, vector content and transparency, and have a text layer for
selection and search. Encrypted files open with their password. Scans open in every format PDF allows: CCITT fax, JBIG2 and JPEG 2000. See [`docs/plan.md`](docs/plan.md).

| Folder | Package | What it is |
| --- | --- | --- |
| `font/` | `font` | Pure-Blood font engine: TrueType, CFF and Type1 outlines |
| `render/` | `pdfrender` | Pages to pixels and a text layer, with a C ABI (`pdfr_*`) |
| `script/` | `script` | What forms work out: number and date formats, checks, totals, and a small JavaScript interpreter that a program can leave out |
| `viewer/` | `viewer` | The standalone viewer: a `pkg/ui` window with search, text selection, links, form filling, an outline and a password prompt |
| `cli/` | `cli` | Draws one page to a PPM file or prints its text; needs no display |
| `hostfonts/` | `hostfonts` | Finds system fonts for text whose font a PDF does not carry |
| `rust/` | `blood-pdf` crate | Safe Rust API that links `pdfrender` as a static library |
| `bindings/` | Python, Node and browsers, Go, Swift, Kotlin | Thin layers over the C ABI, with an example each |
| `rust/gpui/` | `blood-pdf-gpui` crate | `PdfView`, a view that shows PDFs in GPUI apps, and an example window |

It runs on Linux, macOS, Windows, iOS, Android and WebAssembly: [`docs/platforms.md`](docs/platforms.md) says which were run and which only compiled.

## Build

Needs Blood 0.0.22 (`blood --version`), Clang 16+, and Rust for `rust/`.

```sh
blood pkg lock && blood check && blood test
blood build cli.main --strip-blame -o blood-pdf           # blood-pdf FILE PAGE SCALE OUT.ppm | FILE PAGE text|links|fields|outline|info | FILE 0 fill OUT.pdf NAME=VALUE ... | FILE 0 signatures | FILE PAGE sign OUT.pdf KEY.p12 ...
./blood-pdf edit out.pdf a.pdf 3,1-2 b.pdf   # pages of files into a new one; `edit` alone lists what else it does
python3 tools/make_test_pdfs.py /tmp/pdfs   # test PDFs are generated, never committed
python3 tools/check_fonts.py /usr/share/fonts   # every glyph against FreeType
cd rust && cargo run --release --example render -- /tmp/pdfs/vector.pdf
```

### Leaving parts out

An app that will never meet some kinds of file can be smaller. Everything is in by default; the Rust crate (and `blood-pdf-gpui`) has a Cargo
feature for each part, so list the ones to keep:

```toml
blood-pdf = { path = "...", default-features = false, features = ["jbig2", "jpeg2000"] }
```

| Feature | Saves about | Without it |
| --- | --- | --- |
| `jpeg2000` | 100 KB | JPEG 2000 images are left out |
| `brotli` | 75 KB | Brotli streams (new in 2025) are not read |
| `jbig2` | 70 KB | JBIG2 scans are left out |
| `east-asian` | 40 KB | Text in Shift-JIS, EUC, GBK, Big5 and UHC draws and copies only if its font and text map are in the file |

Checking signatures and signing is the other way round: the feature `signatures` puts it in. From C, build `pdfrender.cabi` in place of
`pdfrender` for a library that has both.

Without the crate, set the same parts to `false` in `render/parts.blood`. Functions of the crate that an app does not call, such as filling in forms,
are left out by the linker. `python3 tools/size.py` shows the size, and `--features jbig2,brotli` that of a choice of parts.

### In a GPUI app

```sh
cd rust/gpui && cargo run --release --example viewer -- /tmp/pdfs/text100.pdf
```

`PdfView` takes the bytes of a file and does the rest; `rust/gpui/src/lib.rs` shows how to put it in a window. It needs Rust 1.100
and GPUI 0.3, and on Linux the xkbcommon development packages. The example compiles GPUI's shaders when it starts (`runtime_shaders`), so on a
Mac it builds without Xcode's Metal toolchain; an app of your own needs that feature of `gpui_platform` or the toolchain.

### Viewer

```sh
blood build viewer.main --strip-blame -o blood-pdf-viewer
./blood-pdf-viewer /tmp/pdfs/vector.pdf
```

On Linux, Blood 0.0.22 can't build `pkg/ui` as a dependency of another project, so use
`tools/linux-viewer.sh BLOOD_CHECKOUT blood-pdf-viewer`. It needs Clang 19 (`BLOOD_CC=clang-19`),
wgpu-native v29 in `/usr/local`, a Vulkan driver, and the packages
[`pkg/ui` lists](https://github.com/anomalyco/blood/blob/v0.0.22/pkg/ui/README.md).

| Keys (Cmd on a Mac, Ctrl elsewhere) | |
| --- | --- |
| Wheel, arrows up and down, Page Up and Down, Space | Scroll |
| Ctrl with the wheel, `+` or `-` | Zoom |
| Ctrl with `0` / `9` / `8` | Actual size / fit width / fit page |
| Left, Right, Home, End | Previous, next, first, last page |
| Drag, double click, triple click, Shift with a click | Select letters, words, lines, or up to here |
| Ctrl with `A` / `C` | Select all / copy |
| Ctrl with `F`, then Enter or Shift Enter | Find, next match, previous match |
| Ctrl with `B` | Show or hide the document's outline |
| Click a link; Ctrl with `[` | Follow it; go back |
| Click a field, Tab, Shift Tab | Fill in a form: open a field, the next one, the one before |
| Enter, Space, arrows up and down in a field | End a line or finish the field; change a check box; pick from a list |
| Ctrl with `E` | Show or hide the annotation tools |
| Click an annotation; Delete | Pick it, then drag, resize, recolor or answer it; delete it |
| Ctrl with `Z` / Shift and `Z` | Undo, redo a change to an annotation |
| Ctrl with `S` | Save a copy with what was filled in and annotated |
| Escape | Leave a field as it was, leave the search, or drop the selection |

Web and mail links open in the system's own programs, and the window shows an address before you click it.
What you fill in is saved to a new file next to the original, such as `form (filled).pdf`; the original is never changed.
Closing the window with its own button saves that copy too, if there is something new in it. Closing with Ctrl and `W` warns first.
Click the page number to type another, or a label such as `iv` when the document has its own. An encrypted file asks for its password; `BLOOD_PDF_PASSWORD` in
the environment answers for you.

### Benchmark

`python3 bench/run.py` measures this engine beside PDFium, MuPDF, Poppler, hayro, pdfboss, pdf.js and, on a Mac, Apple's own, on files
that nobody picked. [`bench/README.md`](bench/README.md) says how, and what is wrong with it.

### Corpus score

`python3 tools/corpus.py fetch`, then `score` for pixels or `text` for words: page 1 of every pdf.js
and PDFBox test file against Poppler. The latest numbers are in [`docs/evaluation.md`](docs/evaluation.md),
and [`docs/accuracy.md`](docs/accuracy.md) compares with PDFium, MuPDF and pdf.js as well.

Another Blood project can use one package from this repository:
`Dep { name: "font", source: .Git { url: "https://github.com/karyalabs/blood-pdf.git", tag: "v0.1.0", path: "font" } }`.
