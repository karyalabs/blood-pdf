//! Words that go on to the next line of their paragraph, and come back, when a line above changes. Letters stay in the operators that show
//! them, so their looks, their order and their tags stay too: an operator sets a letter on another line with `Ts`. This is
//! `render/text_flow.blood` in Rust.
use super::typist::{GAP, LineCell, Typist};
use super::{Differing, LineBar, LineChange, all_blank};
use crate::reading::{is_hyphen, is_letter, is_small};
use hayro_interpret::kurbo::{Affine, Rect, Vec2};
use std::collections::HashSet;

/// Where a line of the page lies, along and across its direction.
struct RowAt {
    dir: usize,
    across: f64,
    em: f64,
    start: f64,
    end: f64,
    /// Where its first word ends.
    first: f64,
    free: bool,
}

/// A letter in a paragraph, or a blank between two.
#[derive(Clone, Copy)]
struct FlowLetter {
    /// In `Typist::shown`, or `GAP` for a new one or a gap.
    letter: usize,
    /// For a new one, the number of its `NewRun`, and which of the letters there it is.
    new: Option<(usize, usize)>,
    /// Where it starts in the file, and where it does now that its line has changed.
    was: f64,
    start: f64,
    end: f64,
    /// The first and the last character it stands for.
    says: char,
    ends: char,
}

/// Letters `from..to` of a paragraph, with the blanks up to `next`.
struct FlowWord {
    from: usize,
    to: usize,
    next: usize,
    start: f64,
    end: f64,
    /// The line it is on, from the changed one on, and whether it is the first there.
    row: usize,
    first: bool,
    /// It is the rest of the word before it, which a hyphen broke.
    joins: bool,
}

/// The lines `line..=last` of `chain` belong together.
struct Paragraph {
    chain: Vec<usize>,
    line: usize,
    last: usize,
    /// Where its lines start, but for the first.
    left: f64,
    right: f64,
    spacing: f64,
    /// Its full lines mostly end at the right edge.
    even: bool,
}

/// The line that `i` goes on with above or below, if the text there looks alike.
fn next_row(rows: &[RowAt], i: usize, down: bool) -> Option<usize> {
    let r = &rows[i];
    let (mut best, mut near, mut beside) = (None, r.em * 2.5, false);
    for (j, o) in rows.iter().enumerate() {
        if o.dir != r.dir || o.start >= r.end || o.end <= r.start {
            continue;
        }
        let far = if down { o.across - r.across } else { r.across - o.across };
        if far < r.em * 0.5 || far > near + r.em * 0.3 {
            continue;
        }
        beside = best.is_some() && far > near - r.em * 0.3;
        if far < near {
            (best, near) = (Some(j), far);
        }
    }
    best.filter(|b| !beside && rows[*b].free && (rows[*b].em - r.em).abs() <= r.em * 0.05)
}

