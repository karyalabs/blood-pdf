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
- Do not lecture about Blood being pre-alpha; the owner knows and chose it.
- This is a Karya Labs repo: CI, releases and process follow `karyalabs/matty`
  `docs/engineering-process.md`. Keep CI minimal and fast.
