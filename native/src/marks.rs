//! The comments on a page: listing them, and writing them down when they are added or change. This is `render/marks.blood` and
//! `render/marks_save.blood` in Rust.
use crate::annotate::{Annotation, AnnotationId, AnnotationKind, LineEnd};
use crate::file::{EditError, Entries, MAX_POINTS, even_lines, line, name, number, numbers, numbers_in, plain, put_name, put_text, set, text};
use crate::form::shown;
use crate::look::{HIDDEN, NO_ROTATE, NO_VIEW, annotations, border, flags};
use crate::markup::MAX_BULGE;
use crate::ops::Ops;
use hayro_interpret::TransformExt;
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::object::{Array, Dict, Name, ObjRef};
use hayro_interpret::hayro_syntax::page::{Page, Rotation};
use hayro_interpret::kurbo::{Affine, Point, Rect};

const KINDS: [(AnnotationKind, &str); 15] = {
    use AnnotationKind::*;
    [
        (Note, "Text"),
        (Highlight, "Highlight"),
        (Underline, "Underline"),
        (Squiggly, "Squiggly"),
        (StrikeOut, "StrikeOut"),
        (FreeText, "FreeText"),
        (Line, "Line"),
        (Rectangle, "Square"),
        (Ellipse, "Circle"),
        (Polygon, "Polygon"),
        (PolyLine, "PolyLine"),
        (Ink, "Ink"),
        (Stamp, "Stamp"),
        (Caret, "Caret"),
        (File, "FileAttachment"),
    ]
};
const ENDS: [(LineEnd, &str); 10] = {
    use LineEnd::*;
    [
        (None, "None"),
        (Square, "Square"),
        (Circle, "Circle"),
        (Diamond, "Diamond"),
        (OpenArrow, "OpenArrow"),
        (ClosedArrow, "ClosedArrow"),
        (Butt, "Butt"),
        (BackOpenArrow, "ROpenArrow"),
        (BackClosedArrow, "RClosedArrow"),
        (Slash, "Slash"),
    ]
};
const PRINTED: i64 = 4;
const KEEPS_SIZE: i64 = 8;
const READ_ONLY: i64 = 64;
const LOCKED: i64 = 128;
/// Numbers of annotations that are written inside their page start here.
const INNER: u64 = 1 << 62;

/// An annotation in a page's list, of any kind.
#[derive(Clone)]
pub struct Entry<'a> {
    pub id: AnnotationId,
    /// `None` for one that is not an object of its own.
    pub at: Option<ObjRef>,
    /// What the file has; empty for one that was added.
    pub dict: Dict<'a>,
    pub answers: Option<AnnotationId>,
}

