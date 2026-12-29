//! The pictures that a page shows, and moving, resizing, replacing and deleting them. Each keeps what made it look as it did, a cut around it
//! among that, and is drawn anew where it goes. This is `render/page_pictures.blood` in Rust.
use crate::redact_shapes::put_fine;
use hayro_interpret::font::GlyphRun;
use hayro_interpret::hayro_syntax::content::UntypedIter;
use hayro_interpret::hayro_syntax::object::{Object, ObjectIdentifier};
use hayro_interpret::kurbo::{Affine, BezPath, Point, Rect};
use hayro_interpret::{BlendMode, ClipPath, Device, DrawMode, DrawProps, Image, ImageDrawProps, SoftMask};
use std::collections::BTreeSet;
use std::ops::Range;

/// A picture on a page. A stamp or another annotation is not one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PagePicture {
    /// What it fills, in points from the top left corner of the page as shown. What a cut around it hides does not count.
    pub area: crate::Rect,
    /// It is part of a drawing that other places may use too, and cannot change.
    pub shared: bool,
}

/// Writes down the pictures that show.
#[derive(Default)]
pub struct Shown {
    /// The box of each, and where the operator is in the page's content that shows it. Those in forms have none.
    found: Vec<(Rect, Option<usize>)>,
    at: usize,
    forms: usize,
}

impl<'a> Device<'a> for Shown {
    fn draw_glyph_run(&mut self, _: &GlyphRun<'_, 'a>, _: DrawProps<'a>, _: &DrawMode) {}
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn draw_rect(&mut self, _: &Rect, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_clip_rect(&mut self, _: &Rect) {}
    fn pop_clip(&mut self) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) {}
    fn pop_transparency_group(&mut self) {}

    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        let at = props.transform.transform_rect_bbox(Rect::new(0.0, 0.0, image.width().into(), image.height().into()));
        self.found.push((at, (self.forms == 0).then_some(self.at)));
    }

    fn at_instruction(&mut self, from: usize) {
        if self.forms == 0 {
            self.at = from;
        }
    }

    fn begin_form(&mut self, _: Option<ObjectIdentifier>) { self.forms += 1; }
    fn end_form(&mut self) { self.forms = self.forms.saturating_sub(1); }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    State,
    Space,
    Color,
    Cut,
}

/// An operator whose effect is in force.
#[derive(Clone)]
struct Held {
    kind: Kind,
    /// Where it is in the content, with its operands or its path.
    place: Range<usize>,
    ctm: Affine,
    /// How many `q` were open.
    level: usize,
    /// The box around a cut, on the page as shown.
    around: Rect,
}

/// Where the content goes on with less in force.
struct WayOut {
    level: usize,
    at: usize,
    ctm: Affine,
}

struct Picked {
    place: Range<usize>,
    ctm: Affine,
    level: usize,
    held: Vec<Held>,
    exits: Vec<WayOut>,
}

/// A picture that shows.
pub struct Found {
    area: Rect,
    /// `None` for one in a form.
    own: Option<Picked>,
}

const MOST_HELD: usize = 1024;

/// The box around the square from 0 to 1.
fn square(m: Affine) -> Rect { m.transform_rect_bbox(Rect::new(0.0, 0.0, 1.0, 1.0)) }

/// Whether cut `c` belongs to a picture in `b`: one that goes around more than the picture is for others as well.
fn is_own_cut(c: Rect, b: Rect) -> bool {
    let (dx, dy) = (1.0 + b.width() * 0.02, 1.0 + b.height() * 0.02);
    c.x0 >= b.x0 - dx && c.x1 <= b.x1 + dx && c.y0 >= b.y0 - dy && c.y1 <= b.y1 + dy
}

