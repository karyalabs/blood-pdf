//! What a page says: every letter with its box and look, in the order the page draws them, with spaces and line ends where it only leaves
//! room, and the marks around them. This is `render/textlayer.blood` and `render/marked.blood` in Rust. Text that runs from right to left
//! is put in the order it is read in at the end. `reading` puts the whole page in reading order.
use crate::bidi::{Drawn, is_rtl, reading_order};
use crate::file::{name, number, plain as plain_name, words};
use crate::shapes;
use crate::text::Rect;
use hayro_interpret::font::GlyphRun;
use hayro_interpret::hayro_cmap::{BfString, WritingMode};
use hayro_interpret::hayro_syntax::object::{Array, Dict, ObjectIdentifier, String as PdfString};
use hayro_interpret::kurbo::{self, Affine, BezPath, Point};
use hayro_interpret::{BlendMode, ClipPath, Device, DrawMode, DrawProps, Image, ImageDrawProps, SoftMask};
use std::borrow::Cow;
use std::collections::HashMap;

/// A gap this wide, in ems, separates words.
pub const WORD_GAP: f64 = 0.15;
/// A step this far off the baseline, in ems, starts a line.
pub const LINE_STEP: f64 = 0.6;
/// So does one this far back along it.
const BACK_STEP: f64 = 1.0;
/// Text drawn twice for weight or a shadow is found by looking back this many letters.
const LOOK_BACK: usize = 200;
/// How far letters reach above and below their line, in ems. Fonts say so too, but hayro does not pass that on.
const REACH: (f64, f64) = (-0.22, 0.9);

pub const BOLD: u8 = 1;
pub const ITALIC: u8 = 2;
pub const MONO: u8 = 4;

/// How a letter looks, for telling headings, code and lines apart.
#[derive(Clone, Copy, Debug, Default)]
pub struct Look {
    /// The size of its font in points.
    pub em: f32,
    /// How far down the page its baseline is.
    pub base: f32,
    /// `BOLD`, `ITALIC` and `MONO`.
    pub style: u8,
    /// The text runs from left to right, or back, along the page's width.
    pub flat: bool,
    /// The number of its mark in [`Said::marks`].
    pub mark: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Letter {
    pub c: char,
    /// Empty for spaces and line ends that the page does not draw.
    pub at: Rect,
    pub look: Look,
}

/// One stretch of marked content, with what it takes over from those around it.
#[derive(Clone, Default)]
pub struct Mark {
    /// Its number in the document's structure, and the form it is in; `None` for the page itself.
    pub id: Option<(Option<ObjectIdentifier>, u32)>,
    /// A running header, a page number or the like, which is not part of the text proper.
    pub artifact: bool,
    /// What the page says it says.
    actual: Option<String>,
    /// The first letter inside.
    from: usize,
}

pub struct Said {
    pub letters: Vec<Letter>,
    /// Which glyph each came from; a ligature's share theirs.
    glyphs: Vec<u32>,
    glyph: u32,
    /// Number 0 stands for none.
    pub marks: Vec<Mark>,
    /// Where images are, with their marks.
    pub images: Vec<(kurbo::Rect, u32)>,
    pub page: kurbo::Rect,
    /// The marks open now, and the forms.
    open: Vec<u32>,
    forms: Vec<Option<ObjectIdentifier>>,
    now: u32,
    styles: HashMap<ObjectIdentifier, u8>,
    /// Where the last glyph began and ended.
    begin: Point,
    end: Point,
    dir: kurbo::Vec2,
    em: f64,
    /// Whether the last letter was a space, or nothing came yet.
    blank: bool,
}

/// Bold, italic and fixed-width, as far as a font's name tells.
fn name_style(font: &Dict<'_>) -> u8 {
    let low = font.get::<Array<'_>>("DescendantFonts").and_then(|l| l.iter::<Dict<'_>>().next());
    let called = plain_name(name(low.as_ref().unwrap_or(font), "BaseFont")).to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| called.contains(w));
    let bold = has(&["bold", "black", "heavy", "semibold", "demi", "cmbx", "cmssbx", "sfbx"]);
    let italic = has(&["italic", "oblique", "cmti", "cmsl", "cmbxti", "sfti"]);
    let mono = has(&["mono", "courier", "consol", "menlo", "cmtt", "sftt", "typewriter", "monaco", "fixed"]);
    u8::from(bold) * BOLD | u8::from(italic) * ITALIC | u8::from(mono) * MONO
}

impl Said {
    pub fn new(page: kurbo::Rect) -> Said {
        Said {
            letters: vec![], glyphs: vec![], glyph: 0, marks: vec![Mark::default()], images: vec![], page, open: vec![], forms: vec![], now: 0,
            styles: HashMap::new(), begin: Point::ZERO, end: Point::ZERO, dir: kurbo::Vec2::new(1.0, 0.0), em: 0.0, blank: true,
        }
    }

