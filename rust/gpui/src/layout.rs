//! Where pages sit, in device pixels so that tiles land on the pixel grid. They sit in rows of one or two, and the rows in one
//! scrolling column. Shown one row at a time, each row has a stretch of the column to itself, at least as high as the view.

use blood_pdf::{Destination, Fit as Shown, Rect};

const GAP: f64 = 12.0;
/// Between two pages of a row.
const SEAM: f64 = 4.0;
const MIN_ZOOM: f64 = 0.1;
const MAX_ZOOM: f64 = 16.0;
const ZOOM_STEPS: [f64; 17] = [0.1, 0.25, 0.5, 0.67, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0];
pub const TILE: u32 = 512;

/// What the zoom follows as the view changes size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// The zoom was set by hand and stays.
    Free,
    /// The widest page is as wide as the view.
    Width,
    /// The largest page fits in the view whole.
    Page,
}

/// How many pages lie side by side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Across {
    #[default]
    One,
    Two,
    /// Two, with the first page alone, as in a book with a cover.
    Book,
}

/// The way pages follow each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Flow {
    pub across: Across,
    /// One row at a time, and not all of them in a column.
    pub paged: bool,
    /// The first page of a pair is on the right.
    pub right_to_left: bool,
}

/// One tile of a page at one scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TileKey {
    pub page: usize,
    pub col: u32,
    pub row: u32,
    scale: u64,
}

impl TileKey {
    /// Pixels per point.
    pub fn scale(&self) -> f64 { f64::from_bits(self.scale) }
}

/// A box in the view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// A place on a page, in points from its top left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mark {
    pub page: usize,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy)]
struct PageAt {
    /// From the left of its row.
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

struct Row {
    /// Its pages: this one and up to the next row's first.
    first: usize,
    y: f64,
    w: f64,
    h: f64,
    /// Where its stretch of the column begins and ends, when rows show one at a time.
    from: f64,
    to: f64,
}

pub struct Layout {
    /// Page sizes in points.
    sizes: Vec<(f64, f64)>,
    pages: Vec<PageAt>,
    rows: Vec<Row>,
    flow: Flow,
    /// The row that shows, when they do one at a time.
    row: usize,
    /// No room around the pages, for showing them on a whole screen.
    pub bare: bool,
    pub zoom: f64,
    pub fit: Fit,
    /// Device pixels per screen point.
    pub backing: f64,
    /// Scroll position, and the size of the view and of the column.
    pub x: f64,
    pub y: f64,
    pub vw: f64,
    pub vh: f64,
    w: f64,
    h: f64,
}

/// Rounded up, less float noise, as `Document::page_pixels` does.
fn pixels(points: f64, scale: f64) -> f64 { (points * scale + 0.999_999).floor().max(1.0) }

/// Like `clamp`, but takes NaN and an empty range to `lo`.
fn between(v: f64, lo: f64, hi: f64) -> f64 { if v > lo { v.min(hi.max(lo)) } else { lo } }

impl Layout {
    pub fn new(sizes: Vec<(f64, f64)>) -> Self {
        Self { sizes, pages: Vec::new(), rows: Vec::new(), flow: Flow::default(), row: 0, bare: false, zoom: 1.0, fit: Fit::Width, backing: 1.0, x: 0.0, y: 0.0, vw: 0.0, vh: 0.0, w: 0.0, h: 0.0 }
    }

    pub fn scale(&self) -> f64 { self.zoom * self.backing }

    fn gap(&self) -> f64 { if self.bare { 0.0 } else { (GAP * self.backing).round() } }

    /// The first page of each row.
    fn firsts(&self) -> Vec<usize> {
        let n = self.sizes.len();
        match self.flow.across {
            Across::One => (0..n).collect(),
            Across::Two => (0..n).step_by(2).collect(),
            Across::Book => (0..n.min(1)).chain((1..n).step_by(2)).collect(),
        }
    }

    /// The pages of row `r`.
    fn row_pages(&self, r: usize) -> std::ops::Range<usize> {
        self.rows[r].first..self.rows.get(r + 1).map_or(self.sizes.len(), |next| next.first)
    }

