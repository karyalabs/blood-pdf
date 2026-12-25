//! cargo run --release --example compare -- OLD.pdf NEW.pdf [--text]
//!
//! Prints what is different between two files, one line each, and ends with 1 if anything is. `--text` leaves out how the pages look.

use blood_pdf::{compare, ChangeKind, CompareOptions, Document, Place, Source};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (options, files): (Vec<_>, Vec<_>) = args.iter().partition(|a| a.starts_with("--"));
    let [old, new] = files[..] else {
        eprintln!("usage: compare OLD.pdf NEW.pdf [--text]");
        std::process::exit(2);
    };
    let open = |path: &String| {
        Source::file(path).map_err(|e| e.to_string()).and_then(|s| Document::open(s).map_err(|e| e.to_string())).unwrap_or_else(|e| {
            eprintln!("{path}: {e}");
            std::process::exit(2);
        })
    };
    let options = CompareOptions { looks: !options.iter().any(|o| *o == "--text"), ..CompareOptions::default() };
    let Some(found) = compare(&open(old), &open(new), options, &|_| true) else { return };
    for change in &found.changes {
        let at = |places: &[Place]| {
            let Some(first) = places.first() else { return String::new() };
            let more = if places.len() > 1 { format!(" and {} more", places.len() - 1) } else { String::new() };
            format!("{}{more}", first.page + 1)
        };
        // One line, however long the passage.
        let short = |text: &str| {
            let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if flat.chars().count() > 100 { flat.chars().take(100).chain("...".chars()).collect() } else { flat }
        };
        let (was, is) = (short(&change.old_text), short(&change.new_text));
        let (p, q) = (at(&change.old), at(&change.new));
        let place = |places: &[Place]| places.first().and_then(|p| p.areas.first()).map_or(String::new(), |r| format!(" at {:.0},{:.0} to {:.0},{:.0}", r.x0, r.y0, r.x1, r.y1));
        match change.kind {
            ChangeKind::Added => println!("page {q}: added \"{is}\""),
            ChangeKind::Removed => println!("page {q}: removed \"{was}\" (old page {p})"),
            ChangeKind::Replaced => println!("page {q}: \"{was}\" is now \"{is}\""),
            ChangeKind::Moved => println!("page {q}: moved here from old page {p}: \"{is}\""),
            ChangeKind::Restyled => println!("page {q}: looks different: \"{is}\""),
            ChangeKind::DrawingAdded => println!("page {q}: something drawn was added{}", place(&change.new)),
            ChangeKind::DrawingRemoved => println!("page {q}: something drawn was removed{} (old page {p})", place(&change.old)),
            ChangeKind::DrawingChanged => println!("page {q}: something drawn changed{}", place(&change.new)),
            ChangeKind::DrawingMoved => println!("page {q}: something drawn moved{}", place(&change.new)),
            ChangeKind::PageAdded => println!("page {q}: added: \"{is}\""),
            ChangeKind::PageMoved => println!("page {q}: was page {p}"),
            ChangeKind::PageRemoved => println!("old page {p}: removed: \"{was}\""),
            ChangeKind::PageResized => println!("page {q}: was {was} points, is {is}"),
        }
    }
    for (name, pages) in [(old, &found.unread.0), (new, &found.unread.1)] { for page in pages { println!("{name}: page {} cannot be read", page + 1); } }
    std::process::exit(i32::from(!found.changes.is_empty() || found.unread != Default::default()));
}
