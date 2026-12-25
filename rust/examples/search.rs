//! Times looking for words in a whole document: `search FILE WORDS [THREADS]`, in milliseconds, with the opening of the file.
use blood_pdf::{Document, FindOptions, Source};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [file, words, rest @ ..] = &args[..] else { panic!("search FILE WORDS [THREADS]") };
    let threads = rest.first().map_or(1, |n| n.parse().unwrap());
    let start = std::time::Instant::now();
    let doc = Document::open(Source::file(file).unwrap()).unwrap();
    let found = doc.search(0..doc.page_count(), words, FindOptions::default(), threads);
    let hits: usize = found.iter().map(|page| page.1.len()).sum();
    println!("{hits} on {} pages in {:.1}", found.len(), start.elapsed().as_secs_f64() * 1e3);
}
