//! Writes a new PDF from pages of others: `edit OUT [OPTION ...] FILE [PAGES] [FILE [PAGES] ...]`, with the words of `karya-pdf edit`. PAGES is like
//! `1-3,7,9-`, `z-1` to go backwards, `2+90` to turn one, and `!4-6` for all but those. Options: `blank=WxH`, `user=`, `owner=`, `unlock`,
//! `password=` for the files after it, `smaller` or `smaller=DPI`, `title=`, `attach=FILE`, and `detach=N` for the next file.
//! `tools/check_edits.py --binary` checks the new files with this.
use karya_pdf_native::{Detail, NewFile, Pick, attachments, permissions};
use hayro_interpret::hayro_syntax::Pdf;

fn picks(text: &str, count: usize) -> Option<Vec<Pick>> {
    let end = |s: &str| if s == "z" { Some(count) } else { s.parse().ok().filter(|n| (1..=count).contains(n)) };
    let mut out = vec![];
    for part in text.trim_start_matches('!').split(',') {
        let (range, turns) = part.split_once('+').map_or(Some((part, 0)), |(r, t)| Some((r, t.parse::<u16>().ok()? / 90)))?;
        let (a, b) = match range.split_once('-') {
            None => (end(range)?, end(range)?),
            Some((a, "")) => (end(a)?, count),
            Some((a, b)) => (end(a)?, end(b)?),
        };
        let pages: Vec<usize> = if a <= b { (a..=b).collect() } else { (b..=a).rev().collect() };
        out.extend(pages.into_iter().map(|p| Pick { page: p - 1, turns: turns as u8 }));
    }
    if text.starts_with('!') { Some((0..count).filter(|i| out.iter().all(|p| p.page != *i)).map(Pick::from).collect()) } else { Some(out) }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).skip_while(|a| a == "edit").collect();
    let out = args.first().expect("edit OUT WORDS...");
    let value = |key: &str| args.iter().find_map(|a| a.strip_prefix(key)?.strip_prefix('=')).map(str::to_owned);
    // The files have to outlive what is made of them.
    let (mut files, mut password) = (vec![], String::new());
    for a in &args[1..] {
        if let Some(p) = a.strip_prefix("password=") {
            password = p.to_owned();
        } else if std::path::Path::new(a).is_file() {
            match Pdf::new_with_password(std::fs::read(a).expect("a file"), &password) {
                Ok(pdf) => files.push(pdf),
                Err(e) => stop(&format!("{a}: {e}")),
            }
        }
    }
    let mut new = NewFile::new();
    if let Some(user) = value("user") {
        new = new.lock(&user, &value("owner").unwrap_or_default(), u32::MAX);
    }
    let (mut next, mut leave) = (files.iter(), vec![]);
    let mut words = args[1..].iter().peekable();
    while let Some(a) = words.next() {
        let (key, value) = a.split_once('=').unwrap_or((a, ""));
        new = match key {
            "user" | "owner" | "password" => new,
            "unlock" => new.unlock(),
            "smaller" => new.smaller_pictures(value.parse().unwrap_or(0.0), 75),
            "title" => new.detail(Detail::Title, value),
            "attach" => new.attach(value.rsplit('/').next().unwrap_or(value), "", "", std::fs::read(value).expect("a file to attach")),
            "detach" => {
                leave.push(value.parse::<usize>().expect("a number") - 1);
                new
            }
            "blank" => {
                let (w, h) = value.split_once('x').expect("blank=WxH");
                new.blank(w.parse().expect("a width"), h.parse().expect("a height"))
            }
            _ => {
                let Some(pdf) = next.next() else { return stop(&format!("no such file: {a}")) };
                eprintln!("{a}: {} pages, rights {:x}, {} attachments", pdf.pages().len(), permissions(pdf), attachments(pdf).len());
                new = leave.drain(..).fold(new, |n, i| n.without_attachment(pdf, i));
                let is_pages = |s: &&String| s.bytes().all(|c| c.is_ascii_digit() || b",-+z!".contains(&c));
                let pages = words.next_if(is_pages).map_or("1-", |s| s);
                match picks(pages, pdf.pages().len()) {
                    Some(p) => new.pages(pdf, p),
                    None => return stop(&format!("{a} has {} pages", pdf.pages().len())),
                }
            }
        };
    }
    match new.save() {
        Ok(bytes) => std::fs::write(out, bytes).expect("room for the file"),
        Err(e) => stop(&format!("{e:?}")),
    }
}

fn stop(why: &str) {
    eprintln!("{why}");
    std::process::exit(1);
}
