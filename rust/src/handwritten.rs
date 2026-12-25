//! A person's signature as a drawing: strokes of a pen, a typed name, or a picture. It proves nothing about who put it there or whether the
//! document changed since. Signing with a certificate does; see `Document::sign` with the feature `signatures`.

use crate::{fonts, Annotation, AnnotationId, AnnotationKind, Bitmap, Document, Error, Rect};

/// What the annotation says of itself, unless it brings a subject, so that no program or person takes it for a digital signature.
pub const HANDWRITTEN: &str = "Handwritten signature (a drawing, not a digital signature)";

/// The longest side of pictures, in pixels: at the width of a page this is 150 dots to an inch, and several times that at a signature's.
const SIDE: usize = 1200;
/// A signature as a drawing, to put on pages with [`Handwritten::add_to`].
#[derive(Debug, Clone, PartialEq)]
pub struct Handwritten(Shape);

#[derive(Debug, Clone, PartialEq)]
enum Shape {
    /// Strokes from the corner of their box, its size, and the width of the pen.
    Strokes { size: (f32, f32), pen: f32, strokes: Vec<Vec<(f32, f32)>> },
    /// How much the ink covers each pixel. It has no color yet.
    Ink { width: u32, height: u32, cover: Vec<u8> },
    Picture { width: u32, height: u32, rgba: Vec<u8> },
}

impl Handwritten {
    /// The width of the pen for each unit of the height that is drawn in.
    pub const PEN: f32 = 1.0 / 40.0;

    /// Strokes of a pen, as the pointer gave them, in any unit with y down. The lines between their points are rounded. `height` is that of
    /// the place they were drawn in, which the pen's width follows. `None` when
    /// there is no more than a dot.
    pub fn drawn(strokes: &[Vec<(f32, f32)>], height: f32) -> Option<Self> {
        let pen = (height * Self::PEN).max(f32::MIN_POSITIVE);
        let mut strokes: Vec<_> = strokes.iter().map(|s| rounded(s, pen)).filter(|s| !s.is_empty()).collect();
        let all = || strokes.iter().flatten();
        all().next()?;
        let edge = |of: fn(&(f32, f32)) -> f32| all().map(of).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
        let ((x0, x1), (y0, y1)) = (edge(|p| p.0), edge(|p| p.1));
        if (x1 - x0).max(y1 - y0) < pen * 2.0 { return None; }
        // The pen goes half its width past the points.
        for p in strokes.iter_mut().flatten() { *p = (p.0 - x0 + pen / 2.0, p.1 - y0 + pen / 2.0); }
        let size = (x1 - x0 + pen, y1 - y0 + pen);
        (size.0.is_finite() && size.1.is_finite()).then_some(Self(Shape::Strokes { size, pen, strokes }))
    }

