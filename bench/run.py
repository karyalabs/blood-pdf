#!/usr/bin/env python3
"""Measures this engine beside the other PDF engines. One command does everything:

    python3 bench/run.py

It downloads the other engines in the versions pinned below, builds a small driver around each, downloads the test files,
checks which engine draws which page right, times them, and writes results.json and report.md. bench/README.md explains the
method. Needs git, clang, Rust, Blood 0.0.22 and, for pdf.js, Node. Everything lands in bench/work, which git ignores.

    python3 bench/run.py --per-source 5 --rounds 3      # a short run
    python3 bench/run.py --seed anything                # other files, drawn from the same sources
    python3 bench/run.py --files ~/Documents            # your own files
    python3 bench/run.py report                         # write the report again from results.json
    python3 bench/run.py setup | fetch | check | time   # one step
"""
import argparse, collections, concurrent.futures, hashlib, itertools, json, math, os, pathlib, platform, random, shutil, statistics
import subprocess, sys, tempfile, time, urllib.request

HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parent
MAC = sys.platform == "darwin"
SYSTEM = ("mac" if MAC else "linux") + "-" + ("arm64" if platform.machine() in ("arm64", "aarch64") else "x64")

# What is compared, pinned. The newest releases on 2026-12-25.
PDFIUM = "8230"
MUPDF = "1.28.7"
PDFIUM_SHA = {
    "linux-x64": "c6574db9540041abed514ec5ab51a764a281b9c36bee764b81397ac39ead63a8",
    "linux-arm64": "2aa7b6864f8640a3d529ccbb9658c57c43a95eb311e0e6eafcf663dd44ae5842",
    "mac-arm64": "ff40366e606f1e8fc60a1bc263794f386ec6ce0c891f714d87f2e7c38e324110",
}
CONDA = ["poppler=26.12.0", "poppler-data", "cairo", "glib", "numpy", "pillow", "python=3.13"]
MAMBA = {
    "linux-x64": ("linux-64", "ac4e93e4e20c41525042e7c789efc6a3a615a954dfed52afebe83ddafe4199ad"),
    "linux-arm64": ("linux-aarch64", "e36cb66243374ea21d98a635e5ed697f270e0b0d4007972512bab2a10bad2174"),
    "mac-arm64": ("osx-arm64", "9288bb5412a65b1f71ee0651292750fe53c91bd49561707a5d4d164d6afdeb6f"),
}

# Engines of one family share code, so they can't vouch for each other's pictures.
FAMILY = {
    "blood": "blood", "pdfium": "pdfium", "mupdf": "mupdf", "poppler": "poppler", "poppler-cairo": "poppler",
    "hayro": "hayro", "pdfboss": "pdfboss", "pdfjs": "pdfjs", "apple-pdfkit": "apple", "apple-cg": "apple", "native": "hayro",
}
NAMES = {
    "blood": "**Karya PDF** (Blood)", "pdfium": "PDFium", "mupdf": "MuPDF", "poppler": "Poppler (Splash)", "poppler-cairo": "Poppler (Cairo)",
    "hayro": "hayro", "pdfboss": "pdfboss", "pdfjs": "pdf.js", "apple-pdfkit": "Apple PDFKit", "apple-cg": "Apple CoreGraphics",
    "native": "Karya PDF (Rust)",
}
ENGINES = [e for e in FAMILY if e != "native" and (MAC or not e.startswith("apple"))]
# Our experiment in Rust, measured only when `--engines` names it.
EXTRA = ["native"]

# Test suites of projects that read PDFs, at fixed commits. We never tuned on "new" ones. We did tune on "seen" ones, so
# they are reported apart. Files that are in both count as seen, and so does every file in looked-at.txt.
SOURCES = {
    "pdfjs": ("seen", "https://github.com/mozilla/pdf.js", "8b034f23759af5fa3b9e6d86d46a109be2c72d13"),
    "pdfbox": ("seen", "https://github.com/apache/pdfbox", "a65601e338e67cd9fad5c436e5804cffece38b96"),
    "opendataloader": ("new", "https://github.com/opendataloader-project/opendataloader-bench", "7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109"),
    "pdfplumber": ("new", "https://github.com/jsvine/pdfplumber", "af4c1b149d736e876197c345a6b0378d17b3d189"),
    "camelot": ("new", "https://github.com/camelot-dev/camelot", "dc5e3e62b252f65586d8fe243169897ccad3edbc"),
    "tabula": ("new", "https://github.com/tabulapdf/tabula-java", "2cdf3b4fd3f7e921dca8cc6814cdd9316be40f0f"),
    "ocrmypdf": ("new", "https://github.com/ocrmypdf/OCRmyPDF", "eb6beca35bc26b33c7c4f0aaea08f57e41031c64"),
    "pdfpig": ("new", "https://github.com/UglyToad/PdfPig", "292ccd9c9897ea8fc98c06e2d068505ed7a4b35a"),
    "tika": ("new", "https://github.com/apache/tika", "67c71c1e8724d951ff2190a8f5e9940fcb825a0b"),
    "pdfcpu": ("new", "https://github.com/pdfcpu/pdfcpu", "a21a372de6864eccd9e554df63c7950dfd1a4b47"),
    "pdf-differences": ("new", "https://github.com/pdf-association/pdf-differences", "907fe96e52b73e491489eee545c47b119bf9989b"),
    "pymupdf": ("new", "https://github.com/pymupdf/PyMuPDF", "cd8be6339b0ae51cb83c128098bcb15de0ac4f5e"),
}

BLOCK = 8       # pixels; pictures are compared by the mean color of blocks this size
LEVELS = 32     # of 255; a block is off when a channel's mean differs by more
CORRECT = 0.05  # the most blocks, of those with ink, that may be off between two pictures that agree


# Every engine starts with the same few settings, whatever the shell that runs this has: a long environment costs some of them time.
PLAIN = {k: os.environ[k] for k in ("PATH", "HOME", "TMPDIR") if k in os.environ}
PLAIN["LANG"] = "en_US.UTF-8"


def sh(cmd, **kw):
    subprocess.run([str(c) for c in cmd], check=True, **kw)


def output(cmd, **kw):
    return subprocess.run([str(c) for c in cmd], check=True, stdout=subprocess.PIPE, text=True, **kw).stdout


