//! System fonts, for text whose font the PDF does not carry.

use crate::Source;
use std::{collections::HashMap, path::Path, path::PathBuf, sync::OnceLock};

/// The first of `names` (split by `|`) that this system has; empty when it has none. The engine copies the part it needs, so the file
/// is mapped and not kept.
pub(crate) fn first_of(names: &str) -> Source {
    if let Some(font) = names.split('|').next().and_then(from_system_folder) { return font; }
    let files = files();
    names.split('|').filter_map(|n| files.get(&n.to_lowercase())).find_map(|p| Source::file(p).ok()).unwrap_or_default()
}

/// The same for the engine in Rust, which keeps the file open.
#[cfg(feature = "rust-engine")]
pub(crate) fn to_keep(names: &str) -> Option<std::sync::Arc<dyn AsRef<[u8]> + Send + Sync>> {
    struct Bytes(Source);
    impl AsRef<[u8]> for Bytes {
        fn as_ref(&self) -> &[u8] { &self.0 }
    }
    let font = first_of(names);
    (!font.is_empty()).then(|| std::sync::Arc::new(Bytes(font)) as _)
}

/// The font called `name` where macOS and Windows keep theirs. Only the best name is worth this look: a later one must not win over
/// an earlier one that the user has put elsewhere. Listing every font folder takes about as long as drawing a page of text.
fn from_system_folder(name: &str) -> Option<Source> {
    let folders = if cfg!(target_os = "macos") {
        vec![PathBuf::from("/System/Library/Fonts/Supplemental"), PathBuf::from("/System/Library/Fonts")]
    } else if cfg!(windows) {
        vec![Path::new(&std::env::var_os("WINDIR")?).join("Fonts")]
    } else {
        return None;
    };
    folders.iter().find_map(|f| Source::file(f.join(name)).ok())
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
        // The folder already tells what most entries are. Asking for each file again takes longer than the listing.
        let is_dir = entry.file_type().map_or(true, |t| if t.is_symlink() { path.is_dir() } else { t.is_dir() });
        if is_dir {
            if depth < 6 { list(&path, depth + 1, out); }
        } else {
            out.entry(entry.file_name().to_string_lossy().to_lowercase()).or_insert(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fonts_are_listed_in_folders_and_behind_links() {
        let root = std::env::temp_dir().join(format!("karya-pdf-fonts-{}", std::process::id()));
        std::fs::create_dir_all(root.join("fonts/deep")).unwrap();
        std::fs::create_dir_all(root.join("elsewhere")).unwrap();
        std::fs::write(root.join("fonts/deep/Plain.ttf"), b"a").unwrap();
        std::fs::write(root.join("elsewhere/Linked.ttf"), b"b").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("elsewhere"), root.join("fonts/link")).unwrap();
        let mut found = HashMap::new();
        list(&root.join("fonts"), 0, &mut found);
        let _ = std::fs::remove_dir_all(&root);
        assert!(found.contains_key("plain.ttf"));
        assert_eq!(found.contains_key("linked.ttf"), cfg!(unix));
    }
}