    /// Puts row `first..end` together, from its left and top, and answers how large it is.
    fn join(&self, first: usize, end: usize, scale: f64, out: &mut Vec<PageAt>) -> (f64, f64) {
        let cell = |i: usize| (pixels(self.sizes[i].0, scale), pixels(self.sizes[i].1, scale));
        let at = |x: f64, (w, h): (f64, f64), tall: f64| PageAt { x, y: ((tall - h) / 2.0).floor(), w, h };
        let a = cell(first);
        if self.flow.across == Across::One {
            out.push(at(0.0, a, a.1));
            return a;
        }
        // A page without another keeps to its side: the cover to the right, the last one to the left.
        let seam = (SEAM * self.backing).round();
        let cover = self.flow.across == Across::Book && first == 0;
        let b = if first + 1 < end { cell(first + 1) } else { a };
        let (w, h) = (a.0 + seam + b.0, a.1.max(b.1));
        let flip = |x: f64, wide: f64| if self.flow.right_to_left { w - x - wide } else { x };
        out.push(at(flip(if cover { a.0 + seam } else { 0.0 }, a.0), a, h));
        if first + 1 < end { out.push(at(flip(a.0 + seam, b.0), b, h)); }
        (w, h)
    }

    fn place(&mut self) {
        let gap = self.gap();
        let firsts = self.firsts();
        let ends = || firsts.iter().skip(1).copied().chain([self.sizes.len()]);
        if self.fit != Fit::Free && !self.sizes.is_empty() {
            // In points: the seam does not grow with the zoom, so it counts as room that is gone.
            let (mut widest, mut tallest) = (1.0f64, 1.0f64);
            for (&first, end) in firsts.iter().zip(ends()) {
                let last = end - 1;
                let wide = if self.flow.across == Across::One { self.sizes[first].0 } else { self.sizes[first].0 + self.sizes[last].0 };
                widest = widest.max(wide);
                tallest = tallest.max(self.sizes[first].1).max(self.sizes[last].1);
            }
            let seam = if self.flow.across == Across::One { 0.0 } else { (SEAM * self.backing).round() };
            let mut zoom = (self.vw - 2.0 * gap - seam) / self.backing / widest;
            if self.fit == Fit::Page { zoom = zoom.min((self.vh - 2.0 * gap) / self.backing / tallest); }
            self.zoom = between(zoom, MIN_ZOOM, MAX_ZOOM);
        }
        let scale = self.scale();
        let (mut pages, mut rows) = (Vec::with_capacity(self.sizes.len()), Vec::with_capacity(firsts.len()));
        let mut y = if self.flow.paged { 0.0 } else { gap };
        let mut widest = 0.0f64;
        for (&first, end) in firsts.iter().zip(ends()) {
            let (w, h) = self.join(first, end, scale, &mut pages);
            let from = y;
            if self.flow.paged { y += gap.max(((self.vh - h) / 2.0).floor()); }
            for p in &mut pages[first..] { p.y += y; }
            let top = y;
            y += h + gap;
            if self.flow.paged { y = y.max(from + self.vh); }
            widest = widest.max(w);
            rows.push(Row { first, y: top, w, h, from, to: y });
        }
        (self.pages, self.rows) = (pages, rows);
        self.w = widest + 2.0 * gap;
        self.h = y;
    }

    fn settle(&mut self) {
        self.x = between(self.x, 0.0, self.w - self.vw).round();
        let (from, to) = match self.rows.get(self.row) {
            Some(r) if self.flow.paged => (r.from, r.to),
            _ => (0.0, self.h),
        };
        self.y = between(self.y, from, to - self.vh).round();
    }

    /// The row at height `y` of the column: the first whose bottom edge is below it.
    fn row_at(&self, y: f64) -> usize {
        self.rows.partition_point(|r| r.y + r.h <= y).min(self.rows.len().saturating_sub(1))
    }

    fn row_of(&self, page: usize) -> usize { self.rows.partition_point(|r| r.first <= page).saturating_sub(1) }

    /// The page nearest to a point of the column.
    fn page_near(&self, x: f64, y: f64) -> usize {
        if self.rows.is_empty() { return 0; }
        let off = |i: &usize| {
            let left = self.left(*i);
            (left - x).max(x - left - self.pages[*i].w).max(0.0)
        };
        let row = if self.flow.paged { self.row } else { self.row_at(y) };
        self.row_pages(row).min_by(|a, b| off(a).total_cmp(&off(b))).unwrap_or(0)
    }

    /// Where page `i` begins from the left of the column.
    fn left(&self, i: usize) -> f64 { ((self.w.max(self.vw) - self.rows[self.row_of(i)].w) / 2.0).floor() + self.pages[i].x }

