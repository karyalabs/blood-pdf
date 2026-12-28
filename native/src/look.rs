//! What annotations look like: the drawing each brings, or one written here for those that bring none. This is `render/annot.blood` in
//! Rust; `field.rs` and `markup.rs` write the drawings.
use crate::file::{dicts_in, name, number, numbers, numbers_in, sound_box};
use crate::form::Form;
use crate::ops::Ops;
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::object::{Array, Dict, Object, ObjRef, Stream};
use hayro_interpret::hayro_syntax::page::{Page, Resources, Rotation};
use hayro_interpret::kurbo::{Affine, Point, Rect};
use hayro_interpret::{BlendMode, Context, Device, draw_appearance, draw_content};

pub const HIDDEN: i64 = 2;
pub const NO_ROTATE: i64 = 16;
pub const NO_VIEW: i64 = 32;

/// Content written here, in the space that `place` takes to the page's.
pub struct Look<'a> {
    pub ops: Ops,
    pub resources: Option<Dict<'a>>,
    pub place: Affine,
    /// The width and height of a field, which are the content's space.
    pub size: Option<(f64, f64)>,
    pub alpha: f64,
    pub multiply: bool,
    /// Whether it leaves blank some letters it has no font for.
    pub lacks: bool,
}

impl<'a> Look<'a> {
    pub fn new(ops: Ops, resources: Option<Dict<'a>>, lacks: bool) -> Self {
        Self { ops, resources, place: Affine::IDENTITY, size: None, alpha: 1.0, multiply: false, lacks }
    }
}

pub fn flags(a: &Dict<'_>) -> i64 { number(a, "F").unwrap_or(0.0) as i64 }

/// The annotations of `page`, with their numbers when they are objects of their own.
pub fn annotations<'a>(pdf: &'a Pdf, page: &Page<'a>) -> Vec<(Option<ObjRef>, Dict<'a>)> {
    page.raw().get::<Array<'a>>("Annots").map_or(vec![], |list| dicts_in(pdf, &list))
}

/// Draws the annotations of `page` over it.
pub fn draw<'a>(pdf: &'a Pdf, page: &Page<'a>, form: &Form<'a>, context: &mut Context<'a>, device: &mut impl Device<'a>) {
    for (_, a) in annotations(pdf, page) {
        if flags(&a) & (HIDDEN | NO_VIEW) != 0 || name(&a, "Subtype") == b"Popup" || !context.shows(&a) {
            continue;
        }
        let upright = if flags(&a) & NO_ROTATE != 0 { upright(&a, page.rotation()) } else { Affine::IDENTITY };
        let is_field = name(&a, "Subtype") == b"Widget";
        if !(is_field && form.rewrite && crate::field::holds_text(&a)) {
            if let Some(stream) = own_stream(&a) {
                if let Some(place) = placed(&a, &stream) {
                    draw_appearance(&stream, upright * place, page.resources(), context, device);
                }
                continue;
            }
            // One that brings streams, but none for the state it is in, shows nothing, unless the form asks for new ones.
            if !(is_field && form.rewrite) && a.get::<Dict<'_>>("AP").is_some_and(|ap| ap.contains_key("N")) {
                continue;
            }
        }
        let Some(look) = written(&a, form) else { continue };
        let resources = look.resources.map_or_else(|| page.resources().clone(), Resources::new);
        let group = look.alpha < 1.0 || look.multiply;
        if group {
            let mode = if look.multiply { BlendMode::Multiply } else { BlendMode::Normal };
            device.push_transparency_group(look.alpha as f32, None, mode, false, false);
        }
        draw_content(&look.ops.0, upright * look.place, &resources, context, device);
        if group {
            device.pop_transparency_group();
        }
    }
}

/// The drawing for `a` that is written here.
pub fn written<'a>(a: &Dict<'a>, form: &Form<'a>) -> Option<Look<'a>> {
    if name(a, "Subtype") == b"Widget" { crate::field::look(a, form) } else { crate::markup::look(a, form) }
}