    /// The styles that [`Handwritten::typed`] has for `name` on this system: the names of the font files, those that look written by hand
    /// first. Empty when no font has all the letters. Letters that join or change places, as those of Arabic and Hindi do, need the feature
    /// `shaping`.
    pub fn styles(name: &str) -> Vec<&'static str> {
        if name.trim().is_empty() || name.chars().any(char::is_control) { return Vec::new(); }
        let fits = |file: &&str| { let font = fonts::first_of(file); !font.is_empty() && placed(&font, name.trim()).is_some() };
        let of = |list: &'static [&str], most: usize| list.iter().copied().filter(fits).take(most).collect::<Vec<_>>();
        let mut out = of(WRITTEN, usize::MAX);
        // With one other, where there is little to choose from.
        for list in [LEANING, LEANED, PLAIN] { if out.len() < 2 { out.extend(of(list, 2 - out.len())); } }
        out
    }

    /// `name` in one of its [`Handwritten::styles`].
    pub fn typed(name: &str, style: &str) -> Result<Self, Error> {
        let name = name.trim();
        let font = fonts::first_of(style);
        if name.is_empty() || name.chars().count() > 200 || font.is_empty() { return Err(Error::Unsupported); }
        // Glyphs by their numbers, since not every font names its letters in a way that can be told.
        let (glyphs, wide) = placed(&font, name).ok_or(Error::Unsupported)?;
        // Upright letters of a book look a little more like a hand's when they lean.
        let lean = if LEANED.contains(&style) { 0.2 } else { 0.0 };
        let text: String = glyphs.iter().map(|g| format!("1 0 {lean} 1 {} {} Tm <{:04x}> Tj\n", 150.0 + g.x / 10.0, 170.0 + g.y / 10.0, g.glyph)).collect();
        let (kind, about, number) = if font.starts_with(b"OTTO") { ("FontFile3", "/Subtype/OpenType", 0) } else { ("FontFile2", "", 2) };
        // Letters reach far out of their boxes in such fonts.
        let (width, height) = (wide / 10.0 + 300.0, 400.0);
        let page = one_page(width, height, &format!("BT /F 100 Tf {text} ET"), &[
            &[b"<</Type/Font/Subtype/Type0/BaseFont/Hand/Encoding/Identity-H/DescendantFonts[6 0 R]>>"],
            &[format!(
                "<</Type/Font/Subtype/CIDFontType{number}/BaseFont/Hand/CIDSystemInfo<</Registry(Adobe)/Ordering(Identity)/Supplement 0>>\
                 /FontDescriptor<</Type/FontDescriptor/FontName/Hand/Flags 4/{kind} 7 0 R>>>>",
            ).as_bytes()],
            &[format!("<<{about}/Length {}>>\nstream\n", font.len()).as_bytes(), &font, b"\nendstream"],
        ]);
        let doc = Document::open(page)?;
        let scale = (SIDE as f32 / width).clamp(0.1, 4.0);
        // Once small to see where it is, since a name can fill much less than its page, and then as large as it may be.
        let part = cover_of(&doc, scale)?;
        let better = (f64::from(scale) * SIDE as f64 / f64::from(part.0.max(1))).min(6.0);
        let (width, height, cover) = if better > f64::from(scale) * 1.2 { cover_of(&doc, better as f32)? } else { part };
        Ok(Self(Shape::Ink { width, height, cover }))
    }

    /// A picture, cut to what shows. With `leave_out_paper` it is taken for a photo or a scan of ink on light paper, and only the ink stays.
    /// `rgba` has red, green, blue and how much it covers for each pixel. `None` when nothing is left, or when the sizes do not agree.
    pub fn picture(width: u32, height: u32, rgba: &[u8], leave_out_paper: bool) -> Option<Self> {
        if width == 0 || height == 0 || rgba.len() as u64 != u64::from(width) * u64::from(height) * 4 { return None; }
        let (mut w, mut h, mut rgba) = smaller(width as usize, height as usize, rgba);
        if leave_out_paper { take_ink(w, h, &mut rgba); }
        let cover: Vec<u8> = rgba.chunks_exact(4).map(|p| p[3]).collect();
        let (x0, y0, x1, y1) = shown(w, h, &cover)?;
        rgba = (y0..y1).flat_map(|y| rgba[(y * w + x0) * 4..(y * w + x1) * 4].iter().copied()).collect();
        (w, h) = (x1 - x0, y1 - y0);
        Some(Self(Shape::Picture { width: w as u32, height: h as u32, rgba }))
    }

    /// How wide it is for its height.
    pub fn aspect(&self) -> f32 {
        let (w, h) = match &self.0 {
            Shape::Strokes { size, .. } => *size,
            Shape::Ink { width, height, .. } | Shape::Picture { width, height, .. } => (*width as f32, *height as f32),
        };
        w / h
    }

    /// Whether it takes the color it is given. A picture has its own.
    pub fn takes_color(&self) -> bool { !matches!(self.0, Shape::Picture { .. }) }

    /// Puts it on a page as large as fits into the middle of `like.area`, in `like.color` or black. Strokes become ink and the others a
    /// stamp, so they can be moved, changed and deleted like all annotations. Author, dates and text are those of `like`, and so is the
    /// subject if there is one; else it is [`HANDWRITTEN`].
    pub fn add_to(&self, doc: &Document, page: usize, like: &Annotation) -> Result<AnnotationId, Error> {
        let (r, aspect) = (like.area, self.aspect());
        let height = (r.y1 - r.y0).min((r.x1 - r.x0) / aspect);
        let (x, y) = ((r.x0 + r.x1 - height * aspect) / 2.0, (r.y0 + r.y1 - height) / 2.0);
        let color = like.color.unwrap_or(0);
        let mut mark = Annotation { kind: AnnotationKind::Stamp, area: Rect { x0: x, y0: y, x1: x + height * aspect, y1: y + height }, name: String::new(), ..like.clone() };
        if mark.subject.is_empty() { mark.subject = HANDWRITTEN.into(); }
        match &self.0 {
            Shape::Strokes { size, pen, strokes } => {
                let k = height / size.1;
                mark.kind = AnnotationKind::Ink;
                mark.points = strokes.iter().map(|s| s.iter().map(|p| (x + p.0 * k, y + p.1 * k)).collect()).collect();
                (mark.width, mark.color, mark.dashed) = (pen * k, Some(color), false);
                doc.add_annotation(page, &mark)
            }
            Shape::Ink { width, height, cover } => {
                let [_, r, g, b] = color.to_be_bytes();
                doc.add_picture(page, &mark, *width, *height, cover.iter().flat_map(|&a| [r, g, b, a]).collect())
            }
            Shape::Picture { width, height, rgba } => doc.add_picture(page, &mark, *width, *height, rgba.clone()),
        }
    }

    /// What it looks like on white, `height` pixels high.
    pub fn preview(&self, height: u32, color: u32) -> Result<Bitmap, Error> {
        let width = (height as f32 * self.aspect()).clamp(1.0, 8192.0);
        let doc = Document::open(one_page(width, height as f32, "", &[]))?;
        let area = Rect { x0: 0.0, y0: 0.0, x1: width, y1: height as f32 };
        self.add_to(&doc, 0, &Annotation { color: Some(color), ..Annotation::new(AnnotationKind::Stamp, area) })?;
        doc.render(0, 1.0)
    }

    /// Bytes to keep it as, for [`Handwritten::from_bytes`]. Whoever has them can put it on any page, so keep them as carefully as the
    /// person who drew it would.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = b"BPH1".to_vec();
        match &self.0 {
            Shape::Strokes { size, pen, strokes } => {
                out.push(0);
                for v in [size.0, size.1, *pen] { out.extend(v.to_le_bytes()); }
                for s in strokes {
                    out.extend((s.len() as u32).to_le_bytes());
                    for p in s { out.extend(p.0.to_le_bytes()); out.extend(p.1.to_le_bytes()); }
                }
            }
            Shape::Ink { width, height, cover: pixels } | Shape::Picture { width, height, rgba: pixels } => {
                out.push(if self.takes_color() { 1 } else { 2 });
                for v in [width, height] { out.extend(v.to_le_bytes()); }
                out.extend(pixels);
            }
        }
        out
    }

    /// `None` for what [`Handwritten::to_bytes`] did not write.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (&kind, mut s) = bytes.strip_prefix(b"BPH1")?.split_first()?;
        let mut word = || { let (first, rest) = s.split_first_chunk::<4>()?; s = rest; Some(*first) };
        if kind == 0 {
            let mut number = || word().map(f32::from_le_bytes).filter(|v| v.is_finite());
            let (size, pen) = ((number()?, number()?), number()?);
            if size.0 <= 0.0 || size.1 <= 0.0 || pen <= 0.0 { return None; }
            let mut strokes = Vec::new();
            while let Some(n) = word() {
                let points = (0..u32::from_le_bytes(n)).map(|_| {
                    let (x, y) = (f32::from_le_bytes(word()?), f32::from_le_bytes(word()?));
                    (x.is_finite() && y.is_finite()).then_some((x, y))
                });
                strokes.push(points.collect::<Option<Vec<_>>>()?);
            }
            return (!strokes.is_empty() && s.is_empty()).then_some(Self(Shape::Strokes { size, pen, strokes }));
        }
        let (width, height) = (u32::from_le_bytes(word()?), u32::from_le_bytes(word()?));
        let each = match kind { 1 => 1, 2 => 4, _ => return None };
        if width == 0 || height == 0 || width.max(height) as usize > SIDE * 2 || s.len() != width as usize * height as usize * each { return None; }
        Some(Self(if kind == 1 { Shape::Ink { width, height, cover: s.to_vec() } } else { Shape::Picture { width, height, rgba: s.to_vec() } }))
    }
}

