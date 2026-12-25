// Draws one tile of 16 by 16 pixels from its list of commands. Each invocation has four pixels side by side. The sums on colors are
// those of render/blend.blood, so that a page looks the same whichever of the two draws it.

struct View {
    width: u32, height: u32, stride: u32, across: u32,
    scale: f32, x: f32, y: f32,
    // 1 when the page starts out blank rather than white.
    blank: u32,
}

@group(0) @binding(0) var<uniform> view: View;
// For each tile where its commands and its lines start.
@group(0) @binding(1) var<storage, read> tiles: array<vec2<u32>>;
@group(0) @binding(2) var<storage, read> commands: array<u32>;
@group(0) @binding(3) var<storage, read> lines: array<vec2<u32>>;
@group(0) @binding(4) var<storage, read> layers: array<u32>;
@group(0) @binding(5) var<storage, read> pixels: array<u32>;
@group(0) @binding(6) var<storage, read_write> out: array<u32>;

const DEPTH = 8;

fn scale_px(px: vec4<u32>, cov: vec4<u32>) -> vec4<u32> {
    let m = vec4(0x00ff00ffu);
    let half = vec4(0x00800080u);
    let rb = (px & m) * cov + half;
    let ag = ((px >> vec4(8u)) & m) * cov + half;
    return (((rb + ((rb >> vec4(8u)) & m)) >> vec4(8u)) & m) | ((ag + ((ag >> vec4(8u)) & m)) & vec4(0xff00ff00u));
}

fn over(top: vec4<u32>, below: vec4<u32>) -> vec4<u32> { return top + scale_px(below, 255u - (top >> vec4(24u))); }

fn mul255(a: vec4<u32>, b: vec4<u32>) -> vec4<u32> { return (a * b + 127u) / 255u; }

// How much of each of the four pixels from `x` on, in row `y` of the tile, the outline covers, 0 to 255.
fn covered(start: u32, count: u32, wound: i32, even_odd: bool, x: f32, y: f32) -> vec4<u32> {
    var area = vec4(f32(wound));
    let left = vec4(x, x + 1.0, x + 2.0, x + 3.0);
    for (var i = start; i < start + count; i++) {
        let line = lines[i];
        let p = vec2(f32(line.x & 0xffffu), f32(line.x >> 16u)) / 4096.0;
        let q = vec2(f32(line.y & 0xffffu), f32(line.y >> 16u)) / 4096.0;
        let a = clamp(p.y - y, 0.0, 1.0);
        let b = clamp(q.y - y, 0.0, 1.0);
        let dy = b - a;
        if dy != 0.0 {
            let slope = (q.x - p.x) / (q.y - p.y);
            let xa = p.x + (a + y - p.y) * slope;
            let xb = p.x + (b + y - p.y) * slope;
            let near = vec4(min(xa, xb)) - left;
            let hi = vec4(max(xa, xb)) - left;
            let lo = min(near, vec4(1.0)) - 1e-5;
            let m = min(hi, vec4(1.0));
            let c = max(m, vec4(0.0));
            let d = max(lo, vec4(0.0));
            let share = (m + 0.5 * (d * d - c * c) - lo) / (hi - lo);
            // For an upright line that would divide next to nothing by next to nothing.
            area += dy * select(share, clamp(1.0 - 0.5 * (near + hi), vec4(0.0), vec4(1.0)), hi - near < vec4(1e-3));
        }
        // A line that comes in or leaves at the left edge changes what lies left of the pixels below that.
        if (line.x & 0xffffu) == 0u { area -= clamp(y + 1.0 - p.y, 0.0, 1.0); }
        if (line.y & 0xffffu) == 0u { area += clamp(y + 1.0 - q.y, 0.0, 1.0); }
    }
    area = abs(area);
    if even_odd {
        area -= 2.0 * floor(area * 0.5);
        area = min(area, 2.0 - area);
    }
    return vec4<u32>(min(area, vec4(1.0)) * 255.0 + 0.5);
}

