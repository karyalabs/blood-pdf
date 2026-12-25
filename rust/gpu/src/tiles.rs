//! Sorts the shapes of a recording into tiles of 16 by 16 pixels. For each tile this gives the commands `fine.wgsl` runs: only the
//! shapes that touch it, and of those only the lines inside it. What an opaque shape hides is left out.

use crate::recording::{Clip, Op, Recording};

pub(crate) const TILE: f32 = 16.0;
/// Groups inside each other that the shader has room for.
pub(crate) const DEPTH: usize = 8;

/// What part of the page to draw: a point of the recording times `scale`, less `x` and `y`, is a pixel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub scale: f32,
    pub x: f32,
    pub y: f32,
    pub width: u32,
    pub height: u32,
}

/// What a shape does in a tile: `count` lines from `start` on cut it, or with none it fills the tile. `wound` is the winding
/// number of the tile's top left corner.
#[derive(Clone, Copy, Default)]
struct Part {
    tile: u32,
    start: u32,
    count: u32,
    wound: i32,
}

/// One horizontal slice of the view, some rows of tiles tall, with everything needed to fill it. Slices are independent, so each
/// can have its own thread. The buffers are kept from frame to frame.
#[derive(Default)]
pub(crate) struct Band {
    /// Tiles across, and the first row and the one after the last.
    across: usize,
    rows: (usize, usize),
    pub commands: Vec<Vec<u32>>,
    pub lines: Vec<[u32; 2]>,
    /// One past the clip the shader has at hand in each tile, and how many groups are open there.
    clip_now: Vec<u32>,
    depth: Vec<u8>,
    // For the outline at hand, by tile: lines, and the change of the winding number from the tile before.
    counts: Vec<u32>,
    turns: Vec<i32>,
    /// The first and last column of each row that has any of these.
    spans: Vec<(usize, usize)>,
    pieces: Vec<(u32, [u32; 2])>,
    parts: Vec<Part>,
    clips: Vec<Option<ClipTiles>>,
    groups: Vec<bool>,
}

/// A clip path over the tiles of its box; `None` where it hides all.
struct ClipTiles {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    parts: Vec<Option<Part>>,
}

/// Which tile `v` is in, rounded down. `f32::floor` is a call into a library on some processors.
#[inline]
fn row_of(v: f32) -> i32 {
    let t = v * (1.0 / TILE);
    let whole = t as i32;
    whole - i32::from(whole as f32 > t)
}

/// A place in a tile, in 4096ths of a pixel. 0 across is kept for lines that cross the tile's left edge.
#[inline]
fn pack(x: f32, y: f32) -> u32 {
    let unit = |v: f32| (v * 4096.0) as u32;
    unit(x).clamp(1, 65535) | (unit(y.max(0.0)).min(65535) << 16)
}

fn at_edge(y: f32) -> u32 { ((y.max(0.0) * 4096.0) as u32).min(65535) << 16 }

fn scale_px(px: u32, by: u32) -> u32 {
    let m = 0x00ff_00ff;
    let rb = (px & m) * by + 0x0080_0080;
    let ag = ((px >> 8) & m) * by + 0x0080_0080;
    (((rb + ((rb >> 8) & m)) >> 8) & m) | (ag.wrapping_add((ag >> 8) & m) & 0xff00_ff00)
}

impl Band {
    /// Fills this slice, `rows` of tiles, for `view`.
    pub fn fill(&mut self, page: &Recording, view: View, rows: (usize, usize)) {
        self.across = (view.width as usize).div_ceil(16);
        self.rows = rows;
        let n = self.across * (rows.1 - rows.0);
        self.commands.resize_with(n, Vec::new);
        self.commands.iter_mut().for_each(Vec::clear);
        self.lines.clear();
        self.clip_now.clear();
        self.clip_now.resize(n, 0);
        self.depth.clear();
        self.depth.resize(n, 0);
        self.counts.resize(n, 0);
        self.turns.resize(n, 0);
        self.spans.clear();
        self.spans.resize(rows.1 - rows.0, (usize::MAX, 0));
        self.clips.clear();
        self.clips.resize_with(page.clips.len(), || None);
        self.groups.clear();
        for op in &page.ops {
            match *op {
                Op::Fill { path, even_odd, color, how, clip, layer, mask, x, y } => {
                    if !self.trace(page, path, even_odd, view, (x, y)) { continue; }
                    let parts = std::mem::take(&mut self.parts);
                    for &part in &parts { self.paint(page, view, part, even_odd, [color, how, layer, mask], clip); }
                    self.parts = parts;
                }
                Op::Layer { how, clip, layer, mask } => {
                    let [x, y, w, h] = page.layer_box(layer);
                    let Some((x0, y0, x1, y1)) = self.tiles_in(view, [x, y, x + w, y + h]) else { continue };
                    for row in y0..y1 {
                        for column in x0..x1 {
                            let part = Part { tile: self.tile(row, column) as u32, start: 0, count: 0, wound: 1 };
                            self.paint(page, view, part, false, [0, how, layer, mask], clip);
                        }
                    }
                }
                Op::Push { behind } => self.groups.push(behind),
                Op::Pop { area, how, mask } => {
                    let open = self.groups.len() as u8;
                    self.groups.pop();
                    let Some((x0, y0, x1, y1)) = self.tiles_in(view, area) else { continue };
                    for row in y0..y1 {
                        for column in x0..x1 {
                            let tile = self.tile(row, column);
                            // Nothing was painted here since the group began.
                            if self.depth[tile] < open { continue; }
                            self.depth[tile] -= 1;
                            self.commands[tile].extend([7, how, mask]);
                        }
                    }
                }
            }
        }
    }

