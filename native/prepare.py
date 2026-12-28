#!/usr/bin/env python3
"""Puts hayro-interpret 0.10.0, with `hayro-interpret.patch` applied, in `native/vendor`. Run it once before building."""
import hashlib, pathlib, shutil, subprocess, tarfile, tempfile, urllib.request

HERE = pathlib.Path(__file__).resolve().parent
URL = "https://static.crates.io/crates/hayro-interpret/hayro-interpret-0.10.0.crate"
SHA = "dfbe7770c59913e595be4ac3b3b05b1330d3dd9a36506f79aa38f6d42bf87d5b"

data = urllib.request.urlopen(URL).read()
if hashlib.sha256(data).hexdigest() != SHA:
    raise SystemExit(f"{URL} is not the file this was written for")
to = HERE / "vendor/hayro-interpret"
with tempfile.TemporaryDirectory() as tmp:
    crate = pathlib.Path(tmp, "crate.tgz")
    crate.write_bytes(data)
    with tarfile.open(crate) as tar:
        tar.extractall(tmp, filter="data")
    source = pathlib.Path(tmp, "hayro-interpret-0.10.0")
    subprocess.run(["patch", "-p1", "-s", "-i", HERE / "hayro-interpret.patch"], cwd=source, check=True)
    shutil.rmtree(to, ignore_errors=True)
    shutil.copytree(source, to)
