//! Comparing how two pages look: the words both have, and everything that is not a word.

use super::words::join;
use crate::{Bitmap, Rect};

/// Pixels to a point.
pub(super) const SCALE: f64 = 2.0;
/// The side of a cell, the smallest part that is looked at, in pixels.
const CELL: usize = 8;
/// So many pixels of a cell have to be different.
const FEW: usize = 3;
/// Cells this far apart are still one place.
const REACH: usize = 2;
/// Lighter than this all over is empty paper.
const PAPER: u8 = 250;

/// A drawn page, and which of its pixels are words.
pub(super) struct Sight {
    pub drawn: Bitmap,
    scale: f32,
    word: Vec<bool>,
}

/// Moved by this many pixels to the right and down.
type Shift = (i32, i32);

impl Sight {
    /// `words` are boxes in points, and whether the other page has the word too.
    pub fn new(drawn: Bitmap, scale: f64, words: &[(Rect, bool)]) -> Self {
        let (w, h) = (drawn.width as usize, drawn.height as usize);
        let mut out = Self { drawn, scale: scale as f32, word: vec![false; w * h] };
        for &(r, both) in words {
            // Letters reach a little past their boxes. Around a word that only one page has, that would show.
            let more = if both { 0.0 } else { (r.y1 - r.y0) * 0.25 };
            let (x0, y0, x1, y1) = out.pixels(Rect { x0: r.x0 - more, y0: r.y0 - more, x1: r.x1 + more, y1: r.y1 + more }, 2.0);
            for y in y0..y1 { out.word[y * w + x0..y * w + x1].fill(true); }
        }
        out
    }

    fn pixels(&self, r: Rect, more: f32) -> (usize, usize, usize, usize) {
        let at = |v: f32, by: f32, max: u32| (v * self.scale + by).round().clamp(0.0, max as f32) as usize;
        let (w, h) = (self.drawn.width, self.drawn.height);
        let (x0, y0) = (at(r.x0, -more, w), at(r.y0, -more, h));
        (x0, y0, at(r.x1, more, w).max(x0), at(r.y1, more, h).max(y0))
    }

    fn at(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * self.drawn.width as usize + x) * 4;
        [self.drawn.rgba[i], self.drawn.rgba[i + 1], self.drawn.rgba[i + 2]]
    }

    /// The pixels from `x0` to `x1` of a row.
    fn row(&self, y: usize, x0: usize, x1: usize) -> &[u8] {
        let w = self.drawn.width as usize;
        &self.drawn.rgba[(y * w + x0) * 4..(y * w + x1) * 4]
    }

    /// Each pixel evened out with those around it, so that a line between two rows of pixels is like one on a row.
    fn soft(&self) -> Soft {
        let (w, h) = (self.drawn.width as usize, self.drawn.height as usize);
        let mut across = vec![[0u16; 3]; w * h];
        for y in 0..h {
            for x in 0..w {
                let (p, q, r) = (self.at(x.saturating_sub(1), y), self.at(x, y), self.at((x + 1).min(w - 1), y));
                across[y * w + x] = std::array::from_fn(|c| u16::from(p[c]) + u16::from(q[c]) + u16::from(r[c]));
            }
        }
        let mut even = vec![[0u8; 3]; w * h];
        for y in 0..h {
            let (up, down) = (y.saturating_sub(1) * w, (y + 1).min(h - 1) * w);
            for x in 0..w { even[y * w + x] = std::array::from_fn(|c| ((across[up + x][c] + across[y * w + x][c] + across[down + x][c]) / 9) as u8); }
        }
        Soft { w, h, even }
    }
}

struct Soft {
    w: usize,
    h: usize,
    even: Vec<[u8; 3]>,
}

impl Soft {
    /// The darkest and the lightest of a pixel and those around it. Past the page's edge there is paper.
    fn range(&self, x: i64, y: i64) -> [(u8, u8); 3] {
        let mut out = [(255, 0); 3];
        for y in y - 1..=y + 1 {
            for x in x - 1..=x + 1 {
                let inside = x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h;
                let p = if inside { self.even[y as usize * self.w + x as usize] } else { [255; 3] };
                for c in 0..3 { out[c] = (out[c].0.min(p[c]), out[c].1.max(p[c])); }
            }
        }
        out
    }
}

