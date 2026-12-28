//! Arithmetic on premultiplied pixels, four bytes in a `u32` with red lowest, as in `render/blend.blood`.

/// `px` times `cov` / 255, rounded.
#[inline(always)]
pub fn scale(px: u32, cov: u32) -> u32 {
    let rb = (px & 0x00ff_00ff).wrapping_mul(cov).wrapping_add(0x0080_0080);
    let ag = ((px >> 8) & 0x00ff_00ff).wrapping_mul(cov).wrapping_add(0x0080_0080);
    ((rb.wrapping_add((rb >> 8) & 0x00ff_00ff) >> 8) & 0x00ff_00ff) | (ag.wrapping_add((ag >> 8) & 0x00ff_00ff) & 0xff00_ff00)
}

/// `top` laid over `below`.
#[inline(always)]
pub fn over(top: u32, below: u32) -> u32 {
    top.wrapping_add(scale(below, 255 - (top >> 24)))
}

pub type V8 = [u32; 8];

/// `scale` for 8 pixels, each with its own share.
#[inline(always)]
pub fn scale_8(px: V8, cov: V8) -> V8 {
    let mut out = [0; 8];
    for i in 0..8 {
        out[i] = scale(px[i], cov[i]);
    }
    out
}

/// Eight bytes, each in a lane of its own.
#[inline(always)]
pub fn lanes(c: &[u8; 8]) -> V8 {
    let mut out = [0; 8];
    for i in 0..8 {
        out[i] = u32::from(c[i]);
    }
    out
}

#[inline(always)]
pub fn over_8(top: V8, below: V8) -> V8 {
    let mut out = [0; 8];
    for i in 0..8 {
        out[i] = top[i].wrapping_add(scale(below[i], 255 - (top[i] >> 24)));
    }
    out
}

pub fn premultiply(c: [u8; 4]) -> u32 {
    let a = u32::from(c[3]);
    (scale(u32::from_le_bytes([c[0], c[1], c[2], 0]), a) & 0x00ff_ffff) | a << 24
}

/// Lays `src` over all of `row`.
#[inline]
pub fn lay_span(row: &mut [u32], src: u32) {
    let inv = 255 - (src >> 24);
    if inv == 0 {
        row.fill(src);
        return;
    }
    for p in row {
        *p = src.wrapping_add(scale(*p, inv));
    }
}

/// Lays `color` on `row` where `cov` lets it show.
#[inline]
pub fn lay_cov(row: &mut [u32], cov: &[u8], color: u32) {
    let (rows, rest) = row.as_chunks_mut::<8>();
    let (covs, cov_rest) = cov.as_chunks::<8>();
    let all = [color; 8];
    for (p, c) in rows.iter_mut().zip(covs) {
        let bits = u64::from_le_bytes(*c);
        if bits == 0 {
            continue;
        }
        let s = if bits == u64::MAX { all } else { scale_8(all, lanes(c)) };
        *p = over_8(s, *p);
    }
    for (p, c) in rest.iter_mut().zip(cov_rest) {
        *p = over(scale(color, u32::from(*c)), *p);
    }
}

/// `share` / 256 of the way from `a` to `b`. Two equal pixels stay as they are.
#[inline(always)]
pub fn between(a: u32, b: u32, share: u32) -> u32 {
    const M: u32 = 0x00ff_00ff;
    let rb = (a & M) * (256 - share) + (b & M) * share + 0x0080_0080;
    let ag = (a >> 8 & M) * (256 - share) + (b >> 8 & M) * share + 0x0080_0080;
    (rb >> 8 & M) | (ag & !M)
}
