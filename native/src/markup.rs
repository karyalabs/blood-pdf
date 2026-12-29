//! Drawings for comments that bring none: highlights, lines, shapes, ink, notes and text boxes, and the borders of links. This is
//! `render/markup.blood` in Rust. Shapes are written in the page's own space.
use crate::file::{MAX_POINTS, name, number, numbers, numbers_in, sound_box, text};
use crate::form::Form;
use crate::look::{Border, Look, border, color, turned};
use crate::ops::{Ops, paint};
use crate::typeset::{self, broken};
use hayro_interpret::hayro_syntax::object::{Array, Dict, Name, Object};
use hayro_interpret::kurbo::{Affine, Point, Rect, Vec2};

const NOTE_SIZE: f64 = 20.0;
/// A smaller box than this only says where a note is.
const NOTE_LEAST: f64 = 8.0;
/// A patch over a whole paragraph must not bulge into what is beside it.
pub const MAX_BULGE: f64 = 4.0;

pub fn look<'a>(a: &Dict<'a>, form: &Form<'a>) -> Option<Look<'a>> {
    let kind = name(a, "Subtype");
    let mut look = content(a, &kind, form)?;
    look.alpha = number(a, "CA").unwrap_or(1.0).clamp(0.0, 1.0);
    look.multiply = kind == b"Highlight";
    Some(look)
}

fn content<'a>(a: &Dict<'a>, kind: &[u8], form: &Form<'a>) -> Option<Look<'a>> {
    let rect = sound_box(a, "Rect");
    let b = border(a);
    let mut o = Ops::default();
    match kind {
        b"Highlight" | b"Underline" | b"Squiggly" | b"StrikeOut" => text_marks(a, kind, rect, &mut o)?,
        b"Line" => return line(a, &b, form),
        b"Polygon" | b"PolyLine" => {
            let v = numbers(a, "Vertices", MAX_POINTS).filter(|v| v.len() >= 4)?;
            let closed = kind == b"Polygon";
            pen(a, &b, &mut o);
            let fill = closed && color(a, "IC", true, &mut o);
            o.line(&v);
            o.put(&[], if closed { paint(fill, b.width > 0.0, true) } else { "S" });
            if !closed {
                let p: Vec<Point> = v.chunks_exact(2).map(|p| Point::new(p[0], p[1])).collect();
                line_ends(a, b.width, [p[1], p[0]], [p[p.len() - 2], p[p.len() - 1]], &mut o);
            }
        }
        b"Ink" => {
            pen(a, &b, &mut o);
            o.put(&[1.0], "J");
            o.put(&[1.0], "j");
            for list in a.get::<Array<'_>>("InkList")?.iter::<Array<'_>>().take(MAX_POINTS) {
                let v = numbers_in(&list, MAX_POINTS);
                if v.len() < 2 {
                    continue;
                }
                o.line(&v);
                // A dot is a stroke that goes nowhere.
                if v.len() < 4 {
                    o.put(&v[..2], "l");
                }
                o.put(&[], "S");
            }
        }
        b"Link" => {
            let r = inset(rect?, b.width / 2.0)?;
            // By the book a link that says nothing of a border has a thin black one. No program draws it.
            if !(a.contains_key("BS") || a.contains_key("Border")) || b.width <= 0.0 {
                return None;
            }
            pen(a, &b, &mut o);
            if b.style == b'U' { o.line(&[r.x0, r.y0, r.x1, r.y0]) } else { o.rect(r) }
            o.put(&[], "S");
        }
        b"FreeText" => return text_box(a, &b, rect?, form),
        b"Stamp" => return stamp(a, rect?, form),
        b"Square" | b"Circle" => {
            let r = inner_box(a, rect?, b.width / 2.0)?;
            pen(a, &b, &mut o);
            let fill = color(a, "IC", true, &mut o);
            if kind == b"Square" { o.rect(r) } else { o.circle(r) }
            o.put(&[], paint(fill, b.width > 0.0, false));
        }
        b"Text" => {
            // Some notes give only the corner their icon hangs from, or a box too small to see it in.
            let v = numbers(a, "Rect", 4).filter(|v| v.len() == 4)?;
            let hung = Rect::new(v[0], v[3] - NOTE_SIZE, v[0] + NOTE_SIZE, v[3]);
            let small = |r: &Rect| r.width().min(r.height()) < NOTE_LEAST;
            note(a, rect.map_or(hung, |r| if small(&r) { Rect::new(r.x0, r.y1 - NOTE_SIZE, r.x0 + NOTE_SIZE, r.y1) } else { r }), &mut o);
        }
        b"Caret" => caret(a, inner_box(a, rect?, 0.0)?, &mut o),
        b"FileAttachment" => clip(a, rect?, &mut o),
        _ => return None,
    }
    Some(Look::new(o, None, false))
}

