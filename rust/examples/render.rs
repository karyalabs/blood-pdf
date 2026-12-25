//! cargo run --release --example render -- FILE.pdf [scale]
fn main() {
    let path = std::env::args().nth(1).expect("usage: render FILE.pdf [scale]");
    let scale: f64 = std::env::args().nth(2).map(|s| s.parse().unwrap()).unwrap_or(2.0);
    let doc = blood_pdf::Document::open(blood_pdf::Source::file(&path).unwrap()).expect("open");
    for i in 0..doc.page_count() {
        let t = std::time::Instant::now();
        let b = doc.render(i, scale).expect("render");
        println!("page {}: {}x{} in {:.2} ms", i + 1, b.width, b.height, t.elapsed().as_secs_f64() * 1e3);
    }
}
