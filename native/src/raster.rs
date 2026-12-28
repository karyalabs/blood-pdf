//! Filling shapes: exact signed area on 16-bit fixed point, 8 rows at a time. This is `render/raster.blood` in Rust; see there
//! for the reasons. How edges turn into area comes from `pkg/svg` of Blood (render/NOTICE.md).
use crate::px::{V8, lay_span, over, over_8, scale, scale_8};

const BAND: usize = 8;
const NONE: u32 = u32::MAX;
const ONE: i32 = 65536;
/// Blocks gathered before they are laid down, so that the processor can fetch several at a time.
const WAITING: usize = 512;
const MAX_EDGES: usize = 1 << 20;

#[derive(Clone, Copy)]
struct Edge {
    x: f32,
    dx_dy: f32,
    y0: f32,
    y1: f32,
    dir: f32,
    next: u32,
}

#[derive(Default)]
pub struct Raster {
    edges: Vec<Edge>,
    /// The first edge that starts in each band.
    heads: Vec<u32>,
    active: Vec<u32>,
    /// Change of covered area from pixel to pixel, for the rows of a band; zero again once a row is done with.
    delta: Vec<i32>,
    /// A bit for each block of 8 pixels with anything in `delta`.
    marks: Vec<u64>,
    lefts: [i32; BAND],
    places: Vec<u32>,
    totals: Vec<[i32; 8]>,
    pub min_y: usize,
    pub max_y: usize,
    w: usize,
    h: usize,
    wf: f64,
    hf: f64,
}

fn grow<T: Clone>(v: &mut Vec<T>, n: usize, x: T) {
    if v.len() < n {
        v.resize(n, x);
    }
}

fn delta_row(w: usize) -> usize { w + 16 }
fn marks_row(w: usize) -> usize { w / 512 + 2 }

/// `v`, no further from zero than 2^22, rounded.
#[inline(always)]
fn round(v: f32) -> i32 { (v + 12_582_912.0).to_bits() as i32 - 0x4b40_0000 }

impl Raster {
    /// Starts a shape in an area of `w` by `h` pixels.
    pub fn begin(&mut self, w: usize, h: usize) {
        for i in self.min_y / BAND..(self.max_y / BAND + 1).min(self.heads.len()) {
            self.heads[i] = NONE;
        }
        self.edges.clear();
        self.active.clear();
        grow(&mut self.heads, h / BAND + 1, NONE);
        grow(&mut self.delta, delta_row(w) * BAND, 0);
        grow(&mut self.marks, marks_row(w) * BAND, 0);
        self.places.reserve(WAITING);
        self.totals.reserve(WAITING);
        (self.w, self.h, self.wf, self.hf) = (w, h, w as f64 + 1.0, h as f64);
        (self.min_y, self.max_y) = (h, 0);
    }

    pub fn is_empty(&self) -> bool { self.min_y >= self.max_y }

    #[inline]
    pub fn line(&mut self, mut x0: f64, mut y0: f64, mut x1: f64, mut y1: f64) {
        if (y1 - y0).abs() < 1e-6 {
            return;
        }
        let mut dir = 1.0;
        if y1 < y0 {
            (x0, y0, x1, y1, dir) = (x1, y1, x0, y0, -1.0);
        }
        if y1 <= 0.0 || y0 >= self.hf || (x0 > self.wf && x1 > self.wf) {
            return;
        }
        let dx_dy = (x1 - x0) / (y1 - y0);
        if !(dx_dy.abs() <= 1e12 && x0.abs() <= 1e12) {
            return;
        }
        if y0 < 0.0 {
            x0 -= y0 * dx_dy;
            y0 = 0.0;
        }
        y1 = y1.min(self.hf);
        if x0 <= 0.0 && x0 + (y1 - y0) * dx_dy <= 0.0 {
            self.push(0.0, 0.0, y0, y1, dir);
        } else {
            self.push(x0, dx_dy, y0, y1, dir);
        }
    }