/// Goes through the content of a page for what is in force at the operators that start at `wanted`. `view` takes the page to the page as shown.
fn pick(body: &[u8], view: Affine, wanted: &BTreeSet<usize>) -> Vec<Picked> {
    let mut out: Vec<Picked> = vec![];
    let mut ctm = view;
    let mut held: Vec<Held> = vec![];
    // The transform at each `q`, and how many of `held` there were.
    let mut open: Vec<(Affine, usize)> = vec![];
    // Where the path that is being made starts, and its points.
    let mut path: Option<usize> = None;
    let mut points: Vec<Point> = vec![];
    let mut ops = UntypedIter::new(body);
    loop {
        let (op, v): (Vec<u8>, Vec<f64>) = {
            let Some(ins) = ops.next() else { break };
            (ins.operator.to_vec(), ins.operands().map_while(|o| if let Object::Number(n) = o { Some(n.as_f64()) } else { None }).collect())
        };
        let place = ops.place();
        let level = open.len();
        let mut kind = None;
        match &op[..] {
            b"q" => open.push((ctm, held.len())),
            b"Q" => {
                let Some((was, n)) = open.pop() else { continue };
                ctm = was;
                held.truncate(n);
                for p in out.iter_mut().rev() {
                    if p.level == 0 {
                        break;
                    }
                    if p.level >= level {
                        p.level = level - 1;
                        p.exits.push(WayOut { level: level - 1, at: place.end, ctm });
                    }
                }
            }
            b"cm" if v.len() >= 6 => ctm *= Affine::new([v[0], v[1], v[2], v[3], v[4], v[5]]),
            b"m" | b"l" | b"c" | b"v" | b"y" => {
                path.get_or_insert(place.start);
                points.extend(v.chunks_exact(2).map(|p| Point::new(p[0], p[1])));
            }
            b"re" if v.len() >= 4 => {
                path.get_or_insert(place.start);
                points.extend([Point::new(v[0], v[1]), Point::new(v[0] + v[2], v[1]), Point::new(v[0], v[1] + v[3]), Point::new(v[0] + v[2], v[1] + v[3])]);
            }
            b"W" | b"W*" => {
                if let (Some(from), true) = (path, held.len() <= MOST_HELD) {
                    let mut all = points.iter().map(|p| ctm * *p);
                    let around = all.next().map_or(Rect::ZERO, |p| all.fold(Rect::from_points(p, p), |r, p| r.union_pt(p)));
                    held.push(Held { kind: Kind::Cut, place: from..place.end, ctm, level, around });
                }
            }
            b"n" | b"f" | b"F" | b"f*" | b"S" | b"s" | b"B" | b"B*" | b"b" | b"b*" => {
                path = None;
                points.clear();
            }
            b"gs" => kind = Some(Kind::State),
            b"cs" => kind = Some(Kind::Space),
            b"g" | b"rg" | b"k" | b"sc" | b"scn" => kind = Some(Kind::Color),
            b"Do" | b"BI" if wanted.contains(&place.start) => out.push(Picked { place: place.clone(), ctm, level, held: held.clone(), exits: vec![] }),
            _ => {}
        }
        let Some(kind) = kind else { continue };
        // One color takes the place of another; states can say different things.
        if kind != Kind::State {
            let floor = open.last().map_or(0, |o| o.1);
            if let Some(i) = held[floor..].iter().rposition(|h| h.kind == kind) {
                held.remove(floor + i);
            }
        } else if held.len() > MOST_HELD {
            continue;
        }
        held.push(Held { kind, place, ctm, level, around: Rect::ZERO });
    }
    out
}

impl Shown {
    /// The pictures in drawing order. `body` is the content of the page.
    pub fn all(self, body: &[u8], view: Affine) -> Vec<Found> {
        let wanted = self.found.iter().filter_map(|f| f.1).collect();
        let mut picked: Vec<Option<Picked>> = pick(body, view, &wanted).into_iter().map(Some).collect();
        let one = |(around, at): (Rect, Option<usize>)| {
            let own = at.and_then(|at| picked.iter_mut().find(|p| p.as_ref().is_some_and(|p| p.place.start == at))?.take());
            let mut area = around;
            for h in own.iter().flat_map(|p| &p.held).filter(|h| h.kind == Kind::Cut && is_own_cut(h.around, around)) {
                area = Rect::new(area.x0.max(h.around.x0), area.y0.max(h.around.y0), area.x1.min(h.around.x1), area.y1.min(h.around.y1));
            }
            (area.is_finite() && area.x1 - area.x0 > 1e-3 && area.y1 - area.y0 > 1e-3).then_some(Found { area, own })
        };
        self.found.into_iter().filter_map(one).collect()
    }
}

impl Found {
    pub fn picture(&self) -> PagePicture {
        let r = self.area;
        PagePicture { area: crate::Rect { x0: r.x0 as f32, y0: r.y0 as f32, x1: r.x1 as f32, y1: r.y1 as f32 }, shared: self.own.is_none() }
    }
}

