#!/usr/bin/env python3
"""Puts hayro's crates that `native/` uses in `native/vendor`, with the patches that are here applied. Run it once before building.

They depend on each other by path, so that all use the patched ones, whatever workspace this is part of."""
import hashlib, pathlib, shutil, subprocess, tarfile, tempfile, urllib.request

HERE = pathlib.Path(__file__).resolve().parent
CRATES = {
    "hayro-font-0.6.0": "7280853684e279fa21a972f6d7da39df7a4833a055c27fa5af95412b721a6c08",
    "hayro-interpret-0.10.0": "dfbe7770c59913e595be4ac3b3b05b1330d3dd9a36506f79aa38f6d42bf87d5b",
    "hayro-syntax-0.10.0": "c55fe29b7de834c2dd0f248c06ac6f2d67e6943ddfecfc409bdba7d58fdc4f9e",
}

for full, sha in CRATES.items():
    name = full.rsplit("-", 1)[0]
    url = f"https://static.crates.io/crates/{name}/{full}.crate"
    data = urllib.request.urlopen(url).read()
    if hashlib.sha256(data).hexdigest() != sha:
        raise SystemExit(f"{url} is not the file this was written for")
    to = HERE / "vendor" / name
    with tempfile.TemporaryDirectory() as tmp:
        crate = pathlib.Path(tmp, "crate.tgz")
        crate.write_bytes(data)
        with tarfile.open(crate) as tar:
            tar.extractall(tmp, filter="data")
        source = pathlib.Path(tmp, full)
        patch = HERE / f"{name}.patch"
        if patch.exists():
            subprocess.run(["patch", "-p1", "-s", "-i", patch], cwd=source, check=True)
        manifest = source / "Cargo.toml"
        # Only the package that is built has a say in this.
        text = manifest.read_text().replace('resolver = "2"\n', "").replace("[package]\n", "[package]\npublish = false\n", 1)
        for other in CRATES:
            other = other.rsplit("-", 1)[0]
            text = text.replace(f"[dependencies.{other}]\n", f'[dependencies.{other}]\npath = "../{other}"\n')
        manifest.write_text(text)
        shutil.rmtree(to, ignore_errors=True)
        shutil.copytree(source, to)