    fn tile(&self, row: usize, column: usize) -> usize { (row - self.rows.0) * self.across + column }

    /// The columns and rows of this slice that the box `b` of the recording touches.
    fn tiles_in(&self, view: View, b: [f32; 4]) -> Option<(usize, usize, usize, usize)> {
        let (x0, y0) = (b[0] * view.scale - view.x, b[1] * view.scale - view.y);
        let (x1, y1) = (b[2] * view.scale - view.x, b[3] * view.scale - view.y);
        let low = |v: f32, least: usize| (row_of(v).max(0) as usize).max(least);
        let high = |v: f32, most: usize| ((v / TILE).ceil().max(0.0) as usize).min(most);
        let all = (low(x0, 0), low(y0, self.rows.0), high(x1, self.across), high(y1, self.rows.1));
        (all.0 < all.2 && all.1 < all.3).then_some(all)
    }

    /// Adds the command that paints `part`, with what it needs before it.
    fn paint(&mut self, page: &Recording, view: View, part: Part, even_odd: bool, [color, how, layer, mask]: [u32; 4], clip: u32) {
        let tile = part.tile as usize;
        let Some(cut) = self.set_clip(page, view, tile, clip) else { return };
        let plain = !cut && how < 256 && layer == 0 && mask == 0;
        let odd = u32::from(even_odd) << 8;
        if plain && part.count == 0 && how == 255 && self.groups.is_empty() {
            // It hides everything so far.
            self.commands[tile].clear();
            self.clip_now[tile] = 0;
        }
        while usize::from(self.depth[tile]) < self.groups.len() {
            let behind = self.groups[usize::from(self.depth[tile])];
            self.commands[tile].push(6 | u32::from(behind) << 8);
            self.depth[tile] += 1;
        }
        let to = &mut self.commands[tile];
        if !plain {
            to.extend([3 | odd | u32::from(cut) << 9, part.start, part.count, part.wound as u32, color, how, layer, mask]);
            return;
        }
        let color = if how == 255 { color } else { scale_px(color, how) };
        if part.count == 0 { to.extend([1, color]) } else { to.extend([2 | odd, part.start, part.count, part.wound as u32, color]) }
    }

    /// Makes `clip` the one in force in `tile`. `None` when it hides the whole tile, and false when it hides nothing of it.
    fn set_clip(&mut self, page: &Recording, view: View, tile: usize, clip: u32) -> Option<bool> {
        if clip == 0 { return Some(false); }
        let (row, column) = (tile / self.across + self.rows.0, tile % self.across);
        // Most clips have one or two others around them.
        let mut cuts = [[0u32; 5]; 16];
        let mut n = 0;
        let mut next = clip;
        while next > 0 {
            let this = next as usize - 1;
            let command = match page.clips[this] {
                Clip::Rect { around, edges } => {
                    next = around;
                    let e = [edges[0] * view.scale - view.x, edges[1] * view.scale - view.y, edges[2] * view.scale - view.x, edges[3] * view.scale - view.y];
                    let (x, y) = (column as f32 * TILE, row as f32 * TILE);
                    if e[0] >= x + TILE || e[1] >= y + TILE || e[2] <= x || e[3] <= y { return None; }
                    if e[0] <= x && e[1] <= y && e[2] >= x + TILE && e[3] >= y + TILE { continue; }
                    [5, e[0].to_bits(), e[1].to_bits(), e[2].to_bits(), e[3].to_bits()]
                }
                Clip::Path { around, path, even_odd } => {
                    next = around;
                    if self.clips[this].is_none() { self.clips[this] = Some(self.clip_tiles(page, view, path, even_odd)); }
                    let c = self.clips[this].as_ref()?;
                    if row < c.y0 || row >= c.y1 || column < c.x0 || column >= c.x1 { return None; }
                    let part = c.parts[(row - c.y0) * (c.x1 - c.x0) + column - c.x0]?;
                    if part.count == 0 { continue; }
                    [4 | u32::from(even_odd) << 8, part.start, part.count, part.wound as u32, 0]
                }
            };
            // More than this many outlines through one tile are not worth telling apart.
            if n < cuts.len() { cuts[n] = command; n += 1; }
        }
        if n == 0 { return Some(false); }
        if self.clip_now[tile] != clip {
            self.clip_now[tile] = clip;
            cuts[0][0] |= 0x200;
            for c in &cuts[..n] { self.commands[tile].extend(c); }
        }
        Some(true)
    }

