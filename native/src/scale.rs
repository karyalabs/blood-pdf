//! Changing the size of pictures: every source pixel counts when one shrinks, and neighbours blend when one grows.

use crate::px::between;

/// The source pixels that make up one pixel of the result, and their shares of 2^SHARE.
struct Pick {
    first: u32,
    from: u32,
    to: u32,
}

const SHARE: u32 = 14;

struct Axis {
    picks: Vec<Pick>,
    shares: Vec<u32>,
}

/// For the pixels `cut` of a side of `long` pixels that shows `n` source pixels, backwards if `flip`.
fn axis(n: usize, long: f64, shift: f64, cut: std::ops::Range<usize>, flip: bool, smooth: bool) -> Axis {
    let ratio = n as f64 / long;
    let mut a = Axis { picks: Vec::with_capacity(cut.len()), shares: vec![] };
    for i in cut {
        let (mut lo, mut hi) = ((i as f64 - shift) * ratio, (i as f64 + 1.0 - shift) * ratio);
        if flip {
            (lo, hi) = (n as f64 - hi, n as f64 - lo);
        }
        if ratio < 1.0 && smooth {
            // The two whose centers are nearest.
            let mid = (lo + hi) * 0.5;
            (lo, hi) = (mid - 0.5, mid + 0.5);
        } else if ratio < 1.0 {
            let one = ((lo + hi) * 0.5).floor();
            (lo, hi) = (one, one + 1.0);
        }
        let top = n as f64;
        let (lo, hi) = (lo.clamp(0.0, top - 1e-3), hi.clamp(1e-3, top));
        let (first, last) = (lo as usize, ((hi.ceil() as usize).max(lo as usize + 1)).min(n));
        let from = a.shares.len();
        let whole = (hi - lo).max(1e-9);
        let mut left = 1u32 << SHARE;
        for s in first..last {
            let part = (hi.min(s as f64 + 1.0) - lo.max(s as f64)).max(0.0) / whole;
            let share = if s + 1 == last { left } else { ((part * f64::from(1u32 << SHARE) + 0.5) as u32).min(left) };
            left -= share;
            a.shares.push(share);
        }
        a.picks.push(Pick { first: first as u32, from: from as u32, to: a.shares.len() as u32 });
    }
    a
}

/// Where the picture's own edges are on the grid of the result: its length and its offset, in pixels.
pub struct Span {
    pub long: f64,
    pub shift: f64,
    pub cut: std::ops::Range<usize>,
    pub flip: bool,
}

impl Span {
    /// All of a side of `n` pixels.
    pub fn all(n: usize) -> Span { Span { long: n as f64, shift: 0.0, cut: 0..n, flip: false } }
}

/// Puts 128 times the mean of rows of bytes, by their `shares`, in `sums`. That leaves the sign bit free: processors multiply and add pairs of
/// signed 16 bit numbers fastest.
fn add_rows<'r>(sums: &mut [i16], wide: &mut Vec<u32>, shares: &[u32], row: impl Fn(usize) -> &'r [u8]) {
    if shares.len() <= 12 {
        // Few rows leave each a share that is good enough in 1/128, and 16 bits hold it all.
        let mut left = 128;
        for (k, share) in shares.iter().enumerate() {
            let share = if k + 1 == shares.len() { left } else { ((share + (1 << (SHARE - 8))) >> (SHARE - 7)).min(left) };
            left -= share;
            let share = share as i16;
            if k == 0 {
                sums.iter_mut().zip(row(k)).for_each(|(s, v)| *s = i16::from(*v).wrapping_mul(share));
            } else {
                sums.iter_mut().zip(row(k)).for_each(|(s, v)| *s = s.wrapping_add(i16::from(*v).wrapping_mul(share)));
            }
        }
        return;
    }
    wide.clear();
    wide.resize(sums.len(), 1 << (SHARE - 8));
    for (k, share) in shares.iter().enumerate() {
        wide.iter_mut().zip(row(k)).for_each(|(s, v)| *s += u32::from(*v) * share);
    }
    sums.iter_mut().zip(wide).for_each(|(s, v)| *s = (*v >> (SHARE - 7)) as i16);
}