    /// Puts text that runs from right to left in the order it is read.
    pub fn finish(&mut self) {
        let drawn: Vec<_> = self.letters.iter().zip(&self.glyphs).map(|(l, &glyph)| Drawn { c: l.c, glyph, x0: l.at.x0, x1: l.at.x1 }).collect();
        if let Some(order) = reading_order(&drawn) {
            self.letters = order.into_iter().map(|(i, c)| Letter { c, ..self.letters[i] }).collect();
        }
    }

    fn push(&mut self, c: char, at: kurbo::Rect, look: Look) {
        self.glyphs.push(self.glyph);
        self.letters.push(Letter { c, at: Rect { x0: at.x0 as f32, y0: at.y0 as f32, x1: at.x1 as f32, y1: at.y1 as f32 }, look });
    }

    /// Whether the same letter was just drawn in the same place.
    fn drawn_before(&self, c: char, at: kurbo::Rect, near: f64) -> bool {
        self.letters.iter().rev().take(LOOK_BACK).any(|l| {
            l.c == c && l.at.x1 > l.at.x0 && (f64::from(l.at.x0) - at.x0).abs() < near && (f64::from(l.at.y0) - at.y0).abs() < near
        })
    }

    /// Joins glyph `c`, in the box `at`, with the last letter when one is an accent over or under the other. That letter then stands for
    /// both, in the letter's box.
    fn join_accent(&mut self, c: char, at: kurbo::Rect, look: Look) -> bool {
        let Some(&Letter { c: last, at: r, look: before }) = self.letters.last() else { return false };
        let was = kurbo::Rect::new(r.x0.into(), r.y0.into(), r.x1.into(), r.y1.into());
        let (whole, mark, letter, look) = match (shapes::accented(last, c), shapes::accented(c, last)) {
            (Some(whole), _) => (whole, was, at, look),
            (_, Some(whole)) => (whole, at, was, before),
            _ => return false,
        };
        // The middle of the accent lies within the letter, and the two are about as high.
        let mid = mark.center();
        if mid.x <= letter.x0 || mid.x >= letter.x1 || mid.y <= letter.y0 || mid.y >= letter.y1 {
            return false;
        }
        self.letters.pop();
        self.glyphs.pop();
        self.push(whole, letter, look);
        true
    }

    fn style(&mut self, font: Option<&Dict<'_>>) -> u8 {
        let Some(font) = font else { return 0 };
        match font.obj_id() {
            Some(id) => *self.styles.entry(id).or_insert_with(|| name_style(font)),
            None => name_style(font),
        }
    }

    /// Puts `said` in place of the letters from number `from` on, spread over the room they took.
    fn say_instead(&mut self, mut from: usize, mark: u32, said: &str) {
        // The space or line end in front of the first glyph stays.
        while self.letters.get(from).is_some_and(|l| l.at.x1 <= l.at.x0 && l.at.y1 <= l.at.y0) {
            from += 1;
        }
        let Some(first) = self.letters.get(from).copied() else { return };
        let mut whole = first.at;
        for l in &self.letters[from..] {
            // Text over several lines keeps to the first.
            if l.at.y0 > whole.y1 {
                break;
            }
            whole = Rect { x0: whole.x0.min(l.at.x0), y0: whole.y0.min(l.at.y0), x1: whole.x1.max(l.at.x1), y1: whole.y1.max(l.at.y1) };
        }
        self.letters.truncate(from);
        self.glyphs.truncate(from);
        self.glyph += 1;
        let look = Look { mark, ..first.look };
        spread(said, whole, |c, at| {
            self.letters.push(Letter { c, at, look });
            self.glyphs.push(self.glyph);
        });
    }

