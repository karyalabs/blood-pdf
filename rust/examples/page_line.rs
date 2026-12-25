//! Puts a line on every page: `page_line IN.pdf OUT.pdf PLACE TEXT [SIZE] [under]`, with a place of `top`, `top-left`, `bottom-right` and so on, or `watermark`.

use blood_pdf::{Document, LinePlace, NewFile, PageLine};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [from, to, place, text, ..] = &args[..] else { return eprintln!("page_line IN.pdf OUT.pdf PLACE TEXT [SIZE] [under]") };
    let places = [("top-left", LinePlace::TopLeft), ("top", LinePlace::Top), ("top-right", LinePlace::TopRight), ("bottom-left", LinePlace::BottomLeft), ("bottom", LinePlace::Bottom), ("bottom-right", LinePlace::BottomRight)];
    let mut line = places.iter().find(|p| p.0 == place).map_or_else(|| PageLine::watermark(text), |p| PageLine::at(p.1, text));
    if let Some(size) = args.get(4).and_then(|s| s.parse().ok()) { line.size = size; }
    line.under = args.iter().skip(4).any(|a| a == "under");
    let made = std::fs::read(from).map_err(|e| e.to_string()).and_then(|bytes| {
        let doc = Document::open(bytes).map_err(|e| e.to_string())?;
        NewFile::new().all(&doc).line(&doc, 0..doc.page_count(), line).save().map_err(|e| e.to_string())
    });
    match made { Ok(bytes) => std::fs::write(to, bytes).unwrap(), Err(e) => { eprintln!("{e}"); std::process::exit(1) } }
}
