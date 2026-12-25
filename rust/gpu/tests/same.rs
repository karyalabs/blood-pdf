//! The graphics card must draw what the processor draws. Without one these tests pass without looking; `BLOOD_PDF_SOFTWARE_GPU=1` lets
//! an imitated one count.

use blood_pdf::{Document, Tile};
use blood_pdf_gpu::{Gpu, View};

/// Numbers that look random and are the same every time.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 { self.next() % n }
    /// A place on the page or a little off it, now and then on a whole pixel or the edge of a tile, or far away.
    fn place(&mut self) -> f64 {
        match self.below(12) {
            0 => self.below(14) as f64 * 16.0,
            1 => self.below(200) as f64,
            2 => self.below(40_000) as f64 - 20_000.0,
            _ => self.below(260_000) as f64 / 1000.0 - 30.0,
        }
    }
    fn path(&mut self) -> String {
        let mut out = String::new();
        for _ in 0..=self.below(2) {
            out += &format!("{} {} m ", self.place(), self.place());
            for _ in 0..2 + self.below(5) {
                if self.below(3) == 0 {
                    for _ in 0..6 { out += &format!("{} ", self.place()); }
                    out += "c ";
                } else { out += &format!("{} {} l ", self.place(), self.place()); }
            }
            if self.below(2) == 0 { out += "h "; }
        }
        if self.below(4) == 0 { out = format!("{} {} {} {} re ", self.place(), self.place(), self.below(90), self.below(90)); }
        out
    }
    fn page(&mut self, blends: bool) -> String {
        let mut out = String::new();
        for _ in 0..25 {
            let color = |d: &mut Self| format!("{} {} {}", d.below(100) as f64 / 99.0, d.below(100) as f64 / 99.0, d.below(100) as f64 / 99.0);
            let state = if blends { self.below(17) } else { self.below(2) * 16 };
            out += &format!("q /S{state} gs {} rg {} RG {} w ", color(self), color(self), self.below(9));
            for _ in 0..self.below(3) { out += &format!("{}{} n ", self.path(), ["W", "W*"][self.below(2) as usize]); }
            out += &format!("{}{} Q\n", self.path(), ["f", "f*", "S", "B"][self.below(4) as usize]);
        }
        out
    }
}

fn document(content: &str) -> Document {
    let modes = ["Normal", "Multiply", "Screen", "Overlay", "Darken", "Lighten", "ColorDodge", "ColorBurn", "HardLight", "SoftLight", "Difference", "Exclusion", "Hue", "Saturation", "Color", "Luminosity"];
    let states: String = modes.iter().enumerate().map(|(i, m)| format!("/S{i}<</BM/{m}>>")).collect();
    let colors = "/ColorSpace/DeviceRGB/Extend[true false]/Function<</FunctionType 2/Domain[0 1]/C0[1 0 .2]/C1[0 .4 1]/N 1>>";
    let axial = format!("<</ShadingType 2/Coords[20 30 170 150]{colors}>>");
    let radial = format!("<</ShadingType 3/Coords[60 80 5 120 90 70]{colors}>>");
    let objects = [
        "<</Type/Catalog/Pages 2 0 R>>".to_string(),
        "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_string(),
        format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]/Contents 4 0 R/Resources<</ExtGState<<{states}/S16<</ca .4/CA .7>>>>/Shading<</A {axial}/R {radial}>>/Pattern<</PA<</PatternType 2/Shading {axial}>>/PR<</PatternType 2/Shading {radial}>>>>>>>>"),
        format!("<</Length {}>>\nstream\n{content}\nendstream", content.len()),
    ];
    let mut out = String::from("%PDF-1.4\n");
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for (i, o) in objects.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", out.len());
        out += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let at = out.len();
    out += &format!("{table}trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{at}\n%%EOF\n", objects.len() + 1);
    Document::open(out.into_bytes()).unwrap()
}

/// How many pixels of the two are more than `least` levels apart in some channel.
fn apart(a: &[u8], b: &[u8], least: u8) -> usize {
    assert_eq!(a.len(), b.len());
    a.chunks(4).zip(b.chunks(4)).filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > least)).count()
}

#[test]
fn random_shapes_look_the_same() {
    let Some(gpu) = Gpu::new() else { return };
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
    let mut worst = Vec::new();
    for n in 0..150 {
        let blends = n % 3 == 0;
        let content = dice.page(blends);
        let doc = document(&content);
        let whole = Tile { x: 0, y: 0, width: 300, height: 300 };
        let ours = doc.render_tile(0, 1.5, whole).unwrap().rgba;
        let page = gpu.page(&doc, 0, 1.5).unwrap().expect("nothing here needs the processor");
        let mut theirs = Vec::new();
        gpu.read(&page, View { scale: 1.0, x: 0.0, y: 0.0, width: 300, height: 300 }, &mut theirs).unwrap();
        // Some blend modes make much of a level or two below.
        let off = apart(&ours, &theirs, if blends { 24 } else { 4 });
        if off > if blends { 45 } else { 9 } { worst.push((n, off)); }
    }
    assert!(worst.is_empty(), "pages that differ, and in how many pixels: {worst:?}");
}

#[test]
fn shadings_look_the_same() {
    let Some(gpu) = Gpu::new() else { return };
    let mut dice = Dice(5);
    for name in ["A", "R"] {
        for state in [0, 1, 16] {
            let (clip, fill) = (dice.path(), dice.path());
            let doc = document(&format!("q {clip}W n /{name} sh Q /S{state} gs /Pattern cs /P{name} scn 40 20 m 190 60 l 90 180 l f {fill}f"));
            let ours = doc.render_tile(0, 1.5, Tile { x: 0, y: 0, width: 300, height: 300 }).unwrap().rgba;
            assert!(apart(&ours, &vec![255; ours.len()], 9) > 5000, "it shows");
            let page = gpu.page(&doc, 0, 1.5).unwrap().unwrap();
            let mut theirs = Vec::new();
            gpu.read(&page, View { scale: 1.0, x: 0.0, y: 0.0, width: 300, height: 300 }, &mut theirs).unwrap();
            assert!(apart(&ours, &theirs, 2) < 5, "{name} {state}");
        }
    }
}

#[test]
fn a_part_of_the_page_matches_the_whole() {
    let Some(gpu) = Gpu::new() else { return };
    let doc = document(&Dice(77).page(false));
    let page = gpu.page(&doc, 0, 2.0).unwrap().unwrap();
    let (mut whole, mut part) = (Vec::new(), Vec::new());
    gpu.read(&page, View { scale: 1.0, x: 0.0, y: 0.0, width: 400, height: 400 }, &mut whole).unwrap();
    gpu.read(&page, View { scale: 1.0, x: 37.0, y: 91.0, width: 250, height: 130 }, &mut part).unwrap();
    let cut: Vec<u8> = (91..221).flat_map(|y| whole[(y * 400 + 37) * 4..(y * 400 + 287) * 4].to_vec()).collect();
    assert!(apart(&cut, &part, 2) < 5);
    // Larger than it was noted at, the page is about what the processor draws at that size.
    gpu.read(&page, View { scale: 1.5, x: 0.0, y: 0.0, width: 600, height: 600 }, &mut whole).unwrap();
    let ours = doc.render_tile(0, 3.0, Tile { x: 0, y: 0, width: 600, height: 600 }).unwrap().rgba;
    let off = apart(&ours, &whole, 40);
    assert!(off < 600 * 6, "{off}");
}
