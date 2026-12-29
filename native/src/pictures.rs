//! Brings pictures that are finer than needed down to size, as `render/shrink.blood` does: each is looked at where the pages show it, and those with more
//! pixels than asked for become smaller JPEGs.
use crate::file::{name, number};
use crate::look;
use crate::scale::{Span, scale};
use crate::shrink::Repacked;
use crate::{form, jpeg};
use hayro_interpret::font::{Glyph, GlyphRun};
use hayro_interpret::hayro_syntax::object::{Array, ObjectIdentifier, Stream};
use hayro_interpret::hayro_syntax::{Filter, Pdf};
use hayro_interpret::kurbo::{Affine, BezPath, Rect};
use hayro_interpret::pattern::Pattern;
use hayro_interpret::{
    BlendMode, CacheKey, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageData, ImageDrawProps, InterpreterCache, InterpreterSettings, Paint, RenderContent, SoftMask,
    TransformExt, interpret_page,
};
use std::collections::{HashMap, HashSet};

/// A picture is left alone unless it has this many times the pixels it needs on a side.
const SPARE: f64 = 1.25;
/// Smaller ones are icons, which suffer more than they save.
const FEWEST_PIXELS: f64 = 4096.0;
/// Larger ones would take too much memory.
const MOST_PIXELS: f64 = (200 << 20) as f64;

/// How fine pictures may be: pixels for each inch, and the quality of the JPEGs from 1 to 100.
#[derive(Debug, Clone, Copy)]
pub struct Fineness {
    pub dots: f64,
    pub quality: u32,
}

/// Goes through what pages show.
struct Watcher {
    want: Fineness,
    /// How large each picture shows at most, in points.
    sizes: HashMap<ObjectIdentifier, (f64, f64)>,
    /// Those that show in a pattern, a mask or a letter, where it is hard to tell how large, or in changed colors.
    spared: HashSet<ObjectIdentifier>,
    /// Patterns, masks and letters that were gone through.
    seen: HashSet<u128>,
    /// How deep in those.
    inside: usize,
    /// Whether the sizes are known, and the pictures are to be made.
    making: bool,
    made: HashMap<ObjectIdentifier, Repacked>,
    tried: HashSet<ObjectIdentifier>,
}

/// The pictures of `pages` that get smaller, by their numbers.
pub fn smaller_pictures(pdf: &Pdf, pages: &[usize], want: Fineness) -> HashMap<ObjectIdentifier, Repacked> {
    let mut w = Watcher {
        want,
        sizes: HashMap::new(),
        spared: HashSet::new(),
        seen: HashSet::new(),
        inside: 0,
        making: false,
        made: HashMap::new(),
        tried: HashSet::new(),
    };
    let (cache, fonts) = (InterpreterCache::new(), Default::default());
    let mut settings = InterpreterSettings::default();
    settings.render_content.remove(RenderContent::ANNOTATIONS);
    let form = form::Form::new(pdf, fonts, settings.clone());
    let mut with_pictures = vec![];
    let go = |w: &mut Watcher, i: usize| {
        let page = &pdf.pages()[i];
        let (wide, high) = page.render_dimensions();
        let mut context = Context::new(page.initial_transform(true).to_kurbo(), Rect::new(0.0, 0.0, wide.into(), high.into()), &cache, page.xref(), settings.clone());
        interpret_page(page, &mut context, w);
        look::draw(pdf, page, &form, &mut context, w);
    };
    for &i in pages {
        w.tried.clear();
        go(&mut w, i);
        if !w.tried.is_empty() {
            with_pictures.push(i);
        }
    }
    w.tried.clear();
    w.making = true;
    // Only now is it known how large each one shows on any page.
    for i in with_pictures {
        go(&mut w, i);
    }
    w.made
}

