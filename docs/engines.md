# Engines

One library, one viewer and one set of calls, over more than one engine. The engine reads the file and draws the pages; the Rust crate, the GPUI view and
the apps on top name none, unless they want to choose.

| Engine | Cargo feature | `Engine` | Written in | What building it needs |
| --- | --- | --- | --- | --- |
| Rust | `rust-engine` | `Engine::Rust` | Rust (`native/`), over hayro's reader | Cargo. In a checkout, `python3 native/prepare.py` once |
| Blood | `blood-engine`, on by default | `Engine::Blood` | Blood (`pdf/`, `font/`, `render/`, `script/`) | Blood and Clang, or the ready library from a release |

[`native/README.md`](../native/README.md) compares them: speed, size, text and pictures. The command line tool, the window in `viewer/` and the
[bindings](../bindings/README.md) for other languages run on the Blood engine alone so far.

## Choosing one

For one engine only, turn the default features off, name it, and list the parts to keep:

```toml
blood-pdf = { path = "blood-pdf/rust", default-features = false, features = ["rust-engine", "brotli", "scripts"] }
```

Without any engine the crate does not compile, and says so. With both, which costs the size of both, the program chooses while it runs:

```rust
use blood_pdf::{Document, Engine};

Engine::Blood.choose();                                    // for what is opened from now on; the Rust engine otherwise
let doc = Document::open(bytes)?;
let other = Document::open_with(Engine::Rust, bytes, "")?; // for this document alone
assert_eq!(doc.engine(), Engine::Blood);
```

`Engine::built_in()` lists what the program has, for a settings page. A new file can take pages from documents of several engines; the engine of the first one
writes it. The GPUI view opens files with the chosen engine, and its example viewer takes `--engine rust` or `--engine blood`.

The features `jpeg2000`, `jbig2` and `east-asian` change nothing in the Rust engine, which always has these parts.

## The Rust engine in your app

It is compiled along with your app, so your app's profile decides how fast it is: at `opt-level = "s"` it takes about twice as long as at 3. To
keep the app small and the pages fast, set the level for these crates alone:

```toml
[profile.release.package]
blood-pdf-native.opt-level = 3
hayro-interpret.opt-level = 3
hayro-syntax.opt-level = 3
hayro-font.opt-level = 3
hayro-jpeg2000.opt-level = 3
```

With link-time optimization, `lto = "thin"` or `"fat"`, the last steps run at the level of the program itself. Set that for your own binary crate too
(`your-app.opt-level = 3` in the same place), or drawing stays 1.3 to 1.7 times slower.

## Adding an engine

`rust/src/engine.rs` is the only file that names engines. An engine answers the calls listed there, with the meanings and the records of `render/cabi*.blood`:
`native/src/engine/calls.rs` shows how over an engine that has nothing to do with Blood. What it cannot do yet, it answers as not supported. Then it needs a Cargo feature,
a variant of `Engine` and of `Handle`, and a line in each `match` of that file. The tests of the crate run on whichever engines are built in,
so run them with the new one alone (`cargo test --no-default-features --features ...`) and together with another.
