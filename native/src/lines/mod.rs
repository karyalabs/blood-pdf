//! Changing the words on a page. The letters that the content shows are put together to lines, and a line gets other words by writing the
//! operators that show it anew: letters go, others come in the font of those they replace, and the rest of the line moves up. This is
//! `render/text_lines.blood` in Rust; `flow.rs` has words go on to the next line.
mod flow;
mod typist;

use crate::bidi::is_rtl;
use crate::file::put_name;
use crate::reading::is_blank;
use crate::redact_shapes::put_fine;
use hayro_interpret::hayro_syntax::content::UntypedIter;
use hayro_interpret::hayro_syntax::object::Object;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use typist::{Code, GAP, LineCell, Piece, ShownOp};
pub use typist::Typist;

/// What stands in the way of changing a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineBar {
    Nothing,
    /// It is part of a drawing that other places may use too.
    Shared,
    /// It does not show, as the text behind a scan, so nobody would see the change.
    Unseen,
    /// It runs from right to left.
    Leftward,
    /// The file does not say which letters these are.
    Unknown,
}

/// A line of text on a page, or the part of one up to a wide gap.
#[derive(Debug, Clone, PartialEq)]
pub struct EditLine {
    pub text: String,
    /// In points on the page as shown: top left, top right, bottom left and bottom right of the letters, x before y.
    pub corners: [f32; 8],
    /// The size of the letters in points.
    pub size: f32,
    /// 0xRRGGBB.
    pub color: u32,
    /// The common font that looks most like its own: sans, serif and fixed-width ones, each regular, bold, italic and bold italic.
    pub slot: u8,
    pub bar: LineBar,
}

/// What comes of changing a line.
pub enum Changed {
    /// It says that already.
    Same,
    /// The new content of the page.
    Body(Vec<u8>),
    /// The font does not have these letters.
    Lacks(String),
    /// The page has no room for another line.
    NoRoom,
}

/// A new letter, or a blank that the font has no code for.
#[derive(Clone, Copy)]
struct NewLetter {
    code: Option<Code>,
    /// In ems: how far the pen goes by itself, and how far it should.
    width: f64,
    room: f64,
}

/// Cells of a line that others take the place of, which are a part of the new text.
#[derive(Clone)]
struct Differing {
    cells: Range<usize>,
    want: Range<usize>,
}

/// New letters, and those whose looks they get. `after` says on which side of these they go.
struct NewRun {
    models: Vec<usize>,
    after: bool,
    letters: Vec<NewLetter>,
    at: Vec<f64>,
    lifts: Vec<f64>,
}

/// What becomes of the letters of a line.
#[derive(Default)]
struct LineChange {
    went: HashSet<usize>,
    /// How far along they go.
    moved: HashMap<usize, f64>,
    /// How far across, down the page for a line that runs level.
    lifted: HashMap<usize, f64>,
    new: Vec<NewRun>,
}

/// The least comparisons that are too many to look for what two texts share in their middle.
const MOST_COMPARED: usize = 1_000_000;

fn all_blank(s: &[char]) -> bool { s.iter().all(|c| is_blank(*c)) }

/// Letters whose shape depends on their neighbors, or that change places with them.
fn is_joined(c: char) -> bool {
    is_rtl(c) || matches!(c, '\u{900}'..'\u{e00}' | '\u{f00}'..'\u{10a0}' | '\u{1780}'..'\u{18b0}' | '\u{1b00}'..'\u{1c50}')
}

fn is_accent(c: char) -> bool { matches!(c, '\u{300}'..'\u{370}') }

/// The lines of text on a page.
pub fn lines(mut t: Typist<'_>) -> Vec<EditLine> {
    let all = t.lines();
    let line = |cells: &Vec<LineCell>| {
        let op = &t.ops[t.main_op(cells)];
        let (dir, font) = (t.dirs[op.dir], &t.fonts[op.font]);
        let (up, down) = (op.across - font.ascent * op.em, op.across - font.descent * op.em);
        let (start, end) = (cells[0].start, cells[cells.len() - 1].end);
        let mut corners = [0.0; 8];
        for (c, (s, v)) in corners.chunks_exact_mut(2).zip([(start, up), (end, up), (start, down), (end, down)]) {
            (c[0], c[1]) = ((dir.x * s - dir.y * v) as f32, (dir.y * s + dir.x * v) as f32);
        }
        EditLine { text: t.line_said(cells), corners, size: op.em as f32, color: op.color, slot: font.slot, bar: t.bar(cells) }
    };
    all.iter().map(line).collect()
}

