# Platforms

What Blood 0.0.22 can build `pdfrender` for, and how far each target was tested on 2026-12-25. `bindings/build.sh TARGET` builds one.

"Same pixels" means that page after page has the same hash as on x86-64 Linux or, for the targets built on a Mac, as on macOS arm64: up to 8
pages of every pdf.js and PDFBox test file at 1x, text included. That was 1,705 pages against Linux, and 1,676 against macOS. ARM Linux, Windows and WebAssembly were compared again
later that day, with the features added by then, and still matched on all 1,705. The two groups
were not compared with each other, because the Mac's runs used its own fonts. Files that are refused are refused everywhere.

| Target | Library | Tested | Needs |
| --- | --- | --- | --- |
| `linux-x64` | shared, static | **Run**; the reference | Clang 16+ |
| `linux-arm64` | shared, static | **Run** under QEMU, same pixels; not on real hardware | `gcc-aarch64-linux-gnu`, `lld` |
| `windows-x64` | DLL, and static through a script | **Run** under Wine 9, same pixels; not on real Windows | Visual Studio's libraries, or mingw-w64 elsewhere |
| `wasm32` | one module, no imports | **Run** in Node 22, same pixels; one file checked in Chromium 159 | `wasm-ld` |
| `macos-arm64` | shared, static | **Run** on an M4 Max | a Mac |
| `macos-x64` | shared, and static through a script | **Run** under Rosetta, same pixels; not on an Intel Mac | a Mac, and `tools/platforms/macos-x64-cc.sh` |
| `maccatalyst-arm64` | static only | **Run** on an M4 Max, same pixels | a Mac with Xcode |
| `ios-sim-arm64` | static only | **Run** in the iOS 27.2 simulator, same pixels | a Mac with Xcode |
| `android-arm64` | shared, and static through a script | **Run** in an Android 17 emulator, same pixels; not on a phone | Android NDK, API 28+ |
| `ios-arm64` | static only | Compiled and linked only | a Mac with Xcode |
| `tvos-`, `visionos-`, `watchos-arm64` and their simulators | static only | Compiled and linked only | a Mac with Xcode |
| `windows-arm64` | DLL only | Compiled only, never linked | Visual Studio's ARM64 libraries |
| `x86_64-` and `aarch64-unknown-linux-musl` | static | Not tried | `musl-dev` |

Blood has no target for 32-bit ARM or x86 (older Android phones, `armeabi-v7a`), Android on x86-64, or RISC-V. An x86-64 Android emulator can't run it.

## SIMD

The wide loops are written once, on Blood's `std.simd` types, and the compiler turns them into AVX2, NEON or WebAssembly SIMD, or into plain
code. On the test files, AVX2, AVX-512 and SSE2 builds draw the same pixels as each other, and NEON and WebAssembly match them.

`BLOOD_CPU` picks the level. The default on x86-64 is AVX2, and **such a library does not start on a processor without it**. For an app
that strangers install, build with `BLOOD_CPU=generic`.

Redrawing page 1 at 2x, one thread, best of 45, in milliseconds, on a 2.3 GHz Xeon in a shared virtual machine:

| Page | AVX2 (default) | SSE2 (`generic`) | AVX-512 (`x86-64-v4`) | WebAssembly | WebAssembly, `no-simd128` |
| --- | --- | --- | --- | --- | --- |
| Dense vector page (`vector.pdf`) | 32.1 | 45.1 | 32.6 | 53.9 | 83.8 |
| Page of text without its fonts, so blank (`text100.pdf`) | 1.2 | 1.5 | 1.2 | 2.5 | 2.7 |
| JPEG 2000 image (`issue5481.pdf`) | 13.6 | 18.8 | 13.4 | 22.9 | 32.1 |

AVX-512 gains nothing, so there is no reason to build for it. ARM was measured only on a busy M4 Max and in emulators, which say little about phones:
`docs/evaluation.md` has the Mac's own numbers. The engine has no switch to turn NEON off, so its share of the speed on ARM is not known.

## Traps for whoever builds this

