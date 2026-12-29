//! Writes down the letters that a page shows, with the operators that show them, and puts them together to lines.
use super::{LineBar, NewLetter, all_blank, is_accent};
use crate::bidi::is_rtl;
use crate::file::{name, number, plain as plain_name};
use crate::reading::is_blank;
use crate::said::{WORD_GAP, plain};
use hayro_font::{CharCode, Font, FontGlyph, GlyphId};
use hayro_interpret::font::GlyphRun;
use hayro_interpret::hayro_cmap::BfString;
use hayro_interpret::hayro_syntax::object::{Array, Dict, Object, ObjectIdentifier, Stream, String as PdfString};
use hayro_interpret::kurbo::{BezPath, Rect, Shape, Vec2};
use hayro_interpret::{BlendMode, CacheKey, ClipPath, Device, DrawMode, DrawProps, Image, ImageDrawProps, Paint, SoftMask, TextShown};
use std::collections::HashMap;
use std::ops::Range;

/// How far a gap must be, in ems, to end a line. Words set to fill a column are closer.
const LINE_END_GAP: f64 = 1.0;
const MOST_TWINS_BACK: usize = 4;

/// A code in a string of the content.
#[derive(Clone, Copy, PartialEq)]
pub struct Code {
    pub raw: [u8; 4],
    pub len: u8,
    code: CharCode,
}

impl Code {
    /// The gap between words goes after it.
    pub fn is_blank(self) -> bool { self.code == CharCode { value: 32, len: 1 } }
}

pub struct Said {
    pub said: Vec<char>,
    /// In ems.
    pub width: f64,
}

/// A font that the page uses.
pub struct UsedFont<'a> {
    font: Font<'a>,
    pub composite: bool,
    /// A Type 1 program, where any glyph can be the first.
    bare: bool,
    pub ascent: f64,
    pub descent: f64,
    pub slot: u8,
    /// How much larger its letters are than its size says.
    scale: f64,
    /// The codes that the file gives widths for in a simple font, and the width of all others in a composite one.
    listed: Option<Range<u32>>,
    other_width: Option<f64>,
    pub glyphs: Vec<Said>,
    by_code: HashMap<CharCode, usize>,
}

/// An operator that shows text.
pub struct ShownOp {
    /// Where it starts in the page's content. `None` for one in a form.
    pub from: Option<usize>,
    pub font: usize,
    pub size: f64,
    pub rise: f64,
    pub char_gap: f64,
    pub word_gap: f64,
    mode: u8,
    /// Points on the page for one em along the line, and for one across.
    pub unit: f64,
    pub em: f64,
    /// Which way it runs, in `Typist::dirs`, and how far across that the baseline lies.
    pub dir: usize,
    pub across: f64,
    /// How far a rise of one takes the letters along and across.
    pub lifts: Vec2,
    /// Where the pen was along the line, before and after.
    pub start: f64,
    pub end: f64,
    /// Its part of `Typist::pieces`.
    pub pieces: Range<usize>,
    pub color: u32,
    /// The marked content around it that says otherwise what it shows, in `Typist::spots`.
    pub spot: Option<usize>,
}

pub enum Piece {
    Move,
    /// A letter in `Typist::shown`.
    Show(usize),
}

/// A letter on the page.
pub struct ShownLetter {
    pub op: usize,
    pub code: Code,
    /// In its font.
    pub glyph: usize,
    /// Along its line: where it starts, where its shape ends, and where the pen goes on.
    pub start: f64,
    pub end: f64,
    pub onward: f64,
    /// Another one drawn in the same place, to look bold.
    twin: Option<usize>,
}

/// Marked content of the page that says what it shows: where its operator is, and its number.
#[derive(Clone, Copy)]
pub struct Spot {
    pub from: usize,
    pub mcid: Option<u32>,
}

pub const GAP: usize = usize::MAX;

/// A letter in a line, or a gap that stands for a blank.
#[derive(Clone, Copy)]
pub struct LineCell {
    /// Its number in `Typist::shown`, or `GAP`.
    pub letter: usize,
    pub start: f64,
    pub end: f64,
}

