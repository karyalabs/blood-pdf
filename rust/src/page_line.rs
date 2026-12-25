//! Lines of text that go on many pages of a new file: headers, footers, watermarks and page numbers.

use std::collections::HashMap;

use crate::{edit::Maker, fonts, handwritten, Document, Error, NewFile};

/// Where a [`PageLine`] goes on the page as shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LinePlace { TopLeft, Top, TopRight, #[default] Middle, BottomLeft, Bottom, BottomRight }

/// A header, a footer, a watermark or a page number, for [`NewFile::line`].
#[derive(Debug, Clone, PartialEq)]
pub struct PageLine {
    /// `{page}` stands for the number of the page and `{pages}` for how many there are; `{page:6}` has at least six digits, as numbers for files of a court do.
    pub text: String,
    pub place: LinePlace,
    /// In points. At 0 it is as large as fits well.
    pub size: f32,
    /// How far from the edges of the page, in points.
    pub margin: f32,
    /// 0xRRGGBB.
    pub color: u32,
    /// 0 to 1.
    pub opacity: f32,
    /// Degrees that it is turned against the clock. Only in the middle of a page.
    pub angle: f32,
    pub bold: bool,
    /// Under what the page shows, where a picture or a ground of the page's own hides it.
    pub under: bool,
    /// What the document's first page is called in `{page}`.
    pub first: i64,
}

impl Default for PageLine {
    /// Nothing yet, in the middle of the page.
    fn default() -> Self { Self { text: String::new(), place: LinePlace::Middle, size: 0.0, margin: 36.0, color: 0, opacity: 1.0, angle: 0.0, bold: false, under: false, first: 1 } }
}

impl PageLine {
    /// Large and pale gray letters across the page.
    pub fn watermark(text: &str) -> Self { Self { text: text.into(), opacity: 0.25, angle: 45.0, color: 0x808080, bold: true, ..Self::default() } }

    /// Small letters at an edge.
    pub fn at(place: LinePlace, text: &str) -> Self { Self { text: text.into(), place, size: 10.0, ..Self::default() } }

    /// What it says on page `page`, counted from 0, of `count`.
    pub fn on_page(&self, page: usize, count: usize) -> String {
        let (mut out, mut rest) = (String::new(), self.text.as_str());
        while let Some(at) = rest.find('{') {
            let (before, from) = rest.split_at(at);
            out += before;
            let name = from.find('}').map(|end| &from[1..end]);
            let digits = name.and_then(|n| n.strip_prefix("page:")).and_then(|n| n.parse::<usize>().ok()).filter(|n| *n <= 20);
            let number = page as i64 + self.first;
            match (name, digits) {
                (Some("page"), _) => out += &number.to_string(),
                (Some("pages"), _) => out += &count.to_string(),
                (_, Some(digits)) => out += &format!("{number:0digits$}"),
                _ => { out.push('{'); rest = &from[1..]; continue; }
            }
            rest = &from[name.map_or(1, |n| n.len() + 2)..];
        }
        (out + rest).trim().replace(char::is_control, " ")
    }
}

/// The byte for `c` in Windows' Latin letters, which every viewer has Helvetica for.
fn latin(c: char) -> Option<u8> {
    const MORE: &str = "\u{20ac}\u{81}\u{201a}\u{192}\u{201e}\u{2026}\u{2020}\u{2021}\u{2c6}\u{2030}\u{160}\u{2039}\u{152}\u{8d}\u{17d}\u{8f}\u{90}\u{2018}\u{2019}\u{201c}\u{201d}\u{2022}\u{2013}\u{2014}\u{2dc}\u{2122}\u{161}\u{203a}\u{153}\u{9d}\u{17e}\u{178}";
    match c as u32 {
        0x20..=0x7e | 0xa0..=0xff => Some(c as u32 as u8),
        v if v > 0x9f => MORE.chars().position(|m| m == c).map(|i| i as u8 + 0x80),
        _ => None,
    }
}

const HELVETICA: &str = "<</Type/Font/Subtype/Type1/Encoding/WinAnsiEncoding/BaseFont/Helvetica";

fn hex(text: &[u8]) -> String { text.iter().map(|b| format!("{b:02x}")).collect() }