    /// Where page `i` appears in the view.
    pub fn page_spot(&self, i: usize) -> Spot {
        let p = self.pages[i];
        Spot { x: self.left(i) - self.x, y: p.y - self.y, w: p.w, h: p.h }
    }

    pub fn flow(&self) -> Flow { self.flow }

    /// Page `i` in points.
    pub fn size_of(&self, i: usize) -> (f64, f64) { self.sizes[i] }

    /// Shows the pages in another way, from the same page on.
    pub fn set_flow(&mut self, flow: Flow) {
        let page = self.current();
        self.flow = flow;
        self.place();
        self.go_to(page);
    }

    /// Takes the pages' sizes again, once they are turned.
    pub fn set_sizes(&mut self, sizes: Vec<(f64, f64)>) {
        let page = self.current();
        self.sizes = sizes;
        self.place();
        self.go_to(page);
    }

    /// Moves on to the next row, or back to the one before. False at either end.
    pub fn step_row(&mut self, forward: bool) -> bool {
        let row = self.row_of(self.current());
        let to = if forward { row + 1 } else { row.wrapping_sub(1) };
        let Some(first) = self.rows.get(to).map(|r| r.first) else { return false };
        self.go_to(first);
        true
    }

    /// Whether nothing of the row that shows is left below the view, or above it.
    pub fn at_edge(&self, below: bool) -> bool {
        self.rows.get(self.row).is_none_or(|r| if below { self.y + self.vh >= r.to } else { self.y <= r.from })
    }

    /// Shows the end of the row, for a reader who comes from the one after it.
    pub fn go_to_end(&mut self) {
        self.y = self.rows.get(self.row).map_or(0.0, |r| r.to);
        self.settle();
    }

    /// Lays the column out again around the same spot of the same page, held at `ax`, `ay` in the view.
    fn replace_about(&mut self, ax: f64, ay: f64) {
        if self.pages.is_empty() {
            self.place();
            return self.settle();
        }
        let i = self.page_near(self.x + ax, self.y + ay);
        let s = self.page_spot(i);
        let fx = (ax - s.x) / s.w;
        let fy = between((ay - s.y) / s.h, 0.0, 1.0);
        self.place();
        let p = self.pages[i];
        self.y = p.y + fy * p.h - ay;
        self.x = self.left(i) + fx * p.w - ax;
        self.settle();
    }

    /// Takes the view's size in pixels and its pixels per point.
    pub fn resize(&mut self, vw: f64, vh: f64, backing: f64) {
        if (self.vw, self.vh, self.backing) == (vw, vh, backing) { return; }
        let new = self.vw == 0.0;
        // Pixels from before mean something else at another density.
        let grown = backing / self.backing;
        (self.x, self.y) = (self.x * grown, self.y * grown);
        if grown != 1.0 && !self.pages.is_empty() {
            let (fit, zoom) = (self.fit, self.zoom);
            self.backing = backing;
            self.fit = Fit::Free;
            self.place();
            (self.fit, self.zoom) = (fit, zoom);
        }
        (self.vw, self.vh, self.backing) = (vw, vh, backing);
        self.replace_about(vw / 2.0, 0.0);
        if new { self.y = 0.0; }
    }

    pub fn scroll(&mut self, dx: f64, dy: f64) {
        self.x += dx;
        self.y += dy;
        self.settle();
    }

    pub fn zoom_to(&mut self, zoom: f64, ax: f64, ay: f64) {
        self.fit = Fit::Free;
        self.zoom = between(zoom, MIN_ZOOM, MAX_ZOOM);
        self.replace_about(ax, ay);
    }

    pub fn fit_width(&mut self) {
        self.fit = Fit::Width;
        self.replace_about(self.vw / 2.0, 0.0);
    }

    /// Shows the current page whole.
    pub fn fit_page(&mut self) {
        let i = self.current();
        self.fit = Fit::Page;
        self.place();
        self.go_to(i);
    }

    /// The next zoom step up or down from the current zoom.
    pub fn step(&self, up: bool) -> f64 {
        if up {
            ZOOM_STEPS.into_iter().find(|&z| z > self.zoom * 1.001).unwrap_or(MAX_ZOOM)
        } else {
            ZOOM_STEPS.into_iter().rev().find(|&z| z < self.zoom * 0.999).unwrap_or(MIN_ZOOM)
        }
    }

    pub fn page_count(&self) -> usize { self.sizes.len() }

    /// The page the reader is on: the first of the row a third of the way down the view.
    pub fn current(&self) -> usize {
        let row = if self.flow.paged { self.row } else { self.row_at(self.y + self.vh / 3.0) };
        self.rows.get(row).map_or(0, |r| r.first)
    }

