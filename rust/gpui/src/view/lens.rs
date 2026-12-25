//! The magnifier: what is under the pointer, drawn anew at a larger size.

use super::*;

/// The lens on the screen, in points, and how much larger it shows things.
const SIZE: (f64, f64) = (300.0, 200.0);
const POWER: f64 = 3.0;
/// Drawn beyond each side of the lens, as a part of its size, so that small moves show at once.
const SPARE: f64 = 0.25;

#[derive(Default)]
pub(super) struct Lens {
    /// The pointer, in device pixels.
    at: Option<(f64, f64)>,
    shown: Option<Enlarged>,
    /// The epoch of the drawing under way.
    drawing: Option<u64>,
}

struct Enlarged {
    page: usize,
    scale: f64,
    tile: Tile,
    image: Arc<RenderImage>,
    epoch: u64,
}

/// Where the lens is, where its picture goes, of which only what is in the lens shows, and the picture once there is one.
pub(crate) struct Shown {
    pub lens: Spot,
    pub picture: Option<(Spot, Arc<RenderImage>)>,
}

impl PdfView {
    /// Moves the lens along. Returns whether there is one.
    pub(super) fn move_lens(&mut self, x: f64, y: f64, inside: bool, cx: &mut Context<Self>) -> bool {
        if self.tool != Tool::Magnify || self.presenting() { return false; }
        self.lens.at = inside.then_some((x, y));
        cx.notify();
        true
    }

    pub(super) fn drop_lens(&mut self) {
        self.trash.extend(std::mem::take(&mut self.lens).shown.map(|s| s.image));
    }

    /// The lens as it is now. Has its picture drawn when it moved out of the last one.
    pub(crate) fn lens(&mut self, cx: &mut Context<Self>) -> Option<Shown> {
        let (x, y) = self.lens.at.filter(|_| self.tool == Tool::Magnify && !self.presenting() && self.prose.is_none())?;
        let page = self.layout.mark_at(x, y).page;
        if page >= self.page_count() || self.turning { return None; }
        let (spot, k) = (self.layout.page_spot(page), self.layout.scale());
        if x < spot.x || y < spot.y || x > spot.x + spot.w || y > spot.y + spot.h { return None; }
        let scale = k * POWER;
        // The point under the pointer, in pixels of the enlarged page.
        let (px, py) = ((x - spot.x) * POWER, (y - spot.y) * POWER);
        let (w, h) = (SIZE.0 * self.layout.backing, SIZE.1 * self.layout.backing);
        let (pw, ph) = (spot.w * POWER, spot.h * POWER);
        let span = |at: f64, half: f64, most: f64| ((at - half).clamp(0.0, most).floor(), (at + half).clamp(0.0, most).floor());
        let (need_x, need_y) = (span(px, w / 2.0, pw), span(py, h / 2.0, ph));
        let covers = |s: &Enlarged| {
            let (x0, y0) = (f64::from(s.tile.x), f64::from(s.tile.y));
            // The last pixel is lost to rounding here and there.
            x0 <= need_x.0 && y0 <= need_y.0 && x0 + f64::from(s.tile.width) + 2.0 >= need_x.1 && y0 + f64::from(s.tile.height) + 2.0 >= need_y.1
        };
        let epoch = self.epoch;
        let fresh = self.lens.shown.as_ref().filter(|s| s.epoch == epoch && s.page == page && s.scale == scale);
        if !fresh.is_some_and(covers) && self.lens.drawing != Some(epoch) && !self.failed.contains_key(&page) {
            let (x, y) = (span(px, w * (0.5 + SPARE), pw), span(py, h * (0.5 + SPARE), ph));
            let tile = Tile { x: x.0 as u32, y: y.0 as u32, width: (x.1 - x.0).max(1.0) as u32, height: (y.1 - y.0).max(1.0) as u32 };
            self.enlarge(page, scale, tile, cx);
        }
        let picture = self.lens.shown.as_ref().filter(|s| s.epoch == epoch && s.page == page && s.scale == scale).map(|s| {
            let at = Spot { x: x - px + f64::from(s.tile.x), y: y - py + f64::from(s.tile.y), w: f64::from(s.tile.width), h: f64::from(s.tile.height) };
            (at, s.image.clone())
        });
        Some(Shown { lens: Spot { x: x - w / 2.0, y: y - h / 2.0, w, h }, picture })
    }

    fn enlarge(&mut self, page: usize, scale: f64, tile: Tile, cx: &mut Context<Self>) {
        let (epoch, paper) = (self.epoch, self.paper);
        self.lens.drawing = Some(epoch);
        self.answer(cx, move |doc| look::image_of(doc.render_tile(page, scale, tile)?, paper), move |view, image, cx| {
            view.lens.drawing = None;
            match image.unwrap_or(Err(Error::Internal)) {
                Ok(image) => {
                    let old = view.lens.shown.replace(Enlarged { page, scale, tile, image, epoch });
                    view.trash.extend(old.map(|s| s.image));
                }
                Err(e) => { view.failed.insert(page, e); }
            }
            cx.notify();
        });
    }
}