/// Letters of the same size on one baseline, with no wide gap.
struct LineRun {
    cells: Vec<LineCell>,
    dir: usize,
    across: f64,
    em: f64,
    /// The stretch it goes with, by number.
    with: usize,
    /// Where the last of its letters ends.
    reach: f64,
}

#[derive(Default)]
pub struct Typist<'a> {
    at: usize,
    forms: usize,
    /// The marked content open now that says what it shows.
    open: Vec<Option<Spot>>,
    pub ops: Vec<ShownOp>,
    pub pieces: Vec<Piece>,
    pub shown: Vec<ShownLetter>,
    pub dirs: Vec<Vec2>,
    pub spots: Vec<Spot>,
    /// The places of what is drawn on the page besides text.
    pub drawn: Vec<Rect>,
    pub fonts: Vec<UsedFont<'a>>,
    by_font: HashMap<u128, usize>,
}

/// The number of the common font that looks most like the one called `called`.
fn slot(called: &str, flags: i64) -> u8 {
    let low = called.to_ascii_lowercase();
    let any = |words: &str| words.split(' ').any(|w| low.contains(w));
    if any("dingbat") {
        return 17;
    }
    if low.starts_with("symbol") || any("+symbol") {
        return 16;
    }
    let family = if any("courier mono consol typewriter fixed") {
        8
    } else if any("arial helvetica sans verdana tahoma calibri gothic") {
        0
    } else if any("times serif roman georgia garamond palatino bookman cambria minion century schoolbook") {
        4
    } else if flags & 1 != 0 {
        8
    } else {
        2 * (flags & 2) as u8
    };
    family + u8::from(any("bold black heavy demi") || flags & 1 << 18 != 0) + 2 * u8::from(any("italic oblique") || flags & 64 != 0)
}