/// The parts of `from` that `to` has nowhere it could have moved to.
struct Odd {
    wide: usize,
    /// For each cell the box around its pixels that differ.
    cells: Vec<Option<(usize, usize, usize, usize)>>,
}

fn odd(from: &Sight, to: &Sight, soft: &(Soft, Soft), shifts: &dyn Fn(usize) -> Vec<Shift>, blobs: &[(Spot, Shift)]) -> Odd {
    let (w, h) = (from.drawn.width as usize, from.drawn.height as usize);
    let (wide, high) = (w.div_ceil(CELL), h.div_ceil(CELL));
    let mut cells = vec![None; wide * high];
    let (tw, th) = (to.drawn.width as usize, to.drawn.height as usize);
    // The pixels of a cell that are different under a shift.
    let differs = |cx: usize, cy: usize, by: Shift| {
        let (mut count, mut area) = (0, (usize::MAX, usize::MAX, 0, 0));
        for y in cy * CELL..((cy + 1) * CELL).min(h) {
            for x in cx * CELL..((cx + 1) * CELL).min(w) {
                if from.word[y * w + x] { continue; }
                let (tx, ty) = (x as i64 + i64::from(by.0), y as i64 + i64::from(by.1));
                if tx >= 0 && ty >= 0 && (tx as usize) < tw && (ty as usize) < th && to.word[ty as usize * tw + tx as usize] { continue; }
                let (own, there) = (soft.0.even[y * w + x], soft.1.range(tx, ty));
                let edge = soft.0.range(x as i64, y as i64);
                // Next to an edge a part of a pixel makes much more of a difference than on an even area.
                let far = (0..3).any(|c| {
                    let slack = 10 + (i32::from(edge[c].1) - i32::from(edge[c].0)) / 3;
                    i32::from(own[c]) < i32::from(there[c].0) - slack || i32::from(own[c]) > i32::from(there[c].1) + slack
                });
                if far {
                    count += 1;
                    area = (area.0.min(x), area.1.min(y), area.2.max(x + 1), area.3.max(y + 1));
                }
            }
        }
        (count >= FEW).then_some(area)
    };
    for cy in 0..high {
        let mut moved = None;
        for cx in 0..wide {
            let (x0, x1) = (cx * CELL, ((cx + 1) * CELL).min(w));
            let equal = x1 <= tw && (cy * CELL..((cy + 1) * CELL).min(h)).all(|y| y < th && from.row(y, x0, x1) == to.row(y, x0, x1));
            if equal { continue; }
            let Some(area) = differs(cx, cy, (0, 0)) else { continue };
            // What is near moved words may have moved along.
            let moved = moved.get_or_insert_with(|| shifts(cy * CELL + CELL / 2));
            let (x, y) = (cx * CELL, cy * CELL);
            let along = blobs.iter().filter(|b| b.0.x0 < x + 2 * CELL && x < b.0.x1 + CELL && b.0.y0 < y + 2 * CELL && y < b.0.y1 + CELL).map(|b| &b.1);
            if moved.iter().chain(along).all(|&by| differs(cx, cy, by).is_some()) { cells[cy * wide + cx] = Some(area); }
        }
    }
    Odd { wide, cells }
}

/// A place that is different, in pixels.
#[derive(Clone, Copy, PartialEq)]
struct Spot {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    /// Something is there, not just paper.
    inked: bool,
}

/// The drawings and pictures of a page, each with all that touches it.
fn blobs(sight: &Sight) -> Vec<Spot> {
    let (w, h) = (sight.drawn.width as usize, sight.drawn.height as usize);
    let wide = w.div_ceil(CELL);
    let mut cells: Vec<Option<(usize, usize, usize, usize)>> = vec![None; wide * h.div_ceil(CELL)];
    for y in 0..h {
        for x in 0..w {
            if sight.word[y * w + x] || sight.at(x, y).iter().all(|&v| v >= PAPER) { continue; }
            let area = cells[y / CELL * wide + x / CELL].get_or_insert((x, y, x + 1, y + 1));
            *area = (area.0.min(x), area.1.min(y), area.2.max(x + 1), area.3.max(y + 1));
        }
    }
    Odd { wide, cells }.spots(sight, 1)
}