    #[inline]
    fn push(&mut self, x: f64, dx_dy: f64, y0: f64, y1: f64, dir: f32) {
        let (y0, y1) = (y0 as f32, y1 as f32);
        let sy = y0 as usize;
        if !(y1 > y0) || sy >= self.h || self.edges.len() >= MAX_EDGES {
            return;
        }
        let ey = (y1.ceil() as usize).min(self.h);
        let head = &mut self.heads[sy / BAND];
        self.edges.push(Edge { x: x as f32, dx_dy: dx_dy as f32, y0, y1, dir, next: *head });
        *head = self.edges.len() as u32 - 1;
        self.min_y = self.min_y.min(sy);
        self.max_y = self.max_y.max(ey);
    }

    /// Adds a curve as as many lines of equal share as keep it within a fifth of a pixel (Wang's formula).
    pub fn cubic(&mut self, p: [f64; 8]) {
        let [x0, y0, x1, y1, x2, y2, x3, y3] = p;
        let low = y0.min(y1).min(y2.min(y3));
        let high = y0.max(y1).max(y2.max(y3));
        if high <= 0.0 || low >= self.hf || x0.min(x1).min(x2.min(x3)) > self.wf {
            return;
        }
        let n = steps(p, 0.18);
        if n < 2 {
            return self.line(x0, y0, x3, y3);
        }
        let (mut px, mut py) = (x0, y0);
        curve(p, n, |x, y| {
            self.line(px, py, x, y);
            (px, py) = (x, y);
        });
    }

    fn step(&mut self, top: usize) {
        let (w, wf) = (self.w, self.w as f32);
        let delta = &mut self.delta[..delta_row(w) * BAND];
        let marks = &mut self.marks[..marks_row(w) * BAND];
        self.lefts = [0; BAND];
        let below = (top + BAND) as f32;
        let mut i = 0;
        while i < self.active.len() {
            let e = self.edges[self.active[i] as usize];
            add_edge(e, delta, marks, &mut self.lefts, top, w, wf);
            if e.y1 > below { i += 1 } else { self.active.swap_remove(i); }
        }
        let mut head = std::mem::replace(&mut self.heads[top / BAND], NONE);
        while head != NONE {
            let e = self.edges[head as usize];
            add_edge(e, delta, marks, &mut self.lefts, top, w, wf);
            if e.y1 > below {
                self.active.push(head);
            }
            head = e.next;
        }
    }

    /// Fills the shape with the premultiplied `color`. Its area starts at `origin` in `pixels`, whose rows are `stride` long.
    pub fn paint(&mut self, pixels: &mut [u32], origin: usize, stride: usize, even_odd: bool, color: u32) {
        let w = self.w;
        let mut places = std::mem::take(&mut self.places);
        let mut totals = std::mem::take(&mut self.totals);
        for y in self.min_y..self.max_y {
            let r = y % BAND;
            if r == 0 || y == self.min_y {
                self.step(y - r);
            }
            let mut acc = self.lefts[r];
            let delta = &mut self.delta[r * delta_row(w)..(r + 1) * delta_row(w)];
            let marks = &mut self.marks[r * marks_row(w)..(r + 1) * marks_row(w)];
            let start = origin + y * stride;
            let row = &mut pixels[start..start + w];
            let mut x = 0;
            for (k, mark) in marks.iter_mut().enumerate() {
                let mut left = std::mem::take(mark);
                while left != 0 {
                    let at = (k * 64 + left.trailing_zeros() as usize) * 8;
                    left &= left - 1;
                    if at > x {
                        let c = coverage(acc, even_odd);
                        if c > 0 {
                            lay_span(&mut row[x..at.min(w)], scale(color, c));
                        }
                    }
                    x = at + 8;
                    let block: &mut [i32; 8] = (&mut delta[at..x]).try_into().unwrap();
                    let sums = take_totals(block, &mut acc);
                    if x <= w {
                        places.push((start + at) as u32);
                        totals.push(sums);
                        continue;
                    }
                    for i in at..w {
                        row[i] = over(scale(color, coverage(sums[i - at], even_odd)), row[i]);
                    }
                }
            }
            if x < w {
                let c = coverage(acc, even_odd);
                if c > 0 {
                    lay_span(&mut row[x..w], scale(color, c));
                }
            }
            if places.len() + w / 8 + 1 > WAITING {
                lay_blocks(pixels, &mut places, &mut totals, even_odd, color);
            }
        }
        lay_blocks(pixels, &mut places, &mut totals, even_odd, color);
        (self.places, self.totals) = (places, totals);
        (self.min_y, self.max_y) = (0, 0);
    }