/// The paragraph around line `i`, when it is part of text that is broken at an edge.
fn paragraph_of(rows: &[RowAt], i: usize, gap: f64) -> Option<Paragraph> {
    let me = &rows[i];
    let em = me.em;
    // Also from lines that it cannot go on with.
    let beside = rows.iter().filter(|r| r.dir == me.dir && r.start < me.end && r.end > me.start).map(|r| (r.across - me.across).abs());
    let spacing = beside.filter(|far| *far > em * 0.8).fold(em * 2.5, f64::min);
    let along = |down: bool| {
        let mut out = vec![];
        let mut at = i;
        while let Some(j) = next_row(rows, at, down).filter(|j| ((rows[*j].across - rows[at].across).abs() - spacing).abs() <= em * 0.08) {
            out.push(j);
            at = j;
        }
        out
    };
    let mut chain = along(false);
    chain.reverse();
    let line = chain.len();
    chain.push(i);
    chain.extend(along(true));
    let n = chain.len();
    let mut right = chain.iter().map(|j| rows[*j].end).fold(me.end, f64::max);
    // Other text of the column may show better where it ends.
    let widest = right + em * 4.0;
    for r in rows {
        if r.dir == me.dir && (r.em - em).abs() <= em * 0.05 && r.end <= widest && r.end >= right && chain.iter().any(|j| (rows[*j].start - r.start).abs() < em * 0.3) {
            right = r.end;
        }
    }
    // A line that ends where the next word would still have fit ends its paragraph.
    let mut full = vec![];
    let (mut broken, mut even) = (0, 0);
    for k in 0..n {
        let r = &rows[chain[k]];
        let next = chain.get(k + 1).map(|j| &rows[*j]);
        let is_full = next.is_some_and(|o| r.end + gap + o.first - o.start > right + em * 0.05);
        full.push(is_full);
        if is_full {
            broken += 1;
            even += usize::from(right - r.end < em * 0.15);
        }
        // Centered.
        if let Some(o) = next
            && (k == line || k + 1 == line)
            && (r.start + r.end - o.start - o.end).abs() < em * 0.4
            && (r.start - o.start).abs() > em * 0.5
        {
            return None;
        }
    }
    // The longest line of a list looks full too.
    if broken == 0 || (broken * 2 < n && broken + 1 < n) {
        return None;
    }
    let starts: Vec<f64> = chain.iter().map(|j| rows[*j].start).collect();
    let slack = em * 0.3;
    // Set to the right edge alone.
    let most = starts.iter().map(|a| starts.iter().filter(|b| (*a - **b).abs() < slack).count()).max().unwrap_or(0);
    if n > 2 && most * 2 <= n {
        return None;
    }
    let opens = line == 0 || !full[line - 1] || (starts[line - 1] - starts[line]).abs() > slack;
    let mut last = line;
    if full[line] {
        let step = starts[line + 1] - starts[line];
        let hangs = line + 2 < n && step > 0.0 && step < em * 4.0 && (starts[line + 1] - starts[line + 2]).abs() < slack;
        if step.abs() < slack || (opens && (step < 0.0 || hangs)) {
            last = line + 1;
            while full[last] && (starts[last] - starts[last + 1]).abs() < slack {
                last += 1;
            }
        }
    }
    let mut left = starts[if last > line { line + 1 } else { line }];
    if last == line && opens {
        left = starts.iter().filter(|s| **s > starts[line] - em * 5.0).fold(left, |l, s| l.min(*s));
    }
    Some(Paragraph { chain, line, last, left, right, spacing, even: even > 1 && even * 3 >= broken * 2 })
}

/// The place on the page of what goes along and across direction `d` from the first two of `at` to the last two.
fn place_of(d: Vec2, at: Rect) -> Rect { Affine::new([d.x, d.y, -d.y, d.x, 0.0, 0.0]).transform_rect_bbox(at) }

fn touches(a: Rect, b: Rect) -> bool { a.x0 <= b.x1 && b.x0 <= a.x1 && a.y0 <= b.y1 && b.y0 <= a.y1 }

fn covers(a: Rect, b: Rect) -> bool { a.x0 <= b.x0 && a.y0 <= b.y0 && a.x1 >= b.x1 && a.y1 >= b.y1 }

impl RowAt {
    /// Its letters from `start` to `end`, `by` lower.
    fn reach(&self, start: f64, end: f64, by: f64) -> Rect { Rect { x0: start, y0: self.across - self.em * 0.7 + by, x1: end, y1: self.across + self.em * 0.15 + by } }
}

/// The page around the lines that change.
struct Around<'t, 'a> {
    t: &'t Typist<'a>,
    rows: &'t [RowAt],
    size: (f64, f64),
}

impl Around<'_, '_> {
    fn box_of(&self, r: &RowAt, start: f64, end: f64, by: f64) -> Rect { place_of(self.t.dirs[r.dir], r.reach(start, end, by)) }

    fn row(&self, j: usize) -> Rect { self.box_of(&self.rows[j], self.rows[j].start, self.rows[j].end, 0.0) }

    /// Whether text may go from `was` to `now`: it comes over nothing that it was not over before, leaves no frame, and stays on the page.
    fn may_go(&self, moving: &HashSet<usize>, was: Rect, now: Rect, edge: Rect) -> bool {
        let over = |b: Rect| touches(b, now) && !touches(b, was);
        !(!covers(edge, now) && covers(edge, was)
            || self.t.drawn.iter().any(|b| over(*b) || (covers(*b, was) && !covers(*b, now)))
            || (0..self.rows.len()).any(|j| !moving.contains(&j) && over(self.row(j))))
    }

    /// Line `i` by itself, when it would now run to `end` over something else, and other lines of its column show where that ends.
    fn lone_line(&self, i: usize, end: f64) -> Option<Paragraph> {
        let r = &self.rows[i];
        let edge = Rect::new(0.0, 0.0, self.size.0, self.size.1);
        if end <= r.end || self.may_go(&HashSet::from([i]), self.row(i), self.box_of(r, r.start, end, 0.0), edge) {
            return None;
        }
        let (mut right, mut spacing) = (r.end, r.em * 1.6);
        for o in self.rows.iter().filter(|o| o.dir == r.dir && (o.em - r.em).abs() <= r.em * 0.05) {
            if (o.start - r.start).abs() < r.em * 0.3 {
                right = right.max(o.end);
            }
            let far = (o.across - r.across).abs();
            if o.start < r.end && o.end > r.start && far > r.em * 0.8 {
                spacing = spacing.min(far);
            }
        }
        (right > r.end).then(|| Paragraph { chain: vec![i], line: 0, last: 0, left: r.start, right, spacing, even: false })
    }