/// Drawings of the same size in both that are not in the same place, with how they moved.
fn moved_blobs(old: &Sight, new: &Sight) -> Vec<(Spot, Spot, Shift)> {
    let (a, mut b) = (blobs(old), blobs(new));
    // Those that stayed, but for rounding, are out of it.
    let a: Vec<Spot> = a.into_iter().filter(|s| {
        let at = b.iter().position(|t| [(t.x0, s.x0), (t.y0, s.y0), (t.x1, s.x1), (t.y1, s.y1)].iter().all(|v| v.0.abs_diff(v.1) <= 1));
        if let Some(at) = at { b.swap_remove(at); }
        at.is_none()
    }).collect();
    let mut out = Vec::new();
    for s in a {
        let size = |s: &Spot| (s.x1 - s.x0, s.y1 - s.y0);
        let by = |t: &Spot| (t.x0 as i32 - s.x0 as i32, t.y0 as i32 - s.y0 as i32);
        // Dots are alike everywhere.
        if size(&s).0.max(size(&s).1) < 2 * CELL { continue; }
        let alike = |t: &&Spot| size(t).0.abs_diff(size(&s).0) <= 1 && size(t).1.abs_diff(size(&s).1) <= 1;
        let Some(t) = b.iter().filter(alike).min_by_key(|t| by(t).0.abs() + by(t).1.abs()).copied() else { continue };
        b.retain(|other| *other != t);
        out.push((s, t, by(&t)));
    }
    out
}

impl Odd {
    /// Cells up to `reach` from each other are one place.
    fn spots(mut self, sight: &Sight, reach: usize) -> Vec<Spot> {
        let mut out = Vec::new();
        let high = self.cells.len() / self.wide.max(1);
        for first in 0..self.cells.len() {
            let Some(mut area) = self.cells[first].take() else { continue };
            let mut todo = vec![first];
            while let Some(at) = todo.pop() {
                let (cx, cy) = (at % self.wide, at / self.wide);
                for y in cy.saturating_sub(reach)..(cy + reach + 1).min(high) {
                    for x in cx.saturating_sub(reach)..(cx + reach + 1).min(self.wide) {
                        let Some(more) = self.cells[y * self.wide + x].take() else { continue };
                        area = (area.0.min(more.0), area.1.min(more.1), area.2.max(more.2), area.3.max(more.3));
                        todo.push(y * self.wide + x);
                    }
                }
            }
            let (x0, y0, x1, y1) = area;
            let w = sight.drawn.width as usize;
            let ink = |x: usize, y: usize| !sight.word[y * w + x] && sight.at(x, y).iter().any(|&v| v < PAPER);
            let inked = (y0..y1).any(|y| (x0..x1).any(|x| ink(x, y)));
            out.push(Spot { x0, y0, x1, y1, inked });
        }
        out
    }
}

/// A difference between two pages that is not one of words, in points on the old and on the new page.
pub(super) struct Difference {
    pub old: Option<Rect>,
    pub new: Option<Rect>,
    /// Both have it, in different places.
    pub moved: bool,
    /// Of what only one page has: what it looks like, to know it again on another page.
    pub picture: Vec<u8>,
}

/// The side of a small picture that is kept of a drawing.
const SMALL: usize = 16;

/// A few pixels of what is in `spot`, each the mean of a part of it.
fn small(sight: &Sight, spot: Rect) -> Vec<u8> {
    let (x0, y0, x1, y1) = sight.pixels(spot, 0.0);
    let mut out = Vec::with_capacity(SMALL * SMALL * 3);
    let part = |from: usize, to: usize, i: usize| (from + (to - from) * i / SMALL, (from + ((to - from) * (i + 1)).div_ceil(SMALL)).min(to));
    for j in 0..SMALL {
        for i in 0..SMALL {
            let ((a, b), (c, d)) = (part(x0, x1, i), part(y0, y1, j));
            let mut sum = [0usize; 3];
            for y in c..d { for x in a..b { for (s, v) in sum.iter_mut().zip(sight.at(x, y)) { *s += usize::from(v); } } }
            out.extend(sum.map(|s| (s / ((b - a) * (d - c)).max(1)) as u8));
        }
    }
    out
}

/// Whether two small pictures show the same.
pub(super) fn alike(a: &[u8], b: &[u8]) -> bool {
    let apart = || a.iter().zip(b).map(|(a, b)| usize::from(a.abs_diff(*b)));
    !a.is_empty() && a.len() == b.len() && apart().sum::<usize>() < a.len() * 8 && apart().all(|d| d < 64)
}