/// Fonts that look written by hand, as macOS, Windows, and Linux with common font packages name their files. The last ones are for Hindi,
/// Arabic and Hebrew.
const WRITTEN: &[&str] = &[
    "SnellRoundhand.ttc", "Bradley Hand Bold.ttf", "Savoye LET.ttc", "Brush Script.ttf", "Apple Chancery.ttf", "Noteworthy.ttc",
    "segoesc.ttf", "Inkfree.ttf", "segoepr.ttf", "LHANDW.TTF", "BRUSHSCI.TTF", "MTCORSVA.TTF",
    "DancingScript-Regular.ttf", "DancingScript[wght].ttf", "GreatVibes-Regular.ttf", "Caveat[wght].ttf", "Z003-MediumItalic.otf",
    "Kalam-Regular.ttf", "Waseem.ttc", "Farisi.ttf", "DecoTypeNaskh.ttc", "aldhabi.ttf", "arabtype.ttf", "NotoNastaliqUrdu-Regular.ttf", "DavidCLM-MediumItalic.otf",
];
/// What is taken where there is none of those: letters that lean, then upright ones that are made to lean, for the scripts of South and
/// Southeast Asia, and then any other.
const LEANING: &[&str] = &["Times New Roman Italic.ttf", "timesi.ttf", "LiberationSerif-Italic.ttf", "DejaVuSerif-Italic.ttf", "NotoSerif-Italic.ttf"];
const LEANED: &[&str] = &[
    "ITFDevanagari.ttc", "Kohinoor.ttc", "KohinoorBangla.ttc", "KohinoorGujarati.ttc", "KohinoorTelugu.ttc", "MuktaMahee.ttc", "Tamil Sangam MN.ttc",
    "Malayalam Sangam MN.ttc", "NotoSansKannada.ttc", "NotoSansOriya.ttc", "Sinhala Sangam MN.ttc", "NotoSansMyanmar.ttc", "Khmer Sangam MN.ttf", "Thonburi.ttc",
    "kokila.ttf", "mangal.ttf", "Nirmala.ttc", "Nirmala.ttf", "LeelawUI.ttf", "mmrtext.ttf",
    "NotoSerifDevanagari-Regular.ttf", "NotoSansDevanagari-Regular.ttf", "Lohit-Devanagari.ttf", "NotoSerifBengali-Regular.ttf", "NotoSerifGujarati-Regular.ttf",
    "NotoSerifGurmukhi-Regular.ttf", "NotoSansOriya-Regular.ttf", "NotoSerifTamil-Regular.ttf", "NotoSerifTelugu-Regular.ttf", "NotoSerifKannada-Regular.ttf",
    "NotoSerifMalayalam-Regular.ttf", "NotoSerifSinhala-Regular.ttf", "NotoSerifMyanmar-Regular.ttf", "NotoSerifKhmer-Regular.ttf", "NotoSerifLao-Regular.ttf",
    "NotoSerifThai-Regular.ttf",
];
const PLAIN: &[&str] = &[
    "GeezaPro.ttc", "ArialHB.ttc", "times.ttf", "Amiri-Regular.ttf", "NotoNaskhArabic-Regular.ttf", "NotoSerifHebrew-Regular.ttf", "DejaVuSans.ttf", "Arial Unicode.ttf",
    "NotoSansCJK-Regular.ttc", "wqy-zenhei.ttc",
];

