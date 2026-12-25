//! Has the system read the text of scanned pages: `read_scan FILE.pdf [PAGE] [LANGUAGE...]`, pages counted from 0. Prints what each page is, how long it took and
//! the text; with `--boxes` each word with its place in points instead, for `tools/check_scans.py`. With `--save OUT.pdf` it also writes the file with the
//! text in it. Needs `--features scans`.

use std::{sync::atomic::AtomicBool, time::Instant};

use blood_pdf::{Document, NewFile, SystemReader};

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let boxes = args.iter().position(|a| a == "--boxes").map(|i| args.remove(i)).is_some();
    let save = args.iter().position(|a| a == "--save").filter(|i| i + 1 < args.len()).map(|i| { args.remove(i); args.remove(i) });
    let Some(file) = args.first() else { return eprintln!("read_scan FILE.pdf [PAGE] [LANGUAGE...]") };
    let doc = Document::open(std::fs::read(file).unwrap()).unwrap();
    let one = args.get(1).and_then(|p| p.parse::<usize>().ok());
    let languages = &args[args.len().min(2)..];
    for page in one.map_or(0..doc.page_count(), |p| p..p + 1) {
        let begun = Instant::now();
        let scan = doc.is_scan(page);
        let looked = begun.elapsed();
        if scan == Ok(true) {
            if let Err(e) = doc.read_scan(page, &SystemReader, languages, &AtomicBool::new(false)) { println!("page\t{page}\tfailed: {e}"); continue; }
        }
        println!("page\t{page}\tscan: {scan:?}\tlooked for {looked:?}, all in {:?}", begun.elapsed());
        let text = doc.text(page).unwrap();
        if !boxes { println!("{}", doc.structure(page).unwrap().copied(0..text.text.len())); continue; }
        let mut at = 0;
        for word in text.text.split_inclusive(char::is_whitespace) {
            let end = at + word.trim_end().len();
            if let Some(r) = text.rects(at..end).first() { println!("word\t{}\t{} {} {} {}", word.trim_end(), r.x0, r.y0, r.x1, r.y1); }
            at += word.len();
        }
    }
    if let Some(to) = save { std::fs::write(to, NewFile::new().all(&doc).scanned_text(&doc).save().unwrap()).unwrap(); }
}
