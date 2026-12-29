//! The painter: takes what hayro's interpreter says to draw and puts it on a canvas.
use crate::blend::lay_row;
use crate::px::{between, lay_cov, premultiply, scale as scale_px};
use crate::raster::Raster;
use crate::scale::{Span, grow, scale};
use crate::stroke::{Pen, Style, control, dashed, stroke};
use hayro_interpret::color::AlphaColor;
use hayro_interpret::font::{Glyph, GlyphRun, Type3Glyph};
use hayro_interpret::kurbo::{self, Affine, BezPath, PathEl, Point, Shape};
use hayro_interpret::pattern::{Pattern, TilingPattern};
use hayro_interpret::{
    BlendMode, CacheKey, ClipPath, Device, DrawMode, DrawProps, FillRule, Image, ImageData, ImageDrawProps, LumaData, MaskType, Paint, SoftMask, StrokeProps,
};
use rustc_hash::FxHashMap;
use std::rc::Rc;

/// A rectangle of whole pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Rect {
    /// The pixels that `r` touches.
    fn around(r: kurbo::Rect) -> Rect {
        // Casting keeps large numbers at the ends of the range, and makes NaN 0.
        Rect { x0: r.x0.floor() as i32, y0: r.y0.floor() as i32, x1: r.x1.ceil() as i32, y1: r.y1.ceil() as i32 }
    }
    fn meet(self, o: Rect) -> Rect {
        Rect { x0: self.x0.max(o.x0), y0: self.y0.max(o.y0), x1: self.x1.min(o.x1), y1: self.y1.min(o.y1) }
    }
    fn is_empty(self) -> bool { self.x0 >= self.x1 || self.y0 >= self.y1 }
    fn w(self) -> usize { (self.x1 - self.x0).max(0) as usize }
    fn h(self) -> usize { (self.y1 - self.y0).max(0) as usize }
    fn within(self, o: Rect) -> bool { self.x0 >= o.x0 && self.y0 >= o.y0 && self.x1 <= o.x1 && self.y1 <= o.y1 }
    /// Where row `y` starts in a list of this rectangle's pixels.
    fn row(self, y: i32) -> usize { (y - self.y0) as usize * self.w() }
}

/// Premultiplied pixels of a part of the page.
pub struct Canvas<'p> {
    at: Rect,
    px: Pixels<'p>,
}

/// Those of the page itself may be the caller's.
pub enum Pixels<'p> {
    Own(Vec<u32>),
    Lent(&'p mut [u32]),
}

impl std::ops::Deref for Pixels<'_> {
    type Target = [u32];
    fn deref(&self) -> &[u32] {
        match self {
            Self::Own(v) => v,
            Self::Lent(s) => s,
        }
    }
}

impl std::ops::DerefMut for Pixels<'_> {
    fn deref_mut(&mut self) -> &mut [u32] {
        match self {
            Self::Own(v) => v,
            Self::Lent(s) => s,
        }
    }
}

impl<'p> Canvas<'p> {
    pub fn new(at: Rect, color: u32) -> Self { Self::of(at, vec![color; at.w() * at.h()]) }
    fn of(at: Rect, px: Vec<u32>) -> Self { Self { at, px: Pixels::Own(px) } }
    /// Draws in `px`, which has a pixel for each of `at` and is overwritten.
    pub fn lent(at: Rect, color: u32, px: &'p mut [u32]) -> Self {
        px.fill(color);
        Self { at, px: Pixels::Lent(px) }
    }
    fn row(&mut self, y: i32, x0: i32, x1: i32) -> &mut [u32] {
        let start = self.at.row(y);
        &mut self.px[start + (x0 - self.at.x0) as usize..start + (x1 - self.at.x0) as usize]
    }
}

/// How much shows of each pixel of a part of the page, and outside of it.
struct Cover {
    at: Rect,
    cov: Vec<u8>,
}

impl Cover {
    fn row(&self, y: i32, x0: i32, x1: i32) -> &[u8] {
        let start = self.at.row(y);
        &self.cov[start + (x0 - self.at.x0) as usize..start + (x1 - self.at.x0) as usize]
    }
}

#[derive(Clone)]
struct Clip {
    at: Rect,
    mask: Option<Rc<Cover>>,
}

struct Group<'a> {
    opacity: u8,
    mask: Option<SoftMask<'a>>,
    mode: BlendMode,
    /// It is drawn straight on what is below.
    through: bool,
}

