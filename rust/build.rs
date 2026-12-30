//! Links the Blood `pdfrender` package, and builds it first unless `BLOOD_PDF_LIB_DIR` names a folder that has it ready. That folder holds
//! the library itself or, like `bindings/lib`, one folder for each target by Blood's name for it. A folder `lib` of that kind beside `rust`,
//! as in the archives of a release (`tools/library.sh`), is used without being named.
//! Building needs `blood` on PATH (or BLOOD set to its path) and Clang 16+. `docs/platforms.md` has what each target needs.
mod mix;

use std::{
    env, fs,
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

/// The Android NDK's clang, which has llvm-ar beside it.
fn ndk_clang(name: &str) -> Option<std::ffi::OsString> {
    let ndk = PathBuf::from(env::var_os("ANDROID_NDK_HOME").filter(|_| name == "android-arm64")?);
    let host = ndk.join("toolchains/llvm/prebuilt").read_dir().ok()?.next()?.ok()?.path();
    Some(host.join("bin/clang").into())
}

/// Builds `engine` from `source`, the workspace or a copy of it, for `target`, with the options `extra`. The scripts are in `root`.
fn build(out: &Path, root: &Path, source: &Path, target: &str, engine: &str, extra: &[&str]) {
    let name = blood_target(target);
    let mut blood = Command::new(env::var("BLOOD").unwrap_or_else(|_| "blood".into()));
    // Blood makes only shared libraries for these. A script puts the objects in an archive instead, but it can't run on Windows, where an
    // app then has to come with pdfrender.dll.
    let shared_only = matches!(name, "windows-x64" | "windows-arm64" | "android-arm64" | "macos-x64");
    let archive = shared_only && !cfg!(windows);
    if archive {
        let scripts = root.join("tools/platforms");
        if name == "macos-x64" {
            blood.env("BLOOD_CC", scripts.join("macos-x64-archive-clang")).env("BLOOD_DIRECT_LD", "0");
        } else {
            let clang = env::var_os("BLOOD_CC").or_else(|| ndk_clang(name)).unwrap_or("clang".into());
            blood.env("ARCHIVE_CC", clang).env("BLOOD_CC", scripts.join("archive-cc.sh"));
        }
    }
    let file = match () {
        _ if name.starts_with("windows") && archive => "pdfrender.lib",
        _ if name.starts_with("windows") => "pdfrender.dll",
        _ => "libpdfrender.a",
    };
    let status = blood
        .current_dir(source)
        .args(["build", engine, "--target", name, "--emit", if shared_only { "cdylib" } else { "staticlib" }, "-o"])
        .arg(out.join(file))
        // Leaves out where in the source each check stands: only a trap's message uses it, and it takes a quarter of a megabyte.
        .args((env::var("PROFILE").unwrap() == "release").then_some("--strip-blame"))
        .args(extra)
        .status()
        .expect("could not run `blood`; install it from https://github.com/anomalyco/blood, or set BLOOD_PDF_LIB_DIR to a folder with the library");
    assert!(status.success(), "blood build pdfrender failed");
}

/// The folders of the package `first` and what it depends on in this repository.
fn packages(root: &Path, first: &str) -> Vec<String> {
    let quoted = |text: &str| text.split('"').skip(1).step_by(2).map(str::to_owned).collect::<Vec<_>>();
    let workspace = fs::read_to_string(root.join("workspace.blood")).unwrap();
    let all: Vec<(String, String, String)> = quoted(&workspace).into_iter().map(|folder| {
        let about = fs::read_to_string(root.join(&folder).join("package.blood")).unwrap();
        let name = about.lines().find_map(|l| l.trim().strip_prefix("name: \"")).unwrap().trim_end_matches('"').to_owned();
        (name, folder, about)
    }).collect();
    let mut wanted = vec![first.to_owned()];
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
const PARTS: [(&str, &str); 5] = [
    ("JPEG2000", "has_jpeg2000"),
    ("JBIG2", "has_jbig2"),
    ("BROTLI", "has_brotli"),
    ("EAST_ASIAN", "has_east_asian"),
    ("SCRIPTS", "has_scripts"),
];

/// What stands in for `script/js*.blood` without them. Code that is only never called would stay: functions of one object file share their
/// read-only data, so a linker that keeps one keeps what the others point to.
const NO_SCRIPTS: &str = "namespace script

priv struct Vm { none: bool }

pub fn run_all(mut w: World, source: str) -> bool { run_plain(mut w, source) }
";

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
            let name = file.file_name().unwrap().to_string_lossy().into_owned();
            if package == "script" && name.starts_with("js") && left_out.contains(&"has_scripts") { continue }
            if file.extension().is_some_and(|e| e == "blood") { copy(file.clone(), to.join(package).join(file.file_name().unwrap())) }
        }
    }
    if left_out.contains(&"has_scripts") { fs::write(to.join("script/js.blood"), NO_SCRIPTS).unwrap() }
    let members = packages.iter().map(|p| format!("\"{p}\"")).collect::<Vec<_>>().join(", ");
    fs::write(to.join("workspace.blood"), format!("Workspace {{\n    members: [{members}]\n}}\n")).unwrap();
}

