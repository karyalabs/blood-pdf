//! Puts a typed, a drawn and optionally a photographed signature on the first page: `handwritten IN.pdf OUT.pdf NAME [WIDTH HEIGHT RGBA_FILE]`.

use blood_pdf::{Annotation, AnnotationKind, Document, Handwritten, Rect};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let doc = Document::open(std::fs::read(&args[0]).unwrap()).unwrap();
    let style = Handwritten::styles(&args[2]).first().copied().expect("no font has these letters");
    let wave = (0..60).map(|i| { let t = i as f32 / 8.0; (t * 30.0 + 20.0 * (t * 2.0).sin(), 60.0 + 40.0 * (t * 2.0).cos()) }).collect();
    let mut all = vec![Handwritten::typed(&args[2], style).unwrap(), Handwritten::drawn(&[wave, vec![(10.0, 115.0), (240.0, 105.0)]], 140.0).unwrap()];
    if let [w, h, file] = &args[3..] {
        all.push(Handwritten::picture(w.parse().unwrap(), h.parse().unwrap(), &std::fs::read(file).unwrap(), true).expect("nothing but paper"));
    }
    for (i, hand) in all.iter().enumerate() {
        let y = 40.0 + 90.0 * i as f32;
        hand.add_to(&doc, 0, &Annotation { color: Some(0x1d3a8a), ..Annotation::new(AnnotationKind::Stamp, Rect { x0: 40.0, y0: y, x1: 240.0, y1: y + 70.0 }) }).unwrap();
    }
    std::fs::write(&args[1], doc.save().unwrap()).unwrap();
}