    /// The pages in the same row as `page`.
    pub fn beside(&self, page: usize) -> std::ops::Range<usize> { if self.rows.is_empty() { 0..0 } else { self.row_pages(self.row_of(page)) } }

    pub fn go_to(&mut self, i: usize) {
        if i >= self.pages.len() { return; }
        self.row = self.row_of(i);
        let r = &self.rows[self.row];
        self.y = if self.flow.paged { r.from } else { r.y - self.gap() };
        // Of a row wider than the view, the page asked for.
        let (left, wide) = (self.left(i), self.pages[i].w);
        if left < self.x || left + wide > self.x + self.vw { self.x = left - self.gap(); }
        self.settle();
    }

    /// The page nearest to a point of the view, and where on it that is. The point may be off the page.
    pub fn mark_at(&self, x: f64, y: f64) -> Mark {
        if self.pages.is_empty() { return Mark { page: 0, x: 0.0, y: 0.0 }; }
        let page = self.page_near(self.x + x, self.y + y);
        let s = self.page_spot(page);
        Mark { page, x: ((x - s.x) / self.scale()) as f32, y: ((y - s.y) / self.scale()) as f32 }
    }

    /// Brings a mark back to the top of the view.
    pub fn go_to_mark(&mut self, m: Mark) {
        let Some(&p) = self.pages.get(m.page) else { return };
        self.row = self.row_of(m.page);
        self.y = p.y + f64::from(m.y) * self.scale();
        self.settle();
    }

    /// Where a box on page `page` appears in the view.
    pub fn area_spot(&self, page: usize, a: Rect) -> Spot {
        let p = self.page_spot(page);
        let k = self.scale();
        Spot { x: p.x + f64::from(a.x0) * k, y: p.y + f64::from(a.y0) * k, w: f64::from(a.x1 - a.x0) * k, h: f64::from(a.y1 - a.y0) * k }
    }

    /// Scrolls until a box on a page is well inside the view; stays put when it already is.
    pub fn reveal(&mut self, page: usize, a: Rect) {
        if page >= self.pages.len() { return; }
        if self.flow.paged && self.row != self.row_of(page) { self.go_to(page); }
        let s = self.area_spot(page, a);
        if s.y < self.vh * 0.1 || s.y + s.h > self.vh * 0.9 { self.y += s.y - self.vh * 0.35; }
        if s.x < 0.0 || s.x + s.w > self.vw { self.x += s.x - ((self.vw - s.w) / 2.0).max(0.0); }
        self.settle();
    }

    /// The zoom at which `w` by `h` points fill the view.
    fn filling(&self, w: f64, h: f64) -> f64 {
        let room = 2.0 * self.gap();
        ((self.vw - room) / w).min((self.vh - room) / h) / self.backing
    }

    /// Shows a destination: its page at the size it asks for, with its place at the top of the view.
    pub fn follow(&mut self, d: Destination) {
        let Some(&(_, height)) = self.sizes.get(d.page) else { return };
        if self.pages.is_empty() { return; }
        let middle = self.vw / 2.0;
        match d.fit {
            Shown::Keep => {}
            Shown::Zoom(z) => self.zoom_to(f64::from(z), middle, 0.0),
            Shown::Page => self.fit_page(),
            Shown::Width => self.fit_width(),
            Shown::Height => self.zoom_to(self.filling(1.0, height), middle, 0.0),
            Shown::Area(a) if a.x1 > a.x0 && a.y1 > a.y0 => {
                self.zoom_to(self.filling(f64::from(a.x1 - a.x0), f64::from(a.y1 - a.y0)), middle, 0.0);
            }
            Shown::Area(_) => {}
        }
        self.go_to(d.page);
        let p = self.page_spot(d.page);
        if let Some(y) = d.y { self.y += p.y + f64::from(y).max(0.0) * self.scale() - self.gap(); }
        if let Some(x) = d.x.filter(|_| p.w > self.vw) { self.x += p.x + f64::from(x) * self.scale() - self.gap(); }
        self.settle();
    }

    /// The pages in the view.
    pub fn visible_pages(&self) -> std::ops::Range<usize> { self.pages_within(0.0) }

    fn pages_within(&self, margin: f64) -> std::ops::Range<usize> {
        if self.pages.is_empty() { return 0..0; }
        let row = self.row_at(self.y - margin);
        let end = self.rows.partition_point(|r| r.y < self.y + self.vh + margin);
        let first = self.rows[row].first;
        first..self.rows.get(end).map_or(self.pages.len(), |r| r.first).max(first)
    }