/// The names of the first upright font of this system that `fits`.
pub(crate) fn upright(fits: impl Fn(&[u8]) -> bool) -> Option<&'static str> {
    LEANED.iter().chain(PLAIN).copied().find(|names| { let font = fonts::first_of(names); !font.is_empty() && fits(&font) })
}

/// A glyph, and where it goes from the start of the line, in thousandths of the size with y up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Placed {
    pub glyph: usize,
    pub x: f32,
    pub y: f32,
}

/// The glyphs of `name` and how far they go. `None` if the font lacks a letter.
#[cfg(feature = "shaping")]
pub(crate) fn placed(font: &[u8], name: &str) -> Option<(Vec<Placed>, f32)> { crate::shaping::shape(font, name) }

/// The same with one glyph after the other. `None` also for letters that need more than that.
#[cfg(not(feature = "shaping"))]
pub(crate) fn placed(font: &[u8], name: &str) -> Option<(Vec<Placed>, f32)> {
    let mut x = 0.0;
    let mut out = Vec::new();
    for c in name.chars() {
        if needs_shaping(c) { return None; }
        let glyph = glyph_of(font, c).or((c == ' ').then_some(0))?;
        out.push(Placed { glyph, x, y: 0.0 });
        x += advance_of(font, glyph).unwrap_or(500) as f32;
    }
    Some((out, x))
}

/// Letters that change with their neighbors or are put together from several: Hebrew marks, Arabic, the scripts of South and Southeast Asia,
/// and marks that go over or under a letter.
#[cfg(not(feature = "shaping"))]
fn needs_shaping(c: char) -> bool {
    matches!(c as u32, 0x300..=0x36f | 0x590..=0x10ff | 0x1100..=0x11ff | 0x1780..=0x18af | 0x1900..=0x1cff | 0x200b..=0x200f | 0x202a..=0x202e | 0xa800..=0xabff | 0xfb1d..=0xfdff | 0xfe00..=0xfe0f | 0xfe70..=0xfeff | 0x1f000..)
}

/// The number at `at` in a font file, of `n` bytes.
#[cfg(not(feature = "shaping"))]
fn number(file: &[u8], at: usize, n: usize) -> Option<usize> { file.get(at..at.checked_add(n)?).map(|b| b.iter().fold(0, |v, &b| v << 8 | b as usize)) }

