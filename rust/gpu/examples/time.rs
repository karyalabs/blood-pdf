//! Times drawing a page both ways, in milliseconds: `time FILE PAGE SCALE [RUNS]`. Each is the median and the best of RUNS (30) after a
//! few to warm up. "whole page" is a page drawn once at SCALE. "zoom" is a window of 2880 by 1800 pixels while the page grows by
//! half, each frame at another size.
use std::{hint::black_box, time::Instant};

use blood_pdf::{Document, Tile};
use blood_pdf_gpu::{Gpu, View};

fn times(name: &str, runs: usize, mut one: impl FnMut(usize)) {
    for i in 0..3 { one(i); }
    let mut all: Vec<f64> = (0..runs).map(|i| {
        let start = Instant::now();
        one(i);
        start.elapsed().as_secs_f64() * 1e3
    }).collect();
    all.sort_by(f64::total_cmp);
    println!("  {name:<42} median {:8.2}  best {:8.2}", all[runs / 2], all[0]);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [file, page, scale, rest @ ..] = &args[..] else { panic!("time FILE PAGE SCALE [RUNS]") };
    let runs: usize = rest.first().map_or(30, |n| n.parse().unwrap());
    let gpu = Gpu::new().expect("no graphics card");
    let doc = Document::open(std::fs::read(file).unwrap()).unwrap();
    let (page, scale) = (page.parse::<usize>().unwrap() - 1, scale.parse::<f64>().unwrap());
    let (width, height) = doc.page_pixels(page, scale).unwrap();
    let whole = Tile { x: 0, y: 0, width, height };
    println!("{file} page {} at {scale}x, {width} by {height}, on {}", page + 1, gpu.name());

    for threads in [1, 4, 8] { times(&format!("whole page, processor, {threads} threads"), runs, |_| { black_box(doc.render_tile_parallel(page, scale, whole, threads).unwrap()); }); }
    let Some(noted) = gpu.page(&doc, page, scale).unwrap() else { return println!("  left to the processor") };
    let (steps, points) = noted.recording().counts();
    println!("  {steps} steps, {points} points");
    times("whole page, graphics card, read anew", runs, |_| { black_box(gpu.draw(&doc, page, scale, whole).unwrap()); });
    times("noting the page", runs, |_| { black_box(gpu.page(&doc, page, scale).unwrap()); });
    let mut out = Vec::new();
    let all = View { scale: 1.0, x: 0.0, y: 0.0, width, height };
    times("whole page, graphics card, noted before", runs, |_| { gpu.read(&noted, all, &mut out).unwrap(); });
    let spent = (0..10).filter_map(|_| gpu.read(&noted, all, &mut out)).min_by_key(|s| s.sort + s.send + s.draw + s.fetch).unwrap();
    println!("    of that: {spent:.2?}");

    // The middle of the page stays in the middle of the window.
    let window = (2880u32, 1800u32);
    let grown = |i: usize| 1.0 + 0.5 * (i % runs) as f64 / runs as f64;
    let corner = |k: f64| ((f64::from(width) * k - 2880.0) / 2.0, (f64::from(height) * k - 1800.0) / 2.0);
    times("zoom, processor, 8 threads", runs, |i| {
        let (x, y) = corner(grown(i));
        let tile = Tile { x: x.max(0.0) as u32, y: y.max(0.0) as u32, width: window.0, height: window.1 };
        black_box(doc.render_tile_parallel(page, scale * grown(i), tile, 8).unwrap());
    });
    let view = |i: usize| {
        let (x, y) = corner(grown(i));
        View { scale: grown(i) as f32, x: x.max(0.0) as f32, y: y.max(0.0) as f32, width: window.0, height: window.1 }
    };
    times("zoom, graphics card, pixels read back", runs, |i| { gpu.read(&noted, view(i), &mut out).unwrap(); });
    times("zoom, graphics card, pixels left there", runs, |i| {
        gpu.show(&noted, view(i), |_| {}).unwrap();
        gpu.device().0.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    });
}