/// Pen and stroke color of a shape; black when it names none.
fn pen(a: &Dict<'_>, b: &Border, o: &mut Ops) {
    color(a, "C", false, o);
    b.pen(o);
}

/// An annotation's box less the margins it names in `RD` and `less` on each side.
fn inner_box(a: &Dict<'_>, r: Rect, less: f64) -> Option<Rect> {
    let r = match numbers(a, "RD", 4).as_deref() {
        Some(&[x0, y0, x1, y1]) => Rect::new(r.x0 + x0, r.y0 + y0, r.x1 - x1, r.y1 - y1),
        _ => r,
    };
    inset(r, less)
}

fn inset(r: Rect, by: f64) -> Option<Rect> {
    let r = Rect::new(r.x0 + by, r.y0 + by, r.x1 - by, r.y1 - by);
    (r.x1 > r.x0 && r.y1 > r.y0).then_some(r)
}

/// The direction of a vector; to the right when it has no length.
fn unit(v: Vec2) -> Vec2 { if v.hypot() > 0.0 { v / v.hypot() } else { Vec2::new(1.0, 0.0) } }

/// Marks on text. Each patch of `QuadPoints` gives its top left, top right, bottom left and bottom right.
fn text_marks(a: &Dict<'_>, kind: &[u8], rect: Option<Rect>, o: &mut Ops) -> Option<()> {
    let highlight = kind == b"Highlight";
    let mut v = numbers(a, "QuadPoints", MAX_POINTS).unwrap_or_default();
    if v.len() < 8 {
        let b = rect?;
        v = vec![b.x0, b.y1, b.x1, b.y1, b.x0, b.y0, b.x1, b.y0];
    }
    if !color(a, "C", highlight, o) && highlight {
        o.put(&[1.0, 1.0, 0.0], "rg");
    }
    for q in v.chunks_exact(8) {
        let [tl, tr, bl, br] = [0, 2, 4, 6].map(|i| Point::new(q[i], q[i + 1]));
        // Along the bottom edge and up the left one.
        let (along, up) = (unit(br - bl), unit(tl - bl));
        let height = (tl - bl).hypot();
        let mut to = |points: &[Point], name| o.put(&points.iter().flat_map(|p| [p.x, p.y]).collect::<Vec<_>>(), name);
        match kind {
            b"Highlight" => {
                // The ends bulge, as a marker's do.
                let bulge = (height / 4.0).min(MAX_BULGE);
                to(&[bl], "m");
                to(&[bl + (up - along) * bulge, tl - (up + along) * bulge, tl], "c");
                to(&[tr], "l");
                to(&[tr + (along - up) * bulge, br + (along + up) * bulge, br], "c");
                to(&[], "h");
            }
            b"Squiggly" => {
                let length = (br - bl).hypot().min(20_000.0);
                to(&[bl + up], "m");
                for i in 1..=(length / 2.0).ceil() as usize {
                    let rise = if i % 2 == 1 { 3.0 } else { 1.0 };
                    to(&[bl + along * (i as f64 * 2.0).min(length) + up * rise], "l");
                }
            }
            _ => {
                let rise = up * if kind == b"Underline" { 1.0 } else { height / 2.0 };
                to(&[bl + rise], "m");
                to(&[br + rise], "l");
            }
        }
    }
    o.put(&[], if highlight { "f" } else { "S" });
    Some(())
}

/// The shapes in `LE` on the ends of a line. Each segment runs from inside the line to its end.
fn line_ends(a: &Dict<'_>, width: f64, first: [Point; 2], last: [Point; 2], o: &mut Ops) {
    let Some(ends) = a.get::<Object<'_>>("LE") else { return };
    let fill = color(a, "IC", true, o);
    match ends {
        Object::Array(two) => {
            for (kind, at) in two.iter::<Name<'_>>().zip([first, last]) {
                line_end(&kind, at, width, fill, o);
            }
        }
        // A text box has only one, for the end of its callout.
        Object::Name(kind) => line_end(&kind, last, width, fill, o),
        _ => {}
    }
}