/// Where a table of the first font in `file` starts.
#[cfg(not(feature = "shaping"))]
fn table(file: &[u8], name: &[u8; 4]) -> Option<usize> {
    let start = if file.starts_with(b"ttcf") { number(file, 12, 4)? } else { 0 };
    let entry = (0..number(file, start + 4, 2)?).map(|i| start + 12 + i * 16).find(|&at| file.get(at..at + 4) == Some(name))?;
    number(file, entry + 8, 4)
}

/// How far glyph `glyph` moves the pen, in thousandths of the size.
#[cfg(not(feature = "shaping"))]
fn advance_of(file: &[u8], glyph: usize) -> Option<usize> {
    let units = number(file, table(file, b"head")? + 18, 2).filter(|&u| u > 0)?;
    // Those past the last one listed are as wide as that.
    let last = number(file, table(file, b"hhea")? + 34, 2)?.checked_sub(1)?;
    Some(number(file, table(file, b"hmtx")? + glyph.min(last) * 4, 2)? * 1000 / units)
}

/// The glyph for `c` in the first font of `file`, by the tables that nearly all fonts have for Unicode.
#[cfg(not(feature = "shaping"))]
fn glyph_of(file: &[u8], c: char) -> Option<usize> {
    let number = |at: usize, n: usize| number(file, at, n);
    let (cmap, c) = (table(file, b"cmap")?, c as usize);
    for i in 0..number(cmap + 2, 2)? {
        let at = cmap + 4 + i * 8;
        if !matches!((number(at, 2)?, number(at + 2, 2)?), (0, _) | (3, 1 | 10)) { continue; }
        let t = cmap + number(at + 4, 4)?;
        let glyph = match number(t, 2)? {
            4 => {
                let n = number(t + 6, 2)?;
                let Some(k) = (0..n / 2).find(|k| number(t + 14 + k * 2, 2).is_some_and(|end| end >= c)) else { continue };
                let (from, add, skip) = (number(t + 16 + n + k * 2, 2)?, number(t + 16 + n * 2 + k * 2, 2)?, t + 16 + n * 3 + k * 2);
                if from > c { continue; }
                let glyph = match number(skip, 2)? { 0 => c, off => number(skip + off + (c - from) * 2, 2)? };
                if glyph == 0 { 0 } else { (glyph + add) & 0xffff }
            }
            12 => {
                let groups = (0..number(t + 12, 4)?.min(file.len() / 12)).map(|k| t + 16 + k * 12);
                let on = groups.filter_map(|g| Some((number(g, 4)?, number(g + 4, 4)?, number(g + 8, 4)?))).find(|g| g.0 <= c && c <= g.1);
                on.map_or(0, |g| g.2 + c - g.0)
            }
            _ => 0,
        };
        if glyph != 0 && glyph <= 0xffff { return Some(glyph); }
    }
    None
}

/// A stroke without points that say nothing, with bends where it had corners. One point is a dot.
fn rounded(stroke: &[(f32, f32)], pen: f32) -> Vec<(f32, f32)> {
    let mut p: Vec<(f32, f32)> = Vec::new();
    for (i, &at) in stroke.iter().enumerate().filter(|(_, p)| p.0.is_finite() && p.1.is_finite()) {
        let far = p.last().is_none_or(|l| (at.0 - l.0).hypot(at.1 - l.1) >= pen * 0.6);
        if far { p.push(at); } else if i + 1 == stroke.len() && p.len() > 1 { *p.last_mut().unwrap() = at; }
    }
    if p.len() < 3 { return p; }
    // A curve through all of the points, whose direction at each follows from its neighbors.
    let mut out = vec![p[0]];
    for i in 0..p.len() - 1 {
        let (a, b, c, d) = (p[i.saturating_sub(1)], p[i], p[i + 1], p[(i + 2).min(p.len() - 1)]);
        let steps = (((c.0 - b.0).hypot(c.1 - b.1) / pen).ceil() as usize).clamp(1, 8);
        for k in 1..=steps {
            let t = k as f32 / steps as f32;
            let on = |a: f32, b: f32, c: f32, d: f32| b + t * ((c - a) + t * ((2.0 * a - 5.0 * b + 4.0 * c - d) + t * (3.0 * (b - c) + d - a))) / 2.0;
            out.push((on(a.0, b.0, c.0, d.0), on(a.1, b.1, c.1, d.1)));
        }
    }
    out
}

