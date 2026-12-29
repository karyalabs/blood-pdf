//! Takes areas out of pictures: the pixels are made white and the picture is written anew. This is `render/redact_image.blood` in Rust.
use crate::jpeg;
use hayro_interpret::hayro_syntax::object::stream::ImageDecodeParams;
use hayro_interpret::hayro_syntax::object::{Array, Dict, Name, Number, Stream};
use hayro_interpret::kurbo::{Affine, BezPath, Rect};
use hayro_interpret::{Device, DrawMode, DrawProps, Image, ImageData, ImageDrawProps, LumaData};
use hayro_interpret::hayro_syntax::Filter;

/// A picture for the new file.
pub struct NewImage {
    pub w: usize,
    pub h: usize,
    /// What its dictionary says of its samples.
    pub kind: &'static str,
    pub body: Vec<u8>,
    /// `body` is a JPEG and not plain samples.
    pub jpeg: bool,
    /// A byte for each pixel of a mask, and its size.
    pub mask: Option<(usize, usize, Vec<u8>)>,
    pub smooth: bool,
}

/// Color pictures of more pixels than this that came as JPEGs become JPEGs again.
const PLAIN_PIXELS: usize = 256 * 256;
const FINE_JPEG: u32 = 92;
/// Larger ones, but for scans of single bits, go as a whole.
const MOST_PIXELS: usize = 200 << 20;

/// For each line of a picture of `w` by `h` that `m` puts on the page, the pixels that touch an area: the line, the first and one past
/// the last.
fn spans_under(areas: &[Rect], m: Affine, w: usize, h: usize) -> Vec<(usize, usize, usize)> {
    let [a, b, c, d, e, f] = m.as_coeffs();
    let (fw, fh) = (w as f64, h as f64);
    let (dx, dy) = (a / fw, b / fw);
    let gx = (a.abs() / fw + c.abs() / fh) / 2.0;
    let gy = (b.abs() / fw + d.abs() / fh) / 2.0;
    // One more to each side where that hardly shows, for what decoding smears.
    let more = if w > 64 { 1.0 } else { 0.01 };
    let mut out = vec![];
    for area in areas {
        for y in 0..h {
            let v = 1.0 - (y as f64 + 0.5) / fh;
            // The middle of the first pixel.
            let (px, py) = (c * v + e + dx * 0.5, d * v + f + dy * 0.5);
            let (mut lo, mut hi, mut any) = (0.0f64, fw - 1.0, true);
            for (p, d, from, to) in [(px, dx, area.x0 - gx, area.x1 + gx), (py, dy, area.y0 - gy, area.y1 + gy)] {
                if d.abs() < 1e-12 {
                    any &= p >= from && p <= to;
                    continue;
                }
                let (s, t) = ((from - p) / d, (to - p) / d);
                (lo, hi) = (lo.max(s.min(t)), hi.min(s.max(t)));
            }
            if any && hi >= lo {
                let (first, end) = ((lo - more).ceil().max(0.0) as usize, ((hi + more).floor() as usize + 1).min(w));
                if end > first {
                    out.push((y, first, end));
                }
            }
        }
    }
    out
}

/// Sets the samples in `spans` to `value`, `size` bytes each.
fn wipe(px: &mut [u8], w: usize, spans: &[(usize, usize, usize)], size: usize, value: u8) {
    for (y, from, to) in spans {
        px[(y * w + from) * size..(y * w + to) * size].fill(value);
    }
}

/// The same for single bits.
fn wipe_bits(px: &mut [u8], w: usize, spans: &[(usize, usize, usize)], set: bool) {
    let row = w.div_ceil(8);
    for &(y, from, to) in spans {
        for x in from..to {
            let (at, bit) = (y * row + x / 8, 0x80 >> (x % 8));
            if set { px[at] |= bit } else { px[at] &= !bit }
        }
    }
}

/// Pixels wider than this, in points, are split, so that no more goes than what lies under an area.
const COARSE: f64 = 3.0;
const FINER_PIXELS: f64 = 4.0e6;