- **Intel Mac:** Blood's trap records point at a name in another object file, which x86-64 Mach-O can't express ("unsupported relocation with
  subtraction expression"). The script gives each object its own name instead, so trap messages there don't say which function failed.
- **Windows from Linux or a Mac:** `tools/platforms/windows-libs.sh` stands in for Visual Studio's libraries with mingw-w64's import libraries and
  `windows_start.c`. The DLL imports only `kernel32`, the synchronization API and the Universal C Runtime, all part of Windows 10.
- **macOS:** the default minimum is macOS 15. `MACOSX_DEPLOYMENT_TARGET=13.0` lowers it. For an Intel Mac add `BLOOD_CPU=generic`. Leave that
  out for Apple silicon: the default already is the M1, and with both set Apple's linker crashes ("Cannot select: AArch64ISD::PMULL").

## Static libraries, and the Rust crate

Blood makes no static library for Windows, Android and Intel Macs. `bindings/build.sh TARGET static` does: `tools/platforms/archive-cc.sh` compiles as
Blood asks and, where Blood would link, puts the objects in an archive. A program linked with the Windows archive drew the test pages under Wine
like the DLL. An app that links it needs `synchronization.lib` and `bcrypt.lib` beside the C runtime.

`rust/build.rs` builds the library for Cargo's target by itself, static everywhere but on a Windows host, where the scripts can't run and the app has to
come with `pdfrender.dll`. With `BLOOD_PDF_LIB_DIR` set it links a ready library instead and never calls Blood: the folder holds the library, or
one folder for each target as in `bindings/lib`. The crate's example ran on x86-64 Linux, ARM Linux under QEMU,
macOS on both chips (Intel under Rosetta), the iOS simulator and an Android emulator. For Windows the crate was compiled but no Rust program was linked,
for lack of Microsoft's libraries. For Android set `ANDROID_NDK_HOME`, and give Cargo the NDK's `aarch64-linux-android28-clang` as linker.

### Rust crates without the compiler

Each version of the crates is published as one archive, `blood-pdf-rust-VERSION.tar.xz` under [Releases](https://github.com/karyalabs/blood-pdf/releases),
with the libraries for Linux (x86-64, ARM), macOS (both chips, from 13 on) and Windows x86-64 beside the source. Unpack it and depend on `rust` or `rust/gpui` by
path: `build.rs` finds the folder `lib` and never calls Blood or Clang. The x86-64 libraries run on any such processor, so they draw more slowly than
your own build with AVX2. GitHub builds them: raise the version in `rust/Cargo.toml`, and `.github/workflows/rust-package.yml` does the rest.

Blood keeps compiled objects and knows a Clang only by the script it was given, so it can reuse objects that another Clang made. Before a release,
start with an empty `.blood` folder and point `BLOOD_OBJ_CACHE` at a new one.

### The engine in Rust

The same archive has the engine in Rust (`native/`), with the changed hayro crates in place. The feature `rust-engine` of `blood-pdf` and
`blood-pdf-gpui` takes it instead of the libraries in `lib`; the calls stay the same. In a checkout, run `python3 native/prepare.py` once before
building with it. It does not yet change the words and pictures of a page or put pictures on it as stamps, and answers `Unsupported` for that.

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

## Testing a target

`tools/platforms/smoke.c` draws files through the C interface and prints a hash and a time for each page; `smoke.mjs` does the same for
WebAssembly. Without `-f` they leave out text whose font a file does not carry, so the hashes don't depend on the machine's fonts.

```sh
bindings/build.sh linux-arm64
clang --target=aarch64-linux-gnu -fuse-ld=lld -O2 -Ibindings/go tools/platforms/smoke.c -o smoke -Lbindings/lib/linux-arm64 -lpdfrender -lm -Wl,-rpath,'$ORIGIN/bindings/lib/linux-arm64'
QEMU_LD_PREFIX=/usr/aarch64-linux-gnu qemu-aarch64-static ./smoke corpus/pdfjs/test/pdfs/*.pdf > arm64.txt
```