def download(url, sha, folder):
    folder.mkdir(parents=True, exist_ok=True)
    archive = folder / url.rsplit("/", 1)[1]
    with urllib.request.urlopen(url) as r:
        data = r.read()
    if hashlib.sha256(data).hexdigest() != sha:
        sys.exit(f"{url} is not the file this benchmark was written for")
    archive.write_bytes(data)
    sh(["tar", "xf", archive, "-C", folder])


# ---------------------------------------------------------------- setup


def setup(args):
    work = args.work
    work.mkdir(parents=True, exist_ok=True)
    if SYSTEM not in PDFIUM_SHA:
        sys.exit(f"no pinned builds for {SYSTEM}")
    if not (work / "pdfium/lib").exists():
        print("PDFium", PDFIUM)
        download(f"https://github.com/bblanchon/pdfium-binaries/releases/download/chromium/{PDFIUM}/pdfium-{SYSTEM}.tgz", PDFIUM_SHA[SYSTEM], work / "pdfium")
    env = work / "env"
    if not (env / "include/poppler").exists():
        print("Poppler, from conda-forge")
        name, sha = MAMBA[SYSTEM]
        download(f"https://conda.anaconda.org/conda-forge/{name}/micromamba-2.10.0-1.tar.bz2", sha, work / "mamba")
        sh([work / "mamba/bin/micromamba", "create", "-y", "-q", "-p", env, "-c", "conda-forge", "--override-channels", *CONDA], env={**os.environ, "MAMBA_ROOT_PREFIX": str(work / "mamba/root")})
    src = work / "mupdf"
    jobs = os.cpu_count()
    make = ["make", "-C", src, f"-j{jobs}", "build=release", "HAVE_X11=no", "HAVE_GLUT=no", "HAVE_CURL=no"]
    if not src.exists():
        print("MuPDF", MUPDF, "from source")
        sh(["git", "clone", "-q", "--depth", "1", "--branch", MUPDF, "--recurse-submodules", "--shallow-submodules", "-c", "advice.detachedHead=false", "https://github.com/ArtifexSoftware/mupdf", src])
    if not (src / "build/release/libmupdf.a").exists():
        sh([*make, "libs"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    # MuPDF with only what the others do, to weigh: no EPUB, XPS or JavaScript, and no fonts for other scripts.
    small = work / "mupdf/build/small"
    if not (small / "libmupdf.a").exists():
        off = ["XPS", "SVG", "CBZ", "IMG", "HTML", "FB2", "MOBI", "EPUB", "OFFICE", "TXT", "MD", "HTML_ENGINE", "JS", "OCR_OUTPUT", "DOCX_OUTPUT", "ODT_OUTPUT", "BARCODE", "HYPHEN"]
        flags = " ".join(["-DTOFU", "-DTOFU_CJK", *[f"-DFZ_ENABLE_{o}=0" for o in off]])
        sh([*make, "OUT=build/small", f"XCFLAGS={flags}", "libs"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if "pdfjs" in args.engines and not (HERE / "pdfjs/node_modules/pdfjs-dist").exists():
        print("pdf.js")
        sh(["npm", "ci", "--no-audit", "--no-fund"], cwd=HERE / "pdfjs")
        sh(["npx", "playwright", "install", "chromium"], cwd=HERE / "pdfjs")
    build(args)


def build(args):
    work, out = args.work, args.work / "bin"
    out.mkdir(exist_ok=True)
    env, inc = work / "env", work / "env/include"
    commit = output(["git", "-C", REPO, "rev-parse", "--short=10", "HEAD"]).strip()
    if output(["git", "-C", REPO, "status", "--porcelain", "--", "render", "font", "rust", "native"]).strip():
        commit += "-changed"
    # Blood builds for x86-64-v3, so the Rust engines get the same.
    flags = "-C target-cpu=x86-64-v3" if SYSTEM == "linux-x64" else ""
    rust_env = {**os.environ, "BENCH_COMMIT": commit, "RUSTFLAGS": flags, "MACOSX_DEPLOYMENT_TARGET": "15.0"}
    rust = [e for e in ("blood", "hayro", "pdfboss", "native") if e in args.engines]
    if "native" in rust and not (REPO / "native/vendor/hayro-interpret").exists():
        sh([sys.executable, REPO / "native/prepare.py"])
    if "blood" in rust:
        sh(["blood", "pkg", "fetch"], cwd=REPO, stdout=subprocess.DEVNULL)
    print("building", ", ".join(rust))
    with concurrent.futures.ThreadPoolExecutor(len(rust)) as pool:
        list(pool.map(lambda e: sh(["cargo", "build", "-q", "--release", "--locked", "--manifest-path", HERE / f"rust/{e}/Cargo.toml", "--target-dir", work / f"rust-{e}"], env=rust_env), rust))
    # hayro and pdfboss once more without the fonts and character maps they carry, only to weigh them.
    small = [e for e in ("hayro", "pdfboss") if e in args.engines]
    # Ours as a shared library, which holds every function, to weigh against PDFium's.
    sh(["blood", "build", "pdfrender", "--emit", "cdylib", "--strip-blame", "-o", out / "blood-shared"], cwd=REPO, stdout=subprocess.DEVNULL)
    with concurrent.futures.ThreadPoolExecutor(2) as pool:
        list(pool.map(lambda e: sh(["cargo", "build", "-q", "--release", "--locked", "--no-default-features", "--manifest-path", HERE / f"rust/{e}/Cargo.toml", "--target-dir", work / f"rust-{e}-small"], env=rust_env), small))
    cc = ["clang", "-O3", "-I", HERE / "engines"]
    drv, eng = HERE / "engines/driver.c", HERE / "engines"
    tail = [] if MAC else ["-lm", "-lpthread", "-ldl"]
    gc = ["-Wl,-dead_strip"] if MAC else ["-Wl,--gc-sections"]
    rpath = lambda d: ["-L", d, f"-Wl,-rpath,{d}"]
    sh([*cc, drv, eng / "none.c", "-o", out / "none", *gc, *tail])
    if "pdfium" in args.engines:
        lib = work / "pdfium/lib"
        if MAC:
            sh(["install_name_tool", "-id", "@rpath/libpdfium.dylib", lib / "libpdfium.dylib"])
            sh(["codesign", "-f", "-s", "-", lib / "libpdfium.dylib"], stderr=subprocess.DEVNULL)
        sh([*cc, "-I", work / "pdfium/include", f'-DPDFIUM_VERSION="{PDFIUM}"', drv, eng / "pdfium.c", "-o", out / "pdfium", *rpath(lib), "-lpdfium", *tail])
    if "mupdf" in args.engines:
        for kind, name in (("release", "mupdf"), ("small", "mupdf-small")):
            lib = work / "mupdf/build" / kind
            sh([*cc, "-I", work / "mupdf/include", drv, eng / "mupdf.c", lib / "libmupdf.a", lib / "libmupdf-third.a", "-o", out / name, *gc, *tail, "-lc++" if MAC else "-lstdc++"])
    sh([*cc, "-c", drv, "-o", out / "driver.o"])
    if "poppler" in args.engines:
        sh(["clang++", "-std=c++23", "-O3", "-I", eng, "-I", inc / "poppler", "-I", inc, eng / "poppler.cc", out / "driver.o", "-o", out / "poppler", *rpath(env / "lib"), "-lpoppler", *tail])
    if "poppler-cairo" in args.engines:
        glib = ["-I", inc / "cairo", "-I", inc / "glib-2.0", "-I", env / "lib/glib-2.0/include", "-I", inc / "poppler/glib"]
        sh([*cc, *glib, drv, eng / "poppler_cairo.c", "-o", out / "poppler-cairo", *rpath(env / "lib"), "-lpoppler-glib", "-lgobject-2.0", "-lgio-2.0", "-lglib-2.0", "-lcairo", *tail])
    for e in [*rust, *[f"{e}-small" for e in small]]:
        frameworks = ["-framework", "CoreFoundation", "-framework", "Security"] if MAC else []
        sh([*cc, drv, work / f"rust-{e}" / "release" / ("libbench_" + e.replace("-small", "") + ".a"), "-o", out / e, *gc, *frameworks, *tail])
    if MAC:
        apple = ["-fobjc-arc", "-framework", "Foundation", "-framework", "CoreGraphics"]
        if "apple-cg" in args.engines:
            sh([*cc, drv, eng / "apple.m", "-o", out / "apple-cg", *apple])
        if "apple-pdfkit" in args.engines:
            # PDFKit asks AppKit for some annotations.
            sh([*cc, "-DPDFKIT", drv, eng / "apple.m", "-o", out / "apple-pdfkit", *apple, "-framework", "PDFKit", "-framework", "AppKit"])


# ---------------------------------------------------------------- files


def fetch(args):
    """Takes `per_source` files of each source: those whose path has the lowest hash, so nobody picks. Files that we have looked at come on top."""
    if args.files:
        files = sorted(p for p in args.files.expanduser().rglob("*") if p.suffix.lower() == ".pdf")
        return [{"name": str(p.relative_to(args.files.expanduser())), "path": str(p), "source": "yours", "set": "new"} for p in files]
    chosen, seen = [], set()
    trees = {}
    for name, (kind, url, commit) in SOURCES.items():
        repo = args.work / "files" / name
        git = ["git", "-C", repo]
        if not repo.exists():
            sh(["git", "init", "-q", repo])
            sh([*git, "remote", "add", "origin", url])
        if subprocess.run([*map(str, git), "cat-file", "-e", commit + "^{commit}"], stderr=subprocess.DEVNULL).returncode:
            sh([*git, "fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", commit])
            sh([*git, "config", "remote.origin.promisor", "true"])
        tree = []
        for line in output([*git, "ls-tree", "-r", "-z", commit]).split("\0"):
            if line.lower().endswith(".pdf"):
                meta, path = line.split("\t", 1)
                if meta.startswith("100"):
                    tree.append((meta.split()[2], path))
        trees[name] = tree
        if kind == "seen":
            seen |= {blob for blob, _ in tree}
    looked_at = {line.split()[0] for line in (HERE / "looked-at.txt").read_text().splitlines() if line and line[0] != "#"}
    taken = set()
    for name, (kind, _, commit) in SOURCES.items():
        order = sorted(trees[name], key=lambda t: hashlib.sha256(f"{args.seed}/{name}/{t[1]}".encode()).hexdigest())
        picked = {"new": [], "seen": []}
        for blob, path in order:
            if blob in taken or (kind == "new" and blob in seen):
                continue
            group = picked["seen" if blob in looked_at else kind]
            if args.per_source and len(group) == args.per_source:
                continue
            taken.add(blob)
            group.append((blob, path))
        mine = [(kind, *file) for kind, group in picked.items() for file in group]
        repo = args.work / "files" / name
        missing = [p for _, _, p in mine if not (repo / p).exists()]
        if missing:
            sh(["git", "-C", repo, "checkout", "-q", commit, "--", *missing])
        chosen += [{"name": f"{name}/{p}", "path": str(repo / p), "source": name, "set": k, "blob": b} for k, b, p in mine]
        print(f"{name}: {len(mine)} of {len(trees[name])} files")
    return chosen


# ---------------------------------------------------------------- running


def warm_file(args):
    """What an engine draws before the timing of a warm start."""
    repo, name = args.work / "files/pdfjs", "test/pdfs/tracemonkey.pdf"
    if not repo.exists():
        sh(["git", "init", "-q", repo])
        sh(["git", "-C", repo, "remote", "add", "origin", SOURCES["pdfjs"][1]])
        sh(["git", "-C", repo, "fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", SOURCES["pdfjs"][2]])
        sh(["git", "-C", repo, "config", "remote.origin.promisor", "true"])
    if not (repo / name).exists():
        sh(["git", "-C", repo, "checkout", "-q", SOURCES["pdfjs"][2], "--", name])
    return repo / name


class PdfJs:
    """One Node process that opens a new tab for every request."""

    def __init__(self, args):
        self.args, self.proc = args, None

    def ask(self, **request):
        if self.proc is None or self.proc.poll() is not None:
            self.proc = subprocess.Popen(["node", str(HERE / "pdfjs/bench.mjs"), str(warm_file(self.args))], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
            self.browser = json.loads(self.proc.stdout.readline())["browser"]
        self.proc.stdin.write(json.dumps({"timeout": self.args.timeout, **request}) + "\n")
        self.proc.stdin.flush()
        line = self.proc.stdout.readline()
        return json.loads(line) if line else {"ok": False, "why": "crash"}

    def close(self):
        if self.proc:
            self.proc.stdin.close()
            self.proc.wait()


def drive(args, engine, *words):
    cmd = [str(args.work / "bin" / engine), *map(str, words)]
    try:
        r = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=args.timeout, env=PLAIN)
    except subprocess.TimeoutExpired:
        return {"ok": False, "why": "timeout"}
    try:
        return json.loads(r.stdout.decode("utf-8", "replace").strip().splitlines()[-1])
    except (IndexError, ValueError):
        return {"ok": False, "why": f"crash ({r.returncode})"}


def picture(path):
    """The mean color of each block of a picture."""
    import numpy as np
    from PIL import Image
    Image.MAX_IMAGE_PIXELS = None
    with Image.open(path) as im:
        a = np.asarray(im.convert("RGB"))
    h, w = a.shape[:2]
    a = np.pad(a, ((0, -h % BLOCK), (0, -w % BLOCK), (0, 0)), mode="edge")
    rows = np.add.reduceat(a.astype(np.uint32), np.arange(0, a.shape[0], BLOCK), axis=0)
    return (w, h), np.add.reduceat(rows, np.arange(0, a.shape[1], BLOCK), axis=1) / (BLOCK * BLOCK)


def distance(a, b):
    """The share of blocks with ink in either picture whose color differs; 1 when the sizes do."""
    import numpy as np
    (wa, ha), pa = a
    (wb, hb), pb = b
    if abs(wa - wb) > 2 or abs(ha - hb) > 2:
        return 1.0
    h, w = min(pa.shape[0], pb.shape[0]), min(pa.shape[1], pb.shape[1])
    pa, pb = pa[:h, :w], pb[:h, :w]
    ink = ((pa < 250) | (pb < 250)).any(axis=2)
    off = (np.abs(pa - pb) > LEVELS).any(axis=2)
    # A few blocks of a nearly empty page are not a share of anything.
    return float(off.sum() / max(ink.sum(), 100))


def check_file(args, js, file):
    """Draws up to four pages with every engine and measures how far each pair of pictures is apart."""
    with tempfile.TemporaryDirectory(dir=args.work) as tmp:
        tmp = pathlib.Path(tmp)
        counts, answers = {}, {}
        for e in args.engines:
            (tmp / e).mkdir()
        # The page count is what most engines say; one that disagrees just misses pages.
        for e in args.engines:
            if e == "pdfjs":
                continue
            r = drive(args, e, "check", file["path"], args.scale, "1", tmp / e)
            answers[e], counts[e] = r, r.get("pages", 0) if r.get("ok") else 0
        pages = collections.Counter(c for c in counts.values() if c).most_common(1)
        n = min(pages[0][0], args.max_pages) if pages else 1
        more = sorted({1 + (n - 1) * i // 3 for i in range(4)} - {1})
        if more:
            for e in args.engines:
                if e != "pdfjs" and counts[e]:
                    r = drive(args, e, "check", file["path"], args.scale, ",".join(map(str, more)), tmp / e)
                    if r.get("ok"):
                        answers[e]["drawn"].update(r["drawn"])
        if "pdfjs" in args.engines:
            with args.lock:
                answers["pdfjs"] = js.ask(mode="check", file=file["path"], scale=args.scale, pages=[1, *more], dir=str(tmp / "pdfjs"))
            counts["pdfjs"] = answers["pdfjs"].get("pages", 0) if answers["pdfjs"].get("ok") else 0
        result = {"pages": pages[0][0] if pages else 0, "checked": [1, *more], "counts": counts, "why": {e: r["why"] for e, r in answers.items() if not r.get("ok")},
                  "hash": {e: r.get("drawn", {}).get("1") for e, r in answers.items() if r.get("ok")}, "distances": {}}
        for page in [1, *more]:
            got = {}
            for e in args.engines:
                path = tmp / e / f"{page}.{'png' if e == 'pdfjs' else 'ppm'}"
                if path.exists():
                    try:
                        got[e] = picture(path)
                    except Exception:
                        pass
            result["distances"][str(page)] = {f"{a} {b}": round(distance(got[a], got[b]), 5) for a, b in itertools.combinations(got, 2)}
        return result


def check(args, files):
    import threading
    args.lock = threading.Lock()
    js = PdfJs(args)
    done = 0
    with concurrent.futures.ThreadPoolExecutor(max(1, os.cpu_count() - 1)) as pool:
        jobs = {f["name"]: pool.submit(check_file, args, js, f) for f in files}
        out = {}
        for name, job in jobs.items():
            out[name] = job.result()
            done += 1
            print(f"\rchecked {done} of {len(files)} files", end="", flush=True)
    print()
    js.close()
    return out


class Journal:
    """What a run has measured so far, one line each beside the results, so that a stopped run can go on. The first line says what is run."""

    def __init__(self, args, results):
        self.path = args.out.with_suffix(".partial.jsonl")
        plan = {k: results[k] for k in ("machine", "engines", "settings", "versions")} | {"files": [f["blob"] if "blob" in f else f["name"] for f in results["files"]]}
        plan["programs"] = {e: hashlib.sha256((args.work / "bin" / e).read_bytes()).hexdigest() for e in args.engines if e != "pdfjs"}
        plan = json.loads(json.dumps(plan))
        self.checks, self.timed, self.loads, self.during, self.spent = None, {}, [], [], 0
        lines = self.path.read_text().splitlines(keepends=True) if self.path.exists() else []
        if lines and lines[-1][-1] != "\n":  # stopped while it was writing
            lines.pop()
            self.path.write_text("".join(lines))
        if lines:
            first, *rest = map(json.loads, lines)
            if first["plan"] != plan:
                sys.exit(f"{self.path} is from another run: other files, settings or programs. Delete it to start over.")
            results["date"] = first["date"]
            for line in rest:
                if "checks" in line:
                    self.checks = line["checks"]
                elif "load" in line:
                    self.loads.append(line["load"])
                else:
                    self.timed[line["round"], line["file"]] = line["samples"]
                    self.spent += line["seconds"]
                    self.during.append(line["during"])
            print(f"going on with {self.path}: {len(self.timed)} of {args.rounds * len(results['files'])} timed")
        else:
            self.write(date=results["date"], plan=plan)

    def write(self, **line):
        with self.path.open("a") as f:
            f.write(json.dumps(line) + "\n")


def time_all(args, files, results, journal):
    js, other = PdfJs(args), warm_file(args)
    timed = {f["name"]: {e: {"page": [], "warm": [], "doc": [], "docs": []} for e in args.engines} for f in files}
    total = args.rounds * len(files)
    # What else the machine was doing at each start, once the check's own work has worn off.
    load = os.getloadavg()[0]
    journal.write(load=load)
    results["loads"] = [*journal.loads, load]
    results["during"] = journal.during
    dead = set()
    begin, done, rounds = time.time(), 0, 0
    # Rounds go over all the files, so a slow spell of the machine falls on everyone and shows in the spread.
    for r in range(args.rounds):
        # The time limit only decides whether a whole round is started, and never looks at a result.
        spent = journal.spent + time.time() - begin
        if args.minutes and r >= 3 and spent * (r + 1) / r > args.minutes * 60:
            break
        for i, f in enumerate(files):
            samples = journal.timed.get((r, f["name"]))
            if samples is None:
                start = time.time()
                samples = time_file(args, js, other, f, r, {e for e in args.engines if (f["name"], e) in dead})
                during = os.getloadavg()[0]
                results["during"].append(during)
                journal.write(round=r, file=f["name"], seconds=time.time() - start, during=during, samples=samples)
                done += 1
                left = (time.time() - begin) / done * (total - (r * len(files) + i + 1))
                print(f"\rtimed {r * len(files) + i + 1} of {total}, {left / 60:.0f} minutes left ", end="", flush=True)
            for e, measures in samples.items():
                for measure, sample in measures.items():
                    timed[f["name"]][e][measure].append(sample)
                # What fails or takes too long once is not tried again.
                if not measures["page"]["ok"] or not measures["doc"]["ok"]:
                    dead.add((f["name"], e))
        rounds = r + 1
    results["planned_rounds"], results["settings"]["rounds"] = args.rounds, rounds
    print()
    results["browser"] = getattr(js, "browser", None)
    js.close()
    return timed


def time_file(args, js, other, f, r, dead):
    """One round of one file: every measure of every engine that has not failed on it, the engines in random order."""
    order = args.engines[:]
    random.Random(f"{args.seed}/{r}/{f['name']}").shuffle(order)
    out = {}
    for e in order:
        if e in dead:
            continue
        if e == "pdfjs":
            page = js.ask(mode="page", file=f["path"], scale=args.scale, redraws=args.redraws)
            doc = js.ask(mode="doc", file=f["path"], scale=args.scale, limit=args.max_pages) if page["ok"] else page
        else:
            page = drive(args, e, "page", f["path"], args.scale, args.redraws)
            doc = drive(args, e, "doc", f["path"], args.scale, 1, args.max_pages) if page["ok"] else page
        # pdf.js is always warm.
        warm = page if e == "pdfjs" or not page["ok"] else drive(args, e, "warm", f["path"], args.scale, other)
        out[e] = {"page": page, "warm": warm, "doc": doc}
        if e != "pdfjs" and page["ok"] and doc["ok"] and doc["pages"] > 1:
            out[e]["docs"] = drive(args, e, "doc", f["path"], args.scale, args.workers, args.max_pages)
    return out


# ---------------------------------------------------------------- size


def libraries(path):
    """The shared libraries a program needs, without the system's own."""
    found, todo = {}, [pathlib.Path(path)]
    if not MAC:
        for line in output(["ldd", path]).splitlines():
            target = line.split("=>")[-1].split("(")[0].strip()
            if target.startswith("/") and not target.startswith(("/lib", "/usr/lib", "/lib64")):
                found[pathlib.Path(target).resolve()] = True
        return sorted(found)
    while todo:
        p = todo.pop()
        for line in output(["otool", "-L", p]).splitlines()[1:]:
            name = line.split(" (")[0].strip()
            if name.startswith(("/usr/lib", "/System")):
                continue
            for folder in (p.parent, HERE / "work/pdfium/lib", HERE / "work/env/lib"):
                q = folder / pathlib.Path(name).name
                if q.exists() and q.resolve() not in found and q.resolve() != p.resolve():
                    found[q.resolve()] = True
                    todo.append(q.resolve())
                    break
    return sorted(found)


def stripped(path, whole=True):
    with tempfile.TemporaryDirectory() as tmp:
        copy = pathlib.Path(tmp, "x")
        shutil.copy(path, copy)
        copy.chmod(0o755)
        subprocess.run(["strip", *([] if whole else ["-x"]), str(copy)], stderr=subprocess.DEVNULL, check=False)
        return copy.stat().st_size


def sizes(args):
    base = stripped(args.work / "bin/none")
    out = {"blood-shared": {"program": 0, "libraries": stripped(args.work / "bin/blood-shared", False), "names": []}}
    for e in [*args.engines, *[f"{e}-small" for e in ("mupdf", "hayro", "pdfboss") if e in args.engines]]:
        if e == "pdfjs":
            root = HERE / "pdfjs/node_modules/pdfjs-dist"
            script = sum((root / "build" / n).stat().st_size for n in ("pdf.min.mjs", "pdf.worker.min.mjs"))
            data = sum(p.stat().st_size for d in ("wasm", "cmaps", "standard_fonts", "iccs") for p in (root / d).iterdir())
            out[e] = {"program": script, "libraries": data, "names": ["wasm, cmaps, standard_fonts, iccs"]}
            continue
        libs = libraries(args.work / "bin" / e)
        out[e] = {"program": stripped(args.work / "bin" / e) - base, "libraries": sum(stripped(p, False) for p in libs), "names": [p.name for p in libs],
                  "own": sum(stripped(p, False) for p in libs if "poppler" in p.name or "pdfium" in p.name)}
    return out


# ---------------------------------------------------------------- report


def judge(check, engines, limit=CORRECT):
    """Which engines draw a checked page right: those whose picture agrees with that of two other families."""
    right = {}
    for page, distances in check["distances"].items():
        friends = collections.defaultdict(set)
        for pair, d in distances.items():
            a, b = pair.split()
            if d <= limit and FAMILY[a] != FAMILY[b]:
                friends[a].add(FAMILY[b])
                friends[b].add(FAMILY[a])
        right[page] = {e for e in engines if len(friends[e]) >= 2}
    return right


def machine():
    info = {"system": platform.platform(), "cores": os.cpu_count()}
    try:
        if MAC:
            info["cpu"] = output(["sysctl", "-n", "machdep.cpu.brand_string"]).strip()
            info["system"] = "macOS " + platform.mac_ver()[0]
            info["power"] = output(["pmset", "-g", "batt"]).splitlines()[0]
        else:
            info["cpu"] = next(l.split(":")[1].strip() for l in open("/proc/cpuinfo") if l.startswith("model name"))
            info["virtual machine"] = "hypervisor" in open("/proc/cpuinfo").read()
    except Exception:
        pass
    return info


def quiet(cores):
    """The load up to which a machine counts as doing nothing else."""
    return cores / 16 + 0.5


def mid(values):
    return statistics.median(values)


def geomean(values):
    return math.exp(sum(map(math.log, values)) / len(values))


def interval(ratios):
    """95% of the geometric means when the files are drawn again, with replacement."""
    rng = random.Random(1)
    logs = [math.log(r) for r in ratios]
    means = sorted(sum(rng.choices(logs, k=len(logs))) / len(logs) for _ in range(2000))
    return math.exp(means[50]), math.exp(means[1949])


MEASURES = {
    "open": "Open the file",
    "first": "First draw of page 1",
    "start": "Open and first draw together",
    "warm": "The same in a running program",
    "redraw": "Draw page 1 again",
    "doc": "Whole document, one worker",
    "docs": "Whole document, all workers",
}


def values(results, name, engine):
    """The median over the rounds of each measure, for a file an engine finished."""
    t = results["timed"][name][engine]
    out = {}
    pages = [p for p in t["page"] if p.get("ok")]
    if pages and len(pages) == len(t["page"]):
        out["open"] = mid([p["open"] for p in pages])
        out["first"] = mid([p["first"] for p in pages])
        out["start"] = mid([p["init"] + p["open"] + p["first"] for p in pages])
        warm = [w for w in t.get("warm", []) if w.get("ok")]
        if warm and len(warm) == len(t["warm"]):
            out["warm"] = mid([w["open"] + w["first"] for w in warm])
        if all(p["redraws"] for p in pages):
            out["redraw"] = mid([mid(p["redraws"]) for p in pages])
        if "peak_kb" in pages[0]:
            out["memory"] = mid([p["peak_kb"] for p in pages])
    for key in ("doc", "docs"):
        runs = [d for d in t[key] if d.get("ok") and not d["failed"] and not d["died"]]
        if runs and len(runs) == len(t[key]):
            out[key] = mid([d["ms"] for d in runs])
    return out


def spread(results, engine):
    """How far apart the rounds are: the median file's (slowest - fastest) / middle first draw."""
    out = []
    for t in results["timed"].values():
        v = [p["first"] for p in t[engine]["page"] if p.get("ok")]
        if len(v) > 1:
            out.append((max(v) - min(v)) / mid(v))
    return mid(out) if out else 0


def ms(v):
    return f"{v:.2f}" if v < 10 else f"{v:.1f}" if v < 100 else f"{v:,.0f}"


def mb(v):
    return f"{v / 1e6:.2f} MB"


def report(args, results):
    engines = results["engines"]
    others = [e for e in engines if e != "blood"]
    checks = results["checks"]
    vals = {f["name"]: {e: values(results, f["name"], e) for e in engines} for f in results["files"]}
    good = {n: judge(c, engines) for n, c in checks.items()}
    # Page 1 has to be right for the page measures, every checked page for the document ones.
    page1 = {n: g.get("1", set()) for n, g in good.items()}
    whole = {n: set.intersection(*g.values()) if g else set() for n, g in good.items()}
    needs = lambda m: whole if m in ("doc", "docs") else page1
    lines = []
    say = lines.append
    s, m = results["settings"], results["machine"]
    loads = results.get("loads") or [results["load"]]
    say("# Benchmark results\n")
    say(f"Written by `bench/run.py`. {results['date']}, {m.get('cpu', '?')}, {m['cores']} cores, {m['system']}"
        + (", a virtual machine" if m.get("virtual machine") else "") + f". {len(results['files'])} files, {s['scale']} pixels per point, {s['rounds']} rounds. "
        f"The machine's load just before was {loads[0]:.1f}. Engine versions: " + ", ".join(results["versions"].values()) + ".\n")
    if s["rounds"] < results.get("planned_rounds", 0):
        say(f"{results['planned_rounds']} rounds were planned. The time limit set before the start, {s['minutes']:g} minutes, left room for {s['rounds']}.\n")
    if len(loads) > 1:
        say(f"The timing was stopped and went on later, with a load of " + ", ".join(f"{v:.1f}" for v in loads[1:]) + " just before.\n")
    during = results.get("during")
    if during:
        say(f"While it ran, its own work included, the load was {mid(during):.1f} in the middle and {max(during):.1f} at most.\n")
    # The benchmark itself never keeps more than its workers busy, so a higher load is somebody else's.
    if max(loads) > quiet(m["cores"]) or during and max(during) > s["workers"] + quiet(m["cores"]):
        say("**The machine was busy with something else, so these numbers are not for quoting.**\n")
    say("How it is measured, and what is wrong with it, is in [README.md](README.md). Every ratio below is the other engine's time divided by ours: "
        "above 1 we are faster, below 1 we are slower.\n")

    for kind, title in (("new", "Files we never tuned on"), ("seen", "Files we tuned on or have looked at")):
        names = [f["name"] for f in results["files"] if f["set"] == kind]
        if not names:
            continue
        say(f"## {title} ({len(names)})\n")
        say("Geometric mean of the ratios over the files that both engines draw right, with a 95% interval, and in how many files we are faster.\n")
        shown = [k for k in MEASURES if any(k in vals[n]["blood"] for n in names)]
        say("| Against | " + " | ".join(MEASURES[k] for k in shown) + " |")
        say("| --- |" + " --- |" * len(shown))
        for e in others:
            row = []
            for k in shown:
                right = needs(k)
                r = [vals[n][e][k] / vals[n]["blood"][k] for n in names if {e, "blood"} <= right[n] and k in vals[n][e] and k in vals[n]["blood"] and vals[n]["blood"][k] > 0 and vals[n][e][k] > 0]
                if len(r) < 5:
                    row.append("–")
                    continue
                lo, hi = interval(r)
                row.append(f"{geomean(r):.2f} ({lo:.2f}–{hi:.2f}), {sum(x > 1 for x in r)} of {len(r)}")
            say(f"| {NAMES[e]} | " + " | ".join(row) + " |")
        say("")
        common = {k: [n for n in names if all(e in needs(k)[n] and k in vals[n][e] for e in engines if k != "docs" or e != "pdfjs")] for k in shown}
        say("Times in ms on the files that every engine draws right: middle file / slowest tenth starts at / sum.\n")
        say("| Engine | " + " | ".join(f"{MEASURES[k]} ({len(common[k])} files)" for k in shown) + " |")
        say("| --- |" + " --- |" * len(shown))
        for e in engines:
            row = []
            for k in shown:
                v = sorted(vals[n][e][k] for n in common[k] if k in vals[n][e])
                row.append(f"{ms(mid(v))} / {ms(v[min(len(v) - 1, int(len(v) * 0.9))])} / {ms(sum(v))}" if v else "–")
            say(f"| {NAMES[e]} | " + " | ".join(row) + " |")
        say("")

    say("## Which engine draws what\n")
    say(f"A page is right when its picture agrees with that of at least two engines of other families. Up to four pages of each file are checked, "
        f"{sum(len(g) for g in good.values())} in all. On {sum(not r for g in good.values() for r in g.values())} of them no three families agree, so nobody is right there.\n")
    say("| Engine | Files opened | Pages right, new files | Pages right, seen files | Odd one out |")
    say("| --- | --- | --- | --- | --- |")
    kinds = {f["name"]: f["set"] for f in results["files"]}
    for e in engines:
        opened = sum(c["counts"].get(e, 0) > 0 for c in checks.values())
        cell = []
        for kind in ("new", "seen"):
            pages = [r for n, g in good.items() if kinds[n] == kind for r in g.values() if r]
            cell.append(f"{sum(e in r for r in pages)} of {len(pages)}" if pages else "–")
        odd = sum(1 for g in good.values() for r in g.values() if len(r) >= len(engines) - 1 and e not in r)
        say(f"| {NAMES[e]} | {opened} of {len(checks)} | {cell[0]} | {cell[1]} | {odd} |")
    say("\n\"Odd one out\" counts the pages that every other engine draws right.\n")
    say(f"Does the limit matter? With pictures allowed to differ in {CORRECT / 2:.1%}, {CORRECT:.0%} or {CORRECT * 2:.0%} of their inked blocks, the ratios for open and first draw together, all files, are:\n")
    say("| Against | " + " | ".join(f"{CORRECT * f:.1%}" for f in (0.5, 1, 2)) + " | Not checked at all |")
    say("| --- | --- | --- | --- | --- |")
    judged = [{n: judge(c, engines, CORRECT * f).get("1", set()) for n, c in checks.items()} for f in (0.5, 1, 2)] + [{n: set(engines) for n in checks}]
    for e in others:
        row = []
        for right in judged:
            r = [vals[n][e]["start"] / vals[n]["blood"]["start"] for n in vals if {e, "blood"} <= right[n] and "start" in vals[n][e] and "start" in vals[n]["blood"]]
            row.append(f"{geomean(r):.2f} ({len(r)})" if r else "–")
        say(f"| {NAMES[e]} | " + " | ".join(row) + " |")

    say("\n## Memory and size\n")
    say("Memory is the most a process holds after opening a file and drawing page 1, the file included, in the middle file and in the largest. Size is what the engine "
        "adds to a stripped program that only opens and draws, plus the shared libraries it brings. Where an engine links statically, code that this program "
        "does not call is left out; a shared library is whole.\n")
    say("| Engine | Memory, middle | Memory, most | Program | Libraries | Sum |")
    say("| --- | --- | --- | --- | --- | --- |")
    common = [n for n in vals if all("memory" in vals[n][e] for e in engines if e != "pdfjs")]
    for e in engines:
        mem = sorted(vals[n][e]["memory"] for n in common if "memory" in vals[n][e])
        size = results["sizes"].get(e)
        cells = [f"{mid(mem) / 1024:.0f} MB", f"{mem[-1] / 1024:.0f} MB"] if mem else ["not measured", "not measured"]
        if e.startswith("apple"):
            cells += ["part of macOS"] * 3
        else:
            own = f" ({mb(size['own'])} its own)" if size.get("own", 0) < size["libraries"] and size.get("own") else ""
            cells += [mb(size["program"]), mb(size["libraries"]) + own if size["libraries"] else "none", mb(size["program"] + size["libraries"])]
        say(f"| {NAMES[e]} | " + " | ".join(cells) + " |")
    if "blood-shared" in results["sizes"]:
        say(f"\nPDFium comes as a whole shared library. Ours, built as one with every function in it, is {mb(results['sizes']['blood-shared']['libraries'])}.")
    light = [(NAMES[e], results["sizes"][f"{e}-small"]["program"]) for e in engines if f"{e}-small" in results["sizes"]]
    if light:
        say("\nOurs carries no fonts and takes them from the system. Without the fonts and character maps they carry, the others weigh: "
            + ", ".join(f"{n} {mb(v)}" for n, v in light) + ". MuPDF is then also without its other formats and JavaScript.")
    say("\n## Spread\n")
    say("The middle file's distance between its slowest and fastest round, as a share of the middle one, first draw: "
        + ", ".join(f"{NAMES[e]} {spread(results, e):.0%}" for e in engines) + ".\n")
    if s["rounds"] > 1:
        say("Does one spell of the machine decide it? The ratios for open and first draw together, all files, from each round alone:\n")
        say("| Against | " + " | ".join(f"Round {r + 1}" for r in range(s["rounds"])) + " |")
        say("| --- |" + " --- |" * s["rounds"])
        start = lambda n, e, r: sum(results["timed"][n][e]["page"][r][k] for k in ("init", "open", "first"))
        for e in others:
            both = [n for n in vals if e in page1[n] and "blood" in page1[n] and "start" in vals[n][e] and "start" in vals[n]["blood"]]
            say(f"| {NAMES[e]} | " + " | ".join(f"{geomean([start(n, e, r) / start(n, 'blood', r) for n in both]):.2f}" if both else "–" for r in range(s["rounds"])) + " |")
        say("")
    moved = [(n, e) for n, t in results["timed"].items() for e in engines if e != "pdfjs"
             for p in t[e]["page"][:1] if p.get("ok") and checks[n]["hash"].get(e) and p["hash"] != checks[n]["hash"][e]]
    say(f"The picture that was timed was the picture that was checked in all but {len(moved)} of {sum(1 for t in results['timed'].values() for e in engines if e != 'pdfjs' and t[e]['page'][0].get('ok'))} cases"
        + (": " + ", ".join(sorted({NAMES[e] for _, e in moved})) if moved else "") + ".\n")

    differ = {e: sum(any(not p.get("redraws_same", True) for p in t[e]["page"]) for t in results["timed"].values()) for e in engines}
    differ = [f"{NAMES[e]} in {n} files" for e, n in differ.items() if n]
    say("Drawn again, a page should look the same. It was not the same to the last bit for: " + (", ".join(differ) or "nobody") + ".\n")

    say("## Where we lose\n")
    for k in ("start", "warm", "redraw", "doc"):
        lost = []
        for n in vals:
            ours = vals[n]["blood"].get(k)
            rivals = [(vals[n][e][k], e) for e in others if k in vals[n][e] and e in needs(k)[n]]
            if ours and rivals and "blood" in needs(k)[n]:
                best, e = min(rivals)
                if best < ours:
                    lost.append((ours / best, n, ours, best, e))
        lost.sort(reverse=True)
        fair = sum(1 for n in vals if k in vals[n]["blood"] and "blood" in needs(k)[n])
        say(f"{MEASURES[k]}: someone beats us in {len(lost)} of the {fair} files we draw right. The worst:\n")
        say("| File | Ours | Best | By |")
        say("| --- | --- | --- | --- |")
        for ratio, n, ours, best, e in lost[:15]:
            say(f"| `{n}` | {ms(ours)} ms | {ms(best)} ms, {NAMES[e]} | {ratio:.1f}x |")
        say("")
    say("Pages that at least three families draw alike and we don't:\n")
    wrong = [f"`{n}` page {p}" for n, g in good.items() for p, r in g.items() if r and "blood" not in r]
    say((", ".join(wrong) or "none") + ".\n")

    say("## Every file\n")
    say("Open and first draw together, in ms. ✗ means a wrong picture, and a word means that there is no time.\n")
    say("| File | " + " | ".join(NAMES[e].strip("*") for e in engines) + " |")
    say("| --- |" + " --- |" * len(engines))
    for f in results["files"]:
        n = f["name"]
        row = []
        for e in engines:
            v = vals[n][e].get("start")
            if v is None:
                bad = [p for p in results["timed"][n][e]["page"] if not p.get("ok")]
                row.append(bad[0]["why"] if bad else "–")
            else:
                row.append(ms(v) + ("" if e in page1[n] else " ✗"))
        say(f"| `{n}` | " + " | ".join(row) + " |")
    args.out.with_suffix(".md").write_text("\n".join(lines) + "\n")
    print("wrote", args.out.with_suffix(".md"))


# ---------------------------------------------------------------- main


def save(args, results):
    """Without the paths, which say things about the machine that nobody needs."""
    files = [{k: v for k, v in f.items() if k != "path"} for f in results["files"]]
    args.out.write_text(json.dumps({**results, "files": files}))


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("step", nargs="?", default="all", choices=["all", "setup", "fetch", "check", "time", "report"])
    p.add_argument("--work", type=pathlib.Path, default=HERE / "work")
    p.add_argument("--out", type=pathlib.Path, help="results.json; the report goes beside it")
    p.add_argument("--engines", default=",".join(ENGINES))
    p.add_argument("--files", type=pathlib.Path, help="a folder with PDFs of your own, instead of the pinned sources")
    p.add_argument("--per-source", type=int, default=25, help="0 takes every file")
    p.add_argument("--seed", default="blood-pdf")  # The former name: it decides which files are drawn.
    p.add_argument("--rounds", type=int, default=5)
    p.add_argument("--minutes", type=float, default=0, help="start no round after the third that would not end within this time")
    p.add_argument("--redraws", type=int, default=5)
    p.add_argument("--scale", type=float, default=2.0)
    p.add_argument("--max-pages", type=int, default=50, help="of a document")
    p.add_argument("--workers", type=int, default=min(8, os.cpu_count()))
    p.add_argument("--timeout", type=float, default=60)
    args = p.parse_args()
    args.work = args.work.resolve()
    args.out = args.out or args.work / "results.json"
    args.engines = args.engines.split(",")
    if "blood" not in args.engines or set(args.engines) - {*ENGINES, *EXTRA}:
        p.error("--engines takes blood and any of " + ", ".join(ENGINES + EXTRA))
    if args.step in ("all", "setup"):
        setup(args)
    if args.step == "setup":
        return
    # Comparing pictures takes numpy and Pillow, which the environment that setup made has.
    python = args.work / "env/bin/python"
    if python.exists() and pathlib.Path(sys.prefix).resolve() != (args.work / "env").resolve():
        rest = [a for a in sys.argv[1:] if a != "all"]
        step = [] if args.step == "all" else [args.step]
        rest = [a for a in rest if a != args.step]
        if args.step == "all":
            step = ["time"]
        os.execv(python, [str(python), str(HERE / "run.py"), *step, *rest])
    if args.step == "report":
        return report(args, json.loads(args.out.read_text()))
    files = fetch(args)
    if args.step == "fetch":
        return
    if not files:
        sys.exit("no PDF files")
    results = {
        "date": time.strftime("%Y-%m-%d"), "machine": machine(), "engines": args.engines, "files": files,
        "settings": {k: getattr(args, k) for k in ("per_source", "seed", "rounds", "redraws", "scale", "max_pages", "workers", "timeout", "minutes")},
        "versions": {e: output([args.work / "bin" / e, "version"]).strip() for e in args.engines if e != "pdfjs"},
    }
    journal = Journal(args, results) if args.step != "check" else None
    results["checks"] = journal.checks if journal and journal.checks else check(args, files)
    save(args, results)
    if args.step == "check":
        return
    if not journal.checks:
        journal.write(checks=results["checks"])
        # Let the machine calm down after the check, which uses every core. If something else keeps it busy, the report says so.
        time.sleep(90)
        until = time.time() + 30 * 60
        while os.getloadavg()[0] > quiet(os.cpu_count()) and time.time() < until:
            time.sleep(10)
    results["timed"] = time_all(args, files, results, journal)
    if "pdfjs" in args.engines:
        results["versions"]["pdfjs"] = "pdf.js " + json.loads((HERE / "pdfjs/node_modules/pdfjs-dist/package.json").read_text())["version"] + f" in Chromium {results['browser']}"
    results["sizes"] = sizes(args)
    save(args, results)
    journal.path.unlink()
    report(args, results)


if __name__ == "__main__":
    main()
