//! Links the Blood `pdfrender` package, and builds it first unless `BLOOD_PDF_LIB_DIR` names a folder that has it ready. That folder holds
//! the library itself or, like `bindings/lib`, one folder for each target by Blood's name for it.
//! Building needs `blood` on PATH (or BLOOD set to its path) and Clang 16+. `docs/platforms.md` has what each target needs.
use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

/// Blood's name for a Rust target.
fn blood_target(target: &str) -> &str {
    match target {
        "x86_64-unknown-linux-gnu" => "linux-x64",
        "aarch64-unknown-linux-gnu" => "linux-arm64",
        "aarch64-apple-darwin" => "macos-arm64",
        "x86_64-apple-darwin" => "macos-x64",
        "x86_64-pc-windows-msvc" => "windows-x64",
        "aarch64-pc-windows-msvc" => "windows-arm64",
        "aarch64-linux-android" => "android-arm64",
        "aarch64-apple-ios" => "ios-arm64",
        "aarch64-apple-ios-sim" => "ios-sim-arm64",
        "aarch64-apple-ios-macabi" => "maccatalyst-arm64",
        "x86_64-unknown-linux-musl" | "aarch64-unknown-linux-musl" => target,
        _ => panic!("Blood cannot build for {target}; docs/platforms.md lists the targets"),
    }
}

fn link(dir: &Path, target: &str) {
    println!("cargo:rustc-link-search=native={}", dir.display());
    let is_static = if target.contains("windows") { !dir.join("pdfrender.dll").exists() } else { dir.join("libpdfrender.a").exists() };
    println!("cargo:rustc-link-lib={}=pdfrender", if is_static { "static" } else { "dylib" });
    if is_static && target.contains("windows") {
        for lib in ["synchronization", "bcrypt", "ucrt", "legacy_stdio_definitions"] { println!("cargo:rustc-link-lib=dylib={lib}"); }
    }
}

fn build(out: &Path, root: &Path, target: &str) {
    let name = blood_target(target);
    let mut blood = Command::new(env::var("BLOOD").unwrap_or_else(|_| "blood".into()));
    // Blood makes only shared libraries for these. A script puts the objects in an archive instead, but it can't run on Windows, where an
    // app then has to come with pdfrender.dll.
    let shared_only = matches!(name, "windows-x64" | "windows-arm64" | "android-arm64" | "macos-x64");
    let archive = shared_only && !cfg!(windows);
    if archive {
        let scripts = root.join("tools/platforms");
        let clang = if name == "macos-x64" { scripts.join("macos-x64-cc.sh").into() } else { env::var_os("BLOOD_CC").unwrap_or("clang".into()) };
        blood.env("ARCHIVE_CC", clang).env("BLOOD_CC", scripts.join("archive-cc.sh"));
    }
    let file = match () {
        _ if name.starts_with("windows") && archive => "pdfrender.lib",
        _ if name.starts_with("windows") => "pdfrender.dll",
        _ => "libpdfrender.a",
    };
    let status = blood
        .current_dir(root)
        .args(["build", "pdfrender", "--target", name, "--emit", if shared_only { "cdylib" } else { "staticlib" }, "-o"])
        .arg(out.join(file))
        // Leaves out where in the source each check stands: only a trap's message uses it, and it takes a quarter of a megabyte.
        .args((env::var("PROFILE").unwrap() == "release").then_some("--strip-blame"))
        .status()
        .expect("could not run `blood`; install it from https://github.com/anomalyco/blood, or set BLOOD_PDF_LIB_DIR to a folder with the library");
    assert!(status.success(), "blood build pdfrender failed");
}

fn main() {
    let target = env::var("TARGET").unwrap();
    for name in ["BLOOD_PDF_LIB_DIR", "BLOOD", "BLOOD_CC", "BLOOD_CPU", "MACOSX_DEPLOYMENT_TARGET"] { println!("cargo:rerun-if-env-changed={name}"); }
    if let Some(dir) = env::var_os("BLOOD_PDF_LIB_DIR") {
        let dir = PathBuf::from(dir);
        let own = dir.join(blood_target(&target));
        let dir = if own.is_dir() { own } else { dir };
        println!("cargo:rerun-if-changed={}", dir.display());
        return link(&dir, &target);
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("..");
    build(&out, &root, &target);
    link(&out, &target);
    for dir in ["render", "font", "pdf", "script"] {
        println!("cargo:rerun-if-changed={}", root.join(dir).display());
    }
}