    fn clip_tiles(&mut self, page: &Recording, view: View, path: u32, even_odd: bool) -> ClipTiles {
        let held = std::mem::take(&mut self.parts);
        self.trace(page, path, even_odd, view, (0.0, 0.0));
        let parts = std::mem::replace(&mut self.parts, held);
        let mut c = ClipTiles { x0: usize::MAX, y0: usize::MAX, x1: 0, y1: 0, parts: Vec::new() };
        let place = |p: &Part| (p.tile as usize % self.across, p.tile as usize / self.across + self.rows.0);
        for p in &parts {
            let (x, y) = place(p);
            c = ClipTiles { x0: c.x0.min(x), y0: c.y0.min(y), x1: c.x1.max(x + 1), y1: c.y1.max(y + 1), parts: c.parts };
        }
        if parts.is_empty() { return c; }
        c.parts.resize((c.x1 - c.x0) * (c.y1 - c.y0), None);
        for p in &parts {
            let (x, y) = place(p);
            c.parts[(y - c.y0) * (c.x1 - c.x0) + x - c.x0] = Some(*p);
        }
        c
    }

    /// Puts into `self.parts` what the outlines of `path`, moved by `by`, do in this slice. False when that is nothing.
    fn trace(&mut self, page: &Recording, path: u32, even_odd: bool, view: View, by: (f32, f32)) -> bool {
        self.parts.clear();
        let shape = &page.paths[path as usize];
        let (k, dx, dy) = (view.scale, by.0 * view.scale - view.x, by.1 * view.scale - view.y);
        let (top, bottom) = (self.rows.0 as f32 * TILE, self.rows.1 as f32 * TILE);
        let b = shape.area;
        if b[3] * k + dy < top || b[1] * k + dy >= bottom || b[2] * k + dx < 0.0 || b[0] * k + dx >= self.across as f32 * TILE { return false; }
        self.pieces.clear();
        let mut from = shape.first;
        for &end in &page.ends[shape.outlines.clone()] {
            let points = &page.points[from..end as usize];
            from = end as usize;
            let Some(&[x, y]) = points.last() else { continue };
            let mut last = [x * k + dx, y * k + dy];
            for &[x, y] in points {
                let next = [x * k + dx, y * k + dy];
                self.line(last, next, top, bottom);
                last = next;
            }
        }
        self.gather(even_odd);
        !self.parts.is_empty()
    }

    #[inline]
    fn note(&mut self, row: usize, column: usize, line: [u32; 2]) {
        let tile = row * self.across + column;
        self.counts[tile] += 1;
        self.pieces.push((tile as u32, line));
        self.reach(row, column);
    }

    #[inline]
    fn reach(&mut self, row: usize, column: usize) {
        let s = &mut self.spans[row];
        *s = (s.0.min(column), s.1.max(column));
    }

    /// Changes the winding number by `by` for the tiles of `row` from `column` on.
    fn turn(&mut self, row: usize, column: i32, by: i32) {
        let column = column.max(0) as usize;
        if column >= self.across { return; }
        self.turns[row * self.across + column] += by;
        self.reach(row, column);
    }

