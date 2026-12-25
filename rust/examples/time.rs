//! Times drawing a page: `time FILE PAGE SCALE [THREADS]`, in milliseconds, best of 5 once everything is decoded.
use blood_pdf::{Document, Source, Tile};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [file, page, scale, rest @ ..] = &args[..] else { panic!("time FILE PAGE SCALE [THREADS]") };
    let doc = Document::open(Source::file(file).unwrap()).unwrap();
    let (page, scale) = (page.parse::<usize>().unwrap() - 1, scale.parse::<f64>().unwrap());
    let threads = rest.first().map_or(1, |n| n.parse().unwrap());
    let (width, height) = doc.page_pixels(page, scale).unwrap();
    let best = (0..6).map(|_| {
        let start = std::time::Instant::now();
        std::hint::black_box(doc.render_tile_parallel(page, scale, Tile { x: 0, y: 0, width, height }, threads).unwrap());
        start.elapsed()
    });
    let times: Vec<_> = best.collect();
    println!("first {:.2} then {:.2}", times[0].as_secs_f64() * 1e3, times[1..].iter().min().unwrap().as_secs_f64() * 1e3);
}