/// What a shape is filled with.
enum Src {
    Color(u32),
    /// Pixels of their own, found from those of the page by `inv`.
    Tile { px: Vec<u32>, w: usize, h: usize, inv: Affine, repeat: bool, smooth: bool },
    /// Pixels that lie on those of the page.
    Flat(Rc<Canvas<'static>>),
}

impl Src {
    fn row(&self, y: i32, x0: i32, out: &mut [u32]) {
        match self {
            Src::Color(c) => out.fill(*c),
            Src::Flat(c) => {
                let start = c.at.row(y) + (x0 - c.at.x0) as usize;
                out.copy_from_slice(&c.px[start..start + out.len()]);
            }
            Src::Tile { px, w, h, inv, repeat, smooth } => {
                let [a, b, ..] = inv.as_coeffs();
                let p = *inv * Point::new(f64::from(x0) + 0.5, f64::from(y) + 0.5);
                let (wf, hf) = (*w as i64, *h as i64);
                let get = |x: i64, y: i64| {
                    let (x, y) = if *repeat { (x.rem_euclid(wf), y.rem_euclid(hf)) } else { (x.clamp(0, wf - 1), y.clamp(0, hf - 1)) };
                    px[y as usize * w + x as usize]
                };
                // Positions in 1/65536 of a pixel.
                let fixed = |v: f64| (v * 65536.0) as i64;
                let (dx, dy) = (fixed(a), fixed(b));
                let half = if *smooth { 0.5 } else { 0.0 };
                let (mut x, mut y) = (fixed(p.x - half), fixed(p.y - half));
                let end = (x + dx * (out.len() as i64 - 1), y + dy * (out.len() as i64 - 1));
                let within = |(x, y): (i64, i64)| x >= 0 && y >= 0 && (x >> 16) + 1 < wf && (y >> 16) + 1 < hf;
                if *smooth && within((x, y)) && within(end) {
                    // A straight line between two places inside stays inside.
                    for o in out {
                        let at = (y >> 16) as usize * w + (x >> 16) as usize;
                        let (fx, fy) = ((x >> 8 & 255) as u32, (y >> 8 & 255) as u32);
                        let (above, below) = (&px[at..at + 2], &px[at + w..at + w + 2]);
                        *o = between(between(above[0], above[1], fx), between(below[0], below[1], fx), fy);
                        x += dx;
                        y += dy;
                    }
                    return;
                }
                for o in out {
                    let (xi, yi) = (x >> 16, y >> 16);
                    if *smooth {
                        let (fx, fy) = ((x >> 8 & 255) as u32, (y >> 8 & 255) as u32);
                        let inside = xi >= 0 && yi >= 0 && xi + 1 < wf && yi + 1 < hf;
                        let c = if inside {
                            let at = yi as usize * w + xi as usize;
                            let (above, below) = (&px[at..at + 2], &px[at + w..at + w + 2]);
                            [above[0], above[1], below[0], below[1]]
                        } else {
                            [get(xi, yi), get(xi + 1, yi), get(xi, yi + 1), get(xi + 1, yi + 1)]
                        };
                        *o = between(between(c[0], c[1], fx), between(c[2], c[3], fx), fy);
                    } else {
                        *o = get(xi, yi);
                    }
                    x += dx;
                    y += dy;
                }
            }
        }
    }
}

/// A letter's coverage, `w` by `h` bytes from `start` on, its corner `x` and `y` pixels from where the letter starts.
#[derive(Clone, Copy)]
struct Letter {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    start: u32,
}

#[derive(Clone, Copy)]
enum Kept {
    Letter(Letter),
    /// Too large, or in colors of its own.
    No,
}

/// Bytes of coverage and of pictures to keep.
const MAX_LETTERS: usize = 8 << 20;
const MAX_PICTURES: usize = 128 << 20;
/// Letters taller than this start at whole pixels, and ones with more pixels than that are not kept.
const LARGE_LETTER: f64 = 39.0;
const MAX_LETTER: f64 = 16384.0;

/// What is kept from shape to shape and from page to page.
#[derive(Default)]
pub struct Shared {
    ras: Raster,
    pen: Pen,
    cov: Vec<u8>,
    row: Vec<u32>,
    sizes: FxHashMap<[u64; 4], u32>,
    size: ([u64; 4], u32),
    letters: FxHashMap<(u128, u32), Kept>,
    letter_cov: Vec<u8>,
    outlines: FxHashMap<u128, Rc<BezPath>>,
    pictures: FxHashMap<(u128, [u64; 6]), Rc<Canvas<'static>>>,
    picture_bytes: usize,
    /// The last pictures decoded, by the size they were wanted in. One that is asked for again keeps what came out.
    decoded: Vec<((u128, (u32, u32)), Option<Decoded>)>,
}

type Decoded = Rc<(ImageData, Option<LumaData>)>;

/// How many decoded pictures to remember, and how large they may be together.
const MAX_DECODED: usize = 4;
const MAX_DECODED_BYTES: usize = 32 << 20;

impl Shared {
    fn keep(&mut self, key: (u128, [u64; 6]), made: Rc<Canvas<'static>>) {
        let bytes = made.px.len() * 4;
        if self.picture_bytes + bytes > MAX_PICTURES {
            self.pictures.clear();
            self.picture_bytes = 0;
        }
        self.picture_bytes += bytes;
        self.pictures.insert(key, made);
    }

    fn decoded(&mut self, r: &hayro_interpret::RasterImage<'_>, target: (u32, u32)) -> Option<Decoded> {
        let key = (r.cache_key(), target);
        let at = self.decoded.iter().position(|(k, _)| *k == key);
        if let Some(Some(d)) = at.map(|i| &self.decoded[i].1) {
            return Some(d.clone());
        }
        let mut made = None;
        r.with_rgba(|image, alpha| made = Some(Rc::new((image, alpha))), Some(target));
        let made = made?;
        if r.is_adjusted() {
            return Some(made);
        }
        let bytes = |d: &Decoded| {
            let colors = match &d.0 {
                ImageData::Rgb(d) => d.data.len(),
                ImageData::Luma(d) => d.data.len(),
            };
            colors + d.1.as_ref().map_or(0, |a| a.data.len())
        };
        match at {
            None => {
                if self.decoded.len() == MAX_DECODED {
                    self.decoded.remove(0);
                }
                self.decoded.push((key, None));
            }
            Some(i) if self.decoded.iter().filter_map(|(_, d)| d.as_ref()).chain([&made]).map(bytes).sum::<usize>() <= MAX_DECODED_BYTES => {
                self.decoded[i].1 = Some(made.clone());
            }
            Some(_) => {}
        }
        Some(made)
    }
}

pub struct Draw<'s, 'a> {
    s: &'s mut Shared,
    canvases: Vec<Canvas<'s>>,
    clips: Vec<Clip>,
    groups: Vec<Group<'a>>,
    masks: FxHashMap<u128, Rc<Cover>>,
    /// A pattern's cell or a letter is being drawn, where thin lines stay thin.
    small: bool,
}

struct Look<'m, 'a> {
    src: Src,
    mode: BlendMode,
    mask: Option<&'m SoftMask<'a>>,
}

impl<'s, 'a> Draw<'s, 'a> {
    pub fn new(s: &'s mut Shared, canvas: Canvas<'s>, area: Rect) -> Self {
        let at = canvas.at.meet(area);
        Draw { s, canvases: vec![canvas], clips: vec![Clip { at, mask: None }], groups: vec![], masks: FxHashMap::default(), small: false }
    }

    pub fn finish(mut self) -> Vec<u32> {
        match self.canvases.swap_remove(0).px {
            Pixels::Own(px) => px,
            // It has them already.
            Pixels::Lent(_) => vec![],
        }
    }

