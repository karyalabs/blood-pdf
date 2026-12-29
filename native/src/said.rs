//! What a page says: every letter with its box, in the order the page draws them, with spaces and line ends where it only leaves room.
//! Text that runs from right to left is put in reading order at the end. This is `render/textlayer.blood` in Rust.
use crate::bidi::{Drawn, is_rtl, reading_order};
use crate::shapes;
use crate::text::{PageText, Rect};
use hayro_interpret::font::GlyphRun;
use hayro_interpret::hayro_cmap::{BfString, WritingMode};
use hayro_interpret::kurbo::{self, Affine, BezPath, Point};
use hayro_interpret::{BlendMode, ClipPath, Device, DrawMode, DrawProps, Image, ImageDrawProps, SoftMask};
use std::borrow::Cow;

/// A gap this wide, in ems, separates words.
const WORD_GAP: f64 = 0.15;
/// A step this far off the baseline, in ems, starts a line.
const LINE_STEP: f64 = 0.6;
/// So does one this far back along it.
const BACK_STEP: f64 = 1.0;
/// Text drawn twice for weight or a shadow is found by looking back this many letters.
const LOOK_BACK: usize = 200;
/// How far letters reach above and below their line, in ems. Fonts say so too, but hayro does not pass that on.
const REACH: (f64, f64) = (-0.22, 0.9);

pub struct Said {
    text: PageText,
    letters: Vec<char>,
    /// Which glyph each came from; a ligature's share theirs.
    glyphs: Vec<u32>,
    glyph: u32,
    page: kurbo::Rect,
    /// Where the last glyph began and ended.
    begin: Point,
    end: Point,
    dir: kurbo::Vec2,
    em: f64,
    /// Whether the last letter was a space, or nothing came yet.
    blank: bool,
}

impl Said {
    pub fn new(page: kurbo::Rect) -> Said {
        let (text, dir) = (PageText::default(), kurbo::Vec2::new(1.0, 0.0));
        Said { text, letters: vec![], glyphs: vec![], glyph: 0, page, begin: Point::ZERO, end: Point::ZERO, dir, em: 0.0, blank: true }
    }

    pub fn finish(self) -> PageText {
        let each = self.letters.iter().zip(&self.glyphs).zip(&self.text.chars);
        let drawn: Vec<_> = each.map(|((&c, &glyph), (_, r))| Drawn { c, glyph, x0: r.x0, x1: r.x1 }).collect();
        let Some(order) = reading_order(&drawn) else { return self.text };
        let mut out = PageText::default();
        for (i, c) in order {
            out.chars.push((out.text.len() as u32, self.text.chars[i].1));
            out.text.push(c);
        }
        out
    }

    fn push(&mut self, c: char, at: kurbo::Rect) {
        let start = self.text.text.len() as u32;
        self.text.text.push(c);
        self.letters.push(c);
        self.glyphs.push(self.glyph);
        self.text.chars.push((start, Rect { x0: at.x0 as f32, y0: at.y0 as f32, x1: at.x1 as f32, y1: at.y1 as f32 }));
    }

    /// Whether the same letter was just drawn in the same place.
    fn drawn_before(&self, c: char, at: kurbo::Rect, near: f64) -> bool {
        let last = self.letters.iter().zip(&self.text.chars).rev().take(LOOK_BACK);
        last.into_iter().any(|(l, (_, r))| {
            *l == c && r.x1 > r.x0 && (f64::from(r.x0) - at.x0).abs() < near && (f64::from(r.y0) - at.y0).abs() < near
        })
    }

    /// Joins glyph `c`, in the box `at`, with the last letter when one is an accent over or under the other. That letter then stands for
    /// both, in the letter's box.
    fn join_accent(&mut self, c: char, at: kurbo::Rect) -> bool {
        let (Some(&last), Some(&(start, r))) = (self.letters.last(), self.text.chars.last()) else { return false };
        let was = kurbo::Rect::new(r.x0.into(), r.y0.into(), r.x1.into(), r.y1.into());
        let (whole, mark, letter) = match (shapes::accented(last, c), shapes::accented(c, last)) {
            (Some(whole), _) => (whole, was, at),
            (_, Some(whole)) => (whole, at, was),
            _ => return false,
        };
        // The middle of the accent lies within the letter, and the two are about as high.
        let mid = mark.center();
        if mid.x <= letter.x0 || mid.x >= letter.x1 || mid.y <= letter.y0 || mid.y >= letter.y1 {
            return false;
        }
        self.text.text.truncate(start as usize);
        self.text.chars.pop();
        self.letters.pop();
        self.glyphs.pop();
        self.push(whole, letter);
        true
    }