/// Into how many pixels across and down each one of a picture of `w` by `h` is split, that `m` puts on the page.
fn finer_by(m: Affine, w: usize, h: usize) -> (usize, usize) {
    let [a, b, c, d, ..] = m.as_coeffs();
    let split = |d: f64| if d > COARSE { (d * 2.0).ceil() } else { 1.0 };
    let (kx, ky) = (split(a.hypot(b) / w as f64), split(c.hypot(d) / h as f64));
    if kx * ky * w as f64 * h as f64 <= FINER_PIXELS { (kx as usize, ky as usize) } else { (1, 1) }
}

/// Splits each pixel of `size` bytes into `kx` by `ky`. It looks the same.
fn finer(px: &[u8], w: usize, size: usize, (kx, ky): (usize, usize)) -> Vec<u8> {
    let mut out = Vec::with_capacity(px.len() * kx * ky);
    for row in px.chunks_exact(w * size) {
        let start = out.len();
        row.chunks_exact(size).for_each(|p| (0..kx).for_each(|_| out.extend(p)));
        let end = out.len();
        (1..ky).for_each(|_| out.extend_from_within(start..end));
    }
    out
}

fn bits(px: &[u8], w: usize) -> Vec<u8> {
    px.chunks_exact(w).flat_map(|row| row.chunks(8).map(|p| p.iter().enumerate().fold(0, |b, (i, v)| b | (v >> 7) << (7 - i)))).collect()
}

fn flag(d: &Dict<'_>, short: &str, long: &str) -> bool { d.get::<bool>(short).or_else(|| d.get::<bool>(long)).unwrap_or(false) }

pub fn is_stencil(d: &Dict<'_>) -> bool { flag(d, "IM", "ImageMask") }

/// A black and white scan without what lies under the areas, unpacked no further than to its bits. `None` for anything else.
fn wiped_scan(areas: &[Rect], s: &Stream<'_>, m: Affine) -> Option<NewImage> {
    let d = s.dict();
    let number = |short, long| d.get::<Number>(short).or_else(|| d.get::<Number>(long)).map(|n| n.as_f64());
    let (w, h) = (number("W", "Width")?, number("H", "Height")?);
    if !(w >= 1.0 && h >= 1.0 && w * h < 8e9) {
        return None;
    }
    let (w, h) = (w as usize, h as usize);
    let stencil = is_stencil(d);
    let space = d.get::<Name<'_>>("CS").or_else(|| d.get::<Name<'_>>("ColorSpace"));
    let gray = stencil || space.is_some_and(|n| matches!(&n[..], b"DeviceGray" | b"G"));
    let depth = number("BPC", "BitsPerComponent").unwrap_or(if stencil { 1.0 } else { 8.0 });
    if !gray || depth != 1.0 || ["SMask", "Mask", "SMaskInData"].iter().any(|k| d.contains_key(k)) || finer_by(m, w, h) != (1, 1) {
        return None;
    }
    let turned = match d.get::<Array<'_>>("D").or_else(|| d.get::<Array<'_>>("Decode")) {
        Some(a) => match crate::file::numbers_in(&a, 3)[..] {
            [0.0, 1.0] => false,
            [1.0, 0.0] => true,
            _ => return None,
        },
        None => false,
    };
    let ask = ImageDecodeParams { is_indexed: true, bpc: Some(1), num_components: Some(1), target_dimension: None, width: w as u32, height: h as u32 };
    let found = s.decoded_image(&ask).ok()?;
    if found.image_data.as_ref().is_some_and(|i| (i.width as usize, i.height as usize, i.bits_per_component) != (w, h, 1)) {
        return None;
    }
    let mut body = found.data.into_owned();
    // What is missing at the end is black in a picture, and painted in a stencil.
    body.resize(w.div_ceil(8) * h, 0);
    // The bit of white, or of what is not painted.
    wipe_bits(&mut body, w, &spans_under(areas, m, w, h), !turned);
    let kind = match (stencil, turned) {
        (true, false) => "/ImageMask true/BitsPerComponent 1",
        (true, true) => "/ImageMask true/BitsPerComponent 1/Decode[1 0]",
        (false, false) => "/ColorSpace/DeviceGray/BitsPerComponent 1",
        (false, true) => "/ColorSpace/DeviceGray/BitsPerComponent 1/Decode[1 0]",
    };
    Some(NewImage { w, h, kind, body, jpeg: false, mask: None, smooth: flag(d, "I", "Interpolate") })
}