    fn clip(&self) -> &Clip { &self.clips[self.clips.len() - 1] }

    fn canvas(&mut self) -> &mut Canvas<'s> {
        let last = self.canvases.len() - 1;
        &mut self.canvases[last]
    }

    /// Gives `path` to the rasterizer, as seen from the corner of `at`.
    fn trace(&mut self, path: &BezPath, tf: Affine, at: Rect) {
        let tf = Affine::translate((-f64::from(at.x0), -f64::from(at.y0))) * tf;
        let [a, b, c, d, e, f] = tf.as_coeffs();
        let to = |p: Point| [a * p.x + c * p.y + e, b * p.x + d * p.y + f];
        let ras = &mut self.s.ras;
        ras.begin(at.w(), at.h());
        let (mut start, mut now) = ([0.0; 2], [0.0; 2]);
        for el in path.elements() {
            match *el {
                PathEl::MoveTo(p) => {
                    ras.line(now[0], now[1], start[0], start[1]);
                    start = to(p);
                    now = start;
                }
                PathEl::LineTo(p) => {
                    let p = to(p);
                    ras.line(now[0], now[1], p[0], p[1]);
                    now = p;
                }
                PathEl::ClosePath => {
                    ras.line(now[0], now[1], start[0], start[1]);
                    now = start;
                }
                el => {
                    let c = control(el, now, to);
                    ras.cubic(c);
                    now = [c[6], c[7]];
                }
            }
        }
        ras.line(now[0], now[1], start[0], start[1]);
    }

    /// Fills what was traced for `at`.
    fn fill_traced(&mut self, at: Rect, rule: FillRule, look: &Look<'_, 'a>) {
        let even_odd = rule == FillRule::EvenOdd;
        if self.s.ras.is_empty() {
            return;
        }
        if let (Src::Color(c), BlendMode::Normal, None, None) = (&look.src, look.mode, look.mask, &self.clip().mask) {
            let canvas = &mut self.canvases.last_mut().unwrap();
            let (origin, stride) = (canvas.at.row(at.y0) + (at.x0 - canvas.at.x0) as usize, canvas.at.w());
            return self.s.ras.paint(&mut canvas.px, origin, stride, even_odd, *c);
        }
        let mask = look.mask.map(|m| self.soft_mask(m));
        let mut cov = std::mem::take(&mut self.s.cov);
        cov.resize(at.w().max(cov.len()), 0);
        // Making a mask may have used the rasterizer, so that comes first; `lay` doesn't.
        for y in self.s.ras.min_y..self.s.ras.max_y {
            let (from, to) = self.s.ras.cover(y, even_odd, &mut cov);
            if from < to {
                self.lay(at.y0 + y as i32, at.x0 + from as i32, &mut cov[from..to], look, mask.as_deref());
            }
        }
        self.s.cov = cov;
    }

    /// Lays a row of a shape, whose first pixel is (`x`, `y`), inside of the clip's rectangle.
    fn lay(&mut self, y: i32, x: i32, cov: &mut [u8], look: &Look<'_, 'a>, mask: Option<&Cover>) {
        let end = x + cov.len() as i32;
        for m in [self.clip().mask.as_deref(), mask].into_iter().flatten() {
            for (c, m) in cov.iter_mut().zip(m.row(y, x, end)) {
                *c = ((u32::from(*c) * u32::from(*m) + 127) / 255) as u8;
            }
        }
        let canvas = self.canvases.last_mut().unwrap();
        let row = canvas.row(y, x, end);
        match (&look.src, look.mode) {
            (Src::Color(c), BlendMode::Normal) => lay_cov(row, cov, *c),
            (src, mode) => {
                self.s.row.resize(cov.len(), 0);
                src.row(y, x, &mut self.s.row);
                lay_row(row, &self.s.row, Some(cov), mode);
            }
        }
    }

    fn fill(&mut self, path: &BezPath, tf: Affine, rule: FillRule, props: &DrawProps<'a>) {
        let at = Rect::around(tf.transform_rect_bbox(path.control_box())).meet(self.clip().at);
        if at.is_empty() {
            return;
        }
        let Some((look, inner, at)) = self.look(props, at) else { return };
        // Drawing a pattern uses the rasterizer too, so the shape comes after it.
        if let Some(mask) = look.mask {
            self.soft_mask(mask);
        }
        self.trace(path, tf, at);
        self.fill_traced(at, rule, &look);
        if inner {
            self.clips.pop();
        }
    }

    fn stroke(&mut self, path: &BezPath, tf: Affine, st: &StrokeProps, props: &DrawProps<'a>, text: bool) {
        let [a, b, c, d, ..] = tf.as_coeffs();
        let (sx, sy) = (a.hypot(b), c.hypot(d));
        let most = sx.max(sy);
        let least = if text || self.small { 0.1 } else { 1.0 };
        let width = (f64::from(st.line_width) * most).max(least);
        let reach = width * f64::from(st.miter_limit).max(1.5) * 0.5 + 1.0;
        let at = Rect::around(tf.transform_rect_bbox(path.control_box()).inflate(reach, reach)).meet(self.clip().at);
        if at.is_empty() || most <= 0.0 || !most.is_finite() {
            return;
        }
        let Some((look, inner, at)) = self.look(props, at) else { return };
        if let Some(mask) = look.mask {
            self.soft_mask(mask);
        }
        // A pen that stays round is best worked out in pixels. One that doesn't has its outline moved to the page.
        let round = (sx - sy).abs() < 1e-3 * most && (a * c + b * d).abs() < 1e-3 * most * most;
        let (before, after, scale) = if round { (tf, Affine::IDENTITY, 1.0) } else { (Affine::IDENTITY, tf, most) };
        let after = Affine::translate((-f64::from(at.x0), -f64::from(at.y0))) * after;
        let style = Style { width: width / scale, cap: st.line_cap, join: st.line_join, miter: f64::from(st.miter_limit) };
        let period: f64 = st.dash_array.iter().map(|v| f64::from(v.abs())).sum();
        let cut;
        let path = if period * most >= 0.1 {
            let dashes: Vec<f64> = st.dash_array.iter().map(|v| f64::from(*v)).collect();
            cut = dashed(path, f64::from(st.dash_offset), &dashes);
            &cut
        } else {
            path
        };
        let Shared { ras, pen, .. } = &mut *self.s;
        ras.begin(at.w(), at.h());
        let [a, b, c, d, e, f] = after.as_coeffs();
        let to = |p: [f64; 2]| [a * p[0] + c * p[1] + e, b * p[0] + d * p[1] + f];
        stroke(path.iter(), before, &style, 0.25 / scale, pen, |pts| {
            let Some(last) = pts.last() else { return };
            let mut now = to(*last);
            for p in pts {
                let p = to(*p);
                ras.line(now[0], now[1], p[0], p[1]);
                now = p;
            }
        });
        self.fill_traced(at, FillRule::NonZero, &look);
        if inner {
            self.clips.pop();
        }
    }