impl<'a> UsedFont<'a> {
    fn new(font: &Font<'a>, dict: &Dict<'a>) -> Self {
        let below = dict.get::<Array<'a>>("DescendantFonts").and_then(|l| l.iter::<Dict<'a>>().next());
        let holder = below.as_ref().unwrap_or(dict);
        let descriptor = holder.get::<Dict<'a>>("FontDescriptor").unwrap_or_default();
        let entry = |key| number(&descriptor, key).unwrap_or(0.0);
        let flags = entry("Flags") as i64 | if entry("ItalicAngle") != 0.0 { 64 } else { 0 };
        let (ascent, descent) = (entry("Ascent") / 1000.0, -(entry("Descent") / 1000.0).abs());
        let type3 = name(dict, "Subtype") == b"Type3";
        let widths = |d: &Dict<'a>, key: &str| d.get::<Array<'a>>(key);
        let first = number(dict, "FirstChar").unwrap_or(0.0) as u32;
        let mut out = Self {
            font: font.clone(),
            composite: below.is_some(),
            bare: descriptor.get::<Stream<'a>>("FontFile").is_some(),
            ascent: if ascent > 0.2 && ascent < 2.0 { ascent } else { 0.9 },
            descent: if descent > -1.0 && descent < -0.01 { descent } else { -0.2 },
            slot: slot(&plain_name(name(holder, "BaseFont")), flags),
            scale: 1.0,
            listed: widths(dict, "Widths").map(|w| first..first.saturating_add(w.raw_iter().count() as u32)),
            other_width: below.as_ref().filter(|d| widths(d, "W").is_some()).map(|d| number(d, "DW").unwrap_or(1000.0) / 1000.0),
            glyphs: vec![],
            by_code: HashMap::new(),
        };
        if type3 {
            // The glyphs of a Type 3 font can have any unit, and its box is often wrong, but letters are about half as wide as they are high.
            let all: Vec<f64> = (0..256).map(|v| out.width(CharCode { value: v, len: 1 }).abs()).filter(|w| *w > 0.0).collect();
            let mean = if all.is_empty() { 0.5 } else { all.iter().sum::<f64>() / all.len() as f64 };
            out.scale = if mean > 0.15 && mean < 1.5 { 1.0 } else { mean * 2.0 };
        }
        out
    }

    fn width(&self, c: CharCode) -> f64 { self.font.code_advance(c).x / 1000.0 }

    /// The code that starts at `at` in `s`.
    pub fn read(&self, s: &[u8], at: usize) -> Code {
        let code = self.font.read_code(s, at);
        let bytes = &s[at..(at + usize::from(code.len).clamp(1, 4)).min(s.len())];
        let mut raw = [0; 4];
        raw[..bytes.len()].copy_from_slice(bytes);
        Code { raw, len: bytes.len() as u8, code }
    }

    /// The characters that code `c` stands for.
    pub fn says(&self, c: Code) -> Vec<char> {
        let said = match self.font.glyph(self.font.map_code(c.code), c.code) {
            FontGlyph::Outline(g) => g.as_unicode(),
            FontGlyph::Type3(g) => g.as_unicode(),
        };
        match said {
            Some(BfString::Char(c)) => plain(c.encode_utf8(&mut [0; 4])).chars().collect(),
            Some(BfString::String(s)) => plain(&s).chars().collect(),
            None => vec!['\u{fffd}'],
        }
    }

    fn glyph(&mut self, c: Code) -> usize {
        if let Some(&at) = self.by_code.get(&c.code) {
            return at;
        }
        self.glyphs.push(Said { said: self.says(c), width: self.width(c.code) });
        self.by_code.insert(c.code, self.glyphs.len() - 1);
        self.glyphs.len() - 1
    }

    /// Code `c`, if it shows something for character `ch`. Fonts in a PDF often have only the letters that it used.
    pub(super) fn usable(&self, c: Code, ch: char, on_page: bool) -> Option<NewLetter> {
        let width = self.width(c.code);
        let as_given = NewLetter { code: Some(c), width, room: width };
        let id = self.font.map_code(c.code);
        let g = match self.font.glyph(id, c.code) {
            FontGlyph::Type3(g) => return (width > 0.0 && g.program().is_some()).then_some(as_given),
            FontGlyph::Outline(g) => g,
        };
        if is_blank(ch) {
            return (width > 0.05).then_some(as_given);
        }
        let shape = g.outline();
        if (id == GlyphId::NOTDEF && !(on_page && self.bare)) || shape.elements().is_empty() {
            return None;
        }
        // A width that the file gives for all the letters it did not use says nothing.
        let listed = if self.composite { self.other_width.is_none_or(|w| w != width) } else { self.listed.as_ref().is_none_or(|l| l.contains(&c.code.value)) };
        // Where the program does not say either, there is as much room behind the letter as in front.
        let around = shape.bounding_box();
        let own = g.own_advance().map_or(around.x0 + around.x1, f64::from) / 1000.0;
        let room = if (width > 0.0 && listed) || own <= 0.0 { width } else { own };
        (room > 0.0 || is_accent(ch)).then_some(NewLetter { code: Some(c), width, room })
    }
}

impl<'a> Typist<'a> {
    /// Which of the directions met so far text along `d` runs in.
    fn dir_number(&mut self, d: Vec2) -> usize {
        let from = self.dirs.len().saturating_sub(64);
        if let Some(i) = self.dirs[from..].iter().rposition(|o| o.dot(d) > 0.99995) {
            return from + i;
        }
        self.dirs.push(d);
        self.dirs.len() - 1
    }

    /// The letter of cell `c`, which is one.
    fn op_of(&self, letter: usize) -> &ShownOp { &self.ops[self.shown[letter].op] }

    pub fn cell_said(&self, c: LineCell) -> &[char] {
        if c.letter == GAP { &[' '] } else { &self.fonts[self.op_of(c.letter).font].glyphs[self.shown[c.letter].glyph].said }
    }

    pub fn line_said(&self, cells: &[LineCell]) -> String { cells.iter().flat_map(|c| self.cell_said(*c)).map(|c| if is_blank(*c) { ' ' } else { *c }).collect() }

