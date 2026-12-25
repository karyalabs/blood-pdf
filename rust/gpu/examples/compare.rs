//! Draws a page both ways and says how far apart they are: `compare FILE PAGE SCALE [OUT_PREFIX]`.
use blood_pdf::{Document, Tile};
use blood_pdf_gpu::Gpu;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let gpu = Gpu::new().expect("no graphics card");
    let scale: f64 = args[2].parse().unwrap();
    let Ok(doc) = Document::open(std::fs::read(&args[0]).unwrap()) else { return println!("{} unreadable", args[0]) };
    let page = args[1].parse::<usize>().unwrap() - 1;
    let Ok((width, height)) = doc.page_pixels(page, scale) else { return println!("{} no page", args[0]) };
    let tile = Tile { x: 0, y: 0, width, height };
    let Ok(ours) = doc.render_tile(page, scale, tile) else { return println!("{} not drawn", args[0]) };
    let Some(noted) = gpu.page(&doc, page, scale).unwrap() else { return println!("{} left to the processor", args[0]) };
    let mut rgba = Vec::new();
    gpu.read(&noted, blood_pdf_gpu::View { scale: 1.0, x: 0.0, y: 0.0, width, height }, &mut rgba).unwrap();
    let apart = |least: u8| ours.rgba.chunks(4).zip(rgba.chunks(4)).filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > least)).count() as f64 * 100.0 / (rgba.len() / 4) as f64;
    println!("{} most {} over2 {:.3}% over8 {:.3}% over32 {:.3}%", args[0], ours.rgba.iter().zip(&rgba).map(|(a, b)| a.abs_diff(*b)).max().unwrap(), apart(2), apart(8), apart(32));
    if let Some(to) = args.get(3) {
        for (name, px) in [("cpu", &ours.rgba), ("gpu", &rgba)] {
            let mut out = format!("P6 {width} {height} 255\n").into_bytes();
            out.extend(px.chunks(4).flat_map(|p| [p[0], p[1], p[2]]));
            std::fs::write(format!("{to}-{name}.ppm"), out).unwrap();
        }
    }
}
