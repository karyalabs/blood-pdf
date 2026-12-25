//! Puts one annotation of every kind on the first page of a file: `annotate IN.pdf OUT.pdf`.

use blood_pdf::{Annotation, AnnotationKind as Kind, Document, LineEnd, Rect};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let (Some(from), Some(to)) = (args.next(), args.next()) else { return Err("usage: annotate IN.pdf OUT.pdf".into()) };
    let doc = Document::open_with_password(std::fs::read(from)?, &args.next().unwrap_or_default())?;
    let at = |x: f32, y: f32, w: f32, h: f32| Rect { x0: x, y0: y, x1: x + w, y1: y + h };
    let mut list = Vec::new();
    for (i, (kind, color)) in [(Kind::Highlight, 0xffe600), (Kind::Underline, 0x00aa44), (Kind::Squiggly, 0xff6600), (Kind::StrikeOut, 0xdd0000)].into_iter().enumerate() {
        list.push(Annotation::mark(kind, &[at(40.0 + 130.0 * i as f32, 40.0, 110.0, 16.0)], color));
    }
    let text = |x, name: &str, fill| Annotation { text: name.into(), color: Some(0x1144cc), fill, size: 14.0, ..Annotation::new(Kind::FreeText, at(x, 75.0, 160.0, 40.0)) };
    list.push(text(40.0, "Typed text that is long enough for two lines", Some(0xeef2ff)));
    list.push(text(220.0, "日本語 and Ελληνικά", None));
    list.push(Annotation { points: vec![vec![(40.0, 140.0), (200.0, 170.0)]], end: LineEnd::ClosedArrow, start: LineEnd::Circle, color: Some(0xcc2200), fill: Some(0xffcc00), width: 3.0, ..Annotation::new(Kind::Line, at(0.0, 0.0, 0.0, 0.0)) });
    list.push(Annotation { color: Some(0x0055ff), fill: Some(0xbbddff), width: 4.0, opacity: 0.5, ..Annotation::new(Kind::Rectangle, at(220.0, 135.0, 80.0, 45.0)) });
    list.push(Annotation { color: Some(0x8800cc), width: 2.0, dashed: true, ..Annotation::new(Kind::Ellipse, at(320.0, 135.0, 80.0, 45.0)) });
    let corners = vec![(420.0, 180.0), (460.0, 135.0), (500.0, 180.0)];
    list.push(Annotation { points: vec![corners.clone()], color: Some(0x007755), fill: Some(0xccffee), ..Annotation::new(Kind::Polygon, at(0.0, 0.0, 0.0, 0.0)) });
    list.push(Annotation { points: vec![corners.iter().map(|p| (p.0, p.1 + 60.0)).collect()], color: Some(0x007755), width: 2.0, end: LineEnd::OpenArrow, ..Annotation::new(Kind::PolyLine, at(0.0, 0.0, 0.0, 0.0)) });
    let wave = |y: f32| (0..60).map(|i| (40.0 + i as f32 * 3.0, y + 10.0 * (i as f32 / 5.0).sin())).collect();
    list.push(Annotation { points: vec![wave(205.0), wave(225.0)], color: Some(0x222222), width: 2.0, ..Annotation::new(Kind::Ink, at(0.0, 0.0, 0.0, 0.0)) });
    list.push(Annotation { name: "Approved".into(), color: Some(0x118833), ..Annotation::new(Kind::Stamp, at(240.0, 195.0, 140.0, 40.0)) });
    list.push(Annotation { text: "A note".into(), color: Some(0xffd400), name: "Comment".into(), ..Annotation::new(Kind::Note, at(520.0, 135.0, 20.0, 20.0)) });
    let mut last = None;
    for mut a in list {
        a.author = "Ada".into();
        a.modified = "2026-12-25T12:00:00+05:30".into();
        last = Some(doc.add_annotation(0, &a).map_err(|e| format!("{:?}: {e:?}", a.kind))?);
    }
    doc.add_annotation(0, &Annotation { text: "An answer".into(), author: "Grace".into(), reply_to: last, hidden: true, ..Annotation::new(Kind::Note, at(520.0, 135.0, 20.0, 20.0)) })?;
    std::fs::write(to, doc.save()?)?;
    Ok(())
}
