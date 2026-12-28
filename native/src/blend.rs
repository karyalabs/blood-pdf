//! Laying rows of pixels on a canvas in one of the 16 blend modes.
use crate::px::{lanes, over, over_8, scale, scale_8};
use hayro_interpret::BlendMode;

/// Lays `src` on `row`, each pixel as far as `cov` lets it show.
pub fn lay_row(row: &mut [u32], src: &[u32], cov: Option<&[u8]>, mode: BlendMode) {
    if mode == BlendMode::Normal {
        let (rows, rest) = row.as_chunks_mut::<8>();
        let (srcs, src_rest) = src.as_chunks::<8>();
        if let Some(cov) = cov {
            let (covs, cov_rest) = cov.as_chunks::<8>();
            for ((p, s), c) in rows.iter_mut().zip(srcs).zip(covs) {
                if u64::from_le_bytes(*c) != 0 {
                    *p = over_8(scale_8(*s, lanes(c)), *p);
                }
            }
            for ((p, s), c) in rest.iter_mut().zip(src_rest).zip(cov_rest) {
                *p = over(scale(*s, u32::from(*c)), *p);
            }
        } else {
            for (p, s) in rows.iter_mut().zip(srcs) {
                *p = over_8(*s, *p);
            }
            for (p, s) in rest.iter_mut().zip(src_rest) {
                *p = over(*s, *p);
            }
        }
        return;
    }
    for (i, (p, s)) in row.iter_mut().zip(src).enumerate() {
        let s = cov.map_or(*s, |c| scale(*s, u32::from(c[i])));
        if s >> 24 != 0 {
            *p = mix(s, *p, mode);
        }
    }
}

fn mix(top: u32, below: u32, mode: BlendMode) -> u32 {
    let (at, ab) = (top >> 24, below >> 24);
    if ab == 0 {
        return top;
    }
    let part = |px: u32, i: u32| px >> (8 * i) & 255;
    // Colors on their own, without the opacity they are multiplied with.
    let plain = |px: u32, a: u32| [0, 1, 2].map(|i| (part(px, i) as f32 / a as f32).min(1.0));
    let mixed = if mode == BlendMode::Multiply {
        // The most common one needs no division.
        let c = [0, 1, 2].map(|i| (part(top, i) * part(below, i) + 127) / 255);
        c[0] | c[1] << 8 | c[2] << 16
    } else {
        let both = (at * ab) as f32 / 255.0;
        let c = blend(plain(below, ab), plain(top, at), mode).map(|v| (v.clamp(0.0, 1.0) * both + 0.5) as u32);
        c[0] | c[1] << 8 | c[2] << 16
    };
    let rest = scale(top, 255 - ab);
    let under = scale(below, 255 - at);
    let sum = |i: u32| (part(mixed, i) + part(rest, i) + part(under, i)).min(255) << (8 * i);
    let a = at + ab - (at * ab + 127) / 255;
    sum(0) | sum(1) | sum(2) | a << 24
}

fn blend(b: [f32; 3], s: [f32; 3], mode: BlendMode) -> [f32; 3] {
    use BlendMode::*;
    let hard = |b: f32, s: f32| if s <= 0.5 { b * 2.0 * s } else { b + (2.0 * s - 1.0) - b * (2.0 * s - 1.0) };
    let one = |b: f32, s: f32| match mode {
        Multiply => b * s,
        Screen => b + s - b * s,
        Overlay => hard(s, b),
        Darken => b.min(s),
        Lighten => b.max(s),
        ColorDodge => if b == 0.0 { 0.0 } else if s >= 1.0 { 1.0 } else { (b / (1.0 - s)).min(1.0) },
        ColorBurn => if b >= 1.0 { 1.0 } else if s <= 0.0 { 0.0 } else { 1.0 - ((1.0 - b) / s).min(1.0) },
        HardLight => hard(b, s),
        SoftLight => {
            if s <= 0.5 {
                b - (1.0 - 2.0 * s) * b * (1.0 - b)
            } else {
                let d = if b <= 0.25 { ((16.0 * b - 12.0) * b + 4.0) * b } else { b.sqrt() };
                b + (2.0 * s - 1.0) * (d - b)
            }
        }
        Difference => (b - s).abs(),
        Exclusion => b + s - 2.0 * b * s,
        _ => s,
    };
    match mode {
        Hue => with_light(with_range(s, range(b)), light(b)),
        Saturation => with_light(with_range(b, range(s)), light(b)),
        Color => with_light(s, light(b)),
        Luminosity => with_light(b, light(s)),
        _ => std::array::from_fn(|i| one(b[i], s[i])),
    }
}

fn light(c: [f32; 3]) -> f32 { 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2] }
fn least(c: [f32; 3]) -> f32 { c[0].min(c[1]).min(c[2]) }
fn most(c: [f32; 3]) -> f32 { c[0].max(c[1]).max(c[2]) }
fn range(c: [f32; 3]) -> f32 { most(c) - least(c) }

fn with_light(c: [f32; 3], l: f32) -> [f32; 3] {
    let d = l - light(c);
    let c = c.map(|v| v + d);
    let (n, x) = (least(c), most(c));
    if n < 0.0 {
        c.map(|v| l + (v - l) * l / (l - n))
    } else if x > 1.0 {
        c.map(|v| l + (v - l) * (1.0 - l) / (x - l))
    } else {
        c
    }
}

fn with_range(c: [f32; 3], s: f32) -> [f32; 3] {
    let (n, x) = (least(c), most(c));
    if x > n { c.map(|v| (v - n) * s / (x - n)) } else { [0.0; 3] }
}
