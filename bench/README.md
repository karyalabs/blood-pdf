# Benchmark

```sh
python3 bench/run.py
```

One command: it downloads the other engines, builds a driver around each, downloads the test files, checks who draws what
right, times everything, and writes `bench/work/report.md` and `results.json` with every single sample. It needs git, make,
clang, Python 3.9 or newer, Rust, Blood 0.0.22 and Node. It takes one to two hours at the default size, by estimate; `--per-source 5 --rounds 3` is a
short run. The latest report is in [RESULTS.md](RESULTS.md).

Do you think the files were picked to suit us? `--seed anything-you-like` draws others from the same sources, `--per-source 0`
takes all of them, and `--files FOLDER` takes yours.

## What is compared

| Engine | Version | How it is built | How it is used |
| --- | --- | --- | --- |
| Karya PDF (Blood) | this commit | The library that the Rust crate's own release build makes, for speed and size alike | `Document::open`, `render` |
| PDFium | chromium/8230 | The [release builds](https://github.com/bblanchon/pdfium-binaries) most programs use, no JavaScript, no XFA | Page, annotations and form fields, as Chrome's viewer; the page stays loaded for a redraw |
| MuPDF | 1.28.7 | From source, `make build=release` | `fz_run_page` as `mutool draw`; a redraw goes through a display list as in its viewer |
| Poppler (Splash) | 26.12.0 | conda-forge's release build | One `SplashOutputDev` for the document, settings of `pdftoppm` |
| Poppler (Cairo) | 26.12.0 | conda-forge's release build | `poppler_page_render`, as Evince |
| hayro | 0.10.0 | Cargo release, fat LTO, one codegen unit | Default settings, one `RenderCache` for the document |
| pdfboss | 2.18.0 | the same | Everything it can draw switched on, one `RenderCache` |
| pdf.js | 6.5.438 | npm's minified build, in Playwright's Chromium | A canvas, read back so that the drawing has ended; the tab has drawn another file three times before |
| Apple PDFKit | the Mac's | part of macOS | `PDFPage drawWithBox:toContext:` into an sRGB bitmap |
| Apple CoreGraphics | the Mac's | part of macOS | `CGContextDrawPDFPage`, which leaves annotations out |

Not here: Lege (its repository could not be fetched when this was written), Ghostscript, PDFBox, and the
commercial engines (Foxit, Apryse, Adobe), whose licenses or builds we can't put into a script. No claim should name an engine that is not in the table.

## What is the same for everyone

- **Work.** A whole page at 2 pixels per point (`--scale`), 8 bits per channel, 4 bytes per pixel, opaque on white, gray
  anti-aliasing, annotations on (but for CoreGraphics), up to 24 million pixels. Each engine keeps its own anti-aliasing: hayro, MuPDF and PDFium
  compute coverage in 8 bits, Poppler's Splash takes 4x4 samples. Nobody's is turned down.
- **Clock.** `engines/driver.c` times all native engines with the same code. The file is in memory before the clock starts.
- **Start.** Every sample is a new process, so nothing is left from an earlier file, not even a decoded font. pdf.js gets a new tab.
- **Surroundings.** Every native engine starts with the same four environment variables. Blood's runtime reads the whole environment when it starts; on
  a machine with 21 KB of it that took us 0.25 ms more to open a file, and with these four it does not. So this setting helps us, a little, on such machines.
- **Bytes.** An engine that can borrow the file does. pdfboss and Apple's PDFKit may copy it, because their interfaces ask for bytes of their own.
- **Threads.** One, for everything but "all workers". There each worker takes the next page of the document; workers are processes for every
  engine, because PDFium allows nothing else, and threads for Apple's frameworks. The processor time is in `results.json`, so you can see who used more than one core.
- **Order.** Every round goes over all files, and the engines take turns in a random order for each file. The middle round counts. The report also
  shows each round alone.
- **Stopping.** A stopped run goes on where it was when the same command is given again, as long as the files, settings and programs are the same.
  With `--minutes`, no round after the third is started that would not end in time. That looks at the clock and never at a result. The report
  says when either happened.

## What is measured

| Name | From | To |
| --- | --- | --- |
| Open | The file's bytes are in memory | The number of pages and the size of page 1 are known |
| First draw | that | The pixels of page 1 are there. Fonts and images are read for the first time |
| Open and first draw together | also counts the library's own start (`FPDF_InitLibrary`, a MuPDF context, `karya_pdf::start`) | what a person waits for |
| The same in a running program | A process that has drawn another file three times opens this one | The pixels of page 1 are there. Without what an engine or the system does once per process, which on a Mac is much for some |
| Draw again | Page 1 is drawn once more in the same process | the middle of 5. **Caches make this number small; it says how zooming and scrolling back feel, not how fast an engine draws** |
| Whole document | The process has the bytes | Every page, up to the 50th, is drawn once |

## Did it draw the page?

A fast engine that leaves things out is not fast. Before the timing, each engine draws up to four pages of every file: the first, the last and two between.
No engine is the reference, also not Poppler, which we tuned against. A page is right when its picture agrees
with those of two engines from other families (Poppler's two backends are one family, and so are Apple's two). Two pictures agree when, in
blocks of 8 by 8 pixels, at most 5% of the blocks with ink differ by more than 32 of 255 levels in their mean color. The driver hashes every
picture, so the report can say that the timed picture is the checked one.

How sharp is that? On 62 first pages, a blank page never passes, a page moved by 4 points passes on 6%, and a page with a tenth of its rows wiped
passes on 27%. So it catches an engine that skips much, not one that skips a line. PDFium, MuPDF and Poppler agree with each other on about nine pages of ten.

A ratio counts a file only if both engines drew it right. The report shows what happens at half and at twice the 5%, and without the check.
It lists every file with every engine's time, and the pages we get wrong.

## The files

12 test suites of projects that read PDFs, at fixed commits. From each, `run.py` takes the 25 files whose path has the lowest SHA-256 with the seed, so
nobody chose them. pdf.js's and PDFBox's files are reported apart, because we tuned on them; so did hayro's author. The other ten we never
tuned on. A file that is in both groups counts as tuned on. So does every file whose result we have read, because we then went on to fix
what it showed: [looked-at.txt](looked-at.txt) lists them, and they are measured on top of the 25. Left out: veraPDF's 2,906 and iText's 7,116 files, nearly all of them tiny pages made
by a program to test one rule, and hayro's own suite.

## What is wrong with it

- These are test suites. They hold more odd files, and fewer long ones, than a person's folder of downloads. Use `--files` for that.
- An engine that is wrong in the same way as two others counts as right, and one that alone is right counts as wrong.
- pdf.js reads JBIG2 scans with PDFium's decoder, so on those the two are less independent than they count for.
- A file that an engine fails or takes longer than the time limit on is listed, and in no ratio. That is kind to the engine that failed.
- A geometric mean of ratios gives a tiny page the weight of a heavy one. That is why the sums are there too.
- Poppler comes in conda-forge's build and PDFium in bblanchon's. Building them for one CPU model could make them a little faster. On x86-64 our engine and the two Rust ones
  are built for x86-64-v3 (AVX2), and PDFium, MuPDF and Poppler are not, which favors us there. On a Mac everyone is built for the same arm64.
- An engine draws text whose font the file does not carry with whatever font it has: PDFium, MuPDF, hayro, pdfboss and pdf.js bring some along; Poppler and
  ours use the system's. That changes the size and a little of the time.
- Memory counts the pages of shared libraries that were touched. Don't compare it between machines. On Linux it is the peak resident size, on a Mac the peak footprint. pdf.js is not measured.
- "Open and first draw together" charges an engine for loading itself: shared libraries, the system's font service, frameworks. That matters to a tool that starts for each file and
  hardly to a viewer. Quote it with the running program's number beside it. pdf.js is warm in both, since a cold browser would say nothing about it.
- A virtual machine is a poor clock. Published numbers should come from a real one with nothing else running. The timing waits up to half an hour for a quiet
  machine. The report prints the load just before and while it ran, and says so when something else was busy.

## Sizes

What the engine adds to a small stripped C program that already reads files and prints, plus the shared libraries it needs that the system does not have. The program only opens
and draws, and where an engine links statically (ours, MuPDF, hayro, pdfboss) the linker leaves out what the program does not call. A program that also reads text and fills in forms
gets more; `tools/size.py` shows how much for ours. PDFium comes as a finished shared library with everything in it, so the report also gives the size of ours built that way. The engines don't do the same: MuPDF also opens EPUB
and other formats and carries fonts for many scripts, PDFium edits, pdf.js needs a browser that is not counted, and ours takes fonts for text without one from the system.
So MuPDF, hayro and pdfboss are also weighed without the fonts and character maps they carry, and MuPDF then without its other formats and JavaScript. conda-forge's Poppler is linked with a network and a certificate library; the report says how much of the sum is Poppler itself.

## Before you publish a number

Run it on a real machine, plugged in, with everything else closed, at the default size or more. Say which engine, version and measure you mean, and link the report
with the commit. "Draw again" numbers never stand alone. `results.json` and the report hold the names of the files, so don't share those of a `--files` run.