    /// Where a tile appears in the view. A tile drawn at another scale is stretched into place.
    pub fn tile_spot(&self, k: TileKey) -> Spot {
        let p = self.page_spot(k.page);
        let size = f64::from(TILE) * self.scale() / k.scale();
        let (x, y) = (f64::from(k.col) * size, f64::from(k.row) * size);
        Spot { x: p.x + x, y: p.y + y, w: size.min(p.w - x), h: size.min(p.h - y) }
    }

    pub fn shows(&self, s: Spot) -> bool {
        s.w > 0.0 && s.h > 0.0 && s.x < self.vw && s.y < self.vh && s.x + s.w > 0.0 && s.y + s.h > 0.0
    }

    /// The tiles the view shows, or comes to show when it scrolls up or down by `margin`, page by page.
    pub fn tiles(&self, margin: f64) -> Vec<TileKey> {
        let size = f64::from(TILE);
        let mut out = Vec::new();
        for page in self.pages_within(margin) {
            let s = self.page_spot(page);
            let (x0, x1) = (between(-s.x, 0.0, s.w), between(self.vw - s.x, 0.0, s.w));
            let (y0, y1) = (between(-margin - s.y, 0.0, s.h), between(self.vh + margin - s.y, 0.0, s.h));
            for row in (y0 / size) as u32..(y1 / size).ceil() as u32 {
                for col in (x0 / size) as u32..(x1 / size).ceil() as u32 {
                    out.push(TileKey { page, col, row, scale: self.scale().to_bits() });
                }
            }
        }
        out
    }

    /// Where the scroll bar's thumb sits, as its top and height in the view. `None` when everything shows.
    pub fn thumb(&self) -> Option<(f64, f64)> {
        if self.h <= self.vh || self.vh <= 0.0 { return None; }
        let height = (self.vh * self.vh / self.h).max(32.0 * self.backing).min(self.vh);
        Some((self.y / (self.h - self.vh) * (self.vh - height), height))
    }