/// Where one page has something that is not a word and the other does not have the same.
/// `shifts` are the words that both pages have: where one is on the old page, and by how much it moved, in points.
pub(super) fn drawings(old: &Sight, new: &Sight, shifts: &[(Rect, (f32, f32))]) -> Vec<Difference> {
    if old.drawn.width == new.drawn.width && old.drawn.rgba == new.drawn.rgba { return Vec::new(); }
    let blobs = moved_blobs(old, new);
    let moved = |back: bool| {
        // The middle of each word on this side, and its shift to the other.
        let mut all: Vec<(f32, Shift)> = shifts.iter().map(|(r, by)| {
            let whole = |v: f32| (v * old.scale).round() as i32;
            let by_y = if back { by.1 } else { 0.0 };
            let shift = if back { (-whole(by.0), -whole(by.1)) } else { (whole(by.0), whole(by.1)) };
            (((r.y0 + r.y1) / 2.0 + by_y) * old.scale, shift)
        }).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        move |y: usize| {
            let y = y as f32;
            let at = all.partition_point(|m| m.0 < y);
            let mut out: Vec<Shift> = Vec::new();
            for m in &all[at.saturating_sub(12)..(at + 12).min(all.len())] {
                // Words shift sideways with every word before them; what is drawn follows the line.
                for shift in [m.1, (0, m.1.1)] { if shift != (0, 0) && !out.contains(&shift) { out.push(shift); } }
            }
            out
        }
    };
    let softened = (old.soft(), new.soft());
    // What went along with the words around it is where it belongs. The rest was moved.
    let along = moved(false);
    let stray = |b: &&(Spot, Spot, Shift)| !along((b.0.y0 + b.0.y1) / 2).iter().any(|m| m.0.abs_diff(b.2.0) <= 2 && m.1.abs_diff(b.2.1) <= 2);
    let there = odd(old, new, &softened, &moved(false), &blobs.iter().map(|b| (b.0, b.2)).collect::<Vec<_>>()).spots(old, REACH);
    let softened = (softened.1, softened.0);
    let here = odd(new, old, &softened, &moved(true), &blobs.iter().map(|b| (b.1, (-b.2.0, -b.2.1))).collect::<Vec<_>>()).spots(new, REACH);
    // Spots of the two pages that lie on each other are one difference.
    let touch = |a: &Spot, b: &Spot| a.x0 < b.x1 + CELL && b.x0 < a.x1 + CELL && a.y0 < b.y1 + CELL && b.y0 < a.y1 + CELL;
    let mut groups: Vec<(Vec<Spot>, Vec<Spot>)> = there.into_iter().map(|s| (vec![s], Vec::new())).collect();
    for spot in here {
        let (with, mut rest): (Vec<_>, Vec<_>) = groups.into_iter().partition(|g| g.0.iter().chain(&g.1).any(|s| touch(s, &spot)));
        let mut group = with.into_iter().fold((Vec::new(), Vec::new()), |mut all: (Vec<Spot>, Vec<Spot>), g| {
            all.0.extend(g.0);
            all.1.extend(g.1);
            all
        });
        group.1.push(spot);
        rest.push(group);
        groups = rest;
    }
    let points = |s: &Spot| Rect { x0: s.x0 as f32 / old.scale, y0: s.y0 as f32 / old.scale, x1: s.x1 as f32 / old.scale, y1: s.y1 as f32 / old.scale };
    let area = |spots: &[Spot]| spots.iter().filter(|s| s.inked).map(points).reduce(join);
    let mut out: Vec<Difference> = groups.iter().map(|g| (area(&g.0), area(&g.1))).filter(|d| d.0.is_some() || d.1.is_some()).map(|(a, b)| {
        let picture = match (a, b) { (Some(a), None) => small(old, a), (None, Some(b)) => small(new, b), _ => Vec::new() };
        Difference { old: a, new: b, moved: false, picture }
    }).collect();
    let changed = |b: &(Spot, Spot, Shift)| groups.iter().any(|g| g.0.iter().any(|s| touch(s, &b.0)) || g.1.iter().any(|s| touch(s, &b.1)));
    // The lines of one drawing move together.
    let mut moves: Vec<(Spot, Spot, Shift)> = Vec::new();
    for b in blobs.iter().filter(stray).filter(|b| !changed(b)) {
        let around = |a: &Spot, b: &Spot| Spot { x0: a.x0.min(b.x0), y0: a.y0.min(b.y0), x1: a.x1.max(b.x1), y1: a.y1.max(b.y1), inked: true };
        let near = |a: &Spot, b: &Spot| a.x0 < b.x1 + 8 * CELL && b.x0 < a.x1 + 8 * CELL && a.y0 < b.y1 + 8 * CELL && b.y0 < a.y1 + 8 * CELL;
        match moves.iter_mut().find(|m| m.2.0.abs_diff(b.2.0) <= 1 && m.2.1.abs_diff(b.2.1) <= 1 && near(&m.0, &b.0)) {
            Some(m) => *m = (around(&m.0, &b.0), around(&m.1, &b.1), m.2),
            None => moves.push(*b),
        }
    }
    out.extend(moves.iter().map(|b| Difference { old: Some(points(&b.0)), new: Some(points(&b.1)), moved: true, picture: Vec::new() }));
    out
}