/// How wide Helvetica sets `text`, for a size of 1.
fn latin_width(text: &[u8], bold: bool) -> Result<f32, Error> {
    let font = format!("{HELVETICA}{}>>", if bold { "-Bold" } else { "" });
    // The bar at the end is as wide as the one before.
    let page = handwritten::one_page(20_000.0, 200.0, &format!("BT /F 100 Tf 0 50 Td <{}7c> Tj ET", hex(text)), &[&[font.as_bytes()]]);
    let last = Document::open(page)?.text(0)?.chars.last().ok_or(Error::Internal)?.1;
    Ok(last.x0 / 100.0)
}

/// What shows a text: operators for a size of 1, and how wide it is.
struct Set { show: String, width: f32 }

/// A font to set the texts in, and what its object needs.
enum Face { Latin, System { file: crate::Source } }

struct Setter { face: Face, bold: bool, widths: HashMap<Vec<u8>, f32>, glyphs: Vec<u32> }

impl Setter {
    /// For all `texts`. Fails when no font here has all their letters.
    fn new(texts: &[(usize, String)], bold: bool) -> Result<Self, Error> {
        let face = if texts.iter().all(|t| t.1.chars().all(|c| latin(c).is_some())) { Face::Latin } else {
            let file = handwritten::upright(|file| texts.iter().all(|t| handwritten::placed(file, &t.1).is_some()));
            Face::System { file: file.map(fonts::first_of).ok_or(Error::Unsupported)? }
        };
        Ok(Self { face, bold, widths: HashMap::new(), glyphs: Vec::new() })
    }

    fn set(&mut self, text: &str) -> Result<Set, Error> {
        match &self.face {
            Face::Latin => {
                let bytes: Vec<u8> = text.chars().filter_map(latin).collect();
                // Its digits are all as wide.
                let alike: Vec<u8> = bytes.iter().map(|b| if b.is_ascii_digit() { b'0' } else { *b }).collect();
                let width = match self.widths.get(&alike) { Some(w) => *w, None => { let w = latin_width(&alike, self.bold)?; self.widths.insert(alike, w); w } };
                Ok(Set { show: format!("/F 1 Tf <{}> Tj\n", hex(&bytes)), width })
            }
            Face::System { file } => {
                let (placed, wide) = handwritten::placed(file, text).ok_or(Error::Unsupported)?;
                self.glyphs.extend(placed.iter().map(|g| g.glyph as u32));
                // Which letters the glyphs stand for, as they may have joined or changed places.
                let words: String = text.encode_utf16().map(|u| format!("{u:04x}")).collect();
                let (mut x, mut y) = (0.0, 0.0);
                let glyphs: String = placed.iter().map(|g| {
                    let step = (g.x / 1000.0 - x, g.y / 1000.0 - y);
                    (x, y) = (g.x / 1000.0, g.y / 1000.0);
                    format!("{:.4} {:.4} Td <{:04x}> Tj\n", step.0, step.1, g.glyph)
                }).collect();
                Ok(Set { show: format!("/Span<</ActualText<feff{words}>>>BDC /F 1 Tf {glyphs}EMC\n"), width: wide / 1000.0 })
            }
        }
    }

    /// Writes the font and answers its number.
    fn font(mut self, new: &Maker) -> Result<i64, Error> {
        let Face::System { file } = self.face else { return new.text(&format!("{HELVETICA}{}>>", if self.bold { "-Bold" } else { "" })) };
        self.glyphs.sort_unstable();
        self.glyphs.dedup();
        let (kind, entries, number) = if file.starts_with(b"OTTO") { ("FontFile3", "/Subtype/OpenType", 0) } else { ("FontFile2", "", 2) };
        let program = new.font(entries, &file, &self.glyphs)?;
        let about = new.object(&format!("<</Type/FontDescriptor/FontName/PageLine/Flags 4/FontBBox[-500 -500 1500 1200]/ItalicAngle 0/Ascent 900/Descent -300/CapHeight 700/StemV 80/{kind} "), program, ">>")?;
        // Each glyph is put where it goes, so what the font says of their widths does not matter.
        let letters = new.object(&format!("<</Type/Font/Subtype/CIDFontType{number}/BaseFont/PageLine/CIDSystemInfo<</Registry(Adobe)/Ordering(Identity)/Supplement 0>>{}/FontDescriptor ",
            if number == 2 { "/CIDToGIDMap/Identity" } else { "" }), about, ">>")?;
        new.object("<</Type/Font/Subtype/Type0/BaseFont/PageLine/Encoding/Identity-H/DescendantFonts[", letters, "]>>")
    }
}