pub fn list<'a>(pdf: &'a Pdf, page: &Page<'a>, index: usize) -> Vec<Entry<'a>> {
    let id = |r: ObjRef| AnnotationId(r.obj_number.into());
    let each = |(i, (at, dict)): (usize, (Option<ObjRef>, Dict<'a>))| Entry {
        id: at.map_or(AnnotationId(INNER | (index as u64) << 24 | (i as u64 & 0xff_ffff)), id),
        at,
        answers: dict.get_ref("IRT").map(id),
        dict,
    };
    annotations(pdf, page).into_iter().enumerate().map(each).collect()
}

fn on_text(k: AnnotationKind) -> bool {
    matches!(k, AnnotationKind::Highlight | AnnotationKind::Underline | AnnotationKind::Squiggly | AnnotationKind::StrikeOut)
}

/// The points of `v`, x before y, through `t`.
fn through(t: Affine, v: &[f64]) -> Vec<(f32, f32)> {
    v.chunks_exact(2).map(|p| t * Point::new(p[0], p[1])).map(|p| (p.x as f32, p.y as f32)).collect()
}

/// The color in array `key`: gray, RGB or CMYK by its length.
fn rgb(v: &[f64]) -> Option<u32> {
    let c = match *v {
        [g] => [g, g, g],
        [r, g, b] => [r, g, b],
        [c, m, y, k] => [c, m, y].map(|v| (1.0 - v) * (1.0 - k)),
        _ => return None,
    };
    Some(c.iter().fold(0, |out, v| (out << 8) | (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32))
}

fn rgb_at(d: &Dict<'_>, key: &str) -> Option<u32> { rgb(&numbers(d, key, 4)?) }

/// The size and the color that the text operators `da` set.
fn da_parts(da: &str) -> (f32, Option<u32>) {
    let (mut size, mut color, mut given) = (12.0, Some(0), vec![]);
    for word in da.replace('/', " /").split_ascii_whitespace() {
        if let Ok(v) = word.parse::<f64>() {
            given.push(v);
            continue;
        }
        match (word, &given[..]) {
            ("Tf", [v]) if *v > 0.0 => size = *v as f32,
            ("g" | "rg" | "k", v) => color = rgb(v),
            _ => {}
        }
        given.clear();
    }
    (size, color)
}

/// What entry `e` of `page` is; `None` for links, form fields and what this module cannot write.
pub fn annotation(e: &Entry<'_>, page: &Page<'_>) -> Option<Annotation> {
    let d = &e.dict;
    let named = name(d, "Subtype");
    let kind = KINDS.iter().find(|k| k.1.as_bytes() == named)?.0;
    // Reviews such as "accepted" are kept as notes on notes.
    if d.contains_key("StateModel") {
        return None;
    }
    let v = numbers(d, "Rect", 4).filter(|v| v.len() == 4)?;
    let mut a = Annotation::new(kind, shown(page, Rect::new(v[0], v[1], v[2], v[3]).abs()));
    (a.id, a.reply_to) = (Some(e.id), e.answers);
    let to = page.initial_transform(true).to_kurbo();
    let points = |key, most| numbers(d, key, most).unwrap_or_default();
    a.points = match kind {
        _ if on_text(kind) => points("QuadPoints", MAX_POINTS).chunks_exact(8).map(|q| through(to, q)).collect(),
        AnnotationKind::Line => vec![through(to, &points("L", 4))],
        AnnotationKind::Polygon | AnnotationKind::PolyLine => vec![through(to, &points("Vertices", MAX_POINTS))],
        AnnotationKind::Ink => {
            let lists = d.get::<Array<'_>>("InkList");
            lists.iter().flat_map(|l| l.iter::<Array<'_>>()).take(MAX_POINTS).map(|l| through(to, &numbers_in(&l, MAX_POINTS))).collect()
        }
        _ => vec![],
    };
    a.text = even_lines(&text(d, "Contents").unwrap_or_default());
    (a.author, a.subject) = (line(d, "T"), line(d, "Subj"));
    (a.created, a.modified) = (iso_date(&line(d, "CreationDate")), iso_date(&line(d, "M")));
    a.name = plain(name(d, "Name"));
    a.opacity = number(d, "CA").unwrap_or(1.0).clamp(0.0, 1.0) as f32;
    let b = border(d);
    (a.width, a.dashed) = (b.width as f32, b.style == b'D');
    if kind == AnnotationKind::FreeText {
        a.fill = rgb_at(d, "C");
        (a.size, a.color) = da_parts(&text(d, "DA").unwrap_or_default());
    } else {
        (a.color, a.fill) = (rgb_at(d, "C"), rgb_at(d, "IC"));
    }
    if let (AnnotationKind::Line | AnnotationKind::PolyLine, Some(ends)) = (kind, d.get::<Array<'_>>("LE")) {
        let mut ends = ends.iter::<Name<'_>>().map(|n| ENDS.iter().find(|e| e.1.as_bytes() == &n[..]).map_or(LineEnd::None, |e| e.0));
        (a.start, a.end) = (ends.next().unwrap_or_default(), ends.next().unwrap_or_default());
    }
    a.locked = flags(d) & (READ_ONLY | LOCKED) != 0;
    a.hidden = flags(d) & (HIDDEN | NO_VIEW) != 0;
    Some(a)
}

/// `D:20240531093000+02'00'` as `2024-05-31T09:30:00+02:00`; empty for what is no date.
pub fn iso_date(s: &str) -> String {
    let s = s.strip_prefix("D:").unwrap_or(s);
    let digits = s.bytes().take(14).take_while(u8::is_ascii_digit).count();
    if digits < 4 {
        return String::new();
    }
    // Half a part says nothing. The rest is what a missing part stands for.
    let n = digits & !1;
    let d = format!("{}{}", &s[..n], &"00000101000000"[n..]);
    let at = format!("{}-{}-{}T{}:{}:{}", &d[..4], &d[4..6], &d[6..8], &d[8..10], &d[10..12], &d[12..14]);
    let zone = &s.as_bytes()[n..];
    let two = |b: Option<&[u8]>| b.filter(|b| b.iter().all(u8::is_ascii_digit)).map(|b| format!("{}{}", char::from(b[0]), char::from(b[1])));
    match (zone.first(), two(zone.get(1..3))) {
        (Some(b'Z'), _) => at + "Z",
        (Some(&sign @ (b'+' | b'-')), Some(hours)) => {
            let minutes = two(zone.get(4..6)).filter(|_| zone[3] == b'\'').unwrap_or("00".to_owned());
            format!("{at}{}{hours}:{minutes}", char::from(sign))
        }
        _ => at,
    }
}

/// The other way around.
pub fn pdf_date(s: &str) -> Option<String> {
    let shape: String = s.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect();
    let rest = ["0000-00-00T00:00:00", "0000-00-00 00:00:00", "0000-00-00"].iter().find_map(|head| shape.strip_prefix(head))?;
    let (head, zone) = s.split_at(s.len() - rest.len());
    let digits: String = head.chars().filter(char::is_ascii_digit).collect();
    match rest {
        "" | "Z" => Some(format!("D:{digits}{zone}")),
        "+00:00" | "-00:00" => Some(format!("D:{digits}{}'", zone.replace(':', "'"))),
        _ => None,
    }
}

/// Whether two places are the same, for a host that keeps them in less detail.
fn near(a: f32, b: f32) -> bool { (a - b).abs() < 0.01 }

fn same_points(a: &[Vec<(f32, f32)>], b: &[Vec<(f32, f32)>]) -> bool {
    let same = |(a, b): (&Vec<(f32, f32)>, &Vec<(f32, f32)>)| a.len() == b.len() && a.iter().zip(b).all(|(p, q)| near(p.0, q.0) && near(p.1, q.1));
    a.len() == b.len() && a.iter().zip(b).all(same)
}

fn numbers_text(v: &[f64]) -> Vec<u8> {
    let mut o = Ops::default();
    o.list(v);
    o.0
}

fn text_value(s: &str) -> Option<Vec<u8>> {
    let mut out = vec![];
    put_text(&mut out, s);
    Some(out)
}

fn rgb_parts(c: u32) -> [f64; 3] { [16, 8, 0].map(|by| f64::from((c >> by) & 255) / 255.0) }

fn flat(v: &[Point]) -> Vec<f64> { v.iter().flat_map(|p| [p.x, p.y]).collect() }

fn sound(r: Rect) -> Result<Rect, EditError> {
    if r.is_finite() && r.width() > 0.0 && r.height() > 0.0 { Ok(r) } else { Err(EditError::Refused) }
}

fn kurbo_box(r: crate::Rect) -> Rect { Rect::new(r.x0.into(), r.y0.into(), r.x1.into(), r.y1.into()).abs() }

/// Writes the places of `a`, and the box around them. `onto` goes from the page as shown to its own space.
fn put_places(out: &mut Entries, a: &Annotation, onto: Affine) -> Result<(), EditError> {
    let mut around = onto.transform_rect_bbox(kurbo_box(a.area));
    let least = match a.kind {
        k if on_text(k) => 4,
        AnnotationKind::Line | AnnotationKind::PolyLine | AnnotationKind::Polygon => 2,
        AnnotationKind::Ink => 1,
        _ => 0,
    };
    if least > 0 {
        let ends = a.start != LineEnd::None || a.end != LineEnd::None;
        // Room for the width of the lines and for what is on their ends.
        let width = f64::from(a.width);
        let room = if on_text(a.kind) { 0.0 } else if ends { width.max(0.5) * 6.0 } else { width * 1.5 };
        let mut all: Vec<Vec<Point>> = vec![];
        let mut covered: Option<Rect> = None;
        for one in &a.points {
            let exact = on_text(a.kind) || a.kind == AnnotationKind::Line;
            if one.len() < least || (exact && one.len() != least) {
                return Err(EditError::Refused);
            }
            let v: Vec<Point> = one.iter().map(|&(x, y)| onto * Point::new(x.into(), y.into())).collect();
            // A highlight's ends bulge.
            let more = if a.kind == AnnotationKind::Highlight { ((v[0] - v[2]).hypot() / 4.0).min(MAX_BULGE) } else { room };
            for p in &v {
                let r = Rect::from_points(*p, *p).inflate(more, more);
                covered = Some(covered.map_or(r, |c| c.union(r)));
            }
            all.push(v);
        }
        around = covered.ok_or(EditError::Refused)?;
        let several = on_text(a.kind) || a.kind == AnnotationKind::Ink;
        if !several && all.len() != 1 {
            return Err(EditError::Refused);
        }
        let (key, value) = match a.kind {
            AnnotationKind::Line => ("L", numbers_text(&flat(&all[0]))),
            AnnotationKind::PolyLine | AnnotationKind::Polygon => ("Vertices", numbers_text(&flat(&all[0]))),
            AnnotationKind::Ink => ("InkList", [b"[".to_vec(), all.iter().flat_map(|v| numbers_text(&flat(v))).collect(), b"]".to_vec()].concat()),
            _ => ("QuadPoints", numbers_text(&all.iter().flat_map(|v| flat(v)).collect::<Vec<_>>())),
        };
        set(out, key, Some(value));
    }
    let r = sound(around)?;
    set(out, "Rect", Some(numbers_text(&[r.x0, r.y0, r.x1, r.y1])));
    Ok(())
}

fn put_flags(out: &mut Entries, a: &Annotation, had: i64) {
    let mut flags = had & !(READ_ONLY | LOCKED | HIDDEN | NO_VIEW);
    if a.locked {
        flags |= LOCKED;
    }
    if a.hidden {
        flags |= HIDDEN;
    }
    set(out, "F", Some(flags.to_string().into_bytes()));
}

/// Everything that says how `a` looks, save its places. Width and dashes only where a line is drawn.
fn put_looks(out: &mut Entries, a: &Annotation) {
    use AnnotationKind::*;
    let color = |c: u32| Some(numbers_text(&rgb_parts(c)));
    // With older entries that say the same.
    for key in ["DA", "C", "IC", "CA", "ca", "BS", "Border", "LE", "Name"] {
        set(out, key, None);
    }
    if a.kind == FreeText {
        let mut o = Ops::default();
        o.say("(");
        o.put(&rgb_parts(a.color.unwrap_or(0)), "rg /Helv");
        o.put(&[a.size.into()], "Tf)");
        set(out, "DA", Some(o.0));
        set(out, "C", a.fill.and_then(color));
    } else {
        set(out, "C", a.color.and_then(color));
        if matches!(a.kind, Line | Rectangle | Ellipse | Polygon | PolyLine) {
            set(out, "IC", a.fill.and_then(color));
        }
    }
    let opacity = f64::from(a.opacity.clamp(0.0, 1.0));
    set(out, "CA", (opacity < 1.0).then(|| format!("{opacity:.4}").into_bytes()));
    if !on_text(a.kind) && !matches!(a.kind, Note | Stamp | Caret | File) {
        let width = a.width.max(0.0);
        let dash = if a.dashed { format!("/S/D/D[{}]", width.max(0.5) * 3.0) } else { "/S/S".to_owned() };
        set(out, "BS", Some(format!("<</W {width}{dash}>>").into_bytes()));
    }
    if matches!(a.kind, Line | PolyLine) {
        let named = |e| ENDS.iter().find(|n| n.0 == e).map_or("None", |n| n.1);
        let any = a.start != LineEnd::None || a.end != LineEnd::None;
        set(out, "LE", any.then(|| format!("[/{}/{}]", named(a.start), named(a.end)).into_bytes()));
    }
    let mut named = vec![];
    put_name(&mut named, a.name.as_bytes());
    set(out, "Name", (!a.name.is_empty()).then_some(named));
}

fn same_looks(a: &Annotation, b: &Annotation) -> bool {
    let sizes = [(a.opacity, b.opacity), (a.width, b.width), (a.size, b.size)];
    (a.color, a.fill, a.dashed, a.start, a.end, &a.name) == (b.color, b.fill, b.dashed, b.start, b.end, &b.name) && sizes.iter().all(|s| near(s.0, s.1))
}

fn onto(page: &Page<'_>) -> Affine { page.initial_transform(true).to_kurbo().inverse() }

/// The entries of a new annotation. `num` is its number, for a name that no other has.
pub fn new_mark(out: &mut Entries, a: &Annotation, page: &Page<'_>, num: u32) -> Result<(), EditError> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    if a.kind == AnnotationKind::File {
        return Err(EditError::Refused);
    }
    out.clear();
    put_places(out, a, onto(page))?;
    let kind = KINDS.iter().find(|k| k.0 == a.kind).map_or("Text", |k| k.1);
    set(out, "Type", Some(b"/Annot".to_vec()));
    set(out, "Subtype", Some(format!("/{kind}").into_bytes()));
    // Notes keep their size and stay upright, as other programs write them.
    put_flags(out, a, if a.kind == AnnotationKind::Note { PRINTED | KEEPS_SIZE | NO_ROTATE } else { PRINTED });
    put_looks(out, a);
    set(out, "Contents", text_value(&a.text));
    set(out, "T", text_value(&a.author).filter(|_| !a.author.is_empty()));
    set(out, "Subj", text_value(&a.subject).filter(|_| !a.subject.is_empty()));
    let date = |s| pdf_date(s).map(|d| format!("({d})").into_bytes());
    set(out, "CreationDate", date(&a.created));
    set(out, "M", date(&a.modified));
    // Text and stamps stand upright on a page that is turned.
    let degrees = match page.rotation() {
        Rotation::None => 0,
        Rotation::Horizontal => 90,
        Rotation::Flipped => 180,
        Rotation::FlippedHorizontal => 270,
    };
    if degrees != 0 && matches!(a.kind, AnnotationKind::FreeText | AnnotationKind::Stamp) {
        set(out, "Rotate", Some(degrees.to_string().into_bytes()));
    }
    let mut h = DefaultHasher::new();
    (num, &a.modified, &a.author, &a.text).hash(&mut h);
    set(out, "NM", Some(format!("({num}-{:016x})", h.finish()).into_bytes()));
    Ok(())
}

/// `a`, which was added as `was` with the entries `had`, with its points where its new area takes them, and that area in its own space.
/// `None` when the area stays, or the points themselves are new.
pub fn dragged(was: &Annotation, a: &Annotation, had: &Entries, page: &Page<'_>) -> Option<(Annotation, Vec<u8>)> {
    let same = |a: crate::Rect, b: crate::Rect| near(a.x0, b.x0) && near(a.y0, b.y0) && near(a.x1, b.x1) && near(a.y1, b.y1);
    let onto = onto(page);
    let rect = had.iter().find(|e| e.0 == "Rect")?.1.as_deref()?;
    let rect: Vec<f64> = std::str::from_utf8(rect).ok()?.split(|c: char| "[] ".contains(c)).filter_map(|n| n.parse().ok()).collect();
    let now = onto.inverse().transform_rect_bbox(Rect::new(*rect.first()?, *rect.get(1)?, *rect.get(2)?, *rect.get(3)?));
    let shown = crate::Rect { x0: now.x0 as f32, y0: now.y0 as f32, x1: now.x1 as f32, y1: now.y1 as f32 };
    let to = sound(kurbo_box(a.area)).ok()?;
    if a.points.is_empty() || !same_points(&was.points, &a.points) || same(a.area, was.area) || same(a.area, shown) {
        return None;
    }
    let scale = |to: f64, from: f64| if (to - from).abs() < 0.01 || from <= 0.0 { 1.0 } else { to / from };
    let (sx, sy) = (scale(to.width(), now.width()), scale(to.height(), now.height()));
    let through = |&(x, y): &(f32, f32)| ((to.x0 + (f64::from(x) - now.x0) * sx) as f32, (to.y0 + (f64::from(y) - now.y0) * sy) as f32);
    let points = a.points.iter().map(|v| v.iter().map(through).collect()).collect();
    let r = onto.transform_rect_bbox(to);
    Some((Annotation { points, ..a.clone() }, numbers_text(&[r.x0, r.y0, r.x1, r.y1])))
}

/// Makes `e`, which is `now`, say and look what `to` does. What stays the same is left as the file has it, and so is a drawing of its own
/// as long as nothing it shows changes.
pub fn change_mark(out: &mut Entries, e: &Entry<'_>, now: &Annotation, to: &Annotation, page: &Page<'_>) -> Result<(), EditError> {
    let d = &e.dict;
    let to = &Annotation { kind: now.kind, ..to.clone() };
    let mut made: Entries = vec![];
    let mut redraw = false;
    let (p, q) = (now.area, to.area);
    if !to.points.is_empty() && !same_points(&now.points, &to.points) {
        put_places(&mut made, to, onto(page))?;
        set(&mut made, "RD", None);
        redraw = true;
    } else if ![(p.x0, q.x0), (p.y0, q.y0), (p.x1, q.x1), (p.y1, q.y1)].iter().all(|v| near(v.0, v.1)) {
        let p = onto(page).transform_rect_bbox(kurbo_box(p));
        let q = sound(onto(page).transform_rect_bbox(kurbo_box(q)))?;
        let moved = (q.width() - p.width()).abs() < 0.01 && (q.height() - p.height()).abs() < 0.01;
        let scale = |to: f64, from: f64| if moved || from <= 0.0 { 1.0 } else { to / from };
        let (sx, sy) = (scale(q.width(), p.width()), scale(q.height(), p.height()));
        let t = Affine::new([sx, 0.0, 0.0, sy, q.x0 - p.x0 * sx, q.y0 - p.y0 * sy]);
        let through = |v: Vec<f64>| numbers_text(&flat(&v.chunks_exact(2).map(|p| t * Point::new(p[0], p[1])).collect::<Vec<_>>()));
        for key in ["L", "Vertices", "QuadPoints", "CL"] {
            if let Some(v) = numbers(d, key, MAX_POINTS) {
                set(&mut made, key, Some(through(v)));
            }
        }
        if let Some(lists) = d.get::<Array<'_>>("InkList") {
            let all = lists.iter::<Array<'_>>().take(MAX_POINTS).flat_map(|l| through(numbers_in(&l, MAX_POINTS))).collect();
            set(&mut made, "InkList", Some([b"[".to_vec(), all, b"]".to_vec()].concat()));
        }
        set(&mut made, "Rect", Some(numbers_text(&[q.x0, q.y0, q.x1, q.y1])));
        // A drawing moves along. Stretched, its lines would change their width, which only a picture may.
        redraw = !moved && !matches!(now.kind, AnnotationKind::Stamp | AnnotationKind::Note | AnnotationKind::Caret | AnnotationKind::File);
    }
    // A stamp without words is a picture, which has its own colors.
    if !same_looks(now, to) && !(now.kind == AnnotationKind::Stamp && now.name.is_empty() && to.name.is_empty()) {
        put_looks(&mut made, to);
        redraw = true;
    }
    if now.text != to.text {
        set(&mut made, "Contents", text_value(&to.text));
        // The same text with its styles would hide the new one.
        set(&mut made, "RC", None);
        set(&mut made, "DS", None);
        redraw |= now.kind == AnnotationKind::FreeText || d.contains_key("Cap");
    }
    if now.author != to.author {
        set(&mut made, "T", text_value(&to.author));
    }
    if now.subject != to.subject {
        set(&mut made, "Subj", text_value(&to.subject));
    }
    if (now.locked, now.hidden) != (to.locked, to.hidden) {
        put_flags(&mut made, to, flags(d));
    }
    if !made.is_empty() && let Some(date) = pdf_date(&to.modified) {
        set(&mut made, "M", Some(format!("({date})").into_bytes()));
    }
    if redraw {
        set(&mut made, "AP", None);
        set(&mut made, "AS", None);
    }
    *out = made;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_go_both_ways() {
        for (pdf, iso) in [("D:20240531093000+02'00'", "2024-05-31T09:30:00+02:00"), ("D:20240531093000Z", "2024-05-31T09:30:00Z")] {
            assert_eq!(iso_date(pdf), iso);
            assert_eq!(pdf_date(iso).as_deref(), Some(pdf));
        }
        assert_eq!(iso_date("D:2024"), "2024-01-01T00:00:00");
        assert_eq!(iso_date("D:20240531093000+0é"), "2024-05-31T09:30:00");
        assert_eq!((iso_date("soon"), pdf_date("soon")), (String::new(), None));
    }

    #[test]
    fn text_operators_give_size_and_color() {
        assert_eq!(da_parts("1 0 0 rg /Helv 9 Tf"), (9.0, Some(0xff0000)));
        assert_eq!(da_parts("/Helv 0 Tf 0 0 0 1 k"), (12.0, Some(0)));
    }
}