/// Has line `line` of `lines` say `text`. `was` is what it says now, so that a page that changed since is noticed. The new letters are set
/// like those they replace, and what follows on the line moves; nothing else on the page does. With `size`, that of the page, the words after
/// it flow: what no longer fits goes on to the next line of the paragraph, and what fits again comes back. `None` for a line that cannot
/// change, and for new letters that join with each other, which takes more than this does. `body` is the page's content.
pub fn change(mut t: Typist<'_>, body: &[u8], line: usize, was: &str, text: &str, size: Option<(f64, f64)>) -> Option<Changed> {
    let lines = t.lines();
    let cells = lines.get(line).filter(|l| t.line_said(l) == was && t.bar(l) == LineBar::Nothing)?;
    let want: Vec<char> = text.chars().map(|c| if is_blank(c) || c < ' ' { ' ' } else { c }).collect();
    let runs = t.differs(cells, &want);
    if runs.is_empty() {
        return Some(Changed::Same);
    }
    let mut change = LineChange::default();
    let mut ops: Vec<usize> = vec![];
    let mut lacks: Vec<char> = vec![];
    let mut by = 0.0;
    for (n, run) in runs.iter().enumerate() {
        let part = &want[run.want.clone()];
        if part.iter().any(|c| is_joined(*c)) || cells[run.cells.clone()].iter().any(|c| t.cell_said(*c).iter().any(|c| is_joined(*c))) {
            return None;
        }
        let (mut model, mut after) = t.model(cells, run);
        let mut op = t.shown[model].op;
        let (mut letters, mut missing) = t.set_in(op, part);
        if !missing.is_empty() {
            // Another font of the line may have them all.
            let mut tried = vec![t.ops[op].font];
            for c in cells {
                let Some(l) = t.shown.get(c.letter) else { continue };
                if t.em(*c) < t.ops[op].em * 0.85 || tried.contains(&t.ops[l.op].font) {
                    continue;
                }
                tried.push(t.ops[l.op].font);
                let (others, still) = t.set_in(l.op, part);
                if still.is_empty() {
                    (letters, missing, model, op, after) = (others, still, c.letter, l.op, false);
                    break;
                }
            }
        }
        for c in missing {
            if !lacks.contains(&c) {
                lacks.push(c);
            }
        }
        let (first, last) = (run.cells.start, run.cells.end);
        let start = cells.get(first).map_or_else(|| t.shown[cells[cells.len() - 1].letter].onward, |c| c.start);
        let end = cells.get(last).map_or_else(|| if last > first { cells[last - 1].end } else { start }, |c| c.start);
        let mut pen = start + by;
        let mut at = vec![];
        for l in &letters {
            at.push(pen);
            pen += t.ops[op].advance(l);
        }
        by = pen - end;
        for l in cells[first..last].iter().flat_map(|c| t.copies(c.letter)) {
            change.went.insert(l);
            ops.push(t.shown[l].op);
        }
        if by.abs() > 1e-6 {
            let next = runs.get(n + 1).map_or(cells.len(), |r| r.cells.start);
            for l in cells[last..next].iter().flat_map(|c| t.copies(c.letter)) {
                change.moved.insert(l, by);
                ops.push(t.shown[l].op);
            }
        }
        let models = t.copies(model);
        ops.extend(models.iter().map(|m| t.shown[*m].op));
        change.new.push(NewRun { models, after, lifts: vec![0.0; letters.len()], letters, at });
    }
    if !lacks.is_empty() {
        return Some(Changed::Lacks(lacks.into_iter().collect()));
    }
    // Those that only go elsewhere still say the same.
    let said_anew: HashSet<usize> = ops.iter().copied().collect();
    if let Some(size) = size {
        let Some(more) = t.flow_on(&lines, line, &runs, &want, &mut change, size) else { return Some(Changed::NoRoom) };
        ops.extend(more);
    }
    ops.sort_unstable();
    ops.dedup();
    let mut cuts: Vec<(Range<usize>, Vec<u8>)> = vec![];
    let mut spots = HashMap::new();
    for o in ops {
        let op = &t.ops[o];
        let (place, _, kind) = operator(body, op.from?)?;
        cuts.push((place, t.anew(op, kind, &change)));
        // What it said there no longer holds.
        if said_anew.contains(&o) {
            spots.extend(op.spot.map(|s| (t.spots[s].from, t.spots[s])));
        }
    }
    for spot in spots.into_values() {
        let (place, tag, _) = operator(body, spot.from)?;
        // The operator that starts marked content, without the text that the content was said to be.
        let mut out = b" ".to_vec();
        put_name(&mut out, tag.as_deref().unwrap_or(b"Span"));
        out.extend(spot.mcid.map_or_else(|| " BMC ".into(), |n| format!("<</MCID {n}>>BDC ")).as_bytes());
        cuts.push((place, out));
    }
    cuts.sort_by_key(|c| c.0.start);
    let mut out = Vec::with_capacity(body.len() + 256);
    let mut at = 0;
    for (place, new) in cuts {
        out.extend(&body[at..place.start]);
        out.extend(new);
        at = place.end;
    }
    out.extend(&body[at..]);
    Some(Changed::Body(out))
}

