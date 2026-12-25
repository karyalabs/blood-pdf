//! Builds the Blood `pdfrender` package as a static library and links it.
//! Needs `blood` on PATH (or BLOOD set to its path) and Clang 16+.
use std::{env, path::PathBuf, process::Command};

fn main() {
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("..");
    let blood = env::var("BLOOD").unwrap_or_else(|_| "blood".into());
    let lib = out.join("libpdfrender.a");
    // The library with signatures is two packages; the name they share stands for both.
    let signatures = env::var_os("CARGO_FEATURE_SIGNATURES").is_some();
    let status = Command::new(&blood)
        .current_dir(&root)
        .args(["build", if signatures { "pdfrender.cabi" } else { "pdfrender" }, "--emit", "staticlib", "-o"])
        .arg(&lib)
        // Leaves out where in the source each check stands: only a trap's message uses it, and it takes a quarter of a megabyte.
        .args((env::var("PROFILE").unwrap() == "release").then_some("--strip-blame"))
        .status()
        .expect("could not run `blood`; install it from https://github.com/anomalyco/blood");
    assert!(status.success(), "blood build pdfrender failed");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=pdfrender");
    for dir in ["render", "font", "script", "sign", "signlib"] {
        println!("cargo:rerun-if-changed={}", root.join(dir).display());
    }
    println!("cargo:rerun-if-env-changed=BLOOD");
}
