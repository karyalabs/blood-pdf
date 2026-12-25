# Contributing

## Report a page that draws wrong

Open an issue with:

- the file, or a link to it, if you may share it. An issue is public, so do not attach anything private;
- the page number, and a picture of what you see and what you expected;
- your platform and the commit you built.

For a file that crashes the engine or uses endless time or memory, follow [`SECURITY.md`](SECURITY.md) instead.

## Build and test

```sh
blood pkg fetch
blood check && blood test && blood lint
cd rust && cargo test
cd gpui && cargo test
```

Don't run two `cargo` builds in `rust/` at the same time: the engine is built in a shared folder.

Tests carry their own small PDFs as text. **Never commit a PDF or a font**, not even a small one: `python3 tools/make_test_pdfs.py DIR`
makes files to try things on, and `python3 tools/check_fonts.py /usr/share/fonts` compares every glyph of your fonts with FreeType.

## Check a change to drawing

```sh
python3 tools/corpus.py fetch     # the test files of pdf.js and PDFBox, into an ignored folder
python3 tools/corpus.py score     # page 1 of each, pixel by pixel against Poppler
python3 tools/corpus.py text      # the same for words
```

Put the numbers before and after in the pull request. A change that helps one file often moves another.

## Rules of the code

- `pdf/`, `font/`, `render/` and `script/` are pure Blood: no `unsafe`, no calls into C, and no access to the system (`caps: []`).
- Code taken from elsewhere needs a license that allows it, and a line in [`NOTICE.md`](NOTICE.md).
- [`docs/plan.md`](docs/plan.md) is the plan and the design. Change it in the same pull request when your work changes it, and
  [`docs/features.md`](docs/features.md) when a feature arrives.
- Say what you tested and on which system, and what you did not.

By sending a pull request you agree that your work is under the [MIT license](LICENSE).
