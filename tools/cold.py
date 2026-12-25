#!/usr/bin/env python3
"""Writes rust/cold.txt: the functions that take so little time that the Rust crate builds them for size (see rust/mix.rs).

    python3 tools/corpus.py fetch
    python3 tools/cold.py

It draws page 1 of every corpus file and reads its text, links, fields and outline with a build that counts how often each block of code
runs, then lists the functions none of whose blocks ran more than 100,000 times in all, over more than a thousand files. A function that is not in the list is
built for speed, so new code is never slow for not being listed; run this again now and then to make it small. Image decoders,
decompression and ciphers stay out whatever the counts, since a single file can lean on them. Needs Linux and llvm-profdata.
"""
import collections, concurrent.futures, os, pathlib, re, subprocess, tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
BLOOD = os.environ.get("BLOOD", "blood")
PROFDATA = os.environ.get("LLVM_PROFDATA", "llvm-profdata")
MOST_RUNS = 100_000
LEAST_SAVED = 48
ALWAYS_FAST = re.compile(r"image_|std\.(compress|crypto|simd|rt)|pdfrender_pdfrender\.cabi\.c_(render|recolor)")
# A function that never ran may be hot in a file the corpus lacks. Only these have nothing to do with drawing or reading a page.
IDLE = ["render/*edit*", "render/*annot*", "render/export*", "render/save*", "render/mark*", "render/submit*", "render/work*", "render/navigate*",
        "render/about*", "render/cabi*", "render/print*", "render/copy*", "render/field*", "script/*"]


def plain(symbol):
    """As `plain` in rust/mix.rs."""
    return re.sub(r"_[0-9a-f]{12,}$", "", symbol.removeprefix("blood$").rsplit("$", 1)[0])


def counts(tmp):
    binary = tmp / "counting"
    subprocess.run([BLOOD, "build", "cli.main", "--pgo", f"generate={tmp}", "-o", binary], cwd=ROOT, check=True, stdout=subprocess.DEVNULL)
    env = {**os.environ, "LLVM_PROFILE_FILE": str(tmp / "%4m.profraw")}

    def use(pdf):
        for what in [("2", "time", "1"), ("text",), ("links",), ("fields",), ("outline",), ("info",)]:
            try:
                subprocess.run([binary, pdf, "1", *what], env=env, timeout=20, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            except subprocess.TimeoutExpired:
                pass

    files = sorted((ROOT / "corpus").rglob("*.pdf"))
    assert files, "no corpus: run tools/corpus.py fetch"
    with concurrent.futures.ThreadPoolExecutor() as pool:
        list(pool.map(use, files))
    subprocess.run([PROFDATA, "merge", "-o", tmp / "all", *tmp.glob("*.profraw")], check=True)
    text = subprocess.run([PROFDATA, "show", "--all-functions", "--counts", tmp / "all"], check=True, capture_output=True, text=True).stdout
    return {name: max(map(int, blocks.split(","))) for name, blocks in re.findall(r"^  (blood\S+):\n(?:    .*\n)*?    Block counts: \[(.+)\]", text, re.M)}


def sizes(tmp, *options):
    lib = tmp / "lib.a"
    subprocess.run([BLOOD, "build", "pdfrender", "--emit", "staticlib", "--strip-blame", *options, "-o", lib], cwd=ROOT, check=True, stdout=subprocess.DEVNULL)
    rows = subprocess.run(["nm", "-S", lib], capture_output=True, text=True).stdout.splitlines()
    return {r[3]: int(r[1], 16) for r in map(str.split, rows) if len(r) == 4 and r[2] == "T" and r[3].startswith("blood$")}


def main():
    with tempfile.TemporaryDirectory() as tmp:
        tmp = pathlib.Path(tmp)
        blocks, fast, small = counts(tmp), sizes(tmp), sizes(tmp, "--opt", "z")
    idle = {name for pattern in IDLE for file in ROOT.glob(pattern) if "_tests" not in file.name
            for name in re.findall(r"^(?:priv |pub )?fn ([\w.]+)", file.read_text(), re.M)}
    # Instances of one generic function go together.
    runs, saved = collections.Counter(), collections.Counter()
    for symbol, size in fast.items():
        name = plain(symbol)
        runs[name] = max(runs[name], blocks.get(symbol, 0))
        saved[name] += size - small.get(symbol, size)
    ran = lambda name: runs[name] > 0 or name.partition(".")[2] in idle
    cold = sorted(n for n in saved if saved[n] >= LEAST_SAVED and runs[n] <= MOST_RUNS and ran(n) and not ALWAYS_FAST.match(n))
    (ROOT / "rust/cold.txt").write_text("# Written by tools/cold.py.\n" + "\n".join(cold) + "\n")
    print(f"{len(cold)} functions, {sum(saved[n] for n in cold):,} bytes saved")


main()