    /// Writes the coverage of row `y` and answers the columns it reaches from and to; nothing is written outside them. Rows
    /// must be asked for in order, from `min_y` up to `max_y`.
    pub fn cover(&mut self, y: usize, even_odd: bool, out: &mut [u8]) -> (usize, usize) {
        let w = self.w;
        let out = &mut out[..w];
        let r = y % BAND;
        if r == 0 || y == self.min_y {
            self.step(y - r);
        }
        let mut acc = self.lefts[r];
        let delta = &mut self.delta[r * delta_row(w)..(r + 1) * delta_row(w)];
        let marks = &mut self.marks[r * marks_row(w)..(r + 1) * marks_row(w)];
        let mut first = if acc != 0 { 0 } else { w };
        let mut x = 0;
        for (k, mark) in marks.iter_mut().enumerate() {
            let mut left = std::mem::take(mark);
            while left != 0 {
                let at = (k * 64 + left.trailing_zeros() as usize) * 8;
                left &= left - 1;
                if first == w {
                    first = at.min(w);
                    x = first;
                }
                if at > x {
                    out[x..at.min(w)].fill(coverage(acc, even_odd) as u8);
                }
                x = at + 8;
                let block: &mut [i32; 8] = (&mut delta[at..x]).try_into().unwrap();
                let c = coverage_8(&take_totals(block, &mut acc), even_odd);
                if x <= w {
                    out[at..x].copy_from_slice(&c.map(|v| v as u8));
                } else {
                    for i in at..w {
                        out[i] = c[i - at] as u8;
                    }
                }
            }
        }
        if x >= w {
            return (first, w);
        }
        let c = coverage(acc, even_odd);
        if c == 0 || first == w {
            return (first, x.max(first));
        }
        out[x..w].fill(c as u8);
        (first, w)
    }
}

/// How many lines stand in for a curve so that none is further than `tol` from it.
#[inline]
pub fn steps([x0, y0, x1, y1, x2, y2, x3, y3]: [f64; 8], tol: f64) -> usize {
    let (ax, ay) = (x0 - 2.0 * x1 + x2, y0 - 2.0 * y1 + y2);
    let (bx, by) = (x1 - 2.0 * x2 + x3, y1 - 2.0 * y2 + y3);
    let d = (ax * ax + ay * ay).max(bx * bx + by * by).sqrt();
    // A NaN gives 1.
    (d * (0.75 / tol)).sqrt().ceil().clamp(1.0, 512.0) as usize
}

/// The points of a curve after its first, `n` of them.
#[inline(always)]
pub fn curve([x0, y0, x1, y1, x2, y2, x3, y3]: [f64; 8], n: usize, mut f: impl FnMut(f64, f64)) {
    let (cx, cy) = (3.0 * (x1 - x0), 3.0 * (y1 - y0));
    let (bx, by) = (3.0 * (x2 - x1) - cx, 3.0 * (y2 - y1) - cy);
    let (ax, ay) = (x3 - x0 - cx - bx, y3 - y0 - cy - by);
    let step = 1.0 / n as f64;
    for i in 1..n {
        let t = i as f64 * step;
        f(((ax * t + bx) * t + cx) * t + x0, ((ay * t + by) * t + cy) * t + y0);
    }
    f(x3, y3);
}

#[inline(always)]
fn mark(marks: &mut [u64], a: usize, b: usize) {
    marks[a >> 9] |= 1 << ((a >> 3) & 63);
    marks[b >> 9] |= 1 << ((b >> 3) & 63);
}

#[inline(always)]
fn add_cell(delta: &mut [i32], marks: &mut [u64], ix: usize, a: i32, all: i32) {
    delta[ix] += a;
    delta[ix + 1] += all - a;
    mark(marks, ix, ix + 1);
}

