//! Drawings for form fields that bring none, or whose form asks for new ones. This is `render/field.blood` in Rust.
use crate::file::{number, sound_box, text};
use crate::form::*;
use crate::look::{Look, border, color, turned};
use crate::ops::Ops;
use crate::typeset::{self, Face, LEADING, Line, RISE, Typed, broken};
use hayro_interpret::hayro_syntax::object::Dict;
use hayro_interpret::kurbo::Rect;

/// The room above the first line of a field with several.
const BLOCK_MARGIN: f64 = 3.0;

pub fn holds_text(a: &Dict<'_>) -> bool { matches!(&field_type(a)[..], b"Tx" | b"Ch") }

pub fn look<'a>(a: &Dict<'a>, form: &Form<'a>) -> Option<Look<'a>> {
    let mk = a.get::<Dict<'a>>("MK");
    let (place, w, h) = turned(sound_box(a, "Rect")?, mk.as_ref().and_then(|d| number(d, "R")).unwrap_or(0.0));
    let kind = field_type(a);
    let flags = field_flags(a);
    let mut o = Ops::default();
    let b = border(a);
    let round = kind == b"Btn" && flags & RADIO != 0;
    let framed = frame(mk.as_ref(), &b, round, w, h, &mut o);
    // Without a border there is no room to leave for one.
    let edge = if !framed { 1.0 } else if matches!(b.style, b'B' | b'I') { b.width * 2.0 } else { b.width };
    let own = crate::look::own_stream(a).and_then(|s| s.dict().get::<Dict<'a>>("Resources"));
    // Reading a font can take longer than the rest of the page, so only for text that is there.
    let face = || form.fonts.face(&form.da(a), &[a.get::<Dict<'a>>("DR"), own.clone()]);
    let done = |o: Ops, face: Option<Face<'a>>| {
        let lacks = face.as_ref().is_some_and(|f| f.lacks);
        Some(Look { place, size: Some((w, h)), ..Look::new(o, face.map(|f| f.resources), lacks) })
    };
    if kind == b"Btn" {
        if flags & PUSH == 0 && !is_on(a) {
            return done(o, None);
        }
        let mut face = face()?;
        let caption = mk.as_ref().and_then(|d| text(d, "CA")).unwrap_or_default();
        let (set, share) = if flags & PUSH != 0 {
            (form.fonts.letters(&mut face, &caption), 0.8)
        } else {
            let code = caption.chars().next().and_then(|c| u8::try_from(c).ok()).unwrap_or(if round { b'l' } else { b'4' });
            if round && code == b'l' {
                // Most radio buttons: a dot half as wide as the ring around it.
                let dot = w.min(h) / 2.0 - edge;
                o.say(&face.color);
                o.circle(Rect::from_center_size((w / 2.0, h / 2.0), (dot, dot)));
                o.put(&[], "f");
                return done(o, None);
            }
            face.size = 0.0;
            (form.fonts.dingbat(&mut face, code), 0.95)
        };
        if set.is_empty() {
            return done(o, None);
        }
        let wide = typeset::width(&set);
        if face.size == 0.0 {
            face.size = ((h - edge * 2.0) * share).min((w - edge * 2.0) / wide.max(0.1));
        }
        face.show(&mut o, &set, (w - wide * face.size) / 2.0, h / 2.0 - face.size * 0.35);
        return done(o, Some(face));
    }
    if !holds_text(a) {
        return done(o, None);
    }
    let quad = form.quad(a);
    // Text stays within the border.
    o.put(&[edge, edge, w - edge * 2.0, h - edge * 2.0], "re");
    o.put(&[], "W");
    o.put(&[], "n");
    if kind == b"Ch" && flags & COMBO == 0 {
        let mut face = face()?;
        rows(a, form, &mut face, quad, edge, w, h, &mut o);
        return done(o, Some(face));
    }
    let mut value = if kind == b"Ch" { chosen_text(a) } else { value_text(a) };
    let many = kind == b"Tx" && flags & MULTILINE != 0;
    let mut red = false;
    if flags & PASSWORD == 0 {
        if let Some(shown) = form.formatted(a, &value) {
            (value, red) = shown;
        }
    } else if kind == b"Tx" {
        value = "*".repeat(value.chars().count());
    }
    if !many {
        value = value.replace(|c| c < ' ', " ");
    }
    let cells = if kind == b"Tx" && flags & COMB != 0 && flags & (MULTILINE | PASSWORD) == 0 { limit(a).min(10_000) } else { 0 };
    let left = edge + 2.0;
    if cells > 0 && framed {
        (1..cells).for_each(|i| o.line(&[w * i as f64 / cells as f64, 0.0, w * i as f64 / cells as f64, h]));
        o.put(&[], "S");
    }
    if value.is_empty() {
        return done(o, None);
    }
    let mut face = face()?;
    if red {
        face.color = "1 0 0 rg\n".to_owned();
    }
    let set = form.fonts.letters(&mut face, &value);
    if many {
        block(&mut o, &mut face, &set, quad, left, w - left, h - edge - BLOCK_MARGIN);
    } else if cells > 0 {
        let cell = w / cells as f64;
        if face.size == 0.0 {
            face.size = fitting(h - edge * 2.0, w, 0.0).min(cell);
        }
        // One character in the middle of each cell.
        let empty = cells - set.len().min(cells);
        for (i, l) in set.iter().take(cells).enumerate() {
            let at = empty * usize::from(quad) / 2 + i;
            face.show(&mut o, &[*l], cell * (at as f64 + 0.5) - l.width * face.size / 2.0, h / 2.0 - face.size * 0.36);
        }
    } else {
        let wide = typeset::width(&set);
        if face.size == 0.0 {
            face.size = fitting(h - edge * 2.0, w - left * 2.0, wide);
        }
        // Capitals sit in the middle.
        let top = h / 2.0 - face.size * 0.36 + face.size * RISE;
        face.show_lines(&mut o, &set, &[Line { from: 0, to: set.len(), width: wide }], quad, left, top, w - left);
    }
    done(o, Some(face))
}

/// The size at which text `wide` ems long fills a line.
fn fitting(height: f64, room: f64, wide: f64) -> f64 {
    let size = height / LEADING;
    (if wide * size > room { room / wide } else { size }).max(1.0)
}

/// Draws a field's background and border. Tells whether it has a border.
fn frame(mk: Option<&Dict<'_>>, b: &crate::look::Border, round: bool, w: f64, h: f64, o: &mut Ops) -> bool {
    let Some(mk) = mk else { return false };
    let small = w.min(h);
    let ring = Rect::from_center_size((w / 2.0, h / 2.0), (small, small));
    if color(mk, "BG", true, o) {
        if round { o.circle(ring) } else { o.put(&[0.0, 0.0, w, h], "re") }
        o.put(&[], "f");
    }
    if b.width <= 0.0 || !color(mk, "BC", false, o) {
        return false;
    }
    let half = b.width / 2.0;
    let raised = b.style == b'B';
    if (raised || b.style == b'I') && !round {
        // Light from the top left: two bent strips inside the border.
        let (i, j) = (b.width, b.width * 2.0);
        o.put(&[if raised { 1.0 } else { 0.5 }], "g");
        o.line(&[i, i, i, h - i, w - i, h - i, w - j, h - j, j, h - j, j, j]);
        o.put(&[], "f");
        o.put(&[if raised { 0.5 } else { 0.75 }], "g");
        o.line(&[i, i, w - i, i, w - i, h - i, w - j, h - j, w - j, j, j, j]);
        o.put(&[], "f");
    }
    b.pen(o);
    if round {
        o.circle(ring.inset(-half));
    } else if b.style == b'U' {
        o.line(&[0.0, half, w, half]);
    } else {
        o.put(&[half, half, w - b.width, h - b.width], "re");
    }
    o.put(&[], "S");
    true
}

/// The rows of a list box that fit, from its first visible one.
#[allow(clippy::too_many_arguments)]
fn rows<'a>(a: &Dict<'a>, form: &Form<'a>, face: &mut Face<'a>, quad: u8, edge: f64, w: f64, h: f64, o: &mut Ops) {
    let options = options(a);
    let picked = picked(a, &options);
    if face.size == 0.0 {
        face.size = 12.0;
    }
    let row = face.size * LEADING;
    let first = inherited_number(a, "TI").unwrap_or(0.0).max(0.0) as usize;
    let shown: Vec<usize> = (first..options.len()).take((h / row).ceil().clamp(0.0, 10_000.0) as usize).collect();
    // All rows are set at once, so that they share a font.
    let all: Vec<String> = shown.iter().map(|&i| options[i].1.replace(|c| c < ' ', " ")).collect();
    let set = form.fonts.letters(face, &all.join("\n"));
    let top = h - edge;
    for (k, _) in shown.iter().enumerate().filter(|(_, i)| picked.contains(i)) {
        o.put(&[0.6, 0.757, 0.855], "rg");
        o.put(&[edge, top - row * (k as f64 + 1.0), w - edge * 2.0, row], "re");
        o.put(&[], "f");
    }
    face.show_lines(o, &set, &broken(&set, f64::INFINITY), quad, edge + 2.0, top, w - edge - 2.0);
}

/// Text of several lines, at the largest size that fits when the field leaves that open.
fn block(o: &mut Ops, face: &mut Face<'_>, set: &[Typed], quad: u8, left: f64, right: f64, top: f64) {
    let open = face.size == 0.0;
    if open {
        face.size = 12.0;
    }
    let mut lines = broken(set, (right - left) / face.size);
    while open && face.size > 4.0 && lines.len() as f64 * face.size * LEADING > top {
        face.size -= 0.5;
        lines = broken(set, (right - left) / face.size);
    }
    face.show_lines(o, set, &lines, quad, left, top, right);
}