    /// Adds a glyph that stands for `said`. `tf` takes ems from where the pen is to the page, and `advance` is how far the pen goes.
    fn add(&mut self, said: &str, tf: Affine, advance: kurbo::Vec2, vertical: bool, style: u8) {
        let Some(first) = said.chars().next() else { return };
        let area = if vertical { kurbo::Rect::new(-0.5, advance.y, 0.5, 0.0) } else { kurbo::Rect::new(0.0, REACH.0, advance.x, REACH.1) };
        let whole = tf.transform_rect_bbox(area);
        let [a, b, c, d, ..] = tf.as_coeffs();
        let (em, along) = if vertical { (a.hypot(b), kurbo::Vec2::new(-c, -d)) } else { (c.hypot(d), kurbo::Vec2::new(a, b)) };
        let reach = along.hypot();
        let seen = whole.x1 >= self.page.x0 && whole.y1 >= self.page.y0 && whole.x0 <= self.page.x1 && whole.y0 <= self.page.y1;
        if !(whole.is_finite() && seen && em > 0.0 && reach > 0.0) {
            return;
        }
        let dir = along / reach;
        let start = tf * Point::ZERO;
        let end = tf * advance.to_point();
        let blank = said.chars().all(char::is_whitespace);
        let rtl = is_rtl(first);
        let look = Look { em: em as f32, base: start.y as f32, style, flat: !vertical && dir.y.abs() < 0.02, mark: self.now };
        if !self.letters.is_empty() {
            let size = em.max(self.em);
            let step = (start - self.end) / size;
            let (ahead, aside) = (step.dot(dir), step.cross(dir).abs());
            if (ahead < -0.02 || aside > 0.02) && self.drawn_before(first, whole, em * 0.1) {
                return;
            }
            // An accent and its letter are drawn over each other.
            if ahead < -0.1 && !vertical && said.len() == first.len_utf8() && self.join_accent(first, whole, look) {
                if (end - self.end).dot(dir) > 0.0 {
                    self.end = end;
                }
                return;
            }
            let gap = kurbo::Rect::from_points(self.end, self.end);
            // Arabic and Hebrew drawn in reading order go back by the width of each glyph.
            let before = (self.begin - end).dot(dir) / size;
            let after_rtl = self.blank || self.letters.last().is_some_and(|l| is_rtl(l.c));
            let onward = (rtl || blank) && ahead < 0.0 && before > -0.3 && before < 2.0 && after_rtl;
            self.glyph += 1;
            if dir.dot(self.dir) < 0.9 || aside > LINE_STEP || (ahead < -BACK_STEP && !onward) {
                self.push('\n', gap, look);
                self.blank = true;
            } else if (if onward { before } else { ahead }) > WORD_GAP && !self.blank && !blank {
                self.push(' ', gap, look);
            }
        }
        // The letters of a ligature share its box.
        self.glyph += 1;
        let n = said.chars().count();
        for (i, c) in said.chars().enumerate() {
            let (k, n) = (if rtl { n - 1 - i } else { i }, n as f64);
            let (from, to) = (k as f64 / n, (k as f64 + 1.0) / n);
            let mut part = area;
            if vertical {
                (part.y0, part.y1) = (advance.y * to, advance.y * from);
            } else {
                (part.x0, part.x1) = (advance.x * from, advance.x * to);
            }
            self.push(if c < ' ' { ' ' } else { c }, tf.transform_rect_bbox(part), look);
        }
        (self.blank, self.begin, self.end, self.dir, self.em) = (blank, start, end, dir, em);
    }
}

/// Gives each letter of `said` its share of `whole`.
pub fn spread(said: &str, whole: Rect, mut put: impl FnMut(char, Rect)) {
    let step = (whole.x1 - whole.x0) / said.chars().count().max(1) as f32;
    for (i, c) in said.chars().enumerate().filter(|(_, c)| *c >= ' ') {
        put(c, Rect { x0: whole.x0 + step * i as f32, x1: whole.x0 + step * (i + 1) as f32, ..whole });
    }
}

/// `said` with ligatures and ready-made shapes as their letters.
pub fn plain(said: &str) -> Cow<'_, str> {
    if said.chars().all(|c| shapes::plain(c).is_none()) {
        return Cow::Borrowed(said);
    }
    let mut out = String::new();
    for c in said.chars() {
        match shapes::plain(c) {
            Some(letters) => out.extend(letters),
            None => out.push(c),
        }
    }
    Cow::Owned(out)
}