/// How high the letters without tails are, for a size of 1.
const HEIGHT: f32 = 0.72;

/// The content that shows `set` on a page of `w` by `h` points.
fn content(line: &PageLine, set: &Set, (w, h): (f32, f32)) -> String {
    use LinePlace::*;
    let angle = if line.place == Middle { line.angle.to_radians() } else { 0.0 };
    let (sin, cos) = angle.sin_cos();
    let wide = set.width.max(0.01);
    let size = if line.size > 0.0 { line.size } else {
        let (across, up) = (wide * cos.abs() + sin.abs(), wide * sin.abs() + cos.abs());
        let most = if line.place == Middle { 0.8 } else { 1.0 };
        ((w - if most < 1.0 { 0.0 } else { line.margin * 2.0 }) * most / across).min(h * 0.8 / up).clamp(1.0, if most < 1.0 { 200.0 } else { 24.0 })
    };
    let long = wide * size;
    let (x, y) = match line.place {
        Middle => (w / 2.0 - long / 2.0 * cos - HEIGHT / 2.0 * size * -sin, h / 2.0 + long / 2.0 * sin + HEIGHT / 2.0 * size * cos),
        _ => (
            match line.place { TopLeft | BottomLeft => line.margin, Top | Bottom => (w - long) / 2.0, _ => w - line.margin - long },
            if matches!(line.place, TopLeft | Top | TopRight) { line.margin + HEIGHT * size } else { h - line.margin },
        ),
    };
    let [_, r, g, b] = line.color.to_be_bytes().map(|c| f32::from(c) / 255.0);
    // Letters stand up while y goes down.
    format!("{r:.3} {g:.3} {b:.3} rg BT {:.4} {:.4} {:.4} {:.4} {x:.2} {y:.2} Tm\n{}ET", size * cos, -size * sin, -size * sin, -size * cos, set.show)
}

/// Puts `line` on `pages` of `doc`, which is taken next.
fn put(new: &Maker, doc: &Document, pages: &[usize], line: &PageLine) -> Result<(), Error> {
    let numbers = [line.size, line.margin, line.opacity, line.angle];
    if numbers.iter().any(|v| !v.is_finite()) || line.size < 0.0 { return Err(Error::Unsupported); }
    let count = doc.page_count();
    if pages.iter().any(|p| *p >= count) { return Err(Error::NoSuchPage); }
    let texts: Vec<(usize, String)> = pages.iter().map(|&p| (p, line.on_page(p, count))).filter(|t| !t.1.is_empty()).collect();
    if texts.is_empty() { return Ok(()); }
    let mut setter = Setter::new(&texts, line.bold)?;
    let turned = doc.view_turns() % 2 == 1;
    let mut bodies = Vec::new();
    for (page, text) in &texts {
        let (w, h) = doc.page_size(*page)?;
        bodies.push((*page, content(line, &setter.set(text)?, if turned { (h as f32, w as f32) } else { (w as f32, h as f32) })));
    }
    let font = setter.font(new)?;
    let fonts = format!("/Font<</F {font} 0 R>>");
    let flags = if line.under { 3 } else { 2 };
    if line.opacity >= 1.0 {
        for (page, body) in bodies { new.put_on(page, flags, body.as_bytes(), &fonts)?; }
        return Ok(());
    }
    // Letters that touch show as one, so all are put together before they let anything through.
    let state = new.text(&format!("<</ca {0:.3}/CA {0:.3}>>", line.opacity.max(0.0)))?;
    let mut made: HashMap<String, i64> = HashMap::new();
    for (page, body) in bodies {
        let group = match made.get(&body) { Some(g) => *g, None => new.stream(&format!("/Type/XObject/Subtype/Form/BBox[0 0 20000 20000]/Group<</S/Transparency>>/Resources<<{fonts}>>"), body.as_bytes())? };
        made.insert(body, group);
        new.put_on(page, flags, b"/S gs /G Do", &format!("/ExtGState<</S {state} 0 R>>/XObject<</G {group} 0 R>>"))?;
    }
    Ok(())
}