/// The operator that starts at `from` in `body`: where it is with its operands, its first operand when that is a name, and `'` or `"` when it
/// is one of these, else 0.
fn operator(body: &[u8], from: usize) -> Option<(Range<usize>, Option<Vec<u8>>, u8)> {
    let mut ops = UntypedIter::new(body.get(from..)?);
    let (tag, kind) = {
        let ins = ops.next()?;
        let tag = ins.operands().next().and_then(|o| if let Object::Name(n) = o { Some(n.to_vec()) } else { None });
        (tag, if let [b @ (b'\'' | b'"')] = &ins.operator[..] { *b } else { 0 })
    };
    let place = ops.place();
    Some((from + place.start..from + place.end, tag, kind))
}

impl ShownOp {
    fn gap(&self, c: Option<Code>) -> f64 { self.char_gap + if c.is_some_and(|c| c.is_blank()) { self.word_gap } else { 0.0 } }

    /// How far a new letter in this style moves the pen, in points.
    fn advance(&self, n: &NewLetter) -> f64 { (n.room + self.gap(n.code) / self.size) * self.unit }
}

impl Typist<'_> {
    /// Whose looks the new letters of `run` get, and whether they come after it: the first letter replaced, else the one before or after. An
    /// exponent is not gone on with when the line has larger letters.
    fn model(&self, cells: &[LineCell], run: &Differing) -> (usize, bool) {
        if let Some(c) = cells[run.cells.clone()].iter().find(|c| c.letter != GAP && !all_blank(self.cell_said(**c))) {
            return (c.letter, false);
        }
        let (first, last) = (run.cells.start, run.cells.end);
        let most = cells.iter().map(|c| self.em(*c)).fold(0.0, f64::max) * 0.85;
        if first > 0 && self.em(cells[first - 1]) < most && last < cells.len() && self.em(cells[last]) >= most {
            return (cells[last].letter, false);
        }
        if let Some(c) = cells[..first].iter().rev().find(|c| self.em(**c) >= most) {
            return (c.letter, true);
        }
        let mut k = first;
        while k + 1 < cells.len() && self.em(cells[k]) < most {
            k += 1;
        }
        (cells[k.min(cells.len() - 1)].letter, false)
    }

    /// Where the line differs from `want`, in order. What both have stays as it is.
    fn differs(&self, cells: &[LineCell], want: &[char]) -> Vec<Differing> {
        let said: Vec<Vec<char>> = cells.iter().map(|c| self.cell_said(*c).iter().map(|c| if is_blank(*c) { ' ' } else { *c }).collect()).collect();
        let stands = |at: usize, s: &[char]| want.get(at..).is_some_and(|w| w.starts_with(s));
        let (mut i, mut from) = (0, 0);
        while i < cells.len() && stands(from, &said[i]) {
            from += said[i].len();
            i += 1;
        }
        while i > 0 && want.get(from).is_some_and(|c| is_accent(*c)) {
            i -= 1;
            from -= said[i].len();
        }
        let (mut j, mut to) = (cells.len(), want.len());
        while j > i && to >= from + said[j - 1].len() && stands(to - said[j - 1].len(), &said[j - 1]) {
            j -= 1;
            to -= said[j].len();
        }
        let mut out = vec![];
        if i == j && from == to {
            return out;
        }
        let (rows, wide) = (j - i, to - from + 1);
        if rows * wide > MOST_COMPARED {
            return vec![Differing { cells: i..j, want: from..to }];
        }
        // How many cells from one on fit into the text from a place on.
        let mut fits = vec![0u32; (rows + 1) * wide];
        for row in (0..rows).rev() {
            for p in (0..wide).rev() {
                let mut best = fits[(row + 1) * wide + p];
                if p + 1 < wide {
                    best = best.max(fits[row * wide + p + 1]);
                }
                let n = said[i + row].len();
                if p + n < wide && stands(from + p, &said[i + row]) {
                    best = best.max(fits[(row + 1) * wide + p + n] + 1);
                }
                fits[row * wide + p] = best;
            }
        }
        let (mut row, mut p) = (0, 0);
        let mut now = Differing { cells: i..i, want: from..from };
        while row < rows || p + 1 < wide {
            let n = said.get(i + row).map_or(0, Vec::len);
            // An accent goes with its letter.
            let kept = row < rows
                && p + n < wide
                && stands(from + p, &said[i + row])
                && fits[row * wide + p] == fits[(row + 1) * wide + p + n] + 1
                && !(from + p + n < to && is_accent(want[from + p + n]));
            if kept {
                (row, p) = (row + 1, p + n);
                let next = Differing { cells: i + row..i + row, want: from + p..from + p };
                let was = std::mem::replace(&mut now, next);
                if !(was.cells.is_empty() && was.want.is_empty()) {
                    out.push(was);
                }
            } else if row < rows && (p + 1 >= wide || fits[(row + 1) * wide + p] >= fits[row * wide + p + 1]) {
                row += 1;
                now.cells.end = i + row;
            } else {
                p += 1;
                now.want.end = from + p;
            }
        }
        if !(now.cells.is_empty() && now.want.is_empty()) {
            out.push(now);
        }
        out
    }

    /// Finds `want` in the font of operator `op`. The second list is of what it does not have.
    fn set_in(&self, op: usize, want: &[char]) -> (Vec<NewLetter>, Vec<char>) {
        let (at, op) = (self.ops[op].font, &self.ops[op]);
        let font = &self.fonts[at];
        let open: HashSet<char> = want.iter().copied().collect();
        let mut known: HashMap<char, NewLetter> = HashMap::new();
        let mut look = |c: Code, said: &[char], on_page: bool| {
            let [ch] = said else { return false };
            let ch = if is_blank(*ch) { ' ' } else { *ch };
            if open.contains(&ch) && !known.contains_key(&ch) && let Some(n) = font.usable(c, ch, on_page) {
                known.insert(ch, n);
            }
            known.len() == open.len()
        };
        // The page itself shows best which code a letter has.
        let all = self.shown.iter().filter(|l| self.ops[l.op].font == at).any(|l| look(l.code, &font.glyphs[l.glyph].said, true));
        if !all {
            // The codes of one byte, then those of two.
            let one = (0..=255u8).map(|v| ([v, 0], 1));
            let two = (0..=u16::MAX).filter(|_| font.composite).map(|v| (v.to_be_bytes(), 2));
            _ = one.chain(two).any(|(s, size)| {
                // With something behind it, as one byte at the end of a string counts for a code of two.
                let c = font.read(&s, 0);
                c.len == size && look(c, &font.says(c), false)
            });
        }
        let (mut out, mut lacks) = (vec![], vec![]);
        for c in want {
            match known.get(c) {
                Some(n) => out.push(*n),
                None if *c == ' ' => out.push(NewLetter { code: None, width: 0.0, room: 0.25 * op.em / op.unit }),
                None if !lacks.contains(c) => lacks.push(*c),
                None => {}
            }
        }
        (out, lacks)
    }

    /// Writes `op` anew with its part of `change`. The pen ends where it did, so nothing that comes after is touched.
    fn anew(&self, op: &ShownOp, kind: u8, change: &LineChange) -> Vec<u8> {
        let mut out = b" ".to_vec();
        if kind == b'"' {
            put_fine(&mut out, &[op.word_gap]);
            out.extend(b"Tw ");
            put_fine(&mut out, &[op.char_gap]);
            out.extend(b"Tc ");
        }
        if kind != 0 {
            out.extend(b"T* ");
        }
        out.push(b'[');
        let mut w = OpWriter { out, op, pen: op.start, open: false, lift: 0.0 };
        for p in &self.pieces[op.pieces.clone()] {
            let Piece::Show(i) = *p else { continue };
            self.put_new(&mut w, change, i, false);
            if !change.went.contains(&i) {
                let l = &self.shown[i];
                w.lift_to(change.lifted.get(&i).copied().unwrap_or(0.0));
                w.go(l.start + change.moved.get(&i).unwrap_or(&0.0));
                w.show(l.code);
                w.pen += l.onward - l.start;
            }
            self.put_new(&mut w, change, i, true);
        }
        w.lift_to(0.0);
        w.go(op.end);
        w.close();
        w.out.extend(b"]TJ ");
        w.out
    }

    /// Writes the new letters that go before or after letter `i`.
    fn put_new(&self, w: &mut OpWriter<'_>, change: &LineChange, i: usize, after: bool) {
        for run in change.new.iter().filter(|r| r.after == after && r.models.contains(&i)) {
            // One drawn twice has its second copy a little aside.
            let aside = self.shown[i].start - self.shown[run.models[0]].start;
            for (k, l) in run.letters.iter().enumerate() {
                let Some(c) = l.code else { continue };
                w.lift_to(run.lifts[k]);
                w.go(run.at[k] + aside);
                w.show(c);
                w.pen += (l.width + w.op.gap(l.code) / w.op.size) * w.op.unit;
            }
        }
    }
}