/// The mean of the pixels at the start of `from`, by `shares`.
#[inline(always)]
fn mean<const C: usize>(from: &[i16], shares: &[i16]) -> [u8; C] {
    let mut t = [1i32 << 20; C];
    for (s, share) in from.as_chunks::<C>().0.iter().zip(shares) {
        for c in 0..C {
            t[c] += i32::from(s[c]) * i32::from(*share);
        }
    }
    t.map(|t| (t >> 21) as u8)
}

/// `mean` for packed pixels.
#[inline(always)]
fn mean_pixel(from: &[u32], shares: &[i16]) -> u32 {
    let mut t = [1i32 << 13; 4];
    for (p, share) in from.iter().zip(shares) {
        let p = p.to_le_bytes();
        for c in 0..4 {
            t[c] += i32::from(p[c]) * i32::from(*share);
        }
    }
    u32::from_le_bytes(t.map(|t| (t >> SHARE) as u8))
}

/// Scales `src`, `w` pixels wide with `C` bytes each, to the pixels that `x` and `y` name.
pub fn scale<const C: usize>(src: &[u8], w: usize, h: usize, x: &Span, y: &Span, smooth: bool) -> Vec<u8> {
    let ax = axis(w, x.long, x.shift, x.cut.clone(), x.flip, smooth);
    let ay = axis(h, y.long, y.shift, y.cut.clone(), y.flip, smooth);
    // Only the columns that show.
    let low = ax.picks.iter().map(|p| p.first).min().unwrap_or(0) as usize;
    let high = ax.picks.iter().map(|p| p.first + p.to - p.from).max().unwrap_or(0) as usize;
    let plain = ax.picks.iter().enumerate().all(|(i, p)| p.to - p.from == 1 && p.first as usize == low + i);
    let across: Vec<i16> = ax.shares.iter().map(|s| *s as i16).collect();
    let (rows, _) = src.as_chunks::<C>();
    let mut out = vec![[0u8; C]; x.cut.len() * y.cut.len()];
    let mut sums = vec![0i16; (high - low) * C];
    let mut wide = vec![];
    let mut last: Option<u32> = None;
    let long = x.cut.len();
    for (j, p) in ay.picks.iter().enumerate() {
        let shares = &ay.shares[p.from as usize..p.to as usize];
        let single = shares.len() == 1;
        if single && last == Some(p.first) {
            out.copy_within((j - 1) * long..j * long, j * long);
            continue;
        }
        last = single.then_some(p.first);
        let line = |k: usize| &rows[(p.first as usize + k) * w + low..(p.first as usize + k) * w + high];
        let to = &mut out[j * long..(j + 1) * long];
        if single && plain {
            to.copy_from_slice(line(0));
            continue;
        }
        add_rows(&mut sums, &mut wide, shares, |k| line(k).as_flattened());
        for (to, q) in to.iter_mut().zip(&ax.picks) {
            *to = mean(&sums[(q.first as usize - low) * C..], &across[q.from as usize..q.to as usize]);
        }
    }
    out.into_flattened()
}

