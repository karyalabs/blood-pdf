//! Builds the Blood `pdfrender` package as a static library and links it.
//! Needs `blood` on PATH (or BLOOD set to its path) and Clang 16+.
mod mix;

use std::{env, fs, path::{Path, PathBuf}, process::Command};

/// The folders of the packages that go into the engine: `pdfrender` and what it depends on in this repository.
fn packages(root: &Path) -> Vec<String> {
    let quoted = |text: &str| text.split('"').skip(1).step_by(2).map(str::to_owned).collect::<Vec<_>>();
    let workspace = fs::read_to_string(root.join("workspace.blood")).unwrap();
    let all: Vec<(String, String, String)> = quoted(&workspace).into_iter().map(|folder| {
        let about = fs::read_to_string(root.join(&folder).join("package.blood")).unwrap();
        let name = about.lines().find_map(|l| l.trim().strip_prefix("name: \"")).unwrap().trim_end_matches('"').to_owned();
        (name, folder, about)
    }).collect();
    let mut wanted = vec!["pdfrender".to_owned()];
    let mut folders = Vec::new();
    while let Some(name) = wanted.pop() {
        let (_, folder, about) = all.iter().find(|p| p.0 == name).unwrap_or_else(|| panic!("no package {name} in the workspace"));
        if folders.contains(folder) { continue }
        folders.push(folder.clone());
        // Those with a source come with Blood.
        wanted.extend(about.lines().filter(|l| l.trim().starts_with("Dep {") && !l.contains("source:")).map(|l| quoted(l).swap_remove(0)));
    }
    folders
}

/// Cargo features, and the functions of `render/parts.blood` they stand for.
const PARTS: [(&str, &str); 4] = [
    ("JPEG2000", "has_jpeg2000"),
    ("JBIG2", "has_jbig2"),
    ("BROTLI", "has_brotli"),
    ("EAST_ASIAN", "has_east_asian"),
];

/// Copies the engine's source to `to`, without the parts named in `left_out`.
fn copy_without(root: &Path, to: &Path, packages: &[String], left_out: &[&str]) {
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
    for package in packages {
        // A file deleted since the last build must not stay.
        let _ = fs::remove_dir_all(to.join(package));
        fs::create_dir_all(to.join(package)).unwrap();
        for file in fs::read_dir(root.join(package)).unwrap() {
            let file = file.unwrap().path();
            if file.extension().is_some_and(|e| e == "blood") { copy(file.clone(), to.join(package).join(file.file_name().unwrap())) }
        }
    }
    let members = packages.iter().map(|p| format!("\"{p}\"")).collect::<Vec<_>>().join(", ");
    fs::write(to.join("workspace.blood"), format!("Workspace {{\n    members: [{members}]\n}}\n")).unwrap();
}

fn main() {
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("..");
    let blood = env::var("BLOOD").unwrap_or_else(|_| "blood".into());
    let packages = packages(&root);
    let left_out: Vec<&str> = PARTS.iter().filter(|(feature, _)| env::var_os(format!("CARGO_FEATURE_{feature}")).is_none()).map(|(_, part)| *part).collect();
    let source = if left_out.is_empty() { root.clone() } else { out.join("source") };
    if !left_out.is_empty() {
        copy_without(&root, &source, &packages, &left_out);
        let locked = Command::new(&blood).current_dir(&source).args(["pkg", "lock"]).status().expect("could not run `blood`");
        assert!(locked.success(), "blood pkg lock failed");
    }
    let lib = out.join("libpdfrender.a");
    let release = env::var("PROFILE").unwrap() == "release";
    let build = |lib: &Path, extra: &[&str]| {
        let status = Command::new(&blood)
            .current_dir(&source)
            .args(["build", "pdfrender", "--emit", "staticlib", "-o"])
            .arg(lib)
            // Leaves out where in the source each check stands: only a trap's message uses it, and it takes a quarter of a megabyte.
            .args(release.then_some("--strip-blame"))
            .args(extra)
            .status()
            .expect("could not run `blood`; install it from https://github.com/anomalyco/blood");
        assert!(status.success(), "blood build pdfrender failed");
    };
    build(&lib, &[]);
    // Functions that take next to no time come from a second build, for size. BLOOD_PDF_MIX=0 leaves everything built for speed.
    println!("cargo:rerun-if-env-changed=BLOOD_PDF_MIX");
    if release && env::var("CARGO_CFG_TARGET_OS").unwrap() == "linux" && env::var("BLOOD_PDF_MIX").map_or(true, |v| v != "0") {
        let small = out.join("libsmall.a");
        build(&small, &["--opt", "z"]);
        let mixed = mix::mix(&fs::read(&lib).unwrap(), &fs::read(&small).unwrap(), include_str!("cold.txt"));
        match mixed {
            Some(mixed) => fs::write(&lib, mixed).unwrap(),
            None => println!("cargo:warning=could not mix the two builds of the engine, so it is larger than it could be"),
        }
        fs::remove_file(small).unwrap();
    }
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=pdfrender");
    for dir in &packages {
        println!("cargo:rerun-if-changed={}", root.join(dir).display());
    }
    for file in ["build.rs", "mix.rs", "cold.txt"] { println!("cargo:rerun-if-changed={file}") }
    println!("cargo:rerun-if-env-changed=BLOOD");
}
