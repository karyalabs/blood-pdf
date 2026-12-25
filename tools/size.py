#!/usr/bin/env python3
"""Measures what the engine adds to a program, on Linux and macOS.

    python3 tools/size.py                 # crate, shared library and command line tool
    python3 tools/size.py --symbols       # and the 40 largest functions and tables

The crate: two stripped Rust programs (opt-level 3, fat LTO, one codegen unit, panic = "abort") that read a file. One of them
also opens it as a PDF, draws, reads text, links, the outline and labels, fills in fields and saves. The engine's size is the difference.
The shared library is stripped, and counted whole. No fonts are in either: the engine asks its host for the fonts a PDF does not carry.
"""
import argparse, os, pathlib, re, subprocess, tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
BLOOD = os.environ.get("BLOOD", "blood")

READ = "let file = std::env::args().nth(1).unwrap(); let data = std::fs::read(file).unwrap(); println!(\"{}\", data.len());"
USE = """
    use std::hint::black_box;
    let doc = blood_pdf::Document::open_with_password(data, "").unwrap();
    black_box((doc.page_count(), doc.page_size(0).is_ok(), doc.outline().is_ok(), doc.page_labels().is_ok(), doc.info().is_ok(), doc.links(0).is_ok()));
    black_box((doc.render(0, 2.0).unwrap().width, doc.text(0).unwrap().find("a").len()));
    for field in doc.fields(0).unwrap() {
        if let Some(id) = field.id { black_box(doc.set_field(id, blood_pdf::FieldValue::Text("a".into())).is_ok()); }
    }
    black_box(doc.save().is_ok());
"""


def program(folder, name, body, dependency, strip):
    crate = folder / name
    (crate / "src").mkdir(parents=True)
    (crate / "Cargo.toml").write_text(
        f'[package]\nname = "{name}"\nversion = "0.1.0"\nedition = "2021"\n[dependencies]\n{dependency}\n[workspace]\n'
        f'[profile.release]\nopt-level = 3\nlto = "fat"\ncodegen-units = 1\npanic = "abort"\nstrip = {strip}\n')
    (crate / "src/main.rs").write_text(f"fn main() {{ {READ} {body} }}\n")
    subprocess.run(["cargo", "build", "--release", "--quiet"], cwd=crate, check=True)
    return crate / "target/release" / name


def symbols(binary, count):
    rows = []
    for line in subprocess.run(["nm", "-S", binary], capture_output=True, text=True, check=True).stdout.splitlines():
        parts = line.split()
        if len(parts) == 4:
            rows.append((int(parts[1], 16), re.sub(r"\$[0-9a-f]{32}$", "", parts[3])))
    for size, name in sorted(rows, reverse=True)[:count]:
        print(f"{size:>9,}  {name}")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--symbols", action="store_true")
    p.add_argument("--features", help="Cargo features to keep, instead of all: names with commas, or an empty string")
    a = p.parse_args()
    choice = "" if a.features is None else ", default-features = false, features = [%s]" % ", ".join(f'"{f}"' for f in a.features.split(",") if f)
    dependency = f'blood-pdf = {{ path = "{ROOT / "rust"}"{choice} }}'
    with tempfile.TemporaryDirectory() as tmp:
        tmp = pathlib.Path(tmp)
        bare = program(tmp, "bare", "", "", "true").stat().st_size
        full = program(tmp, "full", USE, dependency, "true").stat().st_size
        print(f"{full - bare:>9,}  the Rust crate, in a program of {full:,} bytes")
        if a.symbols:
            symbols(program(tmp, "named", USE, dependency, "false"), 40)
        if a.features is None:
            for what, args in [("the shared library", ["pdfrender", "--emit", "cdylib"]), ("the command line tool", ["cli.main"])]:
                out = tmp / "out"
                subprocess.run([BLOOD, "build", *args, "--strip-blame", "-o", out], cwd=ROOT, check=True, stdout=subprocess.DEVNULL)
                subprocess.run(["strip", *(["-x"] if os.uname().sysname == "Darwin" else []), out], check=True)
                print(f"{out.stat().st_size:>9,}  {what}")


main()