    /// Cuts the line from `a` to `b` at the edges of tiles. Rows are counted from the slice's first.
    ///
    /// The winding number of a tile's corner counts the lines left of it that reach it from above, those that end there too. Whatever
    /// crosses the tile's left edge below is noted with the tile, and the shader takes it from there.
    fn line(&mut self, a: [f32; 2], b: [f32; 2], top: f32, bottom: f32) {
        // Most lines are short and stay in one tile.
        let (column, row) = (row_of(a[0]), row_of(a[1]));
        if column == row_of(b[0]) && row == row_of(b[1]) {
            let inside = (0..self.across as i32).contains(&column) && (self.rows.0 as i32..self.rows.1 as i32).contains(&row);
            if inside && a[1] != b[1] {
                let (x, y) = (column as f32 * TILE, row as f32 * TILE);
                self.note(row as usize - self.rows.0, column as usize, [pack(a[0] - x, a[1] - y), pack(b[0] - x, b[1] - y)]);
            }
            return;
        }
        let down = if b[1] > a[1] { 1 } else { -1 };
        let ([x0, y0], [x1, y1]) = if down == 1 { (a, b) } else { (b, a) };
        if y1 < top || y0 >= bottom || x0.min(x1) >= self.across as f32 * TILE { return; }
        if y0 == y1 { return self.flat(a, b, top); }
        let slope = (x1 - x0) / (y1 - y0);
        let (least, most) = (x0.min(x1), x0.max(x1));
        let x_at = |y: f32| (x0 + (y - y0) * slope).clamp(least, most);
        let mut row = row_of(y0.max(top) - top) as usize;
        let rows = self.rows.1 - self.rows.0;
        let mut edge = top + row as f32 * TILE;
        let mut xa = if y0 < edge { x_at(edge) } else { x0 };
        while row < rows && edge < y1 {
            let below = edge + TILE;
            if y0 < edge { self.turn(row, row_of(xa) + 1, down); }
            let xb = if y1 <= below { x1 } else { x_at(below) };
            let (ya, yb) = (y0.max(edge) - edge, y1.min(below) - edge);
            if xa.min(xb) < self.across as f32 * TILE && xa.max(xb) >= 0.0 { self.piece(row, xa, ya, xb, yb, down); }
            xa = xb;
            edge = below;
            row += 1;
        }
        // It ends on the edge of a row, which it does not enter.
        if row < rows && edge == y1 && y0 < edge { self.turn(row, row_of(x1) + 1, down); }
    }

    /// Notes the part of a line in one row, from (`xa`, `ya`) down to (`xb`, `yb`) as counted from the row's top.
    fn piece(&mut self, row: usize, xa: f32, ya: f32, xb: f32, yb: f32, down: i32) {
        let (first, last) = (row_of(xa.min(xb)), row_of(xa.max(xb)));
        // `note` wants the end the outline comes from first.
        let order = |p: u32, q: u32, along: bool| if along { [p, q] } else { [q, p] };
        if first == last {
            let x = first as f32 * TILE;
            return self.note(row, first as usize, order(pack(xa - x, ya), pack(xb - x, yb), down == 1));
        }
        let rightward = xb > xa;
        let ((xl, yl), (xr, yr)) = if rightward { ((xa, ya), (xb, yb)) } else { ((xb, yb), (xa, ya)) };
        let slope = (yr - yl) / (xr - xl);
        let y_at = |x: f32| (yl + (x - xl) * slope).clamp(ya, yb);
        for column in first.max(0)..=last.min(self.across as i32 - 1) {
            let x = column as f32 * TILE;
            let p = if column == first { pack(xl - x, yl) } else { at_edge(y_at(x)) };
            let q = if column == last { pack(xr - x, yr) } else { pack(TILE, y_at(x + TILE)) };
            self.note(row, column as usize, order(p, q, rightward == (down == 1)));
        }
    }

    /// Notes a level line. It covers nothing, and only matters where it crosses the left edges of tiles.
    fn flat(&mut self, a: [f32; 2], b: [f32; 2], top: f32) {
        let row = row_of(a[1] - top) as usize;
        let y = a[1] - top - row as f32 * TILE;
        let (first, last) = (row_of(a[0].min(b[0])), row_of(a[0].max(b[0])));
        let rightward = b[0] > a[0];
        for column in (first + 1).max(0)..=last.min(self.across as i32 - 1) {
            if y == 0.0 {
                let by = if rightward { -1 } else { 1 };
                self.turn(row, column, by);
                self.turn(row, column + 1, -by);
            } else {
                let (p, q) = (at_edge(y), pack(1.0, y));
                self.note(row, column as usize, if rightward { [p, q] } else { [q, p] });
            }
        }
    }

    /// Turns the lines of the outline at hand into parts, and clears what was noted for it.
    fn gather(&mut self, even_odd: bool) {
        let base = self.lines.len() as u32;
        let mut start = base;
        for row in 0..self.spans.len() {
            let (first, last) = std::mem::replace(&mut self.spans[row], (usize::MAX, 0));
            if first == usize::MAX { continue; }
            let mut wound = 0;
            for column in first..self.across {
                let tile = row * self.across + column;
                wound += std::mem::take(&mut self.turns[tile]);
                let count = self.counts[tile];
                if count > 0 {
                    self.parts.push(Part { tile: tile as u32, start, count, wound });
                    // From here on it says where the tile's next line goes.
                    self.counts[tile] = start;
                    start += count;
                } else if if even_odd { wound & 1 != 0 } else { wound != 0 } {
                    self.parts.push(Part { tile: tile as u32, start: 0, count: 0, wound });
                } else if column > last { break; }
            }
        }
        self.lines.resize(start as usize, [0; 2]);
        for &(tile, line) in &self.pieces {
            let to = &mut self.counts[tile as usize];
            self.lines[*to as usize] = line;
            *to += 1;
        }
        for part in &self.parts { self.counts[part.tile as usize] = 0; }
    }
}