/// A file with one page and nothing on it but `content`. `objects` go from number 5 on, which is the font `F`.
pub(crate) fn one_page(width: f32, height: f32, content: &str, objects: &[&[&[u8]]]) -> Vec<u8> {
    let page = format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 {width} {height}]/Contents 4 0 R/Resources<<{}>>>>", if objects.is_empty() { "" } else { "/Font<</F 5 0 R>>" });
    let content = format!("<</Length {}>>\nstream\n{content}\nendstream", content.len());
    let first: [&[&[u8]]; 4] = [&[b"<</Type/Catalog/Pages 2 0 R>>"], &[b"<</Type/Pages/Kids[3 0 R]/Count 1>>"], &[page.as_bytes()], &[content.as_bytes()]];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut table = String::from("0000000000 65535 f \n");
    for (i, parts) in first.iter().chain(objects).enumerate() {
        table += &format!("{:010} 00000 n \n", out.len());
        out.extend(format!("{} 0 obj\n", i + 1).into_bytes());
        for part in *parts { out.extend(*part); }
        out.extend(b"\nendobj\n");
    }
    let (at, count) = (out.len(), 5 + objects.len());
    out.extend(format!("xref\n0 {count}\n{table}trailer\n<</Size {count}/Root 1 0 R>>\nstartxref\n{at}\n%%EOF").into_bytes());
    out
}

/// The black of the first page, cut to where there is any.
fn cover_of(doc: &Document, scale: f32) -> Result<(u32, u32, Vec<u8>), Error> {
    let page = doc.render(0, f64::from(scale))?;
    let w = page.width as usize;
    let cover: Vec<u8> = page.rgba.chunks_exact(4).map(|p| 255 - p[0]).collect();
    let (x0, y0, x1, y1) = shown(w, page.height as usize, &cover).ok_or(Error::Unsupported)?;
    Ok(((x1 - x0) as u32, (y1 - y0) as u32, (y0..y1).flat_map(|y| cover[y * w + x0..y * w + x1].iter().copied()).collect()))
}

/// The box around what covers more than a trace: left, top, right and bottom.
fn shown(w: usize, h: usize, cover: &[u8]) -> Option<(usize, usize, usize, usize)> {
    let mut out: Option<(usize, usize, usize, usize)> = None;
    for y in 0..h {
        let row = &cover[y * w..(y + 1) * w];
        let (Some(a), Some(b)) = (row.iter().position(|&c| c > 16), row.iter().rposition(|&c| c > 16)) else { continue };
        out = Some(out.map_or((a, y, b + 1, y + 1), |o| (o.0.min(a), o.1, o.2.max(b + 1), y + 1)));
    }
    out
}

/// Brings a picture down to [`SIDE`], each new pixel the mean of those it stands for.
fn smaller(w: usize, h: usize, rgba: &[u8]) -> (usize, usize, Vec<u8>) {
    if w.max(h) <= SIDE { return (w, h, rgba.to_vec()); }
    let of = |v: usize| (v * SIDE / w.max(h)).max(1);
    let (tw, th) = (of(w), of(h));
    let mut out = Vec::with_capacity(tw * th * 4);
    for y in 0..th {
        let (y0, y1) = (y * h / th, ((y + 1) * h / th).max(y * h / th + 1));
        for x in 0..tw {
            let (x0, x1) = (x * w / tw, ((x + 1) * w / tw).max(x * w / tw + 1));
            // What covers less counts less for the color.
            let mut sum = [0u64; 4];
            for row in y0..y1 {
                for p in rgba[(row * w + x0) * 4..(row * w + x1) * 4].chunks_exact(4) {
                    let a = u64::from(p[3]);
                    for k in 0..3 { sum[k] += u64::from(p[k]) * a; }
                    sum[3] += a;
                }
            }
            let a = sum[3].max(1);
            out.extend([(sum[0] / a) as u8, (sum[1] / a) as u8, (sum[2] / a) as u8, (sum[3] / ((y1 - y0) * (x1 - x0)) as u64) as u8]);
        }
    }
    (tw, th, out)
}