fn layer_px(n: u32, x: i32, y: i32) -> u32 {
    let w = i32(layers[n + 2u]);
    if x < 0 || y < 0 || x >= w || y >= i32(layers[n + 3u]) { return layers[n + 5u]; }
    return pixels[layers[n + 4u] + u32(y * w + x)];
}

// The pixels of layer `number` under the four from `at` on.
fn layer_at(number: u32, at: vec2<u32>) -> vec4<u32> {
    let n = (number - 1u) * 8u;
    let corner = vec2(i32(layers[n]), i32(layers[n + 1u]));
    var got: vec4<u32>;
    for (var i = 0u; i < 4u; i++) {
        if view.scale == 1.0 {
            let p = vec2<i32>(at) + vec2(i32(i), 0) + vec2(i32(view.x), i32(view.y)) - corner;
            got[i] = layer_px(n, p.x, p.y);
        } else {
            let p = (vec2<f32>(at) + vec2(f32(i) + 0.5, 0.5) + vec2(view.x, view.y)) / view.scale - vec2<f32>(corner) - 0.5;
            let base = floor(p);
            let f = p - base;
            let c = vec2<i32>(base);
            let top = mix(unpack4x8unorm(layer_px(n, c.x, c.y)), unpack4x8unorm(layer_px(n, c.x + 1, c.y)), f.x);
            let low = mix(unpack4x8unorm(layer_px(n, c.x, c.y + 1)), unpack4x8unorm(layer_px(n, c.x + 1, c.y + 1)), f.x);
            got[i] = pack4x8unorm(mix(top, low, f.y));
        }
    }
    return got;
}

fn clipped(n: u32, at: vec2<u32>) -> vec4<u32> {
    let r = vec4(bitcast<f32>(commands[n + 1u]), bitcast<f32>(commands[n + 2u]), bitcast<f32>(commands[n + 3u]), bitcast<f32>(commands[n + 4u]));
    let x = vec4(f32(at.x)) + vec4(0.0, 1.0, 2.0, 3.0);
    let y = f32(at.y);
    let across = max(min(x + 1.0, vec4(r.z)) - max(x, vec4(r.x)), vec4(0.0));
    let down = max(min(y + 1.0, r.w) - max(y, r.y), 0.0);
    return vec4<u32>(across * down * 255.0 + 0.5);
}

fn hard(b: i32, s: i32) -> i32 {
    if s < 128 { return (b * 2 * s + 127) / 255; }
    let t = 2 * s - 255;
    return b + t - (b * t + 127) / 255;
}

// One channel, 0 to 255, of the modes that treat each channel by itself. `b` is what lies below.
fn mixed(mode: u32, b: i32, s: i32) -> i32 {
    switch mode {
        case 1u: { return (b * s + 127) / 255; }
        case 2u: { return b + s - (b * s + 127) / 255; }
        case 3u: { return hard(s, b); }
        case 4u: { return min(b, s); }
        case 5u: { return max(b, s); }
        case 8u: { return hard(b, s); }
        case 10u: { return abs(b - s); }
        case 11u: { return b + s - (2 * b * s + 127) / 255; }
        default: { return s; }
    }
}

fn parts(px: u32) -> vec3<i32> { return vec3(i32(px & 255u), i32((px >> 8u) & 255u), i32((px >> 16u) & 255u)); }

fn plain(px: u32) -> vec3<i32> {
    let a = i32(px >> 24u);
    if a == 255 { return parts(px); }
    return min((parts(px) * 255 + a / 2) / a, vec3(255));
}