    /// Scrolls to where the thumb's top is at `top`.
    pub fn drag_thumb(&mut self, top: f64) {
        let Some((_, height)) = self.thumb() else { return };
        self.y = between(top / (self.vh - height), 0.0, 1.0) * (self.h - self.vh);
        self.row = self.row_at(self.y + self.vh / 2.0);
        self.settle();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letters(n: usize) -> Layout {
        let mut l = Layout::new(vec![(612.0, 792.0); n]);
        l.resize(800.0, 600.0, 1.0);
        l
    }

    #[test]
    fn a_new_view_fits_the_widest_page_and_starts_at_the_top() {
        let l = letters(3);
        let s = l.page_spot(0);
        assert_eq!((l.y, s.x, s.y, s.w), (0.0, 12.0, 12.0, 776.0));
        assert_eq!(l.current(), 0);
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer_still() {
        let mut l = letters(3);
        l.scroll(0.0, 1300.0);
        let before = l.mark_at(500.0, 200.0);
        l.zoom_to(3.0, 500.0, 200.0);
        let after = l.mark_at(500.0, 200.0);
        assert_eq!(before.page, after.page);
        assert!((before.x - after.x).abs() < 0.6 && (before.y - after.y).abs() < 0.6, "{before:?} {after:?}");
    }

    #[test]
    fn another_density_keeps_the_place() {
        let mut l = letters(5);
        l.zoom_to(1.5, 0.0, 0.0);
        l.scroll(0.0, 2000.0);
        let before = l.mark_at(400.0, 0.0);
        l.resize(1600.0, 1200.0, 2.0);
        let after = l.mark_at(800.0, 0.0);
        assert_eq!((before.page, l.zoom), (after.page, 1.5));
        assert!((before.y - after.y).abs() < 1.0, "{before:?} {after:?}");
    }

    #[test]
    fn scrolling_stops_at_both_ends() {
        let mut l = letters(2);
        l.scroll(-50.0, -50.0);
        assert_eq!((l.x, l.y), (0.0, 0.0));
        l.scroll(0.0, 1e9);
        let s = l.page_spot(1);
        assert_eq!((s.y + s.h + 12.0, l.current()), (600.0, 1));
    }

    #[test]
    fn tiles_cover_what_the_view_shows_and_nothing_else() {
        let mut l = letters(4);
        l.zoom_to(2.0, 400.0, 300.0);
        l.scroll(0.0, 1300.0);
        let seen = |s: Spot| ((s.x + s.w).min(l.vw) - s.x.max(0.0)) * ((s.y + s.h).min(l.vh) - s.y.max(0.0));
        let tiles = l.tiles(0.0);
        assert!(tiles.iter().all(|&k| l.shows(l.tile_spot(k))));
        let covered: f64 = tiles.iter().map(|&k| seen(l.tile_spot(k))).sum();
        let pages: f64 = l.visible_pages().map(|i| seen(l.page_spot(i))).sum();
        assert_eq!(covered, pages);
        let ahead = l.tiles(600.0);
        assert!(ahead.len() > tiles.len() && tiles.iter().all(|k| ahead.contains(k)));
    }

    #[test]
    fn a_destination_lands_at_the_top() {
        let mut l = letters(4);
        l.follow(Destination { page: 2, fit: Shown::Keep, x: None, y: Some(100.0) });
        let s = l.page_spot(2);
        assert!((s.y + 100.0 * l.scale() - 12.0).abs() <= 1.0);
        l.follow(Destination { page: 1, fit: Shown::Page, x: None, y: None });
        assert_eq!((l.fit, l.page_spot(1).y), (Fit::Page, 12.0));
        l.follow(Destination { page: 9, fit: Shown::Keep, x: None, y: None });
        assert_eq!(l.current(), 1);
    }

    fn flow(across: Across, paged: bool) -> Flow { Flow { across, paged, right_to_left: false } }

    #[test]
    fn pages_lie_side_by_side() {
        let mut l = letters(5);
        l.set_flow(flow(Across::Two, false));
        let (a, b, c) = (l.page_spot(0), l.page_spot(1), l.page_spot(2));
        assert!((a.y, a.x + a.w + 4.0) == (b.y, b.x) && c.y > a.y + a.h && c.x == a.x);
        assert!((a.x - (l.vw - b.x - b.w)).abs() <= 1.0, "{a:?} {b:?}");
        assert_eq!(l.mark_at(b.x + 5.0, 100.0).page, 1);
        // The last page is alone, on its side.
        assert_eq!((l.page_spot(4).x, l.beside(4), l.beside(1)), (a.x, 4..5, 0..2));
        l.go_to(3);
        assert_eq!(l.current(), 2);
        l.set_flow(flow(Across::Book, false));
        assert_eq!((l.current(), l.beside(2), l.beside(0)), (1, 1..3, 0..1));
        assert_eq!(l.page_spot(0).x, l.page_spot(2).x);
        l.set_flow(Flow { right_to_left: true, ..l.flow() });
        assert_eq!(l.page_spot(0).x, l.page_spot(2).x);
        assert!(l.page_spot(2).x < l.page_spot(1).x);
    }

    #[test]
    fn one_row_at_a_time() {
        let mut l = letters(4);
        l.set_flow(flow(Across::One, true));
        l.scroll(0.0, 1e9);
        assert!(l.current() == 0 && l.at_edge(true) && !l.at_edge(false) && l.visible_pages() == (0..1));
        assert!(l.step_row(true) && l.current() == 1 && l.at_edge(false));
        l.go_to_end();
        assert!(l.at_edge(true) && l.current() == 1);
        // A page that fits is in the middle, and alone in the view.
        l.fit_page();
        let s = l.page_spot(1);
        assert!((s.y - (l.vh - s.y - s.h)).abs() <= 1.0 && l.visible_pages() == (1..2) && l.at_edge(true) && l.at_edge(false), "{s:?}");
        l.follow(Destination { page: 3, fit: Shown::Keep, x: None, y: Some(50.0) });
        assert!(l.current() == 3 && !l.step_row(true));
        l.drag_thumb(0.0);
        assert_eq!(l.current(), 0);
        l.set_sizes(vec![(792.0, 612.0); 4]);
        assert!(l.current() == 0 && l.page_spot(0).w > l.page_spot(0).h);
    }

    #[test]
    fn the_thumb_reaches_both_ends() {
        let mut l = letters(9);
        assert_eq!(l.thumb().unwrap().0, 0.0);
        l.drag_thumb(1e9);
        let (top, height) = l.thumb().unwrap();
        assert_eq!((top + height, l.current()), (600.0, 8));
        l.drag_thumb(-5.0);
        assert_eq!(l.y, 0.0);
        assert_eq!(Layout::new(Vec::new()).thumb(), None);
    }
}