fn line_end(kind: &[u8], [from, to]: [Point; 2], width: f64, fill: bool, o: &mut Ops) {
    let along = unit(to - from);
    let size = 6.0 * width.max(0.5);
    let half = size / 2.0;
    let points: &[(f64, f64)] = match kind {
        b"OpenArrow" | b"ClosedArrow" => &[(-size * 0.866, half), (0.0, 0.0), (-size * 0.866, -half)],
        b"ROpenArrow" | b"RClosedArrow" => &[(size * 0.866, half), (0.0, 0.0), (size * 0.866, -half)],
        b"Diamond" => &[(-half, 0.0), (0.0, half), (half, 0.0), (0.0, -half)],
        b"Square" => &[(-half, -half), (-half, half), (half, half), (half, -half)],
        b"Butt" => &[(0.0, half), (0.0, -half)],
        b"Slash" => &[(half * 0.577, size * 0.866), (-half * 0.577, -size * 0.866)],
        b"Circle" => {
            o.circle(Rect::from_center_size(to, (size, size)));
            return o.put(&[], paint(fill, true, false));
        }
        _ => return,
    };
    let turn = Affine::new([along.x, along.y, -along.y, along.x, to.x, to.y]);
    let path: Vec<f64> = points.iter().map(|&p| turn * Point::from(p)).flat_map(|p| [p.x, p.y]).collect();
    o.line(&path);
    let closed = points.len() == 4 || matches!(kind, b"ClosedArrow" | b"RClosedArrow");
    o.put(&[], paint(fill && closed, true, closed));
}

fn line<'a>(a: &Dict<'a>, b: &Border, form: &Form<'a>) -> Option<Look<'a>> {
    let v = numbers(a, "L", 4).filter(|v| v.len() == 4)?;
    let (start, end) = (Point::new(v[0], v[1]), Point::new(v[2], v[3]));
    let (u, length) = (unit(end - start), (end - start).hypot());
    // Along the line from its start, and to its left.
    let turn = Affine::new([u.x, u.y, -u.y, u.x, start.x, start.y]);
    let at = |x: f64, y: f64| turn * Point::new(x, y);
    let lead = number(a, "LL").unwrap_or(0.0);
    let side = if lead < 0.0 { -1.0 } else { 1.0 };
    let past = number(a, "LLE").unwrap_or(0.0).abs() * side;
    let gap = number(a, "LLO").unwrap_or(0.0).abs() * side;
    // A caption on the line leaves a gap in it.
    let mut caption = None;
    if a.get::<bool>("Cap") == Some(true) {
        let mut face = form.fonts.face("/Helv 9 Tf 0 g", &[])?;
        let set = form.fonts.letters(&mut face, &text(a, "Contents").unwrap_or_default());
        caption = Some((face, set)).filter(|c| !c.1.is_empty());
    }
    let wide = caption.as_ref().map_or(0.0, |c| typeset::width(&c.1) * 9.0);
    let above = name(a, "CP") == b"Top";
    let offset = numbers(a, "CO", 2).filter(|v| v.len() == 2).unwrap_or(vec![0.0, 0.0]);
    let middle = length / 2.0 + offset[0];
    let mut o = Ops::default();
    pen(a, b, &mut o);
    let mut part = |p: Point, q: Point| o.line(&[p.x, p.y, q.x, q.y]);
    if caption.is_none() || above || wide + 4.0 >= length {
        part(at(0.0, lead), at(length, lead));
    } else {
        part(at(0.0, lead), at(middle - wide / 2.0 - 2.0, lead));
        part(at(middle + wide / 2.0 + 2.0, lead), at(length, lead));
    }
    if lead != 0.0 {
        part(at(0.0, gap), at(0.0, lead + past));
        part(at(length, gap), at(length, lead + past));
    }
    o.put(&[], "S");
    let (from, to) = (at(0.0, lead), at(length, lead));
    line_ends(a, b.width, [to, from], [from, to], &mut o);
    let Some((face, set)) = caption else { return Some(Look::new(o, None, false)) };
    let rise = if above { b.width + 2.0 } else { -3.0 } + offset[1];
    let p = at(middle - wide / 2.0, lead + rise);
    o.put(&[], "q");
    o.put(&[u.x, u.y, -u.y, u.x, p.x, p.y], "cm");
    face.show(&mut o, &set, 0.0, 0.0);
    o.put(&[], "Q");
    Some(Look::new(o, Some(face.resources), face.lacks))
}

fn text_box<'a>(a: &Dict<'a>, b: &Border, rect: Rect, form: &Form<'a>) -> Option<Look<'a>> {
    let r = inner_box(a, rect, 0.0)?;
    let mut face = form.fonts.face(&form.da(a), &[])?;
    if face.size == 0.0 {
        face.size = 12.0;
    }
    let set = form.fonts.letters(&mut face, &text(a, "Contents").unwrap_or_default());
    let mut o = Ops::default();
    let fill = color(a, "C", true, &mut o);
    // The border has the color of the text, unless the box has no border.
    let bordered = b.width > 0.0 && (a.contains_key("BS") || a.contains_key("Border") || fill);
    o.say(&face.stroke);
    b.pen(&mut o);
    o.rect(r.inset(if bordered { -b.width / 2.0 } else { 0.0 }));
    o.put(&[], paint(fill, bordered, false));
    let call = numbers(a, "CL", 6).unwrap_or_default();
    if call.len() >= 4 {
        o.line(&call);
        o.put(&[], "S");
        let ends = [Point::new(call[2], call[3]), Point::new(call[0], call[1])];
        line_ends(a, b.width, ends, ends, &mut o);
    }
    let margin = b.width + 2.0;
    let (place, w, h) = turned(r, number(a, "Rotate").unwrap_or(0.0));
    o.put(&[], "q");
    o.put(&place.as_coeffs(), "cm");
    let lines = broken(&set, (w - margin * 2.0) / face.size);
    face.show_lines(&mut o, &set, &lines, form.quad(a), margin, h - margin, w - margin);
    o.put(&[], "Q");
    Some(Look::new(o, Some(face.resources), face.lacks))
}