fn add_wide(delta: &mut [i32], marks: &mut [u64], x0: f32, x1: f32, dy: i32, w: usize, wf: f32, left: &mut i32) {
    let dx = x1 - x0;
    if dx < 1e-4 {
        let cx = x0.max(0.0);
        let ix = cx as usize;
        if ix < w {
            add_cell(delta, marks, ix, round(dy as f32 * (1.0 - (cx - ix as f32))), dy);
        }
        return;
    }
    let inv = 1.0 / dx;
    let mut rem = dy;
    let mut x = x0;
    if x < 0.0 {
        let out = round(dy as f32 * (-x * inv));
        *left += out;
        rem -= out;
        x = 0.0;
    }
    let cut = x1 > wf;
    let end = if cut { wf } else { x1 };
    let mut ix = x as usize;
    if ix >= w {
        return;
    }
    let mut cell = ix as f32;
    if !cut && end < cell + 1.0 {
        return add_cell(delta, marks, ix, round(rem as f32 * (1.0 - ((x + end) * 0.5 - cell))), rem);
    }
    let first = ix;
    let per = dy as f32 * inv;
    let mut carry = 0;
    while ix < w && x < end {
        let right = cell + 1.0;
        let next = end.min(right);
        let part = if next >= end && !cut { rem } else { round(per * (next - x)) };
        rem -= part;
        let a = round(part as f32 * (1.0 - ((x + next) * 0.5 - cell)));
        delta[ix] += carry + a;
        carry = part - a;
        (x, cell) = (next, right);
        ix += 1;
    }
    delta[ix] += carry;
    for b in first >> 3..(ix >> 3) + 1 {
        marks[b >> 6] |= 1 << (b & 63);
    }
}

/// Adds the part of an edge that runs from `xa` to `xb` within one row.
#[inline(always)]
fn add_part(delta: &mut [i32], marks: &mut [u64], xa: f32, xb: f32, dy: i32, w: usize, wf: f32, left: &mut i32) {
    let (x0, x1) = (xa.min(xb), xa.max(xb));
    if x1 <= 0.0 {
        *left += dy;
    } else if x0 < wf {
        add_wide(delta, marks, x0, x1, dy, w, wf, left);
    }
}

/// Adds the part of edge `e` that lies in the band that starts at row `top`.
fn add_edge(e: Edge, delta: &mut [i32], marks: &mut [u64], lefts: &mut [i32; 8], top: usize, w: usize, wf: f32) {
    let base = top as f32;
    let from = e.y0.max(base) - base;
    let to = e.y1.min(base + 8.0) - base;
    let x = e.x + (base - e.y0) * e.dx_dy;
    let (xa, xb) = (x + from * e.dx_dy, x + to * e.dx_dy);
    let first = from as usize;
    let end = to.ceil() as usize;
    if end > BAND || first >= end {
        return;
    }
    let (wide, long) = (delta_row(w), marks_row(w));
    if e.dx_dy.abs() > 1.0 || !(xa >= 0.0 && xb >= 0.0 && xa <= wf && xb <= wf) {
        for r in first..end {
            let rf = r as f32;
            let (ya, yb) = (from.max(rf), to.min(rf + 1.0));
            if yb > ya {
                let dy = round((yb - ya) * e.dir * ONE as f32);
                add_part(&mut delta[r * wide..(r + 1) * wide], &mut marks[r * long..(r + 1) * long], x + ya * e.dx_dy, x + yb * e.dx_dy, dy, w, wf, &mut lefts[r]);
            }
        }
        return;
    }
    // Within a row it now reaches over one pixel or two. All eight rows are worked out, and the ones it is in used.
    let (mut at, mut v0, mut v1, mut v2) = ([0i32; 8], [0i32; 8], [0i32; 8], [0i32; 8]);
    for r in 0..8 {
        let rf = r as f32;
        let ya = fmin(fmax(rf, from), to);
        let yb = fmax(fmin(rf + 1.0, to), from);
        let (p, q) = (x + ya * e.dx_dy, x + yb * e.dx_dy);
        let (x0, x1) = (fmin(p, q), fmax(p, q));
        let cell = (x0 - 0.5 + 12_582_912.0) - 12_582_912.0;
        let right = cell + 1.0;
        let mid = fmin(x1, right);
        let tall = (yb - ya) * (ONE as f32 * e.dir);
        let part = tall * (mid - x0) / (x1 - x0);
        let near = if x1 <= right { tall } else { part };
        let (all, near_i) = (round(tall), round(near));
        let a = round(near * (1.0 - ((x0 + mid) * 0.5 - cell)));
        let b = round((tall - near) * (1.0 - (x1 - right) * 0.5));
        at[r] = round(cell);
        v0[r] = a;
        v1[r] = near_i - a + b;
        v2[r] = all - near_i - b;
    }
    for r in first..end {
        let ix = at[r].max(0) as usize;
        if ix >= w {
            continue;
        }
        let o = r * wide + ix;
        let d: &mut [i32; 3] = (&mut delta[o..o + 3]).try_into().unwrap();
        d[0] += v0[r];
        d[1] += v1[r];
        d[2] += v2[r];
        mark(&mut marks[r * long..(r + 1) * long], ix, ix + if v2[r] == 0 { 1 } else { 2 });
    }
}

