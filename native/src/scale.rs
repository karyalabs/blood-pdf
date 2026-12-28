//! Changing the size of pictures: every source pixel counts when one shrinks, and neighbours blend when one grows.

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

/// Puts 256 times the mean of rows of bytes, by their `shares`, in `sums`.
fn add_rows<'r>(sums: &mut [u16], wide: &mut [u32], shares: &[u32], row: impl Fn(usize) -> &'r [u8]) {
    if shares.len() <= 12 {
        // Few rows leave each a share that is good enough in 1/256, and 16 bits hold it all.
        let mut left = 256;
        for (k, share) in shares.iter().enumerate() {
            let share = if k + 1 == shares.len() { left } else { ((share + (1 << (SHARE - 9))) >> (SHARE - 8)).min(left) };
            left -= share;
            let share = share as u16;
            if k == 0 {
                sums.iter_mut().zip(row(k)).for_each(|(s, v)| *s = u16::from(*v).wrapping_mul(share));
            } else {
                sums.iter_mut().zip(row(k)).for_each(|(s, v)| *s = s.wrapping_add(u16::from(*v).wrapping_mul(share)));
            }
        }
        return;
    }
    wide.fill(1 << (SHARE - 9));
    for (k, share) in shares.iter().enumerate() {
        wide.iter_mut().zip(row(k)).for_each(|(s, v)| *s += u32::from(*v) * share);
    }
    sums.iter_mut().zip(wide).for_each(|(s, v)| *s = (*v >> (SHARE - 8)) as u16);
}

/// Scales `src`, `w` pixels wide with `C` bytes each, to the pixels that `x` and `y` name.
pub fn scale<const C: usize>(src: &[u8], w: usize, h: usize, x: &Span, y: &Span, smooth: bool) -> Vec<u8> {
    let ax = axis(w, x.long, x.shift, x.cut.clone(), x.flip, smooth);
    let ay = axis(h, y.long, y.shift, y.cut.clone(), y.flip, smooth);
    // Only the columns that show.
    let low = ax.picks.iter().map(|p| p.first).min().unwrap_or(0) as usize;
    let high = ax.picks.iter().map(|p| p.first + p.to - p.from).max().unwrap_or(0) as usize;
    let plain = ax.picks.iter().enumerate().all(|(i, p)| p.to - p.from == 1 && p.first as usize == low + i);
    let (rows, _) = src.as_chunks::<C>();
    let mut out = vec![[0u8; C]; x.cut.len() * y.cut.len()];
    // Four numbers more than needed, as the second step always reads four at once.
    let mut sums = vec![0u16; (high - low) * C + 4];
    let mut wide = vec![0u32; (high - low) * C];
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
        add_rows(&mut sums[..(high - low) * C], &mut wide, shares, |k| line(k).as_flattened());
        for (to, q) in to.iter_mut().zip(&ax.picks) {
            let shares = &ax.shares[q.from as usize..q.to as usize];
            let mut t = [1u32 << 21; 4];
            let from = &sums[(q.first as usize - low) * C..];
            for (i, share) in shares.iter().enumerate() {
                let s: &[u16; 4] = from[i * C..i * C + 4].try_into().unwrap();
                for c in 0..4 {
                    t[c] += u32::from(s[c]) * share;
                }
            }
            for c in 0..C {
                to[c] = (t[c] >> 22) as u8;
            }
        }
    }
    out.into_flattened()
}
