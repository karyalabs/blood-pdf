//! Packs a picture as a JPEG: baseline, with colors at half the width and height and the tables of the standard's annex K.

/// Each 8 by 8 block is written in this order.
const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22,
    15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];
/// Steps for brightness and for color, row by row.
const STEPS: [[u8; 64]; 2] = [
    [
        16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103,
        77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
    ],
    [
        17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99, 47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
        99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    ],
];
/// Huffman tables: how many codes there are of each length from 1 to 16, and what they stand for. First the means of the blocks, then the
/// rest, for brightness and for color.
const DC: [([u8; 16], &[u8]); 2] =
    [([0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0], &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]), ([0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0], &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11])];
const AC: [([u8; 16], &[u8]); 2] = [
    (
        [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d],
        &[
            0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42,
            0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35,
            0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67,
            0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98,
            0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7,
            0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4,
            0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
        ],
    ),
    (
        [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77],
        &[
            0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1,
            0xc1, 0x09, 0x23, 0x33, 0x52, 0xf0, 0x15, 0x62, 0x72, 0xd1, 0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26, 0x27, 0x28, 0x29, 0x2a,
            0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66,
            0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96,
            0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5,
            0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf2, 0xf3, 0xf4,
            0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
        ],
    ),
];

/// The code and its length for each symbol.
type Codes = [(u16, u8); 256];

fn codes((counts, symbols): &([u8; 16], &[u8])) -> Codes {
    let mut out = [(0, 0); 256];
    let (mut code, mut k) = (0u16, 0);
    for (i, n) in counts.iter().enumerate() {
        for _ in 0..*n {
            out[usize::from(symbols[k])] = (code, i as u8 + 1);
            code += 1;
            k += 1;
        }
        code <<= 1;
    }
    out
}

struct Bits {
    out: Vec<u8>,
    held: u32,
    count: u32,
}

impl Bits {
    fn put(&mut self, v: u16, n: u8) {
        self.held = self.held << n | u32::from(v);
        self.count += u32::from(n);
        while self.count >= 8 {
            let b = (self.held >> (self.count - 8)) as u8;
            self.out.push(b);
            if b == 0xff {
                self.out.push(0);
            }
            self.count -= 8;
        }
        self.held &= (1 << self.count) - 1;
    }

    /// Writes a number whose size goes with `before`, how many zeros came first.
    fn number(&mut self, codes: &Codes, before: u8, v: i32) {
        let size = (32 - v.unsigned_abs().leading_zeros()) as u8;
        let (code, n) = codes[usize::from(before << 4 | size)];
        self.put(code, n);
        self.put(((if v < 0 { v - 1 } else { v }) & ((1 << size) - 1)) as u16, size);
    }
}

/// The frequencies in a block, by a table of cosines.
fn frequencies(b: &[f32; 64], cos: &[[f32; 8]; 8]) -> [f32; 64] {
    let (mut half, mut out) = ([0.0; 64], [0.0; 64]);
    for y in 0..8 {
        for u in 0..8 {
            half[y * 8 + u] = (0..8).map(|x| b[y * 8 + x] * cos[u][x]).sum();
        }
    }
    for v in 0..8 {
        for u in 0..8 {
            out[v * 8 + u] = (0..8).map(|y| half[y * 8 + u] * cos[v][y]).sum();
        }
    }
    out
}