/// What a word looks like: the paper behind it, and how much each color is taken away there.
fn ink(sight: &Sight, area: (usize, usize, usize, usize)) -> ([u8; 3], [f32; 3]) {
    let (x0, y0, x1, y1) = area;
    let mut edge: [Vec<u8>; 3] = Default::default();
    for y in y0..y1 {
        for x in x0..x1 {
            if y > y0 && y + 1 < y1 && x > x0 && x + 1 < x1 { continue; }
            let p = sight.at(x, y);
            for c in 0..3 { edge[c].push(p[c]); }
        }
    }
    let paper: [u8; 3] = std::array::from_fn(|c| {
        edge[c].sort_unstable();
        edge[c].get(edge[c].len() / 2).copied().unwrap_or(255)
    });
    let mut taken = [0.0f32; 3];
    for y in y0..y1 {
        for x in x0..x1 {
            let p = sight.at(x, y);
            for c in 0..3 { taken[c] += f32::from(paper[c]) - f32::from(p[c]); }
        }
    }
    (paper, taken.map(|t| t / 255.0))
}

/// Whether a word that both pages have looks different: another size, width, weight, color, or paper behind it.
pub(super) fn looks_different(old: &Sight, new: &Sight, a: Rect, b: Rect) -> bool {
    let (wide, high) = ((a.x1 - a.x0, b.x1 - b.x0), (a.y1 - a.y0, b.y1 - b.y0));
    if wide.0 <= 0.0 || wide.1 <= 0.0 { return false; }
    let apart = |v: (f32, f32), by: f32| (v.0 - v.1).abs() > v.0.max(v.1) * by && (v.0 - v.1).abs() > 0.5;
    if apart(wide, 0.05) || apart(high, 0.12) { return true; }
    let (p, q) = (old.pixels(a, 1.0), new.pixels(b, 1.0));
    if (p.2 - p.0, p.3 - p.1) == (q.2 - q.0, q.3 - q.1) && (0..p.3 - p.1).all(|y| old.row(p.1 + y, p.0, p.2) == new.row(q.1 + y, q.0, q.2)) { return false; }
    if (a.x0 - b.x0).abs() + (a.y0 - b.y0).abs() < 0.02 && old.drawn.width == new.drawn.width {
        // In the same place every pixel counts, so a mark on a part of a large letter shows.
        let far = |y: usize| old.row(y, p.0, p.2).chunks_exact(4).zip(new.row(y, p.0, p.2).chunks_exact(4)).filter(|(m, n)| (0..3).any(|c| m[c].abs_diff(n[c]) > 64)).count();
        if (p.1..p.3.min(new.drawn.height as usize)).map(far).sum::<usize>() >= 4 * FEW { return true; }
    }
    let (one, two) = (ink(old, p), ink(new, q));
    if (0..3).any(|c| one.0[c].abs_diff(two.0[c]) > 20) { return true; }
    let size = |t: &[f32; 3]| t.iter().map(|v| v * v).sum::<f32>().sqrt();
    let (m, n) = (size(&one.1), size(&two.1));
    // Less than a letter's worth of ink says nothing: hidden text, or a dot.
    let least = 6.0;
    if m.max(n) < least { return false; }
    if (m - n).abs() > m.max(n) * 0.24 { return true; }
    (0..3).any(|c| (one.1[c] / m - two.1[c] / n).abs() > 0.2)
}
