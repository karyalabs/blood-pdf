#!/usr/bin/env python3
"""Runs the RSA of sign/rsa.blood, or that of native/src/sign/crypto.rs, against the Wycheproof test vectors.

    python3 tools/wycheproof.py [native]

Fetches them, writes them into a test that git ignores, and runs that. For native/ it hands them to a test of its own.
"""
import json, os, pathlib, subprocess, sys, tempfile, urllib.request

COMMIT = "cb2308fa39a7451e03405ef4796d62dc9924d82d"
SOURCE = "https://raw.githubusercontent.com/C2SP/wycheproof/{}/testvectors_v1/{}_test.json"
FILES = [
    "rsa_signature_2048_sha256", "rsa_signature_3072_sha384", "rsa_signature_4096_sha512", "rsa_pss_2048_sha1_mgf1_20",
    "rsa_pss_2048_sha256_mgf1_0", "rsa_pss_2048_sha256_mgf1_32", "rsa_pss_4096_sha512_mgf1_32", "rsa_pss_misc",
]
HASHES = {"SHA-1": "Sha1", "SHA-256": "Sha256", "SHA-384": "Sha384", "SHA-512": "Sha512"}
OUT = pathlib.Path(__file__).resolve().parent.parent / "sign" / "wycheproof_generated_tests.blood"

TEST = '''namespace pdfsign

priv fn wy_bytes(s: str) -> Vec<u8> {
    let out: Vec<u8> = []
    for i in 0..(s.len() / 2) { out.push((wy_digit(s.byte(i * 2)) << 4) | wy_digit(s.byte(i * 2 + 1))) }
    out
}

priv fn wy_digit(c: u8) -> u8 { if c <= '9' { c - '0' } else { c - 'a' + 10 } }

priv fn wy_hash(s: str) -> Hash { match s { "Sha1" => .Sha1, "Sha256" => .Sha256, "Sha384" => .Sha384, _ => .Sha512 } }

priv fn wy_run(all: str) {
    let k = RsaKey { n: [], e: [] }
    let how: Vec<str> = []
    for line in all.split(";") {
        let p = line.split(",")
        if p.len() == 5 { k = RsaKey { n: wy_bytes(p[0]), e: wy_bytes(p[1]) }; how = move p; continue }
        let h = wy_hash(how[2])
        let hashed = digest(h, wy_bytes(p[0]).view_of())
        let sig = wy_bytes(p[1])
        let good = if how[4] == "-" { (try k.verify(h, hashed.view_of(), sig.view_of())).ok() ?? false }
            else { (try k.verify_pss(h, wy_hash(how[3]), std.num.parse_u64(how[4]) ?? 0, hashed.view_of(), sig.view_of())).ok() ?? false }
        let want = p[2] == "1"
        if good != want { let which = p[3].clone(); dbg(which) }
        assert good == want
    }
}
'''


def main():
    out, plain, total = [TEST], [], 0
    for name in FILES:
        with urllib.request.urlopen(SOURCE.format(COMMIT, name)) as r:
            data = json.load(r)
        lines, count = [], 0
        for g in data["testGroups"]:
            key = g["publicKey"]
            if g["sha"] not in HASHES or g.get("mgfSha", "SHA-1") not in HASHES:
                continue
            strip = lambda s: s[2:] if s.startswith("00") else s
            pss = "sLen" in g
            lines.append(",".join([strip(key["modulus"]), strip(key["publicExponent"]), HASHES[g["sha"]], HASHES[g["mgfSha"]] if pss else "-", str(g["sLen"]) if pss else "-"]))
            for t in g["tests"]:
                # "acceptable" is a digest without the NULL that belongs there. It is refused.
                lines.append(",".join([t["msg"], t["sig"], "1" if t["result"] == "valid" else "0", f"{name} {t['tcId']}"]))
                count += 1
        plain += lines
        out.append(f'test "wycheproof {name}" {{ wy_run("{";".join(lines)}") }}\n')
        total += count
    print(total, "vectors", flush=True)
    if sys.argv[1:] == ["native"]:
        with tempfile.NamedTemporaryFile("w", suffix=".txt") as f:
            f.write("\n".join(plain))
            f.flush()
            command = ["cargo", "test", "--release", "--features", "signatures", "--lib", "wycheproof", "--", "--ignored"]
            raise SystemExit(subprocess.run(command, cwd=OUT.parent.parent / "native", env=os.environ | {"WYCHEPROOF": f.name}).returncode)
    OUT.write_text("\n".join(out))
    raise SystemExit(subprocess.run(["blood", "test", "-k", "wycheproof"], cwd=OUT.parent.parent).returncode)


if __name__ == "__main__":
    main()