/// Packs `px`, which has red, green and blue for each of `w` by `h` pixels, or only gray. `quality` goes from 1 to 100. `None` for a size
/// that a JPEG cannot have.
pub fn packed(px: &[u8], w: usize, h: usize, quality: u32) -> Option<Vec<u8>> {
    let parts = px.len() / (w * h).max(1);
    if !(1..=65500).contains(&w) || !(1..=65500).contains(&h) || !(parts == 1 || parts == 3) {
        return None;
    }
    let colors = parts == 3;
    let scale = if quality < 50 { 5000 / quality.max(1) } else { 200 - quality.min(100) * 2 };
    let steps = STEPS.map(|t| t.map(|s| ((u32::from(s) * scale + 50) / 100).clamp(1, 255) as u8));
    let mut out = vec![0xff, 0xd8, 0xff, 0xe0, 0, 16, b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0];
    let used = if colors { 2 } else { 1 };
    for (i, t) in steps.iter().enumerate().take(used) {
        out.extend([0xff, 0xdb, 0, 67, i as u8]);
        out.extend(ZIGZAG.iter().map(|z| t[usize::from(*z)]));
    }
    let side = |n: usize| [(n >> 8) as u8, n as u8];
    out.extend([0xff, 0xc0, 0, 8 + 3 * parts as u8, 8]);
    out.extend(side(h));
    out.extend(side(w));
    out.push(parts as u8);
    out.extend_from_slice(if colors { &[1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1] } else { &[1, 0x11, 0] });
    for (class, tables) in [DC, AC].iter().enumerate() {
        for (i, (counts, symbols)) in tables.iter().enumerate().take(used) {
            out.extend([0xff, 0xc4]);
            out.extend(side(19 + symbols.len()));
            out.push((class as u8) << 4 | i as u8);
            out.extend(counts);
            out.extend(*symbols);
        }
    }
    out.extend([0xff, 0xda, 0, 6 + 2 * parts as u8, parts as u8]);
    out.extend_from_slice(if colors { &[1, 0, 2, 0x11, 3, 0x11] } else { &[1, 0] });
    out.extend([0, 63, 0]);

    let mut cos = [[0.0f32; 8]; 8];
    for (u, row) in cos.iter_mut().enumerate() {
        for (x, c) in row.iter_mut().enumerate() {
            let norm = if u == 0 { 0.125f32.sqrt() } else { 0.5 };
            *c = norm * ((2 * x + 1) as f32 * u as f32 * std::f32::consts::PI / 16.0).cos();
        }
    }
    let (dc, ac) = (DC.each_ref().map(codes), AC.each_ref().map(codes));
    let mut bits = Bits { out, held: 0, count: 0 };
    let mut last = [0i32; 3];
    let mut block = |b: &[f32; 64], part: usize| {
        let t = usize::from(part > 0);
        let f = frequencies(b, &cos);
        let q = |i: usize| (f[i] / f32::from(steps[t][i])).round() as i32;
        let mean = q(0);
        bits.number(&dc[t], 0, mean - last[part]);
        last[part] = mean;
        let mut zeros = 0u8;
        for z in &ZIGZAG[1..] {
            let v = q(usize::from(*z)).clamp(-1023, 1023);
            if v == 0 {
                zeros += 1;
                continue;
            }
            while zeros > 15 {
                let (code, n) = ac[t][0xf0];
                bits.put(code, n);
                zeros -= 16;
            }
            bits.number(&ac[t], zeros, v);
            zeros = 0;
        }
        if zeros > 0 {
            let (code, n) = ac[t][0];
            bits.put(code, n);
        }
    };
    let at = |x: usize, y: usize| (y.min(h - 1) * w + x.min(w - 1)) * parts;
    let step = if colors { 16 } else { 8 };
    for y0 in (0..h).step_by(step) {
        for x0 in (0..w).step_by(step) {
            if !colors {
                block(&std::array::from_fn(|i| f32::from(px[at(x0 + i % 8, y0 + i / 8)]) - 128.0), 0);
                continue;
            }
            let mut tints = [[0.0f32; 64]; 2];
            let mut light = [[0.0f32; 64]; 4];
            for y in 0..16 {
                for x in 0..16 {
                    let i = at(x0 + x, y0 + y);
                    let [r, g, b] = [px[i], px[i + 1], px[i + 2]].map(f32::from);
                    light[y / 8 * 2 + x / 8][y % 8 * 8 + x % 8] = 0.299 * r + 0.587 * g + 0.114 * b - 128.0;
                    let k = y / 2 * 8 + x / 2;
                    tints[0][k] += (-0.168_736 * r - 0.331_264 * g + 0.5 * b) / 4.0;
                    tints[1][k] += (0.5 * r - 0.418_688 * g - 0.081_312 * b) / 4.0;
                }
            }
            light.iter().for_each(|b| block(b, 0));
            block(&tints[0], 1);
            block(&tints[1], 2);
        }
    }
    bits.put(0x7f, 7);
    let mut out = bits.out;
    out.extend([0xff, 0xd9]);
    Some(out)
}
