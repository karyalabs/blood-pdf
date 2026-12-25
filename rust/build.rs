//! Builds the Blood `pdfrender` package as a static library and links it.
//! Needs `blood` on PATH (or BLOOD set to its path) and Clang 16+.
use std::{env, fs, path::{Path, PathBuf}, process::Command};

/// The packages that go into the engine.
const PACKAGES: [&str; 3] = ["render", "font", "script"];

/// Cargo features, and the functions of `render/parts.blood` they stand for.
const PARTS: [(&str, &str); 4] = [
    ("JPEG2000", "has_jpeg2000"),
    ("JBIG2", "has_jbig2"),
    ("BROTLI", "has_brotli"),
    ("EAST_ASIAN", "has_east_asian"),
];

/// Copies the engine's source to `to`, without the parts named in `left_out`.
fn copy_without(root: &Path, to: &Path, left_out: &[&str]) {
    let copy = |from: PathBuf, to: PathBuf| {
        let text = fs::read_to_string(&from).unwrap();
        let text = if from.ends_with("render/parts.blood") {
            left_out.iter().fold(text, |text, part| {
                let (on, off) = (format!("fn {part}() -> bool {{ true }}"), format!("fn {part}() -> bool {{ false }}"));
                assert!(text.contains(&on), "render/parts.blood has no {part}");
                text.replace(&on, &off)
            })
        } else {
            text
        };
        fs::write(to, text).unwrap();
    };
    for package in PACKAGES {
        // A file deleted since the last build must not stay.
        let _ = fs::remove_dir_all(to.join(package));
        fs::create_dir_all(to.join(package)).unwrap();
        for file in fs::read_dir(root.join(package)).unwrap() {
            let file = file.unwrap().path();
            if file.extension().is_some_and(|e| e == "blood") { copy(file.clone(), to.join(package).join(file.file_name().unwrap())) }
        }
    }
    let members = PACKAGES.map(|p| format!("\"{p}\"")).join(", ");
    fs::write(to.join("workspace.blood"), format!("Workspace {{\n    members: [{members}]\n}}\n")).unwrap();
}

fn main() {
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("..");
    let blood = env::var("BLOOD").unwrap_or_else(|_| "blood".into());
    let left_out: Vec<&str> = PARTS.iter().filter(|(feature, _)| env::var_os(format!("CARGO_FEATURE_{feature}")).is_none()).map(|(_, part)| *part).collect();
    let source = if left_out.is_empty() { root.clone() } else { out.join("source") };
    if !left_out.is_empty() {
        copy_without(&root, &source, &left_out);
        let locked = Command::new(&blood).current_dir(&source).args(["pkg", "lock"]).status().expect("could not run `blood`");
        assert!(locked.success(), "blood pkg lock failed");
    }
    let lib = out.join("libpdfrender.a");
    let status = Command::new(&blood)
        .current_dir(&source)
        .args(["build", "pdfrender", "--emit", "staticlib", "-o"])
        .arg(&lib)
        // Leaves out where in the source each check stands: only a trap's message uses it, and it takes a quarter of a megabyte.
        .args((env::var("PROFILE").unwrap() == "release").then_some("--strip-blame"))
        .status()
        .expect("could not run `blood`; install it from https://github.com/anomalyco/blood");
    assert!(status.success(), "blood build pdfrender failed");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=pdfrender");
    for dir in PACKAGES {
        println!("cargo:rerun-if-changed={}", root.join(dir).display());
    }
    println!("cargo:rerun-if-env-changed=BLOOD");
}