impl NewFile {
    /// Puts a header, footer, watermark or page number on `pages` of `doc`, counted from 0, wherever those go in the new file. Text that can be written in
    /// Latin letters shows in Helvetica; any other in a font of this system, of which the file gets the letters that it needs. [`NewFile::save`] fails with
    /// [`Error::Unsupported`] when no font has them all; Hindi, Arabic and the like need the feature `shaping`. Cannot go together with [`NewFile::redact`].
    pub fn line(mut self, doc: &Document, pages: impl IntoIterator<Item = usize>, line: PageLine) -> Self {
        let (from, pages) = (doc.clone(), pages.into_iter().collect::<Vec<_>>());
        self.add(doc, move |new| put(new, &from, &pages, &line));
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rect;

    fn doc() -> Document { Document::open(crate::tests::one_page("BT /F 10 Tf 5 50 Td (own) Tj ET")).unwrap() }

    fn with(line: PageLine) -> Document { let d = doc(); Document::open(NewFile::new().all(&d).page(&d, 0).line(&d, [0], line).save().unwrap()).unwrap() }

    fn place(doc: &Document, page: usize, word: &str) -> Rect {
        let text = doc.text(page).unwrap();
        let rects = text.rects(text.find(word).first().unwrap_or_else(|| panic!("{:?}", text.text)).clone());
        rects[0]
    }

    #[test]
    fn numbers_take_their_places() {
        let line = PageLine { text: "{page:4} of {pages} {x} {page} {".into(), first: 11, ..PageLine::default() };
        assert_eq!(line.on_page(1, 30), "0012 of 30 {x} 12 {");
    }

    #[test]
    fn a_line_goes_where_it_should_on_every_copy_of_a_page() {
        let out = with(PageLine { margin: 10.0, ..PageLine::at(LinePlace::BottomRight, "A\u{2013}{page}/{pages}") });
        for page in 0..2 {
            let r = place(&out, page, "A\u{2013}1/1");
            assert!((r.x1 - 90.0).abs() < 0.5 && r.y0 < 84.0 && r.y1 > 89.0 && r.x0 > 60.0, "{r:?}");
            assert!(out.text(page).unwrap().text.contains("own"));
        }
        let r = place(&with(PageLine { margin: 10.0, ..PageLine::at(LinePlace::Top, "mid") }), 0, "mid");
        assert!(((r.x0 + r.x1) / 2.0 - 50.0).abs() < 0.5 && r.y0 < 13.0 && r.y0 > 5.0, "{r:?}");
    }

    #[test]
    fn a_watermark_runs_up_across_the_middle_and_lets_the_page_through() {
        let out = with(PageLine { color: 0xff0000, ..PageLine::watermark("DRAFT") });
        let page = out.render(0, 1.0).unwrap();
        let red: Vec<(usize, usize)> = (0..page.rgba.len() / 4).filter(|i| page.rgba[i * 4] > page.rgba[i * 4 + 1].saturating_add(20)).map(|i| (i % page.width as usize, i / page.width as usize)).collect();
        let mean = |f: fn(&(usize, usize)) -> usize| red.iter().map(f).sum::<usize>() as f32 / red.len() as f32;
        assert!(red.len() > 200 && (mean(|p| p.0) - 50.0).abs() < 5.0 && (mean(|p| p.1) - 50.0).abs() < 5.0);
        // From the lower left to the upper right.
        assert!(red.iter().filter(|p| (p.0 < 40 && p.1 < 40) || (p.0 > 60 && p.1 > 60)).count() < red.len() / 20);
        assert!(page.rgba.chunks(4).all(|p| p[1] > 150 || p[0] == p[1]), "opaque");
    }

    #[test]
    fn other_scripts_bring_their_letters() {
        for text in ["\u{416}\u{443}\u{43a} 1", "\u{939}\u{93f}\u{928}\u{94d}\u{926}\u{940}"] {
            let d = doc();
            let made = NewFile::new().all(&d).line(&d, [0], PageLine::at(LinePlace::Middle, text)).save();
            // Not every system has such fonts, and joined letters need the feature.
            let bytes = match made { Ok(bytes) => bytes, Err(e) => { assert_eq!(e, Error::Unsupported); continue; } };
            assert!(bytes.len() < 60_000, "{}", bytes.len());
            let out = Document::open(bytes).unwrap();
            assert!(out.text(0).unwrap().text.contains(text), "{:?}", out.text(0).unwrap().text);
        }
        let d = doc();
        assert_eq!(NewFile::new().all(&d).line(&d, [1], PageLine::default()).save(), Err(Error::NoSuchPage));
    }
}