impl<'a> Device<'a> for Said {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        let vertical = run.writing_mode() == WritingMode::Vertical;
        let style = self.style(run.font_dict());
        for g in run.glyphs() {
            let mut one = [0; 4];
            let said = g.as_unicode();
            let said = match &said {
                Some(BfString::Char(c)) => c.encode_utf8(&mut one),
                Some(BfString::String(s)) => s.as_str(),
                // What the file does not tell still takes its place.
                None => "\u{fffd}",
            };
            self.add(&plain(said), props.transform * g.pen(), g.advance(), vertical, style);
        }
    }

    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn draw_rect(&mut self, _: &kurbo::Rect, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_clip_rect(&mut self, _: &kurbo::Rect) {}
    fn pop_clip(&mut self) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) {}
    fn pop_transparency_group(&mut self) {}

    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        let size = kurbo::Rect::new(0.0, 0.0, image.width().into(), image.height().into());
        let at = props.transform.transform_rect_bbox(size);
        if at.is_finite() {
            self.images.push((at, self.now));
        }
    }

    fn begin_marked_content(&mut self, tag: &[u8], entries: Option<&Dict<'_>>) {
        let mut m = Mark { from: self.letters.len(), actual: None, ..self.marks[self.now as usize].clone() };
        if tag == b"Artifact" {
            (m.artifact, m.id) = (true, None);
        }
        if let Some(d) = entries {
            if let Some(n) = number(d, "MCID").filter(|n| *n >= 0.0) {
                (m.artifact, m.id) = (false, Some((self.forms.last().copied().flatten(), n as u32)));
            }
            m.actual = d.get::<PdfString<'_>>("ActualText").map(|t| words(t.as_bytes()));
        }
        self.open.push(self.now);
        self.now = self.marks.len() as u32;
        self.marks.push(m);
    }

    fn end_marked_content(&mut self) {
        let Some(outer) = self.open.pop() else { return };
        let mark = std::mem::replace(&mut self.now, outer);
        let m = &mut self.marks[mark as usize];
        if let Some(said) = m.actual.take() {
            let from = m.from;
            self.say_instead(from, mark, &said);
        }
    }

    fn begin_form(&mut self, id: Option<ObjectIdentifier>) { self.forms.push(id); }

    fn end_form(&mut self) { self.forms.pop(); }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The letters as one text.
    fn text(s: &Said) -> String { s.letters.iter().map(|l| l.c).collect() }

    /// Says `words` in 10 point letters half an em wide, each word from its place on.
    fn say(words: &[(&str, f64, f64)]) -> Said {
        let mut s = Said::new(kurbo::Rect::new(0.0, 0.0, 200.0, 100.0));
        for (word, x, y) in words {
            for (i, c) in word.chars().enumerate() {
                let tf = Affine::new([10.0, 0.0, 0.0, -10.0, x + 5.0 * i as f64, *y]);
                s.add(&plain(&c.to_string()), tf, kurbo::Vec2::new(0.5, 0.0), false, 0);
            }
        }
        s.finish();
        s
    }

    #[test]
    fn gaps_become_spaces_and_line_ends() {
        let t = say(&[("one", 10.0, 20.0), ("two", 28.0, 20.0), ("th", 10.0, 32.0), ("ree", 20.5, 32.0)]);
        assert_eq!(text(&t), "one two\nthree");
        let (one, e) = (t.letters[0].at, t.letters[2].at);
        assert_eq!((one.x0, e.x1), (10.0, 25.0));
        assert!((one.y0 - 11.0).abs() < 1e-3 && (one.y1 - 22.2).abs() < 1e-3);
    }

    #[test]
    fn a_shadow_is_not_said_twice() {
        assert_eq!(text(&say(&[("bold", 10.0, 20.0), ("bold", 10.3, 20.0), ("er", 30.3, 20.0)])), "bolder");
        assert_eq!(text(&say(&[("aa", 10.0, 20.0)])), "aa");
    }

    #[test]
    fn right_to_left_text_is_read_the_same_however_it_is_drawn() {
        let (across, back) = (say(&[("גבא", 10.0, 20.0)]), say(&[("א", 20.0, 20.0), ("ב", 15.0, 20.0), ("ג", 10.0, 20.0)]));
        assert_eq!([text(&across), text(&back)], ["אבג"; 2]);
        // The boxes go with their letters.
        assert_eq!((across.letters[0].at.x0, across.letters[2].at.x0), (20.0, 10.0));
        // Room between two letters is a space, drawn either way.
        assert_eq!(text(&say(&[("ב", 10.0, 20.0), ("א", 20.0, 20.0)])), "א ב");
        assert_eq!(text(&say(&[("א", 20.0, 20.0), ("ב", 10.0, 20.0)])), "א ב");
        // Lam with alef in one glyph, then the final shape of meem.
        assert_eq!(text(&say(&[("\u{fee2}\u{fefb}", 10.0, 20.0)])), "لام");
    }

    #[test]
    fn accents_join_their_letters() {
        for (first, then) in [("´", "e"), ("e", "´")] {
            let t = say(&[(first, 10.0, 20.0), (then, 10.0, 20.0), ("t", 15.0, 20.0)]);
            assert_eq!((text(&t).as_str(), t.letters[0].at.x1), ("ét", 15.0));
        }
        assert_eq!(text(&say(&[("¨", 10.0, 20.0), ("ı", 10.0, 20.0)])), "ï");
        assert_eq!(text(&say(&[("´", 10.0, 20.0), ("x", 10.0, 20.0)])), "´x");
    }

    #[test]
    fn ligatures_are_letters_and_what_is_off_the_page_is_left_out() {
        let t = say(&[("\u{fb01}n", 10.0, 20.0), ("gone", 500.0, 20.0)]);
        assert_eq!(text(&t), "fin");
        assert_eq!(t.letters[0].at.x1, 12.5);
    }
}