    /// The lines below a paragraph that move down by `far` with it, or `None` when they cannot. With `tight` they may come closer to what
    /// stays.
    fn pushed_by(&self, p: &Paragraph, far: f64, tight: bool) -> Option<Vec<usize>> {
        let rows = self.rows;
        let (top, end) = (&rows[p.chain[p.line]], &rows[p.chain[p.last]]);
        let mut order: Vec<usize> = (0..rows.len()).filter(|j| rows[*j].dir == top.dir && rows[*j].across > end.across + end.em * 0.3).collect();
        order.sort_by(|a, b| rows[*a].across.total_cmp(&rows[*b].across).then(a.cmp(b)));
        let mut moving: HashSet<usize> = p.chain[p.line..=p.last].iter().copied().collect();
        let mut out = vec![];
        let left = p.left.min(top.start);
        let (mut low, mut lo, mut hi) = (end.across, left, p.right);
        for j in order {
            let r = &rows[j];
            if r.start >= hi || r.end <= lo {
                continue;
            }
            let gap = r.across - low;
            let least = p.spacing * 0.95;
            if gap - far >= if tight { least } else { least.max(gap.min(p.spacing * 1.9)) } {
                break;
            }
            if !r.free {
                return None;
            }
            out.push(j);
            moving.insert(j);
            (low, lo, hi) = (r.across, lo.min(r.start), hi.max(r.end));
        }
        let inset = top.em * 1.5;
        let edge = Rect { x0: 0.0, y0: inset, x1: self.size.0, y1: self.size.1 - inset };
        let mut was = top.reach(left, p.right, 0.0);
        was.y1 = end.across + end.em * 0.15;
        let d = self.t.dirs[top.dir];
        let lower = |r: Rect| Rect { y1: r.y1 + far, ..r };
        let fits = self.may_go(&moving, place_of(d, was), place_of(d, lower(was)), edge)
            && out.iter().all(|j| self.may_go(&moving, self.row(*j), self.box_of(&rows[*j], rows[*j].start, rows[*j].end, far), edge));
        fits.then_some(out)
    }
}

/// Adds the words of `letters[from..]`, which are line `row`.
fn add_words(letters: &[FlowLetter], from: usize, row: usize, words: &mut Vec<FlowWord>) {
    let run = |at: usize, blank: bool| letters[at..].iter().position(|l| (l.says == ' ') != blank).map_or(letters.len(), |n| at + n);
    let mut i = run(from, true);
    let mut first = true;
    while i < letters.len() {
        let to = run(i, false);
        let next = run(to, true);
        let end = letters[i..to].iter().fold(letters[i].end, |e, l| e.max(l.end));
        let broken = |w: &FlowWord| w.to > w.from + 1 && is_hyphen(letters[w.to - 1].ends) && is_letter(letters[w.to - 2].ends) && is_small(letters[i].says);
        let joins = first && words.last().is_some_and(broken);
        words.push(FlowWord { from: i, to, next, start: letters[i].start, end, row, first, joins });
        first = false;
        i = next;
    }
}

/// How the words of a paragraph go on after one another.
struct Setting<'w> {
    letters: &'w [FlowLetter],
    words: &'w [FlowWord],
    even: bool,
    /// Hyphens at the ends of lines break words, and are no part of them.
    soft: bool,
}

impl Setting<'_> {
    /// How far word `k` is from the one before it when both are on one line, where `usual` is how far words mostly are. The rest of a word
    /// takes the place of its hyphen when that is soft, and else follows it.
    fn apart(&self, k: usize, usual: f64) -> f64 {
        let (w, next) = (&self.words[k - 1], &self.words[k]);
        match () {
            () if next.joins && self.soft => self.letters[w.to - 1].start - w.end,
            () if next.joins => 0.0,
            () if !self.even && next.row == w.row => next.start - w.end,
            () => usual,
        }
    }
}

