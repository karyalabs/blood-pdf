# Security

PDFs come from strangers, so a file that makes the engine misbehave is a security matter.

**Report it in private:** use [Report a vulnerability](https://github.com/karyalabs/blood-pdf/security/advisories/new), not a public
issue. Attach the file or a way to make it, and say which platform and commit you used.

Only the newest commit on `main` gets fixes. There are no releases yet.

## What to expect of the engine

- The packages that read a file (`pdf/`, `font/`, `render/`, `script/`) are written in Blood without `unsafe` and are granted no access to files, the
  network or processes (`caps: []`). An out-of-range index ends the call with an error instead of reading other memory.
- A call that fails returns an error to Rust and the other bindings. It does not unwind into them.
- No network request is ever made for a file. Links are handed to the host, which decides what to open.

## What it does not protect from

- **Memory:** there is no cap. A small file can ask for a very large amount.
- **Time:** a page can take very long to draw. The GPUI view can give up after a time you set (`set_time_limit`); other hosts have to run
  the engine where they can stop it.
- **Signatures:** the check has not been reviewed by anyone outside the project. Do not let anything important depend on it alone.

For files you do not trust, run the engine in a process of its own with limits set by the system.