/// A stamp: its name in a frame.
fn stamp<'a>(a: &Dict<'a>, r: Rect, form: &Form<'a>) -> Option<Look<'a>> {
    // Names like `NotApproved`, some with a prefix from the program that made them.
    let mut name = String::from_utf8_lossy(&name(a, "Name")).into_owned();
    if name.is_empty() {
        name = "Draft".to_owned();
    }
    for prefix in ["SB", "SH", "#"] {
        name = name.strip_prefix(prefix).map_or(name.clone(), str::to_owned);
    }
    let mut words = String::new();
    for c in name.chars() {
        if c.is_ascii_uppercase() && !words.is_empty() {
            words.push(' ');
        }
        words.push(c.to_ascii_uppercase());
    }
    let mut face = form.fonts.face("/HeBo 1 Tf 0.75 0.1 0.1 rg", &[])?;
    let set = form.fonts.letters(&mut face, &words);
    let wide = typeset::width(&set);
    let line = r.width().min(r.height()) / 20.0;
    face.size = (r.height() * 0.6).min(r.width() * 0.86 / wide.max(0.1));
    let mut o = Ops::default();
    if color(a, "C", false, &mut o) {
        color(a, "C", true, &mut o);
        face.color.clear();
    } else {
        o.say(&face.stroke);
    }
    o.put(&[line], "w");
    o.rect(r.inset(-line));
    o.put(&[], "S");
    face.show(&mut o, &set, r.center().x - wide * face.size / 2.0, r.center().y - face.size * 0.36);
    Some(Look::new(o, Some(face.resources), face.lacks))
}

fn caret(a: &Dict<'_>, r: Rect, o: &mut Ops) {
    if !color(a, "C", true, o) {
        o.put(&[0.0, 0.0, 1.0], "rg");
    }
    let (w, h, mid) = (r.width(), r.height(), r.center().x);
    o.put(&[r.x0, r.y0], "m");
    o.put(&[r.x0 + w * 0.3, r.y0 + h * 0.1, mid, r.y0 + h * 0.4, mid, r.y1], "c");
    o.put(&[mid, r.y0 + h * 0.4, r.x1 - w * 0.3, r.y0 + h * 0.1, r.x1, r.y0], "c");
    o.put(&[], "f");
}

/// Takes a square of 24 units to the top left corner of a box, where a note's icon stays.
fn icon(r: Rect, o: &mut Ops) {
    let size = r.width().min(r.height()) / 24.0;
    o.put(&[size, 0.0, 0.0, size, r.x0, r.y1 - 24.0 * size], "cm");
    o.put(&[1.0], "j");
    o.put(&[1.0], "J");
}

/// A sheet with a folded corner and lines of writing.
fn note(a: &Dict<'_>, r: Rect, o: &mut Ops) {
    icon(r, o);
    if !color(a, "C", true, o) {
        o.put(&[1.0, 0.9, 0.4], "rg");
    }
    o.put(&[0.2], "G");
    o.put(&[1.2], "w");
    o.line(&[3.0, 2.0, 3.0, 22.0, 15.0, 22.0, 21.0, 16.0, 21.0, 2.0]);
    o.put(&[], "b");
    o.line(&[15.0, 22.0, 15.0, 16.0, 21.0, 16.0]);
    [12.5, 9.0, 5.5].iter().for_each(|&y| o.line(&[6.5, y, 17.5, y]));
    o.put(&[], "S");
}

/// A paper clip.
fn clip(a: &Dict<'_>, r: Rect, o: &mut Ops) {
    icon(r, o);
    o.put(&[1.8], "w");
    if !color(a, "C", false, o) {
        o.put(&[0.3], "G");
    }
    o.put(&[16.0, 17.0], "m");
    o.put(&[16.0, 7.0], "l");
    o.put(&[16.0, 1.5, 8.0, 1.5, 8.0, 7.0], "c");
    o.put(&[8.0, 18.0], "l");
    o.put(&[8.0, 22.0, 13.5, 22.0, 13.5, 18.0], "c");
    o.put(&[13.5, 8.0], "l");
    o.put(&[13.5, 6.0, 10.7, 6.0, 10.7, 8.0], "c");
    o.put(&[10.7, 16.0], "l");
    o.put(&[], "S");
}