impl<'a> Typist<'a> {
    fn row_of(&self, cells: &[LineCell]) -> RowAt {
        let main = &self.ops[self.main_op(cells)];
        let first = cells.iter().skip(1).position(|c| all_blank(self.cell_said(*c))).unwrap_or(cells.len() - 1);
        // Dots that lead to a number keep a line as it is.
        let (mut dots, mut led) = (0, false);
        for c in cells {
            let s = self.cell_said(*c);
            if s == ['.'] {
                dots += 1;
                led |= dots > 3;
            } else if !all_blank(s) {
                dots = 0;
            }
        }
        RowAt { dir: main.dir, across: main.across, em: main.em, start: cells[0].start, end: cells[cells.len() - 1].end, first: cells[first].end, free: !led && self.bar(cells) == LineBar::Nothing }
    }

    fn kept_letter(&self, c: LineCell, by: f64) -> FlowLetter {
        let s = self.cell_said(c);
        let unknown = '\u{fffd}';
        let says = if all_blank(s) { ' ' } else { s.first().copied().unwrap_or(unknown) };
        FlowLetter { letter: c.letter, new: None, was: c.start, start: c.start + by, end: c.end + by, says, ends: s.last().copied().unwrap_or(unknown) }
    }

    /// The letters of the changed line, where its change puts them.
    fn changed_letters(&self, cells: &[LineCell], runs: &[Differing], want: &[char], change: &LineChange) -> Vec<FlowLetter> {
        let mut out = vec![];
        let (mut from, mut by) = (0, 0.0);
        for n in 0..=runs.len() {
            for c in &cells[from..runs.get(n).map_or(cells.len(), |r| r.cells.start)] {
                if c.letter != GAP {
                    by = change.moved.get(&c.letter).copied().unwrap_or(0.0);
                }
                out.push(self.kept_letter(*c, by));
            }
            let Some(run) = runs.get(n) else { break };
            let new = &change.new[n];
            let unit = self.ops[self.shown[new.models[0]].op].unit;
            for (k, (l, at)) in new.letters.iter().zip(&new.at).enumerate() {
                let c = want[run.want.start + k];
                out.push(FlowLetter { letter: GAP, new: Some((n, k)), was: *at, start: *at, end: at + l.room * unit, says: c, ends: c });
            }
            from = run.cells.end;
        }
        out
    }

    fn put_letter(&self, l: &FlowLetter, by: f64, lift: f64, change: &mut LineChange, touched: &mut Vec<usize>) {
        if let Some((run, k)) = l.new {
            change.new[run].at[k] = l.start + by;
            change.new[run].lifts[k] = lift;
        } else if by.abs() >= 1e-6 || lift != 0.0 {
            for c in self.copies(l.letter) {
                change.moved.insert(c, l.start + by - l.was);
                change.lifted.insert(c, lift);
                touched.push(self.shown[c].op);
            }
        }
    }

    fn drop_letter(&self, l: &FlowLetter, change: &mut LineChange, touched: &mut Vec<usize>) {
        if let Some((run, k)) = l.new {
            change.new[run].letters[k].code = None;
        }
        for c in self.copies(l.letter) {
            change.went.insert(c);
            touched.push(self.shown[c].op);
        }
    }

