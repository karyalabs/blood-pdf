//! What a page says: every letter with its box, in the order the page draws them, with spaces and line ends where it only leaves room.
//! This is `render/textlayer.blood` in Rust. Text that runs from right to left stays in the order it is drawn in.
use crate::text::{PageText, Rect};
use hayro_interpret::font::GlyphRun;
use hayro_interpret::hayro_cmap::{BfString, WritingMode};
use hayro_interpret::kurbo::{self, Affine, BezPath, Point};
use hayro_interpret::{BlendMode, ClipPath, Device, DrawMode, DrawProps, Image, ImageDrawProps, SoftMask};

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
    page: kurbo::Rect,
    end: Point,
    dir: kurbo::Vec2,
    em: f64,
    /// Whether the last letter was a space, or nothing came yet.
    blank: bool,
}

impl Said {
    pub fn new(page: kurbo::Rect) -> Said {
        Said { text: PageText::default(), letters: vec![], page, end: Point::ZERO, dir: kurbo::Vec2::new(1.0, 0.0), em: 0.0, blank: true }
    }

    pub fn finish(self) -> PageText { self.text }

    fn push(&mut self, c: char, at: kurbo::Rect) {
        let start = self.text.text.len() as u32;
        self.text.text.push(c);
        self.letters.push(c);
        self.text.chars.push((start, Rect { x0: at.x0 as f32, y0: at.y0 as f32, x1: at.x1 as f32, y1: at.y1 as f32 }));
    }

    /// Whether the same letter was just drawn in the same place.
    fn drawn_before(&self, c: char, at: kurbo::Rect, near: f64) -> bool {
        let last = self.letters.iter().zip(&self.text.chars).rev().take(LOOK_BACK);
        last.into_iter().any(|(l, (_, r))| {
            *l == c && r.x1 > r.x0 && (f64::from(r.x0) - at.x0).abs() < near && (f64::from(r.y0) - at.y0).abs() < near
        })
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
        if !self.letters.is_empty() {
            let size = em.max(self.em);
            let step = (start - self.end) / size;
            let (ahead, aside) = (step.dot(dir), step.cross(dir).abs());
            if (ahead < -0.02 || aside > 0.02) && self.drawn_before(first, whole, em * 0.1) {
                return;
            }
            let gap = kurbo::Rect::from_points(self.end, self.end);
            if dir.dot(self.dir) < 0.9 || aside > LINE_STEP || ahead < -BACK_STEP {
                self.push('\n', gap);
            } else if ahead > WORD_GAP && !self.blank && !blank {
                self.push(' ', gap);
            }
        }
        // The letters of a ligature share its box.
        let n = said.chars().count() as f64;
        for (k, c) in said.chars().enumerate() {
            let (from, to) = (k as f64 / n, (k as f64 + 1.0) / n);
            let mut part = area;
            if vertical {
                (part.y0, part.y1) = (advance.y * to, advance.y * from);
            } else {
                (part.x0, part.x1) = (advance.x * from, advance.x * to);
            }
            self.push(if c < ' ' { ' ' } else { c }, tf.transform_rect_bbox(part));
        }
        (self.blank, self.end, self.dir, self.em) = (blank, end, dir, em);
    }
}

/// The letters of a ligature that is a character of its own.
fn plain(said: &str) -> &str {
    match said {
        "\u{fb00}" => "ff",
        "\u{fb01}" => "fi",
        "\u{fb02}" => "fl",
        "\u{fb03}" => "ffi",
        "\u{fb04}" => "ffl",
        _ => said,
    }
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
                None => continue,
            };
            self.add(plain(said), props.transform * g.pen(), g.advance(), vertical);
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
                s.add(plain(&c.to_string()), tf, kurbo::Vec2::new(0.5, 0.0), false);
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
    fn ligatures_are_letters_and_what_is_off_the_page_is_left_out() {
        let t = say(&[("\u{fb01}n", 10.0, 20.0), ("gone", 500.0, 20.0)]);
        assert_eq!(t.text, "fin");
        assert_eq!(t.rects(0..1)[0].x1, 12.5);
    }
}