    /// How to paint what lies in `at`, and how much of that is painted. The flag says that a clip was added, to be taken off again.
    fn look<'m>(&mut self, props: &'m DrawProps<'a>, mut at: Rect) -> Option<(Look<'m, 'a>, bool, Rect)> {
        let mut inner = false;
        let src = match &props.paint {
            Paint::Color(c) => {
                let c = premultiply(c.to_rgba().to_rgba8());
                if c >> 24 == 0 {
                    return None;
                }
                Src::Color(c)
            }
            Paint::Pattern(p) => match &**p {
                Pattern::Shading(s) => {
                    if let Some(path) = &s.shading.clip_path {
                        self.push_clip(path, FillRule::NonZero);
                        at = at.meet(self.clip().at);
                        if at.is_empty() {
                            self.clips.pop();
                            return None;
                        }
                        inner = true;
                    }
                    // The clip decides where it shows, so the same gradient comes back with the same place.
                    let key = (s.cache_key(), [at.x0, at.y0, at.x1, at.y1, 0, 0].map(|v| v as u64));
                    let found = if s.transfer_function.is_none() { self.s.pictures.get(&key).cloned() } else { None };
                    let made = found.unwrap_or_else(|| {
                        let area = kurbo::Rect::new(at.x0.into(), at.y0.into(), at.x1.into(), at.y1.into());
                        let mut px = Vec::with_capacity(at.w() * at.h());
                        s.encode().sample_texture(area, 1.0, |c| px.push(premultiply(c.map(|v| (v * 255.0 + 0.5) as u8))));
                        let made = Rc::new(Canvas::of(at, px));
                        if s.transfer_function.is_none() {
                            self.s.keep(key, made.clone());
                        }
                        made
                    });
                    Src::Flat(made)
                }
                Pattern::Tiling(t) => self.tiling(t, at)?,
            },
        };
        Some((Look { src, mode: props.blend_mode, mask: props.soft_mask.as_ref() }, inner, at))
    }

    fn sub<'t>(&'t mut self, canvas: Canvas<'t>) -> Draw<'t, 'a> {
        let area = canvas.at;
        let mut d = Draw::new(&mut *self.s, canvas, area);
        d.small = true;
        d
    }

    fn tiling(&mut self, t: &TilingPattern<'a>, at: Rect) -> Option<Src> {
        let [a, b, c, d, ..] = t.matrix.as_coeffs();
        let area = t.matrix.inverse().transform_rect_bbox(kurbo::Rect::new(at.x0.into(), at.y0.into(), at.x1.into(), at.y1.into()));
        let (xs, ys) = (f64::from(t.x_step.abs()), f64::from(t.y_step.abs()));
        let opacity = (t.opacity * 255.0 + 0.5) as u32;
        let fade = |px: &mut Vec<u32>| {
            if opacity < 255 {
                px.iter_mut().for_each(|p| *p = scale_px(*p, opacity));
            }
        };
        let few = (area.width() / xs + 1.0) * (area.height() / ys + 1.0) <= 4.0;
        // Tiles without a width or a height fill nothing.
        if !area.is_finite() || !(t.matrix.determinant().abs() > 1e-12) {
            return None;
        }
        if few {
            // Drawn where it shows, which keeps it sharp.
            let mut sub = self.sub(Canvas::new(at, 0));
            for j in ((area.y0 - t.bbox.y1) / ys).floor() as i32..=((area.y1 - t.bbox.y0) / ys).ceil().min(1e6) as i32 {
                for i in ((area.x0 - t.bbox.x1) / xs).floor() as i32..=((area.x1 - t.bbox.x0) / xs).ceil().min(1e6) as i32 {
                    let tf = t.matrix * Affine::translate((f64::from(i) * xs, f64::from(j) * ys));
                    if !Rect::around(tf.transform_rect_bbox(t.bbox)).meet(at).is_empty() {
                        t.interpret(&mut sub, tf);
                    }
                }
            }
            let mut px = sub.finish();
            fade(&mut px);
            return Some(Src::Flat(Rc::new(Canvas::of(at, px))));
        }
        // One period, stretched to whole pixels, and repeated.
        let side = |step: f64, s: f64| (step * s).round().clamp(1.0, 4096.0);
        let (w, h) = (side(xs, a.hypot(b)), side(ys, c.hypot(d)));
        let to = Affine::scale_non_uniform(w / xs, h / ys) * Affine::translate((-t.bbox.x0, -t.bbox.y0));
        let cell = Rect { x0: 0, y0: 0, x1: w as i32, y1: h as i32 };
        let mut sub = self.sub(Canvas::new(cell, 0));
        for j in -((t.bbox.height() / ys).ceil().min(32.0) as i32 - 1).max(0)..=0 {
            for i in -((t.bbox.width() / xs).ceil().min(32.0) as i32 - 1).max(0)..=0 {
                t.interpret(&mut sub, to * Affine::translate((f64::from(i) * xs, f64::from(j) * ys)));
            }
        }
        let mut px = sub.finish();
        fade(&mut px);
        let inv = to * t.matrix.inverse();
        let [a, b, c, d, ..] = inv.as_coeffs();
        let upright = b.abs() < 1e-9 && c.abs() < 1e-9 && (a.abs() - 1.0).abs() < 0.02 && (d.abs() - 1.0).abs() < 0.02;
        Some(Src::Tile { px, w: w as usize, h: h as usize, inv, repeat: true, smooth: !upright })
    }

    fn soft_mask(&mut self, m: &SoftMask<'a>) -> Rc<Cover> {
        let at = self.canvases[0].at;
        let key = m.cache_key();
        if let Some(mask) = self.masks.get(&key) {
            return mask.clone();
        }
        let light = m.mask_type() == MaskType::Luminosity;
        let back = premultiply(m.background_color().to_rgba().to_rgba8());
        let mut sub = Draw::new(&mut *self.s, Canvas::new(at, if light { back | 0xff00_0000 } else { 0 }), at);
        if light {
            // The group is worked out on its own and then laid on the background.
            sub.open(255, None, BlendMode::Normal);
        }
        m.interpret(&mut sub);
        if light {
            sub.close();
        }
        let px = sub.finish();
        let mut cov: Vec<u8> = if light {
            px.iter().map(|p| (((p & 255) * 77 + (p >> 8 & 255) * 151 + (p >> 16 & 255) * 28 + 128) >> 8) as u8).collect()
        } else {
            px.iter().map(|p| (p >> 24) as u8).collect()
        };
        if let Some(f) = m.transfer_function() {
            f.apply_to(&mut cov);
        }
        let mask = Rc::new(Cover { at, cov });
        self.masks.insert(key, mask.clone());
        mask
    }

    fn open(&mut self, opacity: u8, mask: Option<SoftMask<'a>>, mode: BlendMode) {
        let at = self.clip().at.meet(self.canvas().at);
        let at = if at.is_empty() { Rect { x0: at.x0, y0: at.y0, x1: at.x0, y1: at.y0 } } else { at };
        self.canvases.push(Canvas::new(at, 0));
        self.groups.push(Group { opacity, mask, mode, through: false });
    }

    fn close(&mut self) {
        let Some(g) = self.groups.pop() else { return };
        if g.through {
            return;
        }
        let top = self.canvases.pop().unwrap();
        if top.at.is_empty() {
            return;
        }
        let mask = g.mask.map(|m| self.soft_mask(&m));
        let mut cov = vec![g.opacity; top.at.w()];
        for y in top.at.y0..top.at.y1 {
            let start = top.at.row(y);
            let src = &top.px[start..start + top.at.w()];
            if let Some(m) = &mask {
                for (c, m) in cov.iter_mut().zip(m.row(y, top.at.x0, top.at.x1)) {
                    *c = ((u32::from(*m) * u32::from(g.opacity) + 127) / 255) as u8;
                }
            }
            let plain = mask.is_none() && g.opacity == 255;
            lay_row(self.canvas().row(y, top.at.x0, top.at.x1), src, (!plain).then_some(&cov), g.mode);
        }
    }

    fn push_clip(&mut self, path: &BezPath, rule: FillRule) {
        let old = self.clip().clone();
        let at = Rect::around(path.control_box()).meet(old.at);
        if at.is_empty() || upright(path) {
            return self.clips.push(Clip { at, mask: old.mask });
        }
        self.trace(path, Affine::IDENTITY, at);
        let mut cov = vec![0; at.w() * at.h()];
        for y in self.s.ras.min_y..self.s.ras.max_y {
            let row = &mut cov[y * at.w()..(y + 1) * at.w()];
            self.s.ras.cover(y, rule == FillRule::EvenOdd, row);
            if let Some(old) = &old.mask {
                for (c, m) in row.iter_mut().zip(old.row(at.y0 + y as i32, at.x0, at.x1)) {
                    *c = ((u32::from(*c) * u32::from(*m) + 127) / 255) as u8;
                }
            }
        }
        self.clips.push(Clip { at, mask: Some(Rc::new(Cover { at, cov })) });
    }

    // ---------------------------------------------------------------- letters

    /// A number for the slant and size of `tf`.
    fn size(&mut self, tf: Affine) -> u32 {
        let [a, b, c, d, ..] = tf.as_coeffs();
        let key = [a, b, c, d].map(f64::to_bits);
        let s = &mut *self.s;
        if s.size.0 != key || s.sizes.is_empty() {
            if s.letter_cov.len() > MAX_LETTERS || s.sizes.len() > 4096 {
                s.letters.clear();
                s.sizes.clear();
                s.letter_cov.clear();
            }
            let next = s.sizes.len() as u32;
            s.size = (key, *s.sizes.entry(key).or_insert(next));
        }
        s.size.1
    }

    fn letter(&mut self, g: &Glyph<'a>, tf: Affine, glyph_tf: Affine, props: &DrawProps<'a>) {
        let whole = tf * glyph_tf;
        let [a, b, c, d, e, f] = whole.as_coeffs();
        if !(e.abs() < 1e6 && f.abs() < 1e6) {
            return;
        }
        let outline = matches!(g, Glyph::Outline(_));
        let id = match g {
            Glyph::Outline(g) => g.identifier().glyph_key(),
            Glyph::Type3(g) => g.cache_key(),
        };
        let quarters = if outline && c.abs() + d.abs() > LARGE_LETTER / 1000.0 { 1.0 } else { 4.0 };
        let sub = (e * quarters).floor() / quarters - e.floor();
        let (left, top) = (e.floor() as i32, f.floor() as i32);
        let key = (id, self.size(whole) << 2 | (sub * 4.0) as u32);
        let kept = match self.s.letters.get(&key) {
            Some(k) => *k,
            None => {
                let k = match g {
                    Glyph::Outline(g) => {
                        let path = self.s.outlines.entry(id).or_insert_with(|| Rc::new(g.outline())).clone();
                        self.draw_letter(&path, Affine::new([a, b, c, d, sub, 0.0]))
                    }
                    Glyph::Type3(g) => self.draw_type3(g, Affine::translate((f64::from(left) + sub - e, f64::from(top) - f)) * tf, glyph_tf, left, top),
                };
                self.s.letters.insert(key, k);
                k
            }
        };
        let Kept::Letter(l) = kept else {
            match g {
                Glyph::Outline(g) => {
                    let path = self.s.outlines.entry(id).or_insert_with(|| Rc::new(g.outline())).clone();
                    self.fill(&path, whole, FillRule::NonZero, props);
                }
                Glyph::Type3(g) => g.interpret(self, tf, glyph_tf, &props.paint),
            }
            return;
        };
        let (x, y) = (left + l.x, top + l.y);
        let full = Rect { x0: x, y0: y, x1: x + l.w as i32, y1: y + l.h as i32 };
        let at = full.meet(self.clip().at);
        if at.is_empty() {
            return;
        }
        let Some((look, inner, at)) = self.look(props, at) else { return };
        let plain = matches!(look.src, Src::Color(_)) && look.mode == BlendMode::Normal && look.mask.is_none() && self.clip().mask.is_none();
        let start = |y: i32| l.start as usize + full.row(y) + (at.x0 - full.x0) as usize;
        if let (true, Src::Color(color)) = (plain, &look.src) {
            let canvas = self.canvases.last_mut().unwrap();
            for y in at.y0..at.y1 {
                lay_cov(canvas.row(y, at.x0, at.x1), &self.s.letter_cov[start(y)..start(y) + at.w()], *color);
            }
        } else {
            let mask = look.mask.map(|m| self.soft_mask(m));
            let mut cov = vec![0; at.w()];
            for y in at.y0..at.y1 {
                cov.copy_from_slice(&self.s.letter_cov[start(y)..start(y) + at.w()]);
                self.lay(y, at.x0, &mut cov, &look, mask.as_deref());
            }
        }
        if inner {
            self.clips.pop();
        }
    }

    fn draw_letter(&mut self, path: &BezPath, tf: Affine) -> Kept {
        let b = tf.transform_rect_bbox(path.control_box());
        if b.width() * b.height() > MAX_LETTER || b.width() > MAX_LETTER || b.height() > MAX_LETTER || path.elements().iter().any(|e| !e.is_finite()) {
            return Kept::No;
        }
        let mut at = Rect::around(b);
        at.x1 = at.x0 + (at.w() as i32 + 7) / 8 * 8;
        let start = self.s.letter_cov.len();
        self.s.letter_cov.resize(start + at.w() * at.h(), 0);
        if !at.is_empty() {
            self.trace(path, tf, at);
            let Shared { ras, letter_cov, .. } = &mut *self.s;
            for y in ras.min_y..ras.max_y {
                ras.cover(y, false, &mut letter_cov[start + y * at.w()..start + (y + 1) * at.w()]);
            }
        }
        Kept::Letter(Letter { x: at.x0, y: at.y0, w: at.w() as u32, h: at.h() as u32, start: start as u32 })
    }

    /// Draws a letter that is made of drawing commands in pure red. If nothing else comes out, it takes the color of the text, and its
    /// coverage can be kept.
    fn draw_type3(&mut self, g: &Type3Glyph<'a>, tf: Affine, glyph_tf: Affine, left: i32, top: i32) -> Kept {
        const REACH: i32 = 96;
        let area = Rect { x0: left - REACH, y0: top - REACH, x1: left + REACH, y1: top + REACH };
        let mut sub = self.sub(Canvas::new(area, 0));
        let red = hayro_interpret::color::Color::from_rgba(AlphaColor::new([1.0, 0.0, 0.0, 1.0]));
        g.interpret(&mut sub, tf, glyph_tf, &Paint::Color(red));
        let px = sub.finish();
        let (mut x0, mut x1, mut y0, mut y1) = (2 * REACH, 0, 2 * REACH, 0);
        for (y, row) in px.chunks_exact(2 * REACH as usize).enumerate() {
            if row.iter().any(|p| p & 0x00ff_ff00 != 0 || p >> 24 != p & 255) {
                return Kept::No;
            }
            let Some(first) = row.iter().position(|p| *p != 0) else { continue };
            let last = row.iter().rposition(|p| *p != 0).unwrap();
            (x0, x1) = (x0.min(first as i32), x1.max(last as i32 + 1));
            (y0, y1) = (y0.min(y as i32), y as i32 + 1);
        }
        let start = self.s.letter_cov.len() as u32;
        if y1 == 0 || x0 == 0 || y0 == 0 || x1 == 2 * REACH || y1 == 2 * REACH {
            // Nothing there may also mean that it was off the page.
            return Kept::No;
        }
        for y in y0..y1 {
            let row = (y * 2 * REACH) as usize;
            self.s.letter_cov.extend(px[row + x0 as usize..row + x1 as usize].iter().map(|p| (p >> 24) as u8));
        }
        Kept::Letter(Letter { x: x0 - REACH, y: y0 - REACH, w: (x1 - x0) as u32, h: (y1 - y0) as u32, start })
    }

    // ---------------------------------------------------------------- pictures

    fn image(&mut self, image: Image<'a, '_>, props: &ImageDrawProps<'a>) {
        let whole = kurbo::Rect::new(0.0, 0.0, image.width().into(), image.height().into());
        let b = props.transform.transform_rect_bbox(whole);
        // An edge that rounding put just past a whole pixel would make the picture one larger.
        let even = |v: f64| if (v - v.round()).abs() < 1e-4 { v.round() } else { v };
        let place = kurbo::Rect::new(even(b.x0), even(b.y0), even(b.x1), even(b.y1));
        // A picture grows to whole pixels, so that strips of one leave no gaps between them.
        let full = Rect::around(place);
        let at = full.meet(self.clip().at);
        if at.is_empty() {
            return;
        }
        let [a, b, c, d, ..] = props.transform.as_coeffs();
        let straight = b.abs() < 1e-6 * a.abs() && c.abs() < 1e-6 * d.abs();
        let target = ((a.hypot(b) * whole.x1).ceil() as u32, (c.hypot(d) * whole.y1).ceil() as u32);
        let mask = props.soft_mask.as_ref();
        match image {
            Image::Stencil(s) => s.with_stencil(
                |cov, paint| {
                    let props = DrawProps { transform: props.transform, paint: paint.clone(), soft_mask: props.soft_mask.clone(), blend_mode: props.blend_mode };
                    let Some((look, inner, at)) = self.look(&props, at) else { return };
                    let sf = cov.scale_factors;
                    let cover = if straight {
                        let (x, y) = spans(at, place, a < 0.0, d < 0.0);
                        Cover { at, cov: scale::<1>(&cov.data, cov.width as usize, cov.height as usize, &x, &y, false) }
                    } else {
                        let (w, h) = (cov.width as usize, cov.height as usize);
                        let tf = props.transform * Affine::scale_non_uniform(sf.0.into(), sf.1.into());
                        let (nw, nh) = shrunk(w, h, tf);
                        let px = scale::<1>(&cov.data, w, h, &Span::all(nw), &Span::all(nh), true).iter().map(|v| u32::from(*v) * 0x0101_0101).collect();
                        let canvas = self.turned(px, nw, nh, tf * Affine::scale_non_uniform(w as f64 / nw as f64, h as f64 / nh as f64), at);
                        Cover { at, cov: canvas.px.iter().map(|p| (p >> 24) as u8).collect() }
                    };
                    let mask = look.mask.map(|m| self.soft_mask(m));
                    let mut cov = cover.cov;
                    for (y, row) in (at.y0..at.y1).zip(cov.chunks_exact_mut(at.w())) {
                        self.lay(y, at.x0, row, &look, mask.as_deref());
                    }
                    if inner {
                        self.clips.pop();
                    }
                },
                Some(target),
            ),
            Image::Raster(r) => {
                let key = (r.cache_key(), props.transform.as_coeffs().map(f64::to_bits));
                let mut found = self.s.pictures.get(&key).filter(|c| at.within(c.at)).cloned();
                if found.is_none() {
                    let Some(decoded) = self.s.decoded(&r, target) else { return };
                    let (image, alpha) = &*decoded;
                    let made = Rc::new(if straight {
                        let (x, y) = spans(at, place, a < 0.0, d < 0.0);
                        Canvas::of(at, sized(image, alpha.as_ref(), &x, &y))
                    } else {
                        let sf = image.scale_factors();
                        let (w, h) = (image.width() as usize, image.height() as usize);
                        let tf = props.transform * Affine::scale_non_uniform(sf.0.into(), sf.1.into());
                        let (nw, nh) = shrunk(w, h, tf);
                        let px = sized(image, alpha.as_ref(), &Span::all(nw), &Span::all(nh));
                        self.turned(px, nw, nh, tf * Affine::scale_non_uniform(w as f64 / nw as f64, h as f64 / nh as f64), at)
                    });
                    self.s.keep(key, made.clone());
                    found = Some(made);
                }
                let Some(from) = found else { return };
                let mask = mask.map(|m| self.soft_mask(m));
                let clip = self.clip().mask.clone();
                let mut cov = vec![0; at.w()];
                for y in at.y0..at.y1 {
                    let start = from.at.row(y) + (at.x0 - from.at.x0) as usize;
                    let src = &from.px[start..start + at.w()];
                    let bare = mask.is_none() && clip.is_none();
                    if !bare {
                        cov.fill(255);
                        for m in [&mask, &clip].into_iter().flatten() {
                            for (c, m) in cov.iter_mut().zip(m.row(y, at.x0, at.x1)) {
                                *c = ((u32::from(*c) * u32::from(*m) + 127) / 255) as u8;
                            }
                        }
                    }
                    lay_row(self.canvas().row(y, at.x0, at.x1), src, (!bare).then_some(&cov), props.blend_mode);
                }
            }
        }
    }

    /// A picture that is not upright, looked up pixel by pixel. `shrunk` says what size it should have by then.
    fn turned(&mut self, px: Vec<u32>, w: usize, h: usize, tf: Affine, at: Rect) -> Canvas<'static> {
        let [a, b, c, d, ..] = tf.as_coeffs();
        let smooth = a.hypot(b).max(c.hypot(d)) < 4.0;
        let src = Src::Tile { px, w, h, inv: tf.inverse(), repeat: false, smooth };
        let shape = kurbo::Rect::new(0.0, 0.0, w as f64, h as f64).to_path(0.1);
        self.trace(&shape, tf, at);
        let mut out = Canvas::new(at, 0);
        let mut cov = vec![0; at.w()];
        let mut row = vec![0; at.w()];
        for y in self.s.ras.min_y..self.s.ras.max_y {
            let (from, to) = self.s.ras.cover(y, false, &mut cov);
            if from < to {
                let (y, x) = (at.y0 + y as i32, at.x0 + from as i32);
                src.row(y, x, &mut row[from..to]);
                lay_row(out.row(y, x, at.x0 + to as i32), &row[from..to], Some(&cov[from..to]), BlendMode::Normal);
            }
        }
        out
    }
}

