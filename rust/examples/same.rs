//! For tools/mixed.py: opens each file, draws page 1, reads its text, fills in its fields and saves, and prints a line with the file's name, a sum of
//! what came out, and the shortest times in milliseconds for opening, the first draw, a second one and the text.
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Instant;

fn sum(bytes: &[u8]) -> u64 {
    let mut s = DefaultHasher::new();
    bytes.hash(&mut s);
    s.finish()
}

fn main() {
    for file in std::env::args().skip(1) {
        let data: std::sync::Arc<[u8]> = std::fs::read(&file).unwrap().into();
        let mut best = [f64::MAX; 4];
        let mut out = String::new();
        for _ in 0..3 {
            let mut clock = Instant::now();
            let mut lap = |i: usize| {
                best[i] = best[i].min(clock.elapsed().as_secs_f64() * 1e3);
                clock = Instant::now();
            };
            let doc = match blood_pdf::Document::open(data.clone()) {
                Ok(doc) => doc,
                Err(e) => { out = format!("{e:?}"); break }
            };
            lap(0);
            let first = doc.render(0, 2.0);
            lap(1);
            let second = doc.render(0, 2.0);
            lap(2);
            let text = doc.text(0);
            lap(3);
            let mut filled = 0;
            for id in doc.fields(0).into_iter().flatten().filter_map(|f| f.id) {
                filled += usize::from(doc.set_field(id, blood_pdf::FieldValue::Text("Ab 1".into())).is_ok());
            }
            let saved = doc.save().map_or(0, |s| sum(&s));
            let pages = [first, second, doc.render(0, 1.0)].map(|p| p.map_or(0, |p| sum(&p.rgba)));
            out = format!("{pages:x?} {:x} {filled} {saved:x} {}", text.map_or(0, |t| sum(t.text.as_bytes())), doc.links(0).map_or(0, |l| l.len()));
        }
        println!("{}\t{out}\t{}", file, best.map(|t| format!("{t:.4}")).join(" "));
    }
}
