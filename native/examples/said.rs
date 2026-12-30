//! Prints what the first pages of files say: `said PAGES FILE...`
use karya_pdf_native::{Cache, page_text};
use hayro_interpret::InterpreterSettings;
use hayro_interpret::hayro_syntax::Pdf;

fn main() {
    let mut args = std::env::args().skip(1);
    let pages = args.next().and_then(|n| n.parse().ok()).expect("said PAGES FILE...");
    for file in args {
        let Ok(pdf) = Pdf::new(std::fs::read(&file).expect("a file to read")) else {
            eprintln!("{file}: not a PDF that opens");
            continue;
        };
        let (mut cache, settings) = (Cache::default(), InterpreterSettings::default());
        for page in 0..pdf.pages().len().min(pages) {
            println!("{}", page_text(&pdf, page, &mut cache, &settings).expect("the page is there").text);
        }
    }
}