// Unlike `f32::min` and `max`, these are one instruction each.
#[inline(always)]
fn fmin(a: f32, b: f32) -> f32 { if a < b { a } else { b } }
#[inline(always)]
fn fmax(a: f32, b: f32) -> f32 { if a > b { a } else { b } }

#[inline(always)]
fn coverage(acc: i32, even_odd: bool) -> u32 {
    let v = if even_odd {
        let r = acc & (2 * ONE - 1);
        r.min(2 * ONE - r)
    } else {
        acc.wrapping_abs().min(ONE)
    };
    ((v * 255 + 32768) >> 16) as u32
}

/// Takes the changes out of `d`, and answers the running totals.
#[inline(always)]
fn take_totals(d: &mut [i32; 8], acc: &mut i32) -> [i32; 8] {
    let d = std::mem::take(d);
    let mut sums = [0; 8];
    for i in 0..8 {
        *acc += d[i];
        sums[i] = *acc;
    }
    sums
}

#[inline(always)]
fn coverage_8(sums: &[i32; 8], even_odd: bool) -> V8 {
    let mut out = [0; 8];
    for i in 0..8 {
        out[i] = coverage(sums[i], even_odd);
    }
    out
}

fn lay_blocks(pixels: &mut [u32], places: &mut Vec<u32>, totals: &mut Vec<[i32; 8]>, even_odd: bool, color: u32) {
    let all = [color; 8];
    for (at, sums) in places.iter().zip(totals.iter()) {
        let at = *at as usize;
        let p: &mut V8 = (&mut pixels[at..at + 8]).try_into().unwrap();
        *p = over_8(scale_8(all, coverage_8(sums, even_odd)), *p);
    }
    places.clear();
    totals.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn painted(w: usize, h: usize, lines: &[[f64; 4]]) -> Vec<u32> {
        let mut r = Raster::default();
        r.begin(w, h);
        for l in lines {
            r.line(l[0], l[1], l[2], l[3]);
        }
        let mut px = vec![0; w * h];
        r.paint(&mut px, 0, w, false, u32::MAX);
        px.iter().map(|p| p >> 24).collect()
    }

    #[test]
    fn a_box_covers_what_it_touches_by_area() {
        // From (1, 1) to (18.5, 9.5), over more than one block and band.
        let px = painted(24, 12, &[[1.0, 9.5, 1.0, 1.0], [18.5, 1.0, 18.5, 9.5]]);
        let at = |x: usize, y: usize| px[y * 24 + x];
        assert_eq!([at(0, 4), at(1, 1), at(17, 8), at(19, 4), at(4, 10)], [0, 255, 255, 0, 0]);
        assert_eq!([at(18, 4), at(5, 9), at(18, 9)], [128, 128, 64]);
    }

    #[test]
    fn a_shape_cut_by_the_left_edge_fills_from_there() {
        let px = painted(16, 8, &[[-5.0, 8.0, -5.0, 0.0], [3.0, 0.0, 3.0, 8.0]]);
        assert_eq!(px[..5], [255, 255, 255, 0, 0]);
    }

    #[test]
    fn covering_gives_the_same_as_painting() {
        let lines = [[2.0, 1.0, 30.0, 14.0], [30.0, 14.0, 5.0, 15.5], [5.0, 15.5, 2.0, 1.0]];
        let mut r = Raster::default();
        r.begin(33, 16);
        lines.iter().for_each(|l| r.line(l[0], l[1], l[2], l[3]));
        let mut rows = vec![0; 33 * 16];
        for y in r.min_y..r.max_y {
            r.cover(y, false, &mut rows[y * 33..(y + 1) * 33]);
        }
        assert_eq!(painted(33, 16, &lines), rows.iter().map(|v| u32::from(*v)).collect::<Vec<_>>());
    }
}