fn main() {
    // Cargo builds the engine in Rust itself.
    if env::var_os("CARGO_FEATURE_BLOOD_ENGINE").is_none() { return println!("cargo:rerun-if-changed=build.rs"); }
    let target = env::var("TARGET").unwrap();
    for name in ["BLOOD_PDF_LIB_DIR", "BLOOD", "BLOOD_CC", "BLOOD_CPU", "ANDROID_NDK_HOME", "MACOSX_DEPLOYMENT_TARGET"] { println!("cargo:rerun-if-env-changed={name}"); }
    if let Some(dir) = env::var_os("BLOOD_PDF_LIB_DIR") {
        let dir = PathBuf::from(dir);
        let own = dir.join(blood_target(&target));
        let dir = if own.is_dir() { own } else { dir };
        println!("cargo:rerun-if-changed={}", dir.display());
        return link(&dir, &target);
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("..");
    let ready = root.join("lib").join(blood_target(&target));
    if ready.is_dir() {
        println!("cargo:rerun-if-changed={}", ready.display());
        return link(&ready, &target);
    }
    // The library with signatures is two packages; the name they share stands for both.
    let signatures = env::var_os("CARGO_FEATURE_SIGNATURES").is_some();
    let packages = packages(&root, if signatures { "pdfrender.cabi.signatures" } else { "pdfrender" });
    let left_out: Vec<&str> = PARTS.iter().filter(|(feature, _)| env::var_os(format!("CARGO_FEATURE_{feature}")).is_none()).map(|(_, part)| *part).collect();
    let source = if left_out.is_empty() { root.clone() } else { out.join("source") };
    if !left_out.is_empty() {
        copy_without(&root, &source, &packages, &left_out);
        let locked = Command::new(env::var("BLOOD").unwrap_or_else(|_| "blood".into())).current_dir(&source).args(["pkg", "lock"]).status().expect("could not run `blood`");
        assert!(locked.success(), "blood pkg lock failed");
    }
    let engine = if signatures { "pdfrender.cabi" } else { "pdfrender" };
    build(&out, &root, &source, &target, engine, &[]);
    // Functions that take next to no time come from a second build, for size. BLOOD_PDF_MIX=0 leaves everything built for speed.
    println!("cargo:rerun-if-env-changed=BLOOD_PDF_MIX");
    let mixes = matches!(target.as_str(), "x86_64-unknown-linux-gnu" | "aarch64-apple-darwin") && env::var("PROFILE").unwrap() == "release";
    if mixes && env::var("BLOOD_PDF_MIX").map_or(true, |v| v != "0") {
        let small = out.join("small");
        fs::create_dir_all(&small).unwrap();
        build(&small, &root, &source, &target, engine, &["--opt", "z"]);
        let archive = |dir: &Path| dir.join("libpdfrender.a");
        match mix::mix(&fs::read(archive(&out)).unwrap(), &fs::read(archive(&small)).unwrap(), include_str!("cold.txt")) {
            Some(mixed) => fs::write(archive(&out), mixed).unwrap(),
            None => println!("cargo:warning=could not mix the two builds of the engine, so it is larger than it could be"),
        }
        fs::remove_dir_all(small).unwrap();
    }
    link(&out, &target);
    for dir in &packages { println!("cargo:rerun-if-changed={}", root.join(dir).display()); }
    for file in ["build.rs", "mix.rs", "mix_mac.rs", "cold.txt"] { println!("cargo:rerun-if-changed={file}") }
}