    /// 0 for a gap.
    pub fn em(&self, c: LineCell) -> f64 { if c.letter == GAP { 0.0 } else { self.op_of(c.letter).em } }

    /// Letter `k` and those drawn over it.
    pub fn copies(&self, k: usize) -> Vec<usize> { std::iter::successors((k != GAP).then_some(k), |k| self.shown[*k].twin).collect() }

    /// The operator with the largest letters of a line.
    pub fn main_op(&self, cells: &[LineCell]) -> usize {
        let (mut main, mut em) = (0, 0.0);
        for c in cells {
            if self.em(*c) > em {
                main = self.shown[c.letter].op;
                em = self.ops[main].em;
            }
        }
        main
    }

    pub fn bar(&self, cells: &[LineCell]) -> LineBar {
        let (mut seen, mut letters, mut unknown) = (false, 0, 0);
        for c in cells.iter().filter(|c| c.letter != GAP) {
            let op = self.op_of(c.letter);
            if op.from.is_none() {
                return LineBar::Shared;
            }
            seen |= op.mode % 4 != 3;
            letters += 1;
            let said = self.cell_said(*c);
            if said.iter().any(|c| is_rtl(*c)) {
                return LineBar::Leftward;
            }
            unknown += said.iter().filter(|c| **c == '\u{fffd}').count();
        }
        match () {
            () if !seen => LineBar::Unseen,
            () if unknown * 2 > letters => LineBar::Unknown,
            () => LineBar::Nothing,
        }
    }

    /// Puts letter `k` to one of the last in `s` that it repeats, if there is one.
    fn is_twin(&mut self, s: &LineRun, k: usize) -> bool {
        let l = &self.shown[k];
        for c in s.cells.iter().rev().take(MOST_TWINS_BACK) {
            let o = &self.shown[c.letter];
            if o.op == l.op || o.code != l.code {
                continue;
            }
            let (a, b) = (&self.ops[o.op], &self.ops[l.op]);
            if a.font != b.font || (a.unit - b.unit).abs() > a.unit * 0.01 || (o.start - l.start).abs() > a.unit * 0.12 {
                continue;
            }
            self.shown[k].twin = o.twin;
            self.shown[c.letter].twin = Some(k);
            return true;
        }
        false
    }

