//! Changes a picture on a page, so that `tools/check_pictures.py` can look at the result in other programs:
//! `edit_pictures IN OUT PAGE move|replace|delete`. It takes the largest one that fills less than half of the page, and says where it was and is.

use blood_pdf::{Document, NewPicture, Rect};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [from, to, page, what] = args.as_slice() else { return eprintln!("edit_pictures IN OUT PAGE move|replace|delete") };
    let page: usize = page.parse().unwrap_or(0);
    let doc = match std::fs::read(from).map_err(|e| e.to_string()).and_then(|b| Document::open(b).map_err(|e| e.to_string())) {
        Ok(doc) => doc,
        Err(e) => return println!("closed\t{e}"),
    };
    let (all, (w, h)) = match (doc.pictures(page), doc.page_size(page)) { (Ok(p), Ok(s)) => (p, (s.0 as f32, s.1 as f32)), (Err(e), _) | (_, Err(e)) => return println!("closed\t{e}") };
    println!("pictures\t{}\t{}", all.iter().filter(|p| !p.shared).count(), all.iter().filter(|p| p.shared).count());
    let size = |r: &Rect| (r.x1 - r.x0) * (r.y1 - r.y0);
    let fits = |r: &Rect| r.x0 >= 0.0 && r.y0 >= 0.0 && r.x1 <= w && r.y1 <= h && size(r) < w * h / 2.0;
    let Some(p) = all.iter().filter(|p| !p.shared && fits(&p.area)).max_by(|a, b| size(&a.area).total_cmp(&size(&b.area))) else { return };
    let a = p.area;
    // By whole points, so that it falls on the pixels as before, to the side with more room.
    let step = |lo: f32, hi: f32, end: f32| if end - hi > lo { ((end - hi) / 2.0).floor() } else { -(lo / 2.0).floor() };
    let (dx, dy) = (step(a.x0, a.x1, w), step(a.y0, a.y1, h));
    let b = if what == "move" { Rect { x0: a.x0 + dx, y0: a.y0 + dy, x1: a.x1 + dx, y1: a.y1 + dy } } else { a };
    let pink = NewPicture::Pixels { width: 2, height: 2, rgba: [255, 0, 255, 255].repeat(4) };
    let done = match what.as_str() { "move" => doc.place_picture(p, b), "replace" => doc.replace_picture(p, b, pink), _ => doc.delete_picture(p) };
    let now = doc.pictures(page).unwrap_or_default();
    let near = |r: &Rect| (r.x0 - b.x0).abs() + (r.y0 - b.y0).abs() + (r.x1 - b.x1).abs() + (r.y1 - b.y1).abs() < 0.1;
    let found = now.len() == all.len() - usize::from(what == "delete") && (what == "delete" || now.iter().any(|p| near(&p.area)));
    println!("change\t{done:?}\t{found}\t{} {} {} {}\t{} {} {} {}", a.x0, a.y0, a.x1, a.y1, b.x0, b.y0, b.x1, b.y1);
    if done.is_err() { return; }
    match doc.save() { Ok(bytes) => std::fs::write(to, bytes).unwrap(), Err(e) => println!("unsaved\t{e}") }
}