/// The array of a `TJ` being written.
struct OpWriter<'t> {
    out: Vec<u8>,
    op: &'t ShownOp,
    /// Where the pen is along the line, in points.
    pen: f64,
    /// Inside a string.
    open: bool,
    /// How far across the letters are set from where they were.
    lift: f64,
}

impl OpWriter<'_> {
    fn close(&mut self) {
        if std::mem::take(&mut self.open) {
            self.out.push(b'>');
        }
    }

    /// Sets what follows `to` points across from the line that the operator shows its letters on.
    fn lift_to(&mut self, to: f64) {
        if (to - self.lift).abs() < 1e-5 {
            return;
        }
        self.close();
        self.out.extend(b"]TJ ");
        put_fine(&mut self.out, &[self.op.rise + to / self.op.lifts.y]);
        self.out.extend(b"Ts [");
        self.pen += (to - self.lift) / self.op.lifts.y * self.op.lifts.x;
        self.lift = to;
    }

    fn go(&mut self, to: f64) {
        let v = (self.pen - to) / self.op.unit * 1000.0;
        // Less than a hundredth of a thousandth of an em is what adding up numbers leaves.
        if v.abs() < 0.01 {
            return;
        }
        self.close();
        put_fine(&mut self.out, &[(v * 1000.0).round() / 1000.0]);
        self.pen = to;
    }

    fn show(&mut self, c: Code) {
        if !std::mem::replace(&mut self.open, true) {
            self.out.push(b'<');
        }
        crate::file::put_hex(&mut self.out, &c.raw[..usize::from(c.len)]);
    }
}