/// The size to bring a picture to before it is turned, so that none of its pixels are passed over.
fn shrunk(w: usize, h: usize, tf: Affine) -> (usize, usize) {
    let [a, b, c, d, ..] = tf.as_coeffs();
    let small = |n: usize, s: f64| if s < 0.75 { ((n as f64 * s).ceil() as usize).max(1) } else { n };
    (small(w, a.hypot(b)), small(h, c.hypot(d)))
}

/// Where a picture that covers `place` lies on the pixels `at`.
fn spans(at: Rect, place: kurbo::Rect, flip_x: bool, flip_y: bool) -> (Span, Span) {
    let one = |lo: f64, hi: f64, from: i32, to: i32, flip: bool| {
        let (a, b) = (lo.floor(), hi.ceil());
        let start = (f64::from(from) - a) as usize;
        Span { long: b - a, shift: 0.0, cut: start..start + (to - from) as usize, flip }
    };
    (one(place.x0, place.x1, at.x0, at.x1, flip_x), one(place.y0, place.y1, at.y0, at.y1, flip_y))
}

fn pixels(bytes: &[u8]) -> Vec<u32> { bytes.as_chunks::<4>().0.iter().map(|p| u32::from_le_bytes(*p)).collect() }

/// The picture at the size that `x` and `y` say, premultiplied.
fn sized(image: &ImageData, alpha: Option<&LumaData>, x: &Span, y: &Span) -> Vec<u32> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let smooth = x.long / (w as f64) < 4.0 || image.interpolate();
    let same = alpha.is_some_and(|a| (a.width as usize, a.height as usize) == (w, h));
    if let (true, Some(a)) = (same, alpha) {
        // Colors where nothing shows must not count, so they are multiplied first.
        let px = match image {
            ImageData::Rgb(d) => d.data.as_chunks::<3>().0.iter().zip(&a.data).map(|(c, a)| premultiply([c[0], c[1], c[2], *a]).to_le_bytes()).collect::<Vec<_>>().into_flattened(),
            ImageData::Luma(d) => d.data.iter().zip(&a.data).map(|(c, a)| premultiply([*c, *c, *c, *a]).to_le_bytes()).collect::<Vec<_>>().into_flattened(),
        };
        return pixels(&scale::<4>(&px, w, h, x, y, smooth));
    }
    let grown = y.long >= h as f64;
    let mut px: Vec<u32> = match image {
        ImageData::Rgb(d) if grown => {
            let rows = d.data.as_chunks::<3>().0;
            grow(w, h, x, y, smooth, |k, from, to| to.iter_mut().zip(&rows[k * w + from..]).for_each(|(p, c)| *p = u32::from_le_bytes([c[0], c[1], c[2], 255])))
        }
        ImageData::Luma(d) if grown => {
            grow(w, h, x, y, smooth, |k, from, to| to.iter_mut().zip(&d.data[k * w + from..]).for_each(|(p, c)| *p = u32::from(*c) * 0x01_0101 | 0xff00_0000))
        }
        ImageData::Rgb(d) => scale::<3>(&d.data, w, h, x, y, smooth).as_chunks::<3>().0.iter().map(|c| u32::from_le_bytes([c[0], c[1], c[2], 255])).collect(),
        ImageData::Luma(d) => scale::<1>(&d.data, w, h, x, y, smooth).iter().map(|c| u32::from(*c) * 0x01_0101 | 0xff00_0000).collect(),
    };
    if let Some(a) = alpha {
        let a = scale::<1>(&a.data, a.width as usize, a.height as usize, x, y, smooth);
        px.iter_mut().zip(a).for_each(|(p, a)| *p = scale_px(*p, u32::from(a)));
    }
    px
}