// `s` with its color blended with `b` below it.
fn blend(mode: u32, b: u32, s: u32) -> u32 {
    let sa = i32(s >> 24u);
    let ba = i32(b >> 24u);
    if sa == 0 || ba == 0 { return s; }
    let cs = plain(s);
    let cb = plain(b);
    let m = vec3(mixed(mode, cb.x, cs.x), mixed(mode, cb.y, cs.y), mixed(mode, cb.z, cs.z));
    let v = vec3<u32>((((255 - ba) * cs + ba * m + 127) / 255 * sa + 127) / 255);
    return (u32(sa) << 24u) | v.x | (v.y << 8u) | (v.z << 16u);
}

fn lum(c: vec3<f32>) -> f32 { return dot(c, vec3(77.0, 151.0, 28.0) / 256.0); }
fn most(c: vec3<f32>) -> f32 { return max(c.x, max(c.y, c.z)); }
fn least(c: vec3<f32>) -> f32 { return min(c.x, min(c.y, c.z)); }

fn to_sat(c: vec3<f32>, sat: f32) -> vec3<f32> {
    let low = least(c);
    let span = most(c) - low;
    return (c - low) * select(sat / max(span, 0.001), 0.0, span < 0.001);
}

fn to_lum(c: vec3<f32>, to: f32) -> vec3<f32> {
    let l = lum(c);
    // How far the color may go from gray before a channel leaves the range.
    let k = min(min(to / max(l - least(c), 0.00001), (1.0 - to) / max(most(c) - l, 0.00001)), 1.0);
    return clamp(to + (c - l) * k, vec3(0.0), vec3(1.0));
}

// The modes that divide, take a root or mix channels, which are worked out from 0 to 1.
fn is_fine(mode: u32) -> bool { return mode == 6u || mode == 7u || mode == 9u || mode >= 12u; }

fn fine(mode: u32, b: vec3<f32>, s: vec3<f32>) -> vec3<f32> {
    switch mode {
        case 6u: { return select(min(b / max(1.0 - s, vec3(0.001)), vec3(1.0)), vec3(0.0), b < vec3(0.001)); }
        case 7u: { return select(max(1.0 - (1.0 - b) / max(s, vec3(0.001)), vec3(0.0)), vec3(1.0), 1.0 - b < vec3(0.001)); }
        case 9u: {
            let twice = s + s - 1.0;
            let up = select(sqrt(b), ((16.0 * b - 12.0) * b + 4.0) * b, b <= vec3(0.25));
            return select(b + twice * (up - b), b + twice * b * (1.0 - b), s <= vec3(0.5));
        }
        case 12u: { return to_lum(to_sat(s, most(b) - least(b)), lum(b)); }
        case 13u: { return to_lum(to_sat(b, most(s) - least(s)), lum(b)); }
        case 14u: { return to_lum(s, lum(b)); }
        default: { return to_lum(b, lum(s)); }
    }
}

// `mix_fine` of blend.blood: `s` blended with the backdrop `b` and laid on `d`.
fn lay_fine(mode: u32, s: u32, b: u32, d: u32) -> u32 {
    let sa = f32(s >> 24u);
    let ba = f32(b >> 24u);
    let sp = vec3<f32>(parts(s));
    let m = fine(mode, vec3<f32>(parts(b)) / max(ba, 1.0), sp / max(sa, 1.0));
    let v = sp * (1.0 - ba / 255.0) + sa * ba / 255.0 * m + vec3<f32>(parts(d)) * (1.0 - sa / 255.0);
    let alpha = (s >> 24u) + ((d >> 24u) * (255u - (s >> 24u)) + 127u) / 255u;
    let o = min(vec3<u32>(v + 0.5), vec3(alpha));
    return (alpha << 24u) | o.x | (o.y << 8u) | (o.z << 16u);
}

fn lay(mode: u32, src: vec4<u32>, dst: vec4<u32>, under: vec4<u32>) -> vec4<u32> {
    var s = src;
    if mode != 0u {
        let below = over(dst, under);
        if is_fine(mode) {
            for (var i = 0u; i < 4u; i++) { s[i] = lay_fine(mode, src[i], below[i], dst[i]); }
            return s;
        }
        for (var i = 0u; i < 4u; i++) { s[i] = blend(mode, below[i], src[i]); }
    }
    return over(s, dst);
}