/// The state that `a` is in; empty when it has none.
pub fn state(a: &Dict<'_>) -> Vec<u8> { name(a, "AS") }

/// The stream `a` brings for the state it is in.
pub fn own_stream<'a>(a: &Dict<'a>) -> Option<Stream<'a>> {
    match a.get::<Dict<'a>>("AP")?.get::<Object<'a>>("N")? {
        Object::Stream(s) => Some(s),
        // One stream for each state, as check boxes have.
        Object::Dict(states) => states.get::<Stream<'a>>(&state(a)[..]),
        _ => None,
    }
}

/// The stream's box, once its matrix has turned it, is stretched to fill the annotation's.
fn placed(a: &Dict<'_>, stream: &Stream<'_>) -> Option<Affine> {
    let rect = sound_box(a, "Rect")?;
    let bbox = sound_box(stream.dict(), "BBox")?;
    let m = numbers(stream.dict(), "Matrix", 6).and_then(|m| <[f64; 6]>::try_from(m).ok());
    let b = Affine::new(m.unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])).transform_rect_bbox(bbox);
    if !(b.is_finite() && b.width() > 0.0 && b.height() > 0.0) {
        return None;
    }
    let (sx, sy) = (rect.width() / b.width(), rect.height() / b.height());
    Some(Affine::new([sx, 0.0, 0.0, sy, rect.x0 - b.x0 * sx, rect.y0 - b.y0 * sy]))
}

/// Turns annotation `a` back on a page that is turned, about its upper left corner.
fn upright(a: &Dict<'_>, turned: Rotation) -> Affine {
    let quarters = match turned {
        Rotation::None => return Affine::IDENTITY,
        Rotation::Horizontal => 1.0,
        Rotation::Flipped => 2.0,
        Rotation::FlippedHorizontal => 3.0,
    };
    sound_box(a, "Rect").map_or(Affine::IDENTITY, |r| Affine::rotate_about(quarters * std::f64::consts::FRAC_PI_2, Point::new(r.x0, r.y1)))
}

/// The space of a box turned by `degrees`, with its bottom left corner at 0, and its width and height.
pub fn turned(b: Rect, degrees: f64) -> (Affine, f64, f64) {
    let (w, h) = (b.width(), b.height());
    match ((degrees / 90.0).round() as i64).rem_euclid(4) {
        1 => (Affine::new([0.0, 1.0, -1.0, 0.0, b.x1, b.y0]), h, w),
        2 => (Affine::new([-1.0, 0.0, 0.0, -1.0, b.x1, b.y1]), w, h),
        3 => (Affine::new([0.0, -1.0, 1.0, 0.0, b.x0, b.y1]), h, w),
        _ => (Affine::translate((b.x0, b.y0)), w, h),
    }
}

/// How an annotation's outline is drawn.
pub struct Border {
    pub width: f64,
    /// `S` solid, `D` dashed, `B` beveled, `I` inset, `U` underline.
    pub style: u8,
    pub dash: Vec<f64>,
}

pub fn border(a: &Dict<'_>) -> Border {
    let mut b = Border { width: 1.0, style: b'S', dash: vec![] };
    if let Some(s) = a.get::<Dict<'_>>("BS") {
        b.width = number(&s, "W").unwrap_or(1.0);
        b.style = name(&s, "S").first().copied().unwrap_or(b'S');
        if b.style == b'D' {
            b.dash = numbers(&s, "D", 8).unwrap_or(vec![3.0]);
        }
    } else if let Some(old) = a.get::<Array<'_>>("Border") {
        let items: Vec<Object<'_>> = old.iter().take(4).collect();
        if let Some(Object::Number(w)) = items.get(2) {
            b.width = w.as_f64();
        }
        if let Some(Object::Array(dash)) = items.get(3) {
            b.dash = numbers_in(dash, 8);
            if !b.dash.is_empty() {
                b.style = b'D';
            }
        }
    }
    b.width = b.width.max(0.0);
    b
}

impl Border {
    /// Sets the line width and dashes.
    pub fn pen(&self, o: &mut Ops) {
        o.put(&[self.width], "w");
        if !self.dash.is_empty() {
            o.say("[");
            o.put(&self.dash, "] 0 d");
        }
    }
}

/// Sets the color in array `key` of `d`. False when there is none, or it is empty, which stands for clear.
pub fn color(d: &Dict<'_>, key: &str, fill: bool, o: &mut Ops) -> bool { numbers(d, key, 4).is_some_and(|v| o.color(&v, fill)) }
