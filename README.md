# Karya PDF

A PDF library and viewer that runs on more than one engine: one in Rust, and one written in
[Blood](https://github.com/anomalyco/blood) with its own font engine, image decoders and rasterizer. Both answer the same calls, and an app takes
either or [chooses between them](docs/engines.md) while it runs. It draws pages, reads their text, fills in forms, and runs on desktops, phones and the web. There is a ready-made view for
[GPUI](https://crates.io/crates/gpui) apps, and there are bindings for Rust, Python, JavaScript, Go, Swift and Kotlin.

![The GPUI viewer with a document open: its outline on the left, a search for "shape" with the hits marked on the page](docs/viewer.png)

> **Status: early.** It opens and draws nearly all of the 1,274 files it is tested on, but no version has been released and calls
> still change. You build it from source.
>
> It was called Blood PDF until version 0.0.7.

## What it does

- **Draws pages:** TrueType, CFF and Type 1 fonts, every image format in the standard (JPEG, JPEG 2000, JBIG2, fax), transparency,
  shadings, patterns, layers, and print colors. A page can be drawn whole, in tiles, or on several threads.
- **Reads them:** text with a box for every character, tagged structure, links, outline, page labels, and export as text.
- **Works with forms:** shows fields, fills them in, and saves a copy without touching the original's bytes.
- **Marks them up:** adds, changes and undoes highlights, notes, ink, shapes and stamps, with a list of comments and answers.
- **Exchanges comments** as XFDF files, from Rust and the GPUI view.
- **Changes words** on the page in their own font, and has the rest of the paragraph flow on to the next line, from Rust, C and the GPUI view.
- **Reads scans** with the reader the system has, so that their text can be searched, copied, redacted and saved in the file (Rust and GPUI).
- **Puts headers, watermarks and page numbers** on pages, in any script that the system has a font for (Rust and GPUI).
- **Edits files** from the command line: reorders, turns, merges and takes out pages.
- **Copes with bad files:** encrypted files open with their password, and damaged ones are mended where that is possible.
- **Checks and adds signatures** from Rust and the command line.

What is missing is listed just as openly: [`docs/features.md`](docs/features.md) compares with Acrobat Reader, PDF-XChange, Foxit,
Okular, pdf.js, PDFium and MuPDF, row by row.

## Try it

This builds the command line tool, which runs on the Blood engine. You need [Blood 0.0.22](https://github.com/anomalyco/blood#readme) and Clang 16 or newer; the Rust parts also need Rust 1.100 or newer.

```sh
git clone https://github.com/karyalabs/karya-pdf && cd karya-pdf
blood pkg fetch
blood build cli.main --strip-blame -o karya-pdf

./karya-pdf FILE.pdf 1 2 page.ppm     # draw page 1 at twice its size
./karya-pdf FILE.pdf 1 text           # print its text; also: markdown, html, links, fields, outline, info
./karya-pdf edit out.pdf a.pdf 3,1-2 b.pdf   # pages of files into a new one; `edit` alone lists what else it does
```

No PDF at hand? `python3 tools/make_test_pdfs.py /tmp/pdfs` makes a few (it needs `pip install reportlab`).

To see the window in the picture:

```sh
cd rust/gpui
cargo run --release --example viewer -- FILE.pdf
cargo run --release --example viewer -- OLD.pdf NEW.pdf   # what is different
```

On Linux that needs the development packages of xkbcommon and a Vulkan driver (on Debian and Ubuntu:
`libxkbcommon-dev libxkbcommon-x11-dev mesa-vulkan-drivers`).

## Use it in your own program

### Rust

```toml
[dependencies]
karya-pdf = { git = "https://github.com/karyalabs/karya-pdf" }
```

```rust
let doc = karya_pdf::Document::open(std::fs::read("file.pdf")?)?;
for page in 0..doc.page_count() {
    let picture = doc.render(page, 2.0)?;           // RGBA pixels
    println!("{} x {}", picture.width, picture.height);
}
```

That takes the Blood engine, which is compiled along with your program and linked into it, so `blood` has to be installed. On Windows it is a DLL instead.
The [Rust engine](docs/engines.md) needs nothing but Cargo.
Or take the crates with [the engine ready-built](docs/platforms.md#rust-crates-without-the-compiler), which needs no Blood at all.

### GPUI

```rust
karya_pdf_gpui::init(cx);
let view = cx.new(|cx| karya_pdf_gpui::PdfView::new(bytes, window, cx));
```

That is a complete viewer: scrolling, zoom, selection, search, links, passwords, forms, annotating, changing words and pictures on the page, and printing. The host adds a toolbar if it wants
one, and can replace the colors and every text. [`rust/gpui/examples/viewer.rs`](rust/gpui/examples/viewer.rs) is the window in the picture.
The example compiles GPUI's shaders when it starts (`runtime_shaders`), so on a Mac it builds without Xcode's Metal toolchain; your own
app needs that feature of `gpui_platform` or the toolchain.

### Other languages

Python, Node and browsers, Go, Swift, Kotlin and Java, and anything that can call C: see [`bindings/`](bindings/README.md). `bindings/build.sh linux-x64`
builds the library for one platform.

### Blood

One package can be used alone, such as the font engine. Pin a commit:

```
Dep { name: "font", source: .Git { url: "https://github.com/karyalabs/karya-pdf.git", rev: "COMMIT", path: "font" } }
```

### Leaving parts out

An app that will never meet some kinds of file can be smaller. Everything is in by default; the Rust crate (and `karya-pdf-gpui`) has a Cargo
feature for each part, so list the ones to keep, and an [engine](docs/engines.md):

```toml
karya-pdf = { git = "https://github.com/karyalabs/karya-pdf", default-features = false, features = ["blood-engine", "jbig2", "jpeg2000"] }
```

| Feature | Saves about | Without it |
| --- | --- | --- |
| `jpeg2000` | 100 KB | JPEG 2000 images are left out |
| `brotli` | 75 KB | Brotli streams (new in 2025) are not read |
| `jbig2` | 70 KB | JBIG2 scans are left out |
| `east-asian` | 40 KB | Text in Shift-JIS, EUC, GBK, Big5 and UHC draws and copies only if its font and text map are in the file |
| `scripts` | 320 KB | Forms keep the standard formats, checks and totals; other JavaScript in them does not run |

The feature `scans`, about 170 KB on Linux, has the system read the text in scanned pages: Vision on a Mac, Windows' own reader, or Tesseract where it is installed.
`karya-pdf-gpui` has it by default.

Checking signatures and signing is the other way round: the feature `signatures` puts it in, at about 170 KB for an app that checks and
480 KB for one that also signs. `karya-pdf-gpui` then has `PdfSignatures`, a line for above the pages. From C, build `pdfrender.cabi` in place of
`pdfrender` for a library that has both.

The feature `shaping`, about 700 KB, lets people type names for drawn signatures in scripts such as Devanagari and Arabic. It is off
unless you ask for it, except in `karya-pdf-gpui` on Linux, where GPUI has that code already and it adds 2 KB. Pages with such text need nothing of it.

Without the crate, set the same parts to `false` in `render/parts.blood`. Functions of the crate that an app does not call, such as filling in forms,
are left out by the linker. `python3 tools/size.py` shows the size, and `--features jbig2,brotli` that of a choice of parts.

On x86-64 Linux and Apple Silicon a release build of the crate builds the engine twice, takes code that hardly ever runs from the smaller one,
and lets the linker leave out what the app does not call. On Linux, an app that only opens and draws gets 2.2 MB, and one that keeps every function 3.5 MB. On a Mac both were
about a tenth smaller when last measured there.
Set `KARYA_PDF_MIX=0` to build once, without either.

Checking signatures and signing is the other way round: the feature `signatures` puts it in. From C, build `pdfrender.cabi` in place of
`pdfrender` for a library that has both.

## Platforms

| | |
| --- | --- |
| Run and compared page by page | Linux (x86-64, ARM), macOS (Apple silicon, Intel under Rosetta), Windows x86-64 under Wine, WebAssembly, the iOS simulator, an Android emulator |
| Compiled only | iPhone and iPad hardware, tvOS, watchOS, visionOS, Windows on ARM |

[`docs/platforms.md`](docs/platforms.md) has the details, and says what each run did and did not cover. The default build for x86-64 needs a processor with AVX2; build with
`BLOOD_CPU=generic` for programs that strangers install.

## How good is it?

These numbers are for the Blood engine. [`native/README.md`](native/README.md) has those for the Rust engine, against this one.

**Accuracy.** Page 1 of each file is compared with PDFium, MuPDF, Poppler and pdf.js, and counts as close when at most 1% of the picture
differs from the engine nearest to ours.

| Files | Compared | Close |
| --- | --- | --- |
| From 23 projects it was not tuned on, first run | 1,905 | 1,887 (99%) |
| The test files of pdf.js and PDFBox, which it is developed with | 1,250 | 1,198 (96%) |

[`docs/accuracy.md`](docs/accuracy.md) says how that is counted, which is kinder than a comparison with a single engine, and lists the pages
that are still wrong.

**Damaged files.** 127,505 damaged copies of the test files were drawn without a crash or a hang, with limits of 8 seconds and 3 GB each.

**Size.** A program that opens and draws PDFs grows by 2.3 MB on a Mac with Apple silicon. That is less than with the other engines we measured
as they ship: hayro adds 5.1 MB and PDFium 6.2 MB. Ours carries no fonts and takes them from the system. Without the fonts it carries, pdfboss is
smaller, at 2.0 MB.

**Speed.** `python3 bench/run.py` compares it with other engines on public files chosen by a fixed rule and not by hand. On an M4 Max, over the
250 files it was never tuned on, the others take this many times as long as ours, on average, to open a file and draw its first page in a new
process:

| hayro | pdfboss | MuPDF | Apple CoreGraphics | PDFium | Poppler (Cairo) | Poppler (Splash) | pdf.js |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1.5× | 2.2× | 4.0× | 4.4× | 4.8× | 4.8× | 7.2× | 12.6× |

The Mac was in ordinary use and not idle; a second run came within 3%. Opening alone is a tie with hayro. In 65 of 367 files another engine is
faster, and a few pages take ours up to three times as long as the best. The [results](bench/RESULTS.md) list every file, and
[`bench/README.md`](bench/README.md) says how it is measured and what is wrong with it.

## Limits to know about

- PDFs that ask for a font without carrying it use a system font. In a browser or on a phone, your program has to supply one.
- Files locked to a certificate do not open, and XFA forms show only their plain copy.
- The engine puts no cap on memory. A hostile file can ask for a lot; see [`SECURITY.md`](SECURITY.md).

## What is where

| Folder | What it is |
| --- | --- |
| `pdf/` | Reads the file: objects, cross-reference tables, encryption |
| `font/` | Font engine: TrueType, CFF and Type 1 outlines, East Asian encodings |
| `render/` | Pages to pixels and text, and the C interface (`pdfr_*`) |
| `script/` | What forms work out: number and date formats, checks, totals, and a small JavaScript interpreter that a program can leave out |
| `sign/`, `hosttrust/` | Signatures, and the certificates a system trusts |
| `hostfonts/` | Finds system fonts |
| `cli/` | The command line tool; needs no display |
| `viewer/` | A viewer written in Blood alone: [`docs/viewer.md`](docs/viewer.md) |
| `native/` | The engine in Rust |
| `rust/`, `rust/gpui/` | The Rust crate and the GPUI view |
| `bindings/` | The other languages |
| `bench/` | The comparison with other engines, and [how it measures](bench/README.md) |
| `docs/` | The [plan and design](docs/plan.md), [accuracy](docs/accuracy.md), [timings and scores](docs/evaluation.md), [features](docs/features.md) |

## Contributing

Bug reports with a file that draws wrong are the most useful thing you can send. [`CONTRIBUTING.md`](CONTRIBUTING.md) says how, and how to run the tests.

## License

[MIT](LICENSE). The parser and parts of the rasterizer started from Blood's own packages, and the glyph names come from Adobe; see [`NOTICE.md`](NOTICE.md).