/// Picture `s`, which `m` puts on the page, without what lies under the areas. `show` has hayro draw it on a device. `None` when it cannot
/// be read.
pub fn wiped<'a>(areas: &[Rect], s: &Stream<'a>, m: Affine, show: impl FnOnce(&mut Taker)) -> Option<NewImage> {
    if let Some(scan) = wiped_scan(areas, s, m) {
        return Some(scan);
    }
    let mut taker = Taker::default();
    show(&mut taker);
    let (image, alpha) = taker.found?;
    let (mut w, mut h) = (image.width() as usize, image.height() as usize);
    let smooth = image.interpolate();
    let split = if smooth { (1, 1) } else { finer_by(m, w, h) };
    let (mut px, size) = match image {
        ImageData::Rgb(d) => (d.data, 3),
        ImageData::Luma(d) => (d.data, 1),
    };
    if w == 0 || h == 0 || px.len() != w * h * size {
        return None;
    }
    let mut lossy = s.filters().iter().any(|f| matches!(f, Filter::DctDecode | Filter::JpxDecode));
    if split != (1, 1) {
        px = finer(&px, w, size, split);
        (w, h, lossy) = (w * split.0, h * split.1, false);
    }
    wipe(&mut px, w, &spans_under(areas, m, w, h), size, if taker.stencil { 0 } else { 255 });
    if taker.stencil {
        return Some(NewImage { w, h, kind: "/ImageMask true/BitsPerComponent 1/Decode[1 0]", body: bits(&px, w), jpeg: false, mask: None, smooth });
    }
    let mask = match alpha {
        Some(a) => {
            let (mw, mh, mut cover) = (a.width as usize, a.height as usize, a.data);
            if mw == 0 || mh == 0 || cover.len() != mw * mh {
                return None;
            }
            // Coarse pixels of a mask show as much as those of a picture.
            let split = if a.interpolate { (1, 1) } else { finer_by(m, mw, mh) };
            if split != (1, 1) {
                cover = finer(&cover, mw, 1, split);
            }
            let (mw, mh) = (mw * split.0, mh * split.1);
            wipe(&mut cover, mw, &spans_under(areas, m, mw, mh), 1, 255);
            Some((mw, mh, cover))
        }
        None => None,
    };
    let kind = if size == 1 { "/ColorSpace/DeviceGray/BitsPerComponent 8" } else { "/ColorSpace/DeviceRGB/BitsPerComponent 8" };
    let smaller = if lossy && w * h > PLAIN_PIXELS { jpeg::packed(&px, w, h, FINE_JPEG) } else { None };
    Some(NewImage { w, h, kind, jpeg: smaller.is_some(), body: smaller.unwrap_or(px), mask, smooth })
}

/// Takes in the first picture that is drawn, unpacked.
#[derive(Default)]
pub struct Taker {
    found: Option<(ImageData, Option<LumaData>)>,
    stencil: bool,
}

impl<'a> Device<'a> for Taker {
    fn draw_image(&mut self, image: Image<'a, '_>, _: ImageDrawProps<'a>) {
        if self.found.is_some() || image.width() as usize * image.height() as usize > MOST_PIXELS {
            return;
        }
        match image {
            Image::Raster(r) => r.with_rgba(|image, alpha| self.found = Some((image, alpha)), None),
            Image::Stencil(s) => s.with_stencil(
                |cover, _| {
                    self.stencil = true;
                    self.found = Some((ImageData::Luma(cover), None));
                },
                None,
            ),
        }
    }
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &hayro_interpret::ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<hayro_interpret::SoftMask<'a>>, _: hayro_interpret::BlendMode, _: bool, _: bool) {}
    fn draw_glyph_run(&mut self, _: &hayro_interpret::font::GlyphRun<'_, 'a>, _: DrawProps<'a>, _: &DrawMode) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}