@compute @workgroup_size(4, 16)
fn main(@builtin(workgroup_id) tile: vec3<u32>, @builtin(local_invocation_id) local: vec3<u32>) {
    let at = vec2(tile.x * 16u + local.x * 4u, tile.y * 16u + local.y);
    if at.x >= view.width || at.y >= view.height { return; }
    let x = f32(local.x * 4u);
    let y = f32(local.y);
    let place = tiles[tile.y * view.across + tile.x];
    var n = place.x;
    var dst = vec4(select(0xffffffffu, 0u, view.blank == 1u));
    var under = vec4(0u);
    var clip = vec4(255u);
    var held: array<vec4<u32>, DEPTH>;
    var held_under: array<vec4<u32>, DEPTH>;
    var depth = 0u;
    loop {
        let op = commands[n];
        let odd = (op & 0x100u) != 0u;
        switch op & 0xffu {
            // An opaque or see-through color over the whole tile.
            case 1u: { dst = over(vec4(commands[n + 1u]), dst); n += 2u; }
            // A color inside an outline.
            case 2u: {
                let cov = covered(place.y + commands[n + 1u], commands[n + 2u], bitcast<i32>(commands[n + 3u]), odd, x, y);
                if any(cov != vec4(0u)) { dst = over(scale_px(vec4(commands[n + 4u]), cov), dst); }
                n += 5u;
            }
            // Anything else that is painted.
            case 3u: {
                var cov = covered(place.y + commands[n + 1u], commands[n + 2u], bitcast<i32>(commands[n + 3u]), odd, x, y);
                if (op & 0x200u) != 0u { cov = mul255(cov, clip); }
                if any(cov != vec4(0u)) {
                    let how = commands[n + 5u];
                    cov = mul255(cov, vec4(how & 255u));
                    var color = vec4(commands[n + 4u]);
                    if commands[n + 6u] != 0u { color = layer_at(commands[n + 6u], at); }
                    if commands[n + 7u] != 0u { cov = mul255(cov, layer_at(commands[n + 7u], at) & vec4(255u)); }
                    dst = lay(how >> 8u, scale_px(color, cov), dst, under);
                }
                n += 8u;
            }
            // The clip for what follows: bit 9 starts a new one, else it is cut further.
            case 4u: {
                let cov = covered(place.y + commands[n + 1u], commands[n + 2u], bitcast<i32>(commands[n + 3u]), odd, x, y);
                if (op & 0x200u) != 0u { clip = cov; } else { clip = mul255(clip, cov); }
                n += 5u;
            }
            case 5u: {
                let cov = clipped(n, at);
                if (op & 0x200u) != 0u { clip = cov; } else { clip = mul255(clip, cov); }
                n += 5u;
            }
            // A group begins; bit 8 lets what is below it take part in its blending.
            case 6u: {
                held[depth] = dst;
                held_under[depth] = under;
                depth += 1u;
                if odd { under = over(dst, under); } else { under = vec4(0u); }
                dst = vec4(0u);
                n += 1u;
            }
            case 7u: {
                depth -= 1u;
                let how = commands[n + 1u];
                var cov = vec4(how & 255u);
                if commands[n + 2u] != 0u { cov = mul255(cov, layer_at(commands[n + 2u], at) & vec4(255u)); }
                under = held_under[depth];
                dst = lay(how >> 8u, scale_px(dst, cov), held[depth], under);
                n += 3u;
            }
            default: { break; }
        }
        if (op & 0xffu) == 0u { break; }
    }
    if view.blank == 1u { dst = over(dst, vec4(0xffffffffu)); }
    let to = at.y * view.stride + at.x;
    for (var i = 0u; i < 4u; i++) { if at.x + i < view.width { out[to + i] = dst[i]; } }
}