    /// The letters of the page in stretches, from the top down for those that run level.
    fn runs(&mut self) -> Vec<LineRun> {
        let mut order: Vec<(usize, f64, f64, usize)> = self.shown.iter().enumerate().map(|(k, l)| (self.ops[l.op].dir, self.ops[l.op].across, l.start, k)).collect();
        order.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.3.cmp(&b.3)));
        let mut out: Vec<LineRun> = vec![];
        let mut from = 0;
        while from < order.len() {
            // Letters on one baseline, give or take a tenth of their size.
            let mut to = from + 1;
            while to < order.len() && order[to].0 == order[from].0 && order[to].1 - order[to - 1].1 <= self.op_of(order[to].3).em * 0.1 {
                to += 1;
            }
            let row = &mut order[from..to];
            row.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.3.cmp(&b.3)));
            // Texts can lie over each other, so there may be more than one that a letter could go on with.
            let mut open = out.len();
            for &mut (dir, across, start, k) in row {
                let em = self.op_of(k).em;
                let (mut best, mut near, mut twin) = (out.len(), f64::INFINITY, false);
                for n in open..out.len() {
                    let gap = start - out[n].reach;
                    if gap > LINE_END_GAP * em.max(out[n].em) {
                        if n == open {
                            open += 1;
                        }
                        continue;
                    }
                    if self.is_twin(&out[n], k) {
                        twin = true;
                        break;
                    }
                    let last = out[n].cells[out[n].cells.len() - 1].letter;
                    // The content mostly shows the letters of a word one after the other, an accent and its letter in the same place.
                    let next = k <= last + 2 && last <= k + 2;
                    if gap < em * if next { -1.5 } else { -0.35 } {
                        continue;
                    }
                    let far = if self.shown[last].op == self.shown[k].op { 0.0 } else { gap.abs() };
                    if far < near {
                        (best, near) = (n, far);
                    }
                }
                if twin {
                    continue;
                }
                if best == out.len() {
                    out.push(LineRun { cells: vec![], dir, across, em: 0.0, with: best, reach: start });
                }
                let end = self.shown[k].end.max(start);
                let run = &mut out[best];
                run.reach = run.reach.max(end);
                if em > run.em {
                    (run.em, run.across) = (em, across);
                }
                run.cells.push(LineCell { letter: k, start, end });
            }
            from = to;
        }
        out
    }

    /// The lines of the page, each as its letters and gaps in order.
    pub fn lines(&mut self) -> Vec<Vec<LineCell>> {
        let mut all = self.runs();
        let tallest = all.iter().map(|s| s.em).fold(0.0, f64::max);
        for i in 0..all.len() {
            for j in i + 1..all.len().min(i + 200) {
                if all[j].dir != all[i].dir || all[j].across - all[i].across > tallest * 0.6 {
                    break;
                }
                if !goes_with(&all[i], &all[j]) {
                    continue;
                }
                let (a, b) = (all[i].with.min(all[j].with), all[i].with.max(all[j].with));
                if a != b {
                    all.iter_mut().filter(|s| s.with == b).for_each(|s| s.with = a);
                }
            }
        }
        let mut at = HashMap::new();
        let mut joined: Vec<Vec<LineCell>> = vec![];
        for s in all {
            let i = *at.entry(s.with).or_insert(joined.len());
            if i == joined.len() {
                joined.push(vec![]);
            }
            joined[i].extend(s.cells);
        }
        let mut lines = vec![];
        for mut cells in joined {
            cells.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.letter.cmp(&b.letter)));
            let blank = |c: &LineCell| all_blank(self.cell_said(*c));
            let Some(from) = cells.iter().position(|c| !blank(c)) else { continue };
            let to = cells.iter().rposition(|c| !blank(c)).unwrap_or(from);
            let mut line: Vec<LineCell> = vec![];
            let (mut reach, mut was_blank) = (cells[from].start, true);
            for c in &cells[from..=to] {
                let is_blank = blank(c);
                let l = &self.shown[c.letter];
                let em = self.ops[l.op].em;
                // Letters that are set apart evenly are still a word.
                let apart = line.last().and_then(|o| self.shown.get(o.letter)).is_some_and(|o| o.op == l.op && (o.onward - l.start).abs() < em * 0.01 && c.start - reach < em * 0.5);
                if !is_blank && !was_blank && !apart && c.start - reach > em * WORD_GAP {
                    line.push(LineCell { letter: GAP, start: reach, end: c.start });
                }
                line.push(*c);
                was_blank = is_blank;
                reach = reach.max(c.end);
            }
            lines.push(line);
        }
        lines
    }
}

/// Whether one of the two is an index or an exponent in the other.
fn goes_with(a: &LineRun, b: &LineRun) -> bool {
    if a.em < b.em {
        return goes_with(b, a);
    }
    let lifted = a.across - b.across;
    if b.em > a.em * 0.85 || lifted > a.em * 0.6 || lifted < a.em * -0.35 {
        return false;
    }
    let ends = |r: &LineRun| (r.cells[0].start, r.cells[r.cells.len() - 1].end);
    let ((a0, a1), (b0, b1)) = (ends(a), ends(b));
    if b0 - a1 > a.em * 0.3 || a0 - b1 > a.em * 0.3 {
        return false;
    }
    let over = |c: &LineCell| a.cells.iter().any(|o| (c.start + c.end) / 2.0 > o.start && (c.start + c.end) / 2.0 < o.end);
    !b.cells.iter().any(over)
}

