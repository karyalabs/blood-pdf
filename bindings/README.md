# Bindings

Thin layers over the engine's C interface (`render/cabi.blood`). They all have the same calls: open a file or its bytes, with a password
if it needs one; the size of a page; draw a page or a part of it; its text with a box for each character; links; the outline; page
labels; document details; layers; form fields, filling them in, and saving; and pages as plain text, Markdown or HTML. Python, Node
and Go also run the scripts and buttons of a form, and say what it asks for. Python and Node can list attachments, and merge, split, reorder and turn pages into a new file. What the C interface has beyond that, such as annotations
and signatures, is in the lowest layer only.

| Language | Folder | Reaches the engine through | Example |
| --- | --- | --- | --- |
| Python 3.9+ | `python/` | `ctypes`, no compiling and no dependencies | `BLOOD_PDF_LIB=../lib/linux-x64/libpdfrender.so python3 example.py FILE.pdf` |
| Node 20+, Deno, Bun, browsers | `node/` | WebAssembly, one file for every system | `node example.mjs FILE.pdf` |
| Go 1.21+ | `go/` | cgo | `LD_LIBRARY_PATH=../lib/linux-x64 go run ./example FILE.pdf` |
| Swift 5.9+ (macOS, iOS) | `swift/` | the C header as a module | `swift run -Xlinker -L../lib/macos-arm64 -Xlinker -rpath -Xlinker "$PWD/../lib/macos-arm64" example FILE.pdf` |
| Kotlin and Java (Android, any JVM) | `kotlin/` | JNI | see below |
| Rust | [`../rust`](../rust) | the C interface, linked statically | `cargo run --release --example render -- FILE.pdf` |

Nothing is published to a package registry. Build the engine for your platform first; it goes to `lib/TARGET`:

```sh
bindings/build.sh linux-x64     # or macos-arm64, windows-x64, android-arm64, ios-arm64, wasm32 ...
```

[`docs/platforms.md`](../docs/platforms.md) lists the targets and what each needs.

`generate.py` writes the lowest layer of each language (`_native.py`, `native.mjs`, `native.go`, `Native.kt`, `native.c`) and the copies
of `pdfr.h` from the C header, so a new C function reaches them all when `build.sh` runs. The layer above it, with the types and the
records of `render/records.blood`, is written by hand in each language: about 300 lines.

`check.sh` runs the example of each language it finds on a list of files and says where they differ. On a Mac, Go, Swift and Kotlin matched
Python on 30 corpus files on 2026-12-25. The examples also ran on two files in the iOS 27.2 simulator (Swift) and in an Android 17 emulator (Kotlin).

## Kotlin and Android

`native.c` goes into one library with the JVM's names for the functions, which links the engine's:

```sh
cc -O2 -fPIC -shared -I"$JAVA_HOME/include" -I"$JAVA_HOME/include/linux" -Igo kotlin/native.c -o libbloodpdf.so -Llib/linux-x64 -lpdfrender -Wl,-rpath,'$ORIGIN'
kotlinc kotlin/src/*.kt kotlin/Example.kt -include-runtime -d example.jar
java -cp example.jar ExampleKt libbloodpdf.so FILE.pdf page1.png
```

On Android, compile `native.c` with the NDK's `aarch64-linux-android28-clang` (no `-I` for the JVM needed), put both libraries in `jniLibs/arm64-v8a`,
and call `System.loadLibrary("bloodpdf")` once.

## Things to know

- A document takes one call at a time. To draw on several threads, open the file once for each.
- A file may name a font without carrying it. The bindings then look in the system's font folders; pass `fonts` to supply your own, as you
  must in a browser.
- In WebAssembly every document has its own instance, so a file that sets off a bug in the engine cannot disturb another.