    /// Adds a glyph that stands for `said`. `tf` takes ems from where the pen is to the page, and `advance` is how far the pen goes.
    fn add(&mut self, said: &str, tf: Affine, advance: kurbo::Vec2, vertical: bool) {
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
        if !self.letters.is_empty() {
            let size = em.max(self.em);
            let step = (start - self.end) / size;
            let (ahead, aside) = (step.dot(dir), step.cross(dir).abs());
            if (ahead < -0.02 || aside > 0.02) && self.drawn_before(first, whole, em * 0.1) {
                return;
            }
            // An accent and its letter are drawn over each other.
            if ahead < -0.1 && !vertical && said.len() == first.len_utf8() && self.join_accent(first, whole) {
                if (end - self.end).dot(dir) > 0.0 {
                    self.end = end;
                }
                return;
            }
            let gap = kurbo::Rect::from_points(self.end, self.end);
            // Arabic and Hebrew drawn in reading order go back by the width of each glyph.
            let before = (self.begin - end).dot(dir) / size;
            let after_rtl = self.blank || self.letters.last().is_some_and(|&c| is_rtl(c));
            let onward = (rtl || blank) && ahead < 0.0 && before > -0.3 && before < 2.0 && after_rtl;
            self.glyph += 1;
            if dir.dot(self.dir) < 0.9 || aside > LINE_STEP || (ahead < -BACK_STEP && !onward) {
                self.push('\n', gap);
                self.blank = true;
            } else if (if onward { before } else { ahead }) > WORD_GAP && !self.blank && !blank {
                self.push(' ', gap);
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
            self.push(if c < ' ' { ' ' } else { c }, tf.transform_rect_bbox(part));
        }
        (self.blank, self.begin, self.end, self.dir, self.em) = (blank, start, end, dir, em);
    }
}

/// `said` with ligatures and ready-made shapes as their letters.
fn plain(said: &str) -> Cow<'_, str> {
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
        for g in run.glyphs() {
            let mut one = [0; 4];
            let said = g.as_unicode();
            let said = match &said {
                Some(BfString::Char(c)) => c.encode_utf8(&mut one),
                Some(BfString::String(s)) => s.as_str(),
                None => "\u{fffd}",
            };
            self.add(&plain(said), props.transform * g.pen(), g.advance(), vertical);
        }
    }

    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn draw_rect(&mut self, _: &kurbo::Rect, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_clip_rect(&mut self, _: &kurbo::Rect) {}
    fn pop_clip(&mut self) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) {}
    fn pop_transparency_group(&mut self) {}
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Says `words` in 10 point letters half an em wide, each word from its place on.
    fn say(words: &[(&str, f64, f64)]) -> PageText {
        let mut s = Said::new(kurbo::Rect::new(0.0, 0.0, 200.0, 100.0));
        for (word, x, y) in words {
            for (i, c) in word.chars().enumerate() {
                let tf = Affine::new([10.0, 0.0, 0.0, -10.0, x + 5.0 * i as f64, *y]);
                s.add(&plain(&c.to_string()), tf, kurbo::Vec2::new(0.5, 0.0), false);
            }
        }
        s.finish()
    }

    #[test]
    fn gaps_become_spaces_and_line_ends() {
        let t = say(&[("one", 10.0, 20.0), ("two", 28.0, 20.0), ("th", 10.0, 32.0), ("ree", 20.5, 32.0)]);
        assert_eq!(t.text, "one two\nthree");
        assert_eq!(t.find("TWO three").len(), 1);
        let one = t.rects(0..3)[0];
        assert_eq!((one.x0, one.x1), (10.0, 25.0));
        assert!((one.y0 - 11.0).abs() < 1e-3 && (one.y1 - 22.2).abs() < 1e-3);
    }

    #[test]
    fn a_shadow_is_not_said_twice() {
        assert_eq!(say(&[("bold", 10.0, 20.0), ("bold", 10.3, 20.0), ("er", 30.3, 20.0)]).text, "bolder");
        assert_eq!(say(&[("aa", 10.0, 20.0)]).text, "aa");
    }

    #[test]
    fn right_to_left_text_is_read_the_same_however_it_is_drawn() {
        let (across, back) = (say(&[("גבא", 10.0, 20.0)]), say(&[("א", 20.0, 20.0), ("ב", 15.0, 20.0), ("ג", 10.0, 20.0)]));
        assert_eq!([across.text.as_str(), back.text.as_str()], ["אבג"; 2]);
        // The boxes go with their letters.
        assert_eq!((across.chars[0].1.x0, across.chars[2].1.x0), (20.0, 10.0));
        // Room between two letters is a space, drawn either way.
        assert_eq!(say(&[("ב", 10.0, 20.0), ("א", 20.0, 20.0)]).text, "א ב");
        assert_eq!(say(&[("א", 20.0, 20.0), ("ב", 10.0, 20.0)]).text, "א ב");
        // Lam with alef in one glyph, then the final shape of meem.
        assert_eq!(say(&[("\u{fee2}\u{fefb}", 10.0, 20.0)]).text, "لام");
    }

    #[test]
    fn accents_join_their_letters() {
        for (first, then) in [("´", "e"), ("e", "´")] {
            let t = say(&[(first, 10.0, 20.0), (then, 10.0, 20.0), ("t", 15.0, 20.0)]);
            assert_eq!((t.text.as_str(), t.rects(0..2)[0].x1), ("ét", 15.0));
        }
        assert_eq!(say(&[("¨", 10.0, 20.0), ("ı", 10.0, 20.0)]).text, "ï");
        assert_eq!(say(&[("´", 10.0, 20.0), ("x", 10.0, 20.0)]).text, "´x");
    }

    #[test]
    fn ligatures_are_letters_and_what_is_off_the_page_is_left_out() {
        let t = say(&[("\u{fb01}n", 10.0, 20.0), ("gone", 500.0, 20.0)]);
        assert_eq!(t.text, "fin");
        assert_eq!(t.rects(0..1)[0].x1, 12.5);
    }
}
