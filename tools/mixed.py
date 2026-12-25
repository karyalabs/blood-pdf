#!/usr/bin/env python3
"""Checks what taking rarely run code from a build for size (rust/mix.rs) does to results and speed.

    python3 tools/mixed.py                # all PDFs in corpus/
    python3 tools/mixed.py FOLDER         # those in FOLDER

Builds rust/examples/same.rs with and without it, runs both on page 1 of each file in turns, and says which files come out different, and how
the times compare. Takes about two minutes for the corpus. Nothing else should run meanwhile.
"""
import concurrent.futures, math, os, pathlib, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
STEPS = ["open", "first draw", "draw again", "text"]


def build(mix):
    # One after the other: Blood stops a build when another one of the same source starts.
    target = ROOT / f"rust/target/mixed-{mix}"
    env = os.environ | {"BLOOD_PDF_MIX": mix, "CARGO_TARGET_DIR": str(target)}
    subprocess.run(["cargo", "build", "--release", "--quiet", "--example", "same"], cwd=ROOT / "rust", env=env, check=True)
    program = target / "release/examples/same"
    print(f"{program.stat().st_size:>9,}  bytes, {'mixed' if mix == '1' else 'all for speed'}")
    return program


def run(program, file):
    try:
        out = subprocess.run([program, file], capture_output=True, text=True, timeout=60)
    except subprocess.TimeoutExpired:
        return "timeout", None
    parts = out.stdout.rstrip("\n").split("\t")
    if out.returncode or len(parts) != 3:
        return f"stopped with {out.returncode}", None
    return parts[1], [float(t) for t in parts[2].split()]


def main():
    folder = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "corpus"
    files = sorted(folder.rglob("*.pdf"))
    programs = [build("0"), build("1")]
    with concurrent.futures.ThreadPoolExecutor(3) as pool:
        rows = list(pool.map(lambda f: (f, [run(p, f) for p in programs * 2]), files))
    different = [f for f, r in rows if len({x[0] for x in r}) > 1]
    print(f"{len(files)} files, {len(different)} different", *different[:20], sep="\n  ")
    # Files that do not open have no times.
    timed = [(f, r) for f, r in rows if all(t and max(t) < 1e9 and min(t) > 0 for _, t in r)]
    worst = []
    print(f"{len(timed)} files timed, in milliseconds:")
    for i, step in enumerate(STEPS):
        pairs = [(min(r[0][1][i], r[2][1][i]), min(r[1][1][i], r[3][1][i]), f) for f, r in timed]
        typical = math.exp(sum(math.log(b / a) for a, b, _ in pairs) / max(len(pairs), 1))
        print(f"  {step:<10}  all for speed {sum(p[0] for p in pairs):8.0f}   mixed {sum(p[1] for p in pairs):8.0f}   typical file x{typical:.3f}")
        worst += [(b - a, step, a, b, f.name) for a, b, f in pairs]
    print("most lost:")
    for lost, step, a, b, name in sorted(worst, reverse=True)[:12]:
        print(f"  {name}, {step}: {a:.2f} to {b:.2f}")
    sys.exit(bool(different))


main()