/// `scale` for pictures that get no lower. `read` puts a row of the source, from the pixel it is given on, in place, as packed pixels. Each is
/// brought to its width once, and the rows of the result are blends of two of those.
pub fn grow(w: usize, h: usize, x: &Span, y: &Span, smooth: bool, read: impl Fn(usize, usize, &mut [u32])) -> Vec<u32> {
    let ax = axis(w, x.long, x.shift, x.cut.clone(), x.flip, smooth);
    let ay = axis(h, y.long, y.shift, y.cut.clone(), y.flip, smooth);
    // The first pixel and the share of the next one, in 256ths. The next one is there even if it counts for nothing.
    let pair = |a: &Axis, p: &Pick| {
        let next = if p.to - p.from > 1 { (a.shares[p.from as usize + 1] + (1 << (SHARE - 9))) >> (SHARE - 8) } else { 0 };
        (p.first, next)
    };
    let low = ax.picks.iter().map(|p| p.first).min().unwrap_or(0);
    let wider = x.long >= w as f64;
    let high = ax.picks.iter().map(|p| p.first + if wider { 1 } else { p.to - p.from }).max().unwrap_or(0);
    let shares: Vec<i16> = ax.shares.iter().map(|s| *s as i16).collect();
    let across: Vec<(u32, u32)> = ax.picks.iter().map(|p| pair(&ax, p)).map(|(first, next)| (first - low, next)).collect();
    let plain = wider && across.iter().enumerate().all(|(i, (first, next))| *first as usize == i && *next == 0);
    let n = (high - low) as usize;
    let long = x.cut.len();
    let mut line = vec![0; n + 1];
    let mut held = [vec![0; long], vec![0; long]];
    let mut has = [usize::MAX; 2];
    let mut out = Vec::with_capacity(long * y.cut.len());
    let last = (low as usize + n + 1).min(w) - low as usize;
    for p in &ay.picks {
        let (first, next) = pair(&ay, p);
        let first = first as usize;
        for k in first..=first + usize::from(next > 0) {
            if has[k % 2] == k {
                continue;
            }
            has[k % 2] = k;
            let to = &mut held[k % 2];
            if plain {
                read(k, low as usize, to);
                continue;
            }
            read(k, low as usize, &mut line[..last]);
            if !wider {
                for (to, p) in to.iter_mut().zip(&ax.picks) {
                    *to = mean_pixel(&line[(p.first - low) as usize..], &shares[p.from as usize..p.to as usize]);
                }
                continue;
            }
            for (to, (first, next)) in to.iter_mut().zip(&across) {
                let first = *first as usize;
                *to = between(line[first], line[first + 1], *next);
            }
        }
        let (a, b) = (&held[first % 2], &held[(first + 1) % 2]);
        if next == 0 {
            out.extend_from_slice(a);
        } else {
            out.extend(a.iter().zip(b).map(|(a, b)| between(*a, *b, next)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole(long: usize, flip: bool) -> Span { Span { long: long as f64, shift: 0.0, cut: 0..long, flip } }

    fn noise(n: usize) -> Vec<u8> { (0..n as u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect() }

    #[test]
    fn shrinking_keeps_the_mean() {
        // 6 by 2 pixels, to 3 by 1.
        let src = [0, 100, 255, 255, 10, 20, 100, 200, 255, 255, 30, 40];
        assert_eq!(scale::<1>(&src, 6, 2, &whole(3, false), &whole(1, false), true), [100, 255, 25]);
        assert_eq!(scale::<1>(&src, 6, 2, &whole(3, true), &whole(1, false), true), [25, 255, 100]);
        // Many rows take another way.
        assert_eq!(scale::<3>(&[200; 3 * 40 * 40], 40, 40, &whole(3, false), &whole(2, false), true), [200; 18]);
    }

    #[test]
    fn growing_is_the_same_both_ways() {
        let (w, h) = (13, 9);
        let src = noise(w * h);
        for (x, y, smooth) in [(13, 9, true), (20, 31, true), (20, 31, false), (13, 20, true), (27, 9, true), (7, 20, true), (3, 9, true)] {
            for flip in [false, true] {
                let (x, y) = (whole(x, flip), whole(y, !flip));
                let slow = scale::<1>(&src, w, h, &x, &y, smooth);
                let fast = grow(w, h, &x, &y, smooth, |k, from, to| to.iter_mut().zip(&src[k * w + from..]).for_each(|(p, v)| *p = u32::from(*v)));
                assert!(slow.iter().zip(&fast).all(|(a, b)| u32::from(*a).abs_diff(*b) <= 2), "{} {} {smooth}", x.long, y.long);
            }
        }
    }
}