/// Goes from the space `now` to the space `to`.
fn go_to(out: &mut Vec<u8>, now: &mut Affine, to: Affine) -> Option<()> {
    let m = (now.determinant() != 0.0).then(|| now.inverse() * to).filter(Affine::is_finite)?;
    *now = to;
    if m.as_coeffs().iter().zip([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]).map(|(a, b)| (a - b).abs()).sum::<f64>() >= 1e-7 {
        out.push(b' ');
        put_fine(out, &m.as_coeffs());
        out.extend(b"cm ");
    }
    Some(())
}

/// The content `body` of a page with picture `number` of `all` filling `to`, or without it. `was` is the area it fills now. With `name`, the
/// image of that name is shown in its place, upright on the page as shown. A picture that something in the content would cut where it goes is
/// drawn after that ends, or before it starts when it does not end. `None` when it cannot change.
pub fn change(body: &[u8], all: &[Found], number: usize, was: Rect, to: Option<Rect>, name: Option<&str>) -> Option<Vec<u8>> {
    let found = all.get(number)?;
    let (now, p) = (found.area, found.own.as_ref()?);
    let near = |a: f64, b: f64| (a - b).abs() < 0.01;
    if !(near(now.x0, was.x0) && near(now.y0, was.y0) && near(now.x1, was.x1) && near(now.y1, was.y1)) {
        return None;
    }
    let mut out = Vec::with_capacity(body.len() + 256);
    let Some(to) = to else {
        out.extend(&body[..p.place.start]);
        out.push(b' ');
        out.extend(&body[p.place.end..]);
        return Some(out);
    };
    let (w, h) = (to.x1 - to.x0, to.y1 - to.y0);
    if !(w > 1e-3 && h > 1e-3 && w < 1e6 && h < 1e6 && to.x0.abs() < 1e6 && to.y0.abs() < 1e6) {
        return None;
    }
    let (sx, sy) = (w / now.width(), h / now.height());
    let by = Affine::new([sx, 0.0, 0.0, sy, to.x0 - now.x0 * sx, to.y0 - now.y0 * sy]);
    let around = square(p.ctm);
    let holds = |c: Rect| to.x0 >= c.x0 - 0.5 && to.x1 <= c.x1 + 0.5 && to.y0 >= c.y0 - 0.5 && to.y1 <= c.y1 + 0.5;
    // The first cut that it has to be outside of.
    let bound = p.held.iter().find(|c| c.kind == Kind::Cut && (is_own_cut(c.around, around) || !holds(c.around)));
    let (at, mut ctm) = match bound {
        None => (p.place.start, p.ctm),
        Some(c) => p.exits.iter().find(|e| e.level < c.level).map_or((c.place.start, c.ctm), |e| (e.at, e.ctm)),
    };
    let mut o = b" q ".to_vec();
    if bound.is_some() {
        for h in &p.held {
            if h.kind == Kind::Cut && (name.is_some() || !is_own_cut(h.around, around)) {
                continue;
            }
            if matches!(h.kind, Kind::Cut | Kind::State) {
                go_to(&mut o, &mut ctm, by * h.ctm)?;
            }
            o.push(b' ');
            o.extend(&body[h.place.clone()]);
            o.extend(if h.kind == Kind::Cut { &b" n "[..] } else { b" " });
        }
    }
    match name {
        None => {
            go_to(&mut o, &mut ctm, by * p.ctm)?;
            o.push(b' ');
            o.extend(&body[p.place.clone()]);
        }
        Some(name) => {
            go_to(&mut o, &mut ctm, Affine::new([w, 0.0, 0.0, -h, to.x0, to.y1]))?;
            o.extend(format!("/{name} Do").as_bytes());
        }
    }
    o.extend(b" Q ");
    let mut cuts = [(p.place.clone(), &b" "[..]), (at..at, &o)];
    if bound.is_none() {
        cuts = [(p.place.clone(), &o), (body.len()..body.len(), b"")];
    }
    cuts.sort_by_key(|c| c.0.start);
    let mut from = 0;
    for (place, new) in cuts {
        out.extend(&body[from..place.start]);
        out.extend(new);
        from = place.end;
    }
    out.extend(&body[from..]);
    Some(out)
}
