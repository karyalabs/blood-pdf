//! A page as `Document::record` gives it: shapes made of straight lines, in the order they are painted.

use std::ops::Range;

/// A page ready to be drawn at any size and place.
pub struct Recording {
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// The page starts out blank rather than white.
    pub(crate) blank: bool,
    pub(crate) points: Vec<[f32; 2]>,
    pub(crate) ends: Vec<u32>,
    pub(crate) paths: Vec<Path>,
    pub(crate) clips: Vec<Clip>,
    pub(crate) ops: Vec<Op>,
    pub(crate) layers: Vec<u32>,
    pub(crate) pixels: Vec<u32>,
}

pub(crate) struct Path {
    pub first: usize,
    /// Its part of `ends`.
    pub outlines: Range<usize>,
    /// Left, top, right, bottom.
    pub area: [f32; 4],
}

/// Clips are numbered from 1; `around` is the one this one cuts further, or 0.
pub(crate) enum Clip {
    Rect { around: u32, edges: [f32; 4] },
    Path { around: u32, path: u32, even_odd: bool },
}

/// `how` is the opacity, and from bit 8 on the blend mode. Layers and masks are numbered from 1, and 0 is none.
pub(crate) enum Op {
    Fill { path: u32, even_odd: bool, color: u32, how: u32, clip: u32, layer: u32, mask: u32, x: f32, y: f32 },
    Layer { how: u32, clip: u32, layer: u32, mask: u32 },
    Push { behind: bool },
    Pop { area: [f32; 4], how: u32, mask: u32 },
}

const MAGIC: u32 = 0x3252_4450;
/// Coordinates past this are cut off, so that sums on them stay finite.
const FAR: f32 = 1.0e7;

impl Recording {
    /// Reads what `Document::record` gave. `None` if it is not laid out right, or nests groups deeper than the shader can.
    pub fn new(words: &[u32]) -> Option<Self> {
        let (head, mut rest) = words.split_at_checked(11)?;
        if head[0] != MAGIC { return None; }
        let mut take = |n: u32| {
            let (part, after) = rest.split_at_checked(n as usize)?;
            rest = after;
            Some(part)
        };
        let (points, ends, paths) = (take(head[4])?, take(head[5])?, take(head[6])?);
        let (clips, layers, ops, pixels) = (take(head[7])?, take(head[8])?, take(head[9])?, take(head[10])?);
        let near = |v: u32| { let v = f32::from_bits(v); if v.is_nan() { 0.0 } else { v.clamp(-FAR, FAR) } };
        let points: Vec<[f32; 2]> = points.chunks_exact(2).map(|p| [near(p[0]), near(p[1])]).collect();
        // Outlines follow each other through all of the points.
        if !ends.is_sorted() || ends.last().is_some_and(|&n| n as usize > points.len()) { return None; }
        let starts = paths.chunks_exact(2).map(|p| p[1] as usize).skip(1).chain([ends.len()]);
        let paths: Option<Vec<Path>> = paths.chunks_exact(2).zip(starts).map(|(p, end)| {
            let (first, outlines) = (p[0] as usize, p[1] as usize..end);
            let last = ends.get(outlines.clone())?.last().map_or(first, |&n| n as usize);
            let mut area = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for &[x, y] in points.get(first..last)? { area = [area[0].min(x), area[1].min(y), area[2].max(x), area[3].max(y)]; }
            Some(Path { first, outlines, area })
        }).collect();
        let paths = paths?;
        let count = layers.len() as u32 / 8;
        let whole = layers.chunks_exact(8).all(|l| u64::from(l[4]) + u64::from(l[2]) * u64::from(l[3]) <= pixels.len() as u64);
        if !whole { return None; }
        let clips: Option<Vec<Clip>> = clips.chunks_exact(8).enumerate().map(|(i, c)| {
            // Each clip comes after the ones around it, so following them ends.
            if c[0] as usize > i || c[1] == 0 && c[2] as usize >= paths.len() { return None; }
            Some(if c[1] == 1 { Clip::Rect { around: c[0], edges: [near(c[4]), near(c[5]), near(c[6]), near(c[7])] } } else { Clip::Path { around: c[0], path: c[2], even_odd: c[3] == 1 } })
        }).collect();
        let clips = clips?;
        let mut depth = 0;
        let mut out = Vec::with_capacity(ops.len() / 10);
        for o in ops.chunks_exact(10) {
            let known = |clip: u32, layer: u32, mask: u32| clip as usize <= clips.len() && layer <= count && mask <= count;
            out.push(match o[0] {
                1 if (o[1] as usize) < paths.len() && known(o[5], o[6], o[7]) => {
                    Op::Fill { path: o[1], even_odd: o[2] == 1, color: o[3], how: o[4], clip: o[5], layer: o[6], mask: o[7], x: near(o[8]), y: near(o[9]) }
                }
                2 if o[6] > 0 && known(o[5], o[6], o[7]) => Op::Layer { how: o[4], clip: o[5], layer: o[6], mask: o[7] },
                3 if depth < crate::tiles::DEPTH => { depth += 1; Op::Push { behind: o[5] == 1 } }
                4 if depth > 0 && known(0, 0, o[7]) => {
                    depth -= 1;
                    Op::Pop { area: [o[1] as f32, o[2] as f32, o[3] as f32, o[5] as f32], how: o[4], mask: o[7] }
                }
                _ => return None,
            });
        }
        if depth > 0 { return None; }
        Some(Self { width: head[1], height: head[2], blank: head[3] == 1, points, ends: ends.to_vec(), paths, clips, ops: out, layers: layers.to_vec(), pixels: pixels.to_vec() })
    }

    /// The size in pixels it was recorded at.
    pub fn size(&self) -> (u32, u32) { (self.width, self.height) }

    /// How many shapes and points it has.
    pub fn counts(&self) -> (usize, usize) { (self.ops.len(), self.points.len()) }

    /// x, y, width and height of layer `n`.
    pub(crate) fn layer_box(&self, n: u32) -> [f32; 4] {
        let l = &self.layers[(n as usize - 1) * 8..];
        [l[0] as f32, l[1] as f32, l[2] as f32, l[3] as f32]
    }
}