impl<'a> Device<'a> for Typist<'a> {
    fn wants_text(&self) -> bool { true }

    fn text_shown(&mut self, t: &TextShown<'_, 'a>) {
        let [a, b, c, d, e, f] = t.place.as_coeffs();
        let unit = a.hypot(b);
        if !t.visible || !t.font.is_horizontal() || !t.place.is_finite() || unit <= 1e-6 || t.size == 0.0 {
            return;
        }
        let key = t.font_dict.cache_key();
        let font = *self.by_font.entry(key).or_insert_with(|| {
            self.fonts.push(UsedFont::new(t.font, t.font_dict));
            self.fonts.len() - 1
        });
        let em = (a * d - b * c).abs() / unit * self.fonts[font].scale;
        if em <= 1e-6 {
            return;
        }
        let dir = self.dir_number(Vec2::new(a / unit, b / unit));
        let along = self.dirs[dir];
        let (first, op) = (self.pieces.len(), self.ops.len());
        let start = e * along.x + f * along.y;
        let mut pen = start;
        for item in &t.items {
            let s = match item {
                Object::Number(n) => {
                    pen -= n.as_f64() / 1000.0 * unit;
                    self.pieces.push(Piece::Move);
                    continue;
                }
                Object::String(s) => s.as_bytes(),
                _ => continue,
            };
            let mut at = 0;
            while at < s.len() {
                let code = self.fonts[font].read(s, at);
                at += usize::from(code.len);
                let glyph = self.fonts[font].glyph(code);
                let width = self.fonts[font].glyphs[glyph].width;
                let gap = t.char_gap + if code.is_blank() { t.word_gap } else { 0.0 };
                let onward = pen + (width + gap / t.size) * unit;
                self.pieces.push(Piece::Show(self.shown.len()));
                self.shown.push(ShownLetter { op, code, glyph, start: pen, end: pen + width * unit, onward, twin: None });
                pen = onward;
            }
        }
        let color = if let Paint::Color(c) = &t.paint { c.to_rgba().to_rgba8()[..3].iter().fold(0, |c, b| c << 8 | u32::from(*b)) } else { 0 };
        let spot = self.open.iter().rev().find_map(|s| *s).map(|s| {
            if self.spots.last().is_none_or(|l| l.from != s.from) {
                self.spots.push(s);
            }
            self.spots.len() - 1
        });
        self.ops.push(ShownOp {
            from: (self.forms == 0).then_some(self.at),
            font,
            size: t.size,
            rise: t.rise,
            char_gap: t.char_gap,
            word_gap: t.word_gap,
            mode: t.mode,
            unit,
            em,
            dir,
            across: f * along.x - e * along.y,
            lifts: Vec2::new((c * along.x + d * along.y) / t.size, (d * along.x - c * along.y) / t.size),
            start,
            end: pen,
            pieces: first..self.pieces.len(),
            color,
            spot,
        });
    }

    fn draw_glyph_run(&mut self, _: &GlyphRun<'_, 'a>, _: DrawProps<'a>, _: &DrawMode) {}
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, _: &DrawMode) { self.drawn.push(props.transform.transform_rect_bbox(path.bounding_box())); }
    fn draw_rect(&mut self, r: &Rect, props: DrawProps<'a>, _: &DrawMode) { self.drawn.push(props.transform.transform_rect_bbox(*r)); }
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_clip_rect(&mut self, _: &Rect) {}
    fn pop_clip(&mut self) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) {}
    fn pop_transparency_group(&mut self) {}

    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        self.drawn.push(props.transform.transform_rect_bbox(Rect::new(0.0, 0.0, image.width().into(), image.height().into())));
    }

    fn at_instruction(&mut self, from: usize) {
        if self.forms == 0 {
            self.at = from;
        }
    }

    fn begin_marked_content(&mut self, _: &[u8], entries: Option<&Dict<'_>>) {
        let says = entries.filter(|d| self.forms == 0 && d.get::<PdfString<'_>>("ActualText").is_some());
        self.open.push(says.map(|d| Spot { from: self.at, mcid: number(d, "MCID").filter(|n| *n >= 0.0).map(|n| n as u32) }));
    }

    fn end_marked_content(&mut self) { self.open.pop(); }
    fn begin_form(&mut self, _: Option<ObjectIdentifier>) { self.forms += 1; }
    fn end_form(&mut self) { self.forms = self.forms.saturating_sub(1); }
}
