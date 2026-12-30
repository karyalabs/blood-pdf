# Agent guide

- The plan of record is `docs/plan.md`. Update it in the same pull request as any work that
  changes the plan. The evaluation behind it is `docs/evaluation.md`.
- Write Blood with Blood's own skill (`skills/blood/SKILL.md` in anomalyco/blood) and run
  `blood check`, `blood test` and `blood lint` before a pull request.
- Pure Blood in `font/` and `render/`: no FFI, no `unsafe`, `caps: []`. Platform code, if
  ever needed, lives in its own package.
- Never commit PDF or font files. Generate test PDFs with `tools/`; fetch public corpora
  (pdf.js, PDFBox test files) by script into an ignored folder.
- Every rendering change reports corpus numbers against Poppler (pixel difference per file).
- Blood does not take outside pull requests. Offer upstream work (for example the font
  engine, or `pkg/pdf` filters) as an issue on anomalyco/blood that links this repository.
- This is a Karya Labs repo: CI, releases and process follow `karyalabs/matty`
  `docs/engineering-process.md`. Keep CI minimal and fast.
- The Rust crate names engines in `rust/src/engine.rs` alone (`docs/engines.md`). Run its tests with `rust-engine`, with `blood-engine` and with both.
- Keep the engine small. Run `python3 tools/size.py` before and after a feature, and give both numbers in the pull request.
  `--symbols` lists what takes the space. Tables go in packed (see `unpack_chars` in `render/cjk.blood`).
- A feature that many apps can do without (a codec, a big table) becomes an optional part: add a function to
  `render/parts.blood`, start the code's one entrance with `if !has_part() { fail ... }`, and add the feature to `PARTS` in
  `rust/build.rs`, both `Cargo.toml` files under `rust/`, and the table in the README. It stays on by default.
- On x86-64 Linux and Apple Silicon the Rust crate takes the functions listed in `rust/cold.txt` from a second build, for size (`rust/mix.rs`). Code that is not listed is built for
  speed, so nothing needs doing for new code; `python3 tools/cold.py` writes the list anew, and `python3 tools/mixed.py` compares results and speed with a plain build. If a page is slow only through the crate, try
  `KARYA_PDF_MIX=0`, and keep the function out with `ALWAYS_FAST` in `tools/cold.py`.
- Sort with `pdf.arrange`, not `Vec.sort_by`: Blood compiles its sort anew for every call, at 7 KB each.