impl Watcher {
    /// The size that picture `s` should have, unless it is to stay as it is.
    fn fit(&self, s: &Stream<'_>) -> Option<(usize, usize)> {
        let (d, id) = (s.dict(), s.obj_id());
        let &(wide, high) = self.sizes.get(&id)?;
        let (w, h) = (number(d, "Width")?, number(d, "Height")?);
        let over = |n: f64, points: f64| n / (points / 72.0 * self.want.dots).max(1.0);
        let over = over(w, wide).min(over(h, high));
        if self.spared.contains(&id) || over < SPARE || w * h < FEWEST_PIXELS || w * h > MOST_PIXELS {
            return None;
        }
        // Pictures of single bits are text, and suffer more than they save.
        let bits = number(d, "BitsPerComponent") == Some(1.0) || s.filters().iter().any(|f| matches!(f, Filter::CcittFaxDecode | Filter::Jbig2Decode));
        // What makes parts clear by their color would no longer find it.
        let clear = d.get::<Array<'_>>("Mask").is_some() || d.contains_key("SMaskInData") || d.get::<Stream<'_>>("SMask").is_some_and(|m| m.dict().contains_key("Matte"));
        if bits || clear || d.contains_key("F") || name(d, "Subtype") != b"Image" {
            return None;
        }
        let side = |n: f64| ((n / over).round() as usize).max(1);
        Some((side(w), side(h)))
    }

    fn make(&mut self, image: &hayro_interpret::RasterImage<'_>) {
        let s = image.stream();
        let Some((nw, nh)) = self.fit(s) else { return };
        let quality = self.want.quality.clamp(1, 100);
        let mut made = None;
        image.with_rgba(
            |image, _| {
                let (w, h) = (image.width() as usize, image.height() as usize);
                let (x, y) = (Span::all(nw), Span::all(nh));
                let (kind, px) = match image {
                    ImageData::Rgb(d) if d.data.len() == w * h * 3 => ("RGB", scale::<3>(&d.data, w, h, &x, &y, true)),
                    ImageData::Luma(d) if d.data.len() == w * h => ("Gray", scale::<1>(&d.data, w, h, &x, &y, true)),
                    _ => return,
                };
                made = jpeg::packed(&px, nw, nh, quality).map(|data| (kind, data));
            },
            None,
        );
        let Some((kind, data)) = made.filter(|(_, data)| data.len() < s.sealed_data().len()) else { return };
        let entries = format!("/Width {nw}/Height {nh}/ColorSpace/Device{kind}/BitsPerComponent 8/Filter/DCTDecode").into_bytes();
        const DROP: &[&[u8]] = &[b"Length", b"Filter", b"DecodeParms", b"DP", b"ColorSpace", b"BitsPerComponent", b"Width", b"Height", b"Decode"];
        self.made.insert(s.obj_id(), Repacked { drop: DROP, entries, data });
    }

    fn within(&mut self, key: u128, go: impl FnOnce(&mut Self)) {
        if self.seen.insert(key) {
            self.inside += 1;
            go(self);
            self.inside -= 1;
        }
    }

    fn mask(&mut self, m: Option<&SoftMask<'_>>) {
        if let Some(m) = m.filter(|_| !self.making) {
            self.within(m.cache_key(), |w| m.interpret(w));
        }
    }

    fn props(&mut self, props: &DrawProps<'_>) {
        self.mask(props.soft_mask.as_ref());
        self.paint(&props.paint);
    }

    fn paint(&mut self, paint: &Paint<'_>) {
        if let Paint::Pattern(p) = paint {
            if let Pattern::Tiling(t) = &**p {
                if !self.making {
                    self.within(t.cache_key(), |w| _ = t.interpret(w, Affine::IDENTITY));
                }
            }
        }
    }
}

impl<'a> Device<'a> for Watcher {
    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        self.mask(props.soft_mask.as_ref());
        let r = match &image {
            Image::Stencil(_) => return,
            Image::Raster(r) => r,
        };
        let id = r.stream().obj_id();
        if self.inside > 0 || r.is_adjusted() {
            self.spared.insert(id);
        } else if self.making {
            if self.tried.insert(id) {
                self.make(r);
            }
        } else {
            let [a, b, c, d, ..] = props.transform.as_coeffs();
            let size = (a.hypot(b) * f64::from(image.width()), c.hypot(d) * f64::from(image.height()));
            let most = self.sizes.entry(id).or_default();
            *most = (most.0.max(size.0), most.1.max(size.1));
            self.tried.insert(id);
        }
    }

    fn draw_path(&mut self, _: &BezPath, props: DrawProps<'a>, _: &DrawMode) { self.props(&props); }

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        self.props(&props);
        let glyphs = if self.making { &[] } else { run.glyphs() };
        for g in glyphs {
            if let Glyph::Type3(t) = &**g {
                self.within(t.cache_key(), |w| t.interpret(w, props.transform, g.transform(), &props.paint));
            }
        }
    }

    fn push_transparency_group(&mut self, _: f32, mask: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) { self.mask(mask.as_ref()); }

    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}
