# The engine in Rust

The engine of this project once more, in Rust. [hayro](https://github.com/LaurenzV/hayro)'s crates read the file, its fonts and its images,
with the patches here; everything from "draw this shape" to the pixels, the page's text, forms, saving, signatures and redaction is this
project's own code. The Rust crate and the GPUI view run on it instead of the Blood engine with their feature `rust-engine`
([docs/platforms.md](../docs/platforms.md#the-engine-in-rust)). They call the same functions in both engines; `src/engine/` has them.

## How it compares

A cloud VM with 4 cores, 2026-12-28, page 1 at 2 pixels per point, one thread, 3 rounds with the engines in random order, 206 files from ten test
suites we never tuned the Blood engine on. We did tune `native/` on these files, which favors it. The time of each over the time of the Blood engine, as a geometric mean
with a 95% interval; below 1 is faster:

| | native | hayro 0.10.0 |
| --- | --- | --- |
| Open the file | 0.87 (0.84 to 0.90) | 0.85 (0.82 to 0.88) |
| First draw of page 1 | 1.06 (1.02 to 1.10) | 1.51 (1.43 to 1.59) |
| Draw page 1 again | 0.86 (0.80 to 0.91) | 2.42 (2.22 to 2.66) |
| The first 20 pages | 1.06 (1.02 to 1.10) | 1.49 (1.41 to 1.57) |
| Peak memory | 1.06 (1.04 to 1.08) | 1.14 (1.11 to 1.17) |

- **Drawing** is as fast in Rust: a page drawn again takes less time. The first draw also reads fonts and pictures, which is hayro's code here, and
  a page of text loses under a millisecond there.
- **The slowest files** are worse than the mean says: the first draws of all files together take 3.4 s against 2.9 s. Two files, `hugemono.pdf` with a scan of 35,000 by
  35,000 pixels and `test_5001.pdf` with many wide pictures, are three quarters of that gap.
- **Size** of a stripped program that opens and draws: 5.8 MB, against 2.5 with the Blood engine. About 0.8 of it is fonts and character maps, which the Blood engine does without.
- **Pictures**: 192 of 210 first pages are within the benchmark's limit of the Blood engine's, against 184 for hayro. By its rule for a right page (two
  others agree) this gets 183, the Blood engine 184, hayro 179 and PDFium 192, with only these engines to compare.
- **Text** of 169 first pages that have any: 94.6% of the words are those of Poppler's `pdftotext -raw` in the mean file, against 93.4% with the Blood
  engine. Reading it takes the same time in both.
- **Forms and comments**: on the first five pages of 1,484 files, `fields` and `annotations` give what the Blood engine gives, but for a file with a
  field that is its own parent, a damaged one where this finds a stamp more, and 9 files that only one of the two opens. We filled in every field of
  137 forms and changed the comments of 1,401 files with both engines. Read back by the Blood engine, the copies differ in the form with the field
  that is its own parent, and in 3 files whose page box hayro reads differently. PDFium draws 466 of 467 commented copies the same.
- **Scripts of forms**: 62 of those forms have scripts or buttons that reset. With both engines filling in each field and pressing each button, the
  forms ask for the same things, send the same data and end with the same values. The interpreter passes the tables of `script/js_tests.blood`, 298
  expressions with the answers of Node 22 among them. It adds 0.28 MB to a program that fills in forms (feature `scripts`, on by default).
  Drawing takes the same time as without it (first draw 1.00, in a pass of its own); opening takes 6% longer, a few microseconds in most files.
- **Signatures** (`src/sign/`, feature `signatures`, off by default): checks them and signs, with the checks and the words of `sign/`. On 167
  files, 55 of them from the tests of pyHanko, pypdf and others, the answers are the Blood engine's to the letter, but for P-521 keys, which only this one knows. It also tells what was added to an encrypted file after
  signing, which the Blood engine leaves open. `tools/check_signatures.py`, given the example below, finds the same as pyHanko and pdfsig, and
  `tools/wycheproof.py native` runs 1,349 vectors for RSA. The curves, RSA's arithmetic, digests and ciphers are the RustCrypto project's; the paddings
  of RSA, certificates and envelopes are read here. Our part has not been audited.
  110,000 altered copies of signed files and key files crashed nothing, and none whose signed part had changed came out as sound. Checking adds 0.50 MB
  to a program that draws, against 0.17 with the Blood engine; checking and signing add 0.49 MB to one that fills in forms.

- **Links, the outline, page labels and the document's details** of 1,245 files, links on the first 20 pages of each, are those of the Blood
  engine to a hundredth of a point, but for one file where this finds the name of the producer.
- **Words**: the first five pages of 1,274 files have 171,334 words with the Blood engine, and 170,526 of them are here. The others
  are mostly codes that neither can name, and Chinese under an old encoding. Of 881 files that say something, 828 read the same word for word.

- **Taking content out for good** (`redact`, or `NewFile::redact` for several areas) works as `docs/plan.md` describes, and passes the tests of
  `render/redact_tests.blood`. `tools/check_redaction.py` got nothing back from the 1,133 pdf.js files with MuPDF and PDFium: we looked at each of the 63 lines it
  reports, and they are names of fonts, words of the file format, comments outside the area with the same word, and small changes around it. It took 0.64 s for the slowest of 1,246 files. Pictures that
  hayro reads wrongly are saved the way it read them when an area touches them. It adds 0.33 MB to a program that uses it. About 60,000 files damaged at random led
  to one crash, in hayro's JPEG 2000 reader, which `hayro-syntax.patch` now prevents; some took up to 7 s.

- **New files from pages** (`src/newfile.rs`): reorder, turn, take, delete and merge pages, with attachments, details, outline and passwords, as
  `render/newfile.blood` does. `tools/check_edits.py --binary` compares the copies with the originals in PDFium and MuPDF: 1,271 of the 1,274
  pdf.js and PDFBox files went through eight edits each, and the rest hang one of the viewers. About 40
  can't be compared, since the viewers don't open the original or count its pages differently. What differs is not a fault: MuPDF marks signed fields
  whose value is dropped, two files are mended by the copy, PDFium draws one differently once encrypted, a fuzzed stream is salvaged differently,
  and Poppler counts a complaint twice for a page that is there twice.
- **Changing words and pictures** (`src/lines/`, `src/shown.rs`) gives what the Blood engine gives. On the first two pages of 1,484 files we took a word out
  of one line and put two into another, which then flows: of 1,332 changes each, 1,291 were made, against 1,292. Those left were refused for the same reasons, a
  font without the letters or no room on the page. Every saved copy said the same as the open document, and taking the change back restored each page.
- **Smaller copies** cut fonts down to the letters used (`src/cut.rs`, `src/letters.rs`) and bring pictures down to a resolution
  (`src/pictures.rs`). On the 1,274 pdf.js and PDFBox files, a copy with cut fonts is 0.75 to 0.80 of the original in the middle file. A font whose
  outlines don't all stay the same is kept whole.
- **Changes to encrypted and damaged files**: `Edits` seals what it adds with the file's own key. When the end of a file is damaged, it is written anew
  and keeps its password. A comment on page 1 of the same files is read back by
  PDFium, MuPDF and qpdf in all but the files that these already found damaged, 24 encrypted ones among them.
- 3,423 damaged copies, put through copying, locking, turning and shrinking, crashed nothing and took at most 0.2 s each; all 8,199 new files open again.

- **Through the Rust crate**, on 51 files, first draws take as long as with the Blood engine built for any x86-64 processor (1.00), and draws after
  that 0.91 of its time. The Blood engine built for processors with AVX2 takes a quarter less time than either; this one has no such build. All
  that the crate tells about 1,484 files was compared too. Of 1,453 first pages, 1,054 have at most 0.1% of their pixels drawn differently, 1,413
  at most 5%. Most of the rest have rare graphics: knockout groups, transfer functions, odd tilings. Text differs on 83 of 1,791 pages, mostly because this names more
  letters. Four files, three of them made by fuzzing, open only with the Blood engine, and one only with this.
- 58,037 files damaged at random were opened, drawn, read, filled in and saved through the crate: none crashed it or ran on, and the slowest page took 4 s.

These are numbers from a virtual machine, for a decision and not for quoting.

## What is missing

Letters of fields and comments that neither their font nor Helvetica has, which stay blank; knockout groups; transfer functions in some
places. In the text, boxes have the same height in every font. Signs of ZapfDingbats that the file does not carry come from PDFium's font, which
draws some of them another way, such as scissors that point left.

## Try it

```sh
python3 native/prepare.py            # fetches hayro's crates and applies the patches here
cargo test --manifest-path native/Cargo.toml
python3 bench/run.py --engines blood,hayro,pdfium,native --per-source 5 --rounds 3
```

In `native/`, `cargo run --release --example said -- 1 FILE` prints the text of a page, and `--example form -- FILE` lists fields and comments,
and fills in a field, with the form's scripts, when a name, a value and a file for the copy follow. `cargo run --release --features signatures --example signatures -- FILE 0 signatures` checks signatures, and `FILE 1 sign OUT KEY` signs.
For redaction, build the example `redact` and run
`python3 tools/check_redaction.py --binary native/target/release/examples/redact FOLDER`. `--example edit -- OUT FILE 1-3` writes a new file from pages, with
the words of `blood-pdf edit`, and `python3 tools/check_edits.py --binary native/target/release/examples/edit FOLDER` checks such files.

The patch of hayro-interpret blends CMYK from the 16 full mixes of ink, as `render/color.blood` does, works out a few colors of a CMYK profile without preparing a table for all,
leaves sRGB pictures as they are, makes very large scans smaller while they are still single bits, passes on how far each letter
moves the pen, and draws content that is not in the file, for fields and comments that bring no drawing.

It also stops content that draws itself over and over.

That of hayro-font tells what a letter is when the PDF does not: from the font's own table, from the usual character of the code, or, for glyph
numbers of a Windows font that the file does not carry, from what is known of that font, which also draws the right letters. That of
hayro-syntax keeps a page with many broken pictures in its text from taking forever, and opens up what saving encrypted files needs. It also
tells a missing password from a damaged file, and opens files that encrypt only their attachments.