    /// Breaks the paragraph around the changed line anew, and has `change` put its words there. Answers the operators that this touches, or
    /// `None` when there is no room for the lines it takes. `lines` are those of the page, before the change.
    pub(super) fn flow_on(&self, lines: &[Vec<LineCell>], line: usize, runs: &[Differing], want: &[char], change: &mut LineChange, size: (f64, f64)) -> Option<Vec<usize>> {
        let rows: Vec<RowAt> = lines.iter().map(|cells| self.row_of(cells)).collect();
        let mut gaps: Vec<f64> = vec![];
        for j in [Some(line), next_row(&rows, line, false), next_row(&rows, line, true)].into_iter().flatten() {
            let letters: Vec<FlowLetter> = lines[j].iter().map(|c| self.kept_letter(*c, 0.0)).collect();
            let mut words = vec![];
            add_words(&letters, 0, 0, &mut words);
            gaps.extend(words.windows(2).map(|w| w[1].start - w[0].end));
        }
        gaps.sort_by(f64::total_cmp);
        let em = rows[line].em;
        // Lines set to both edges have wider gaps than the text would have by itself.
        let gap = gaps.get(gaps.len() / 4).copied().unwrap_or(em * 0.25);
        // One line that ends in a hyphen may be a word that has it anyway. More of them show that words were broken.
        let hyphen = |cells: &Vec<LineCell>| cells.len() > 2 && self.cell_said(cells[cells.len() - 1]).last().is_some_and(|c| is_hyphen(*c));
        let soft = lines.iter().filter(|c| hyphen(c)).count() > 1;
        let mut letters = self.changed_letters(&lines[line], runs, want, change);
        let around = Around { t: self, rows: &rows, size };
        let Some(p) = paragraph_of(&rows, line, gap).or_else(|| around.lone_line(line, letters.last()?.end)) else { return Some(vec![]) };
        let own = &p.chain[p.line..=p.last];
        let count = own.len();
        // Beside a picture or other text a line keeps its own end.
        let right_of = |k: &usize| {
            let r = &rows[*k];
            let (was, wide) = (around.row(*k), around.box_of(r, r.start, p.right, 0.0));
            let over = |b: Rect| touches(b, wide) && !touches(b, was);
            let barred = self.drawn.iter().any(|b| over(*b)) || (0..rows.len()).any(|j| !own.contains(&j) && over(around.row(j)));
            if barred { r.end } else { p.right }
        };
        let rights: Vec<f64> = own.iter().map(right_of).collect();
        let mut words = vec![];
        add_words(&letters, 0, 0, &mut words);
        for (k, j) in own.iter().enumerate().skip(1) {
            let from = letters.len();
            letters.extend(lines[*j].iter().map(|c| self.kept_letter(*c, 0.0)));
            add_words(&letters, from, k, &mut words);
        }
        let set = Setting { letters: &letters, words: &words, even: p.even, soft };
        let least = if p.even && !gaps.is_empty() { gap.min(gaps[0].max(gap * 0.7)) } else { gap };
        let mut touched = vec![];
        let (mut row, mut k) = (0, 0);
        // Where a first word is that stayed at its place, all is as it was from there on.
        while k < words.len() && !(row > 0 && words[k].first && words[k].row == row) {
            let from = if row == 0 { rows[line].start } else { p.left };
            let right = rights.get(row).copied().unwrap_or(p.right);
            let wide = |k: usize| words[k].end - words[k].start;
            let (mut to, mut reach, mut ink, mut blanks) = (k + 1, from + wide(k), wide(k), 0);
            while to < words.len() {
                let far = reach + set.apart(to, least) + wide(to);
                if far > right + em * 0.05 {
                    break;
                }
                reach = far;
                ink += wide(to) + if words[to].joins { set.apart(to, 0.0) } else { 0.0 };
                blanks += usize::from(!words[to].joins);
                to += 1;
            }
            let mut usual = gap;
            if p.even && blanks > 0 {
                let even = (right - from - ink) / blanks as f64;
                if to == words.len() {
                    usual = gap.min(even);
                } else if even < em * 0.9 {
                    usual = even;
                }
            }
            let across = own.get(row).map_or_else(|| rows[own[count - 1]].across + (row + 1 - count) as f64 * p.spacing, |j| rows[*j].across);
            let mut pen = from;
            for n in k..to {
                let w = &words[n];
                if n > k {
                    pen += set.apart(n, usual);
                    if w.joins && soft {
                        self.drop_letter(&letters[words[n - 1].to - 1], change, &mut touched);
                    }
                }
                let lift = across - rows[own[w.row]].across;
                // A blank at the end of a line would come to lie before words that are put there later.
                let last = if n + 1 == to { w.to } else { w.next };
                letters[w.from..last].iter().for_each(|l| self.put_letter(l, pen - w.start, lift, change, &mut touched));
                letters[last..w.next].iter().for_each(|l| self.drop_letter(l, change, &mut touched));
                pen += w.end - w.start;
            }
            k = to;
            row += 1;
        }
        // Blanks at the ends of lines would come to lie within others.
        let kept: HashSet<usize> = letters.iter().flat_map(|l| self.copies(l.letter)).collect();
        for (i, l) in self.shown.iter().enumerate() {
            let op = &self.ops[l.op];
            if kept.contains(&i) || change.went.contains(&i) || op.dir != rows[line].dir || op.from.is_none() || l.start < p.left - em * 2.0 || l.start > p.right + em * 2.0 {
                continue;
            }
            let on = own.iter().any(|j| (rows[*j].across - op.across).abs() < em * 0.15);
            if on && all_blank(&self.fonts[op.font].glyphs[l.glyph].said) {
                change.went.insert(i);
                touched.push(l.op);
            }
        }
        if k == words.len() && row > count {
            let far = (row - count) as f64 * p.spacing;
            let below = around.pushed_by(&p, far, false).or_else(|| around.pushed_by(&p, far, true))?;
            for l in below.iter().flat_map(|j| &lines[*j]).flat_map(|c| self.copies(c.letter)) {
                change.lifted.insert(l, far);
                touched.push(self.shown[l].op);
            }
        }
        Some(touched)
    }
}