/// Whether `path` is one upright rectangle.
fn upright(path: &BezPath) -> bool {
    let mut pts = [Point::ZERO; 5];
    let mut n = 0;
    for el in path.elements() {
        match el {
            PathEl::MoveTo(p) if n == 0 => (pts[0], n) = (*p, 1),
            PathEl::LineTo(p) if n > 0 && n < 5 => {
                pts[n] = *p;
                n += 1;
            }
            PathEl::ClosePath => {}
            _ => return false,
        }
    }
    let same = |a: f64, b: f64| (a - b).abs() < 1e-3;
    let [a, b, c, d, e] = pts;
    (n == 4 || n == 5 && same(a.x, e.x) && same(a.y, e.y))
        && (same(a.x, b.x) && same(b.y, c.y) && same(c.x, d.x) && same(d.y, a.y) || same(a.y, b.y) && same(b.x, c.x) && same(c.y, d.y) && same(d.x, a.x))
}

impl<'a> Device<'a> for Draw<'_, 'a> {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, mode: &DrawMode) {
        match mode {
            DrawMode::Fill(rule) => self.fill(path, props.transform, *rule, &props),
            DrawMode::Stroke(st) => self.stroke(path, props.transform, st, &props, false),
            DrawMode::FillAndStroke(rule, st) => {
                self.fill(path, props.transform, *rule, &props);
                self.stroke(path, props.transform, st, &props, false);
            }
            DrawMode::Invisible => {}
        }
    }

    fn push_clip_path(&mut self, clip: &ClipPath) { self.push_clip(&clip.path, clip.fill) }

    fn push_clip_rect(&mut self, rect: &kurbo::Rect) {
        let old = self.clip().clone();
        self.clips.push(Clip { at: Rect::around(*rect).meet(old.at), mask: old.mask });
    }

    fn pop_clip(&mut self) {
        if self.clips.len() > 1 {
            self.clips.pop();
        }
    }

    fn push_transparency_group(&mut self, opacity: f32, mask: Option<SoftMask<'a>>, mode: BlendMode, isolated: bool, knockout: bool) {
        let opacity = (opacity * 255.0 + 0.5) as u8;
        if opacity == 255 && mask.is_none() && mode == BlendMode::Normal && !isolated && !knockout {
            return self.groups.push(Group { opacity, mask, mode, through: true });
        }
        self.open(opacity, mask, mode);
    }

    fn pop_transparency_group(&mut self) { self.close() }

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, mode: &DrawMode) {
        for g in run.glyphs() {
            if matches!(mode, DrawMode::Fill(_) | DrawMode::FillAndStroke(..)) {
                self.letter(g, props.transform, g.transform(), &props);
            }
            if let DrawMode::Stroke(st) | DrawMode::FillAndStroke(_, st) = mode {
                match &**g {
                    Glyph::Outline(o) => {
                        let id = o.identifier().glyph_key();
                        let path = self.s.outlines.entry(id).or_insert_with(|| Rc::new(o.outline())).clone();
                        self.stroke(&(g.transform() * (*path).clone()), props.transform, st, &props, true);
                    }
                    Glyph::Type3(t) => t.interpret(self, props.transform, g.transform(), &props.paint),
                }
            }
        }
    }

    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) { self.image(image, &props) }
}
