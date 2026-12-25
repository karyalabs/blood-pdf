//! Where pages sit in the scrolling column, in device pixels so that tiles land on the pixel grid.

use blood_pdf::{Destination, Fit as Shown, Rect};

const GAP: f64 = 12.0;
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
    y: f64,
    w: f64,
    h: f64,
}

pub struct Layout {
    /// Page sizes in points.
    sizes: Vec<(f64, f64)>,
    pages: Vec<PageAt>,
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
        Self { sizes, pages: Vec::new(), zoom: 1.0, fit: Fit::Width, backing: 1.0, x: 0.0, y: 0.0, vw: 0.0, vh: 0.0, w: 0.0, h: 0.0 }
    }

    pub fn scale(&self) -> f64 { self.zoom * self.backing }

    fn gap(&self) -> f64 { (GAP * self.backing).round() }

    fn place(&mut self) {
        let gap = self.gap();
        if self.fit != Fit::Free && !self.sizes.is_empty() {
            let (widest, tallest) = self.sizes.iter().fold((1.0f64, 1.0f64), |most, s| (most.0.max(s.0), most.1.max(s.1)));
            let mut zoom = (self.vw - 2.0 * gap) / self.backing / widest;
            if self.fit == Fit::Page { zoom = zoom.min((self.vh - 2.0 * gap) / self.backing / tallest); }
            self.zoom = between(zoom, MIN_ZOOM, MAX_ZOOM);
        }
        let scale = self.scale();
        let mut y = gap;
        let mut widest = 0.0f64;
        self.pages.clear();
        for &(w, h) in &self.sizes {
            let at = PageAt { y, w: pixels(w, scale), h: pixels(h, scale) };
            y += at.h + gap;
            widest = widest.max(at.w);
            self.pages.push(at);
        }
        self.w = widest + 2.0 * gap;
        self.h = y;
    }

    fn settle(&mut self) {
        self.x = between(self.x, 0.0, self.w - self.vw).round();
        self.y = between(self.y, 0.0, self.h - self.vh).round();
    }

    /// The page at height `y` of the column: the first whose bottom edge is below it.
    fn page_at(&self, y: f64) -> usize {
        self.pages.partition_point(|p| p.y + p.h <= y).min(self.pages.len().saturating_sub(1))
    }

    /// Where page `i` appears in the view.
    pub fn page_spot(&self, i: usize) -> Spot {
        let p = self.pages[i];
        Spot { x: ((self.w.max(self.vw) - p.w) / 2.0).floor() - self.x, y: p.y - self.y, w: p.w, h: p.h }
    }

    /// Lays the column out again around the same spot of the same page, held at `ax`, `ay` in the view.
    fn replace_about(&mut self, ax: f64, ay: f64) {
        if self.pages.is_empty() {
            self.place();
            return self.settle();
        }
        let i = self.page_at(self.y + ay);
        let s = self.page_spot(i);
        let fx = (ax - s.x) / s.w;
        let fy = between((ay - s.y) / s.h, 0.0, 1.0);
        self.place();
        let p = self.pages[i];
        self.y = p.y + fy * p.h - ay;
        self.x = (self.w.max(self.vw) - p.w) / 2.0 + fx * p.w - ax;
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

    /// The page the reader is on: the one a third of the way down the view.
    pub fn current(&self) -> usize { self.page_at(self.y + self.vh / 3.0) }

    pub fn go_to(&mut self, i: usize) {
        let Some(p) = self.pages.get(i) else { return };
        self.y = p.y - self.gap();
        self.settle();
    }

    /// The page nearest to a point of the view, and where on it that is. The point may be off the page.
    pub fn mark_at(&self, x: f64, y: f64) -> Mark {
        if self.pages.is_empty() { return Mark { page: 0, x: 0.0, y: 0.0 }; }
        let page = self.page_at(self.y + y);
        let s = self.page_spot(page);
        Mark { page, x: ((x - s.x) / self.scale()) as f32, y: ((y - s.y) / self.scale()) as f32 }
    }

    /// Brings a mark back to the top of the view.
    pub fn go_to_mark(&mut self, m: Mark) {
        let Some(p) = self.pages.get(m.page) else { return };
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
        let first = self.page_at(self.y - margin);
        first..self.pages.partition_point(|p| p.y < self.y + self.vh + margin).max(first)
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