/// Leaves the ink of a photo: what is clearly darker than the paper around it, all in the one color that its darkest parts have. Light that
/// falls unevenly makes paper gray, so what counts as paper is looked for in every part of the picture.
fn take_ink(w: usize, h: usize, rgba: &mut [u8]) {
    let light: Vec<u8> = rgba.chunks_exact(4).map(|p| {
        let gray = (u32::from(p[0]) * 299 + u32::from(p[1]) * 587 + u32::from(p[2]) * 114) / 1000;
        // On white, if it lets anything through.
        (255 - (255 - gray) * u32::from(p[3]) / 255) as u8
    }).collect();
    // The lightness that four fifths of the pixels do not reach.
    let level = |x0: usize, y0: usize, x1: usize, y1: usize| {
        let mut counts = [0usize; 256];
        for y in y0..y1 { for &v in &light[y * w + x0..y * w + x1] { counts[v as usize] += 1; } }
        let mut left = (x1 - x0) * (y1 - y0) / 5;
        (0..256).rev().find(|&v| { let over = counts[v] > left; left = left.saturating_sub(counts[v]); over }).unwrap_or(0) as f32
    };
    let whole = level(0, 0, w, h);
    let cell = (w.max(h) / 12).max(8);
    let (cols, rows) = (w.div_ceil(cell), h.div_ceil(cell));
    // A part full of ink has no paper to go by.
    let paper: Vec<f32> = (0..rows * cols).map(|i| {
        let (x, y) = (i % cols * cell, i / cols * cell);
        level(x, y, (x + cell).min(w), (y + cell).min(h)).max(whole * 0.6)
    }).collect();
    let around = |x: usize, y: usize| {
        let place = |v: usize, n: usize| { let v = (v as f32 / cell as f32 - 0.5).clamp(0.0, (n - 1) as f32); (v as usize, (v as usize + 1).min(n - 1), v.fract()) };
        let ((x0, x1, fx), (y0, y1, fy)) = (place(x, cols), place(y, rows));
        let row = |y: usize| paper[y * cols + x0] * (1.0 - fx) + paper[y * cols + x1] * fx;
        row(y0) * (1.0 - fy) + row(y1) * fy
    };
    let cover: Vec<u8> = (0..w * h).map(|i| {
        let dark = 1.0 - f32::from(light[i]) / around(i % w, i / w).max(1.0);
        ((dark - 0.15) / 0.3 * 255.0).clamp(0.0, 255.0) as u8
    }).collect();
    let (mut sum, mut count) = ([0u64; 3], 0u64);
    for (p, _) in rgba.chunks_exact(4).zip(&cover).filter(|(_, &c)| c == 255) { for k in 0..3 { sum[k] += u64::from(p[k]); } count += 1; }
    let ink = sum.map(|s| (s / count.max(1)) as u8);
    for (p, c) in rgba.chunks_exact_mut(4).zip(cover) { p.copy_from_slice(&[ink[0], ink[1], ink[2], c]); }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank() -> Document { Document::open(one_page(200.0, 100.0, "", &[])).unwrap() }

    fn dark(b: &Bitmap, r: std::ops::Range<u32>, rows: std::ops::Range<u32>) -> usize {
        rows.flat_map(|y| r.clone().map(move |x| (y * b.width + x) as usize * 4)).filter(|&i| b.rgba[i] < 128).count()
    }

    #[test]
    fn strokes_keep_their_shape_in_the_middle_of_the_box() {
        let line = |a: (f32, f32), b: (f32, f32)| (0..=20).map(|i| (a.0 + (b.0 - a.0) * i as f32 / 20.0, a.1 + (b.1 - a.1) * i as f32 / 20.0)).collect::<Vec<_>>();
        let hand = Handwritten::drawn(&[line((100.0, 300.0), (300.0, 300.0)), line((100.0, 300.0), (100.0, 400.0)), vec![(300.0, 400.0)]], 160.0).unwrap();
        assert!((hand.aspect() - 204.0 / 104.0).abs() < 0.01);
        let doc = blank();
        let like = Annotation { author: "Ada".into(), color: Some(0x102030), ..Annotation::new(AnnotationKind::Stamp, Rect { x0: 10.0, y0: 10.0, x1: 190.0, y1: 60.0 }) };
        hand.add_to(&doc, 0, &like).unwrap();
        let a = &doc.annotations(0).unwrap()[0];
        assert_eq!((a.kind, a.points.len(), a.author.as_str(), a.subject.as_str(), a.color), (AnnotationKind::Ink, 3, "Ada", HANDWRITTEN, Some(0x102030)));
        let p = &a.points[0];
        assert!((p[0].0 + p[p.len() - 1].0 - 200.0).abs() < 0.1 && (p[0].1 - 10.96).abs() < 0.1, "{p:?}");
        assert_eq!(Handwritten::from_bytes(&hand.to_bytes()), Some(hand.clone()));
        let small = hand.preview(50, 0).unwrap();
        assert_eq!((small.width, small.height), (99, 50));
        assert!(dark(&small, 10..90, 0..2) > 60 && dark(&small, 10..90, 10..40) == 0);
        assert_eq!((Handwritten::drawn(&[], 100.0), Handwritten::drawn(&[vec![], vec![(5.0, 5.0)]], 100.0)), (None, None));
    }

    #[test]
    fn corners_become_bends_that_go_through_every_point() {
        let zigzag = [(0.0, 0.0), (10.0, 10.0), (20.0, 0.0), (20.1, 0.0), (30.0, 10.0)];
        let out = rounded(&zigzag, 1.0);
        assert!([0, 1, 2, 4].iter().all(|&i| out.iter().any(|p| (p.0 - zigzag[i].0).hypot(p.1 - zigzag[i].1) < 1e-3)) && out.len() > 20);
        assert_eq!(rounded(&[(1.0, 1.0), (1.1, 1.0)], 1.0), [(1.0, 1.0)]);
    }

    #[test]
    fn a_name_is_typed_in_a_font_that_has_its_letters() {
        // Systems without any of the fonts have no styles.
        let Some(style) = Handwritten::styles("Zoë Kim").first().copied() else { return };
        let hand = Handwritten::typed(" Zoë Kim ", style).unwrap();
        assert!(hand.aspect() > 1.5 && hand.aspect() < 8.0, "{}", hand.aspect());
        let wide = hand.preview(60, 0).unwrap();
        // Ink from the first column to the last.
        assert!(dark(&wide, 0..wide.width / 4, 0..60) > 20 && dark(&wide, wide.width * 3 / 4..wide.width, 0..60) > 20);
        let doc = blank();
        hand.add_to(&doc, 0, &Annotation { color: Some(0x2040c0), ..Annotation::new(AnnotationKind::Stamp, Rect { x0: 0.0, y0: 0.0, x1: 200.0, y1: 100.0 }) }).unwrap();
        assert_eq!(doc.annotations(0).unwrap()[0].kind, AnnotationKind::Stamp);
        assert!(doc.render(0, 1.0).unwrap().rgba.chunks_exact(4).any(|p| p[..3] == [0x20, 0x40, 0xc0]));
        #[cfg(not(feature = "shaping"))]
        assert!(Handwritten::styles("आर्य").is_empty());
        assert!(Handwritten::styles("  ").is_empty() && Handwritten::styles("a\u{f8ff}\u{e123}").is_empty());
        assert_eq!(Handwritten::from_bytes(&hand.to_bytes()), Some(hand));
    }

    #[cfg(feature = "shaping")]
    #[test]
    fn names_of_other_scripts_are_typed_too() {
        for name in ["आर्यकुमार झा", "محمد علي", "דוד לוי", "আর্য", "Arya आर्य"] {
            // Systems have fonts for some of them.
            for style in Handwritten::styles(name) {
                let hand = Handwritten::typed(name, style).unwrap();
                assert!(hand.aspect() > 0.8 && hand.aspect() < 9.0, "{name} in {style}: {}", hand.aspect());
            }
        }
    }

    #[test]
    fn a_photo_loses_its_paper_and_keeps_its_ink() {
        // Paper that gets darker to the right, with a blue bar.
        let (w, h) = (1600usize, 400usize);
        let photo: Vec<u8> = (0..w * h).flat_map(|i| {
            let (x, y) = (i % w, i / w);
            if (400..1200).contains(&x) && (180..220).contains(&y) { return [20, 30, 120, 255]; }
            let v = (240 - x * 90 / w) as u8;
            [v, v, v - 10, 255]
        }).collect();
        let ink = Handwritten::picture(w as u32, h as u32, &photo, true).unwrap();
        assert!((ink.aspect() - 20.0).abs() < 0.5 && !ink.takes_color(), "{}", ink.aspect());
        let look = ink.preview(20, 0).unwrap();
        let middle = &look.rgba[(10 * look.width as usize + 100) * 4..][..3];
        assert!(middle[2] > 90 && middle[0] < 40, "{middle:?}");
        let whole = Handwritten::picture(w as u32, h as u32, &photo, false).unwrap();
        assert_eq!(whole.aspect(), 4.0);
        assert_eq!(Handwritten::from_bytes(&whole.to_bytes()), Some(whole));
        assert_eq!(Handwritten::picture(2, 2, &[255; 16], true), None);
        assert_eq!(Handwritten::picture(2, 2, &[0; 16], false), None);
        for bytes in [&b""[..], b"BPH1", b"BPH1\x02\x01\0\0\0\x01\0\0\0\0", b"BPH1\0\0\0\x80\x3f\0\0\x80\x3f\0\0\x80\x3f\xff\xff\xff\xff"] { assert_eq!(Handwritten::from_bytes(bytes), None); }
    }
}
