//! System fonts, for text whose font the PDF does not carry.

use std::{collections::HashMap, path::Path, path::PathBuf, sync::OnceLock};

const SLOTS: usize = 14;

/// The first of `names` (split by `|`) that this system has; empty when it has none. Read once for each
/// slot and kept, because many documents ask for the same few.
pub(crate) fn for_slot(slot: usize, names: &str) -> &'static [u8] {
    static CACHE: [OnceLock<Vec<u8>>; SLOTS] = [const { OnceLock::new() }; SLOTS];
    let Some(cell) = CACHE.get(slot) else { return &[] };
    cell.get_or_init(|| {
        let files = files();
        names.split('|').filter_map(|n| files.get(&n.to_lowercase())).find_map(|p| std::fs::read(p).ok()).unwrap_or_default()
    })
}

/// Font files by lower-case name.
fn files() -> &'static HashMap<String, PathBuf> {
    static FILES: OnceLock<HashMap<String, PathBuf>> = OnceLock::new();
    FILES.get_or_init(|| {
        let mut roots: Vec<PathBuf> = [
            "/System/Library/Fonts", "/Library/Fonts", "/usr/share/fonts", "/usr/local/share/fonts",
            "/run/current-system/sw/share/X11/fonts", "/system/fonts",
        ].iter().map(PathBuf::from).collect();
        if let Some(windows) = std::env::var_os("WINDIR") { roots.push(Path::new(&windows).join("Fonts")); }
        if let Some(home) = std::env::var_os("HOME") {
            for folder in ["Library/Fonts", ".local/share/fonts", ".fonts"] { roots.push(Path::new(&home).join(folder)); }
        }
        let mut out = HashMap::new();
        for root in roots { list(&root, 0, &mut out); }
        out
    })
}

fn list(dir: &Path, depth: usize, out: &mut HashMap<String, PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth < 6 { list(&path, depth + 1, out); }
        } else {
            out.entry(entry.file_name().to_string_lossy().to_lowercase()).or_insert(path);
        }
    }
}
