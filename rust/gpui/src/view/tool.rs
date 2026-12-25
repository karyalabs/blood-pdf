//! What the pointer does on the pages besides selecting text: moving them, zooming to a box, copying a box as a picture. And the place a
//! reader is at, to come back to.

use std::io::Cursor;

use gpui::CursorStyle;

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    /// Selects text.
    #[default]
    Text,
    /// Moves the pages.
    Hand,
    /// Zooms to the box that is drawn, or a step in where the reader clicks, and out with Shift.
    Zoom,
    /// Copies the box that is drawn as a picture.
    Picture,
    /// Measures from click to click. A double click ends it, a click on the first point closes it and gives an area.
    Measure,
    /// Shows what is under the pointer larger. A drag moves the pages.
    Magnify,
    /// Marks the box that is drawn to be removed for good; a click on a mark takes it back. See [`PdfView::apply_redactions`].
    Redact,
    /// Opens a box with the text of the line that is clicked, to change it. Letters that the line's font does not have cannot come in.
    EditText,
    /// Picks the picture that is clicked, to move it, resize it by its corners, replace or delete it. With Shift a corner changes its shape.
    EditPicture,
}

/// Where a reader is in a document and how it shows, for the host to keep and give back to [`PdfView::go_to_place`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PdfPlace {
    pub page: usize,
    /// What is at the view's top left corner, in points from the page's.
    pub x: f32,
    pub y: f32,
    pub zoom: f64,
    pub fit: Fit,
    pub flow: Flow,
}

/// Boxes smaller than this, in points on the screen, are clicks.
const CLICK: f64 = 4.0;
/// Pictures have at least this many pixels to a point: 300 to an inch.
const SHARP: f64 = 300.0 / 72.0;
/// And at most this many in all.
const MAX_PICTURE: f64 = 50_000_000.0;

impl PdfView {
    pub fn tool(&self) -> Tool { self.tool }

    /// Chooses what the pointer does from now on. Escape goes back to selecting text.
    pub fn set_tool(&mut self, tool: Tool, cx: &mut Context<Self>) {
        self.tool = tool;
        // One tool at a time.
        self.marking.tool = MarkTool::Select;
        self.drag = Drag::None;
        self.measuring.forget();
        self.drop_lens();
        self.commit_line(cx);
        self.retyping.forget();
        self.placing.forget();
        self.over = Over::Nothing;
        cx.notify();
    }

    /// Takes hold of the pages, whatever the tool.
    pub(crate) fn grab(&mut self, x: f64, y: f64, cx: &mut Context<Self>) {
        if self.document().is_none() || self.presenting() { return; }
        self.drag = Drag::Pan { x, y };
        cx.notify();
    }

    /// Begins what the tool does. Returns false when it is selecting text.
    pub(super) fn use_tool(&mut self, x: f64, y: f64, clicks: usize, back: bool, cx: &mut Context<Self>) -> bool {
        self.drag = match self.tool {
            Tool::Text | Tool::EditText | Tool::EditPicture => return false,
            Tool::Hand | Tool::Magnify => Drag::Pan { x, y },
            Tool::Measure => {
                self.measure_at(x, y, clicks, cx);
                return true;
            }
            Tool::Zoom | Tool::Picture | Tool::Redact => Drag::Box { from: (x, y), to: (x, y), back },
        };
        self.selection = None;
        cx.notify();
        true
    }

    pub(super) fn pan(&mut self, dx: f64, dy: f64, cx: &mut Context<Self>) {
        self.layout.scroll(-dx, -dy);
        self.moved(cx);
    }

    /// The box is drawn.
    pub(super) fn end_box(&mut self, from: (f64, f64), to: (f64, f64), back: bool, cx: &mut Context<Self>) {
        let (x0, x1, y0, y1) = (from.0.min(to.0), from.0.max(to.0), from.1.min(to.1), from.1.max(to.1));
        let click = (x1 - x0).max(y1 - y0) < CLICK * self.layout.backing;
        match self.tool {
            Tool::Zoom if click => {
                self.layout.zoom_to(self.layout.step(!back), x0, y0);
                self.moved(cx);
            }
            Tool::Zoom => {
                let factor = (self.layout.vw / (x1 - x0).max(1.0)).min(self.layout.vh / (y1 - y0).max(1.0));
                let (x, y) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
                self.layout.zoom_to(self.layout.zoom * factor, x, y);
                self.layout.scroll(x - self.layout.vw / 2.0, y - self.layout.vh / 2.0);
                self.moved(cx);
            }
            Tool::Redact if click => self.unmark_at(x0, y0, cx),
            Tool::Redact => self.mark_box(x0, y0, x1, y1, cx),
            Tool::Picture if !click => {
                let a = self.layout.mark_at(x0, y0);
                let spot = self.layout.page_spot(a.page);
                let k = self.layout.scale();
                let area = Rect { x0: a.x, y0: a.y, x1: ((x1 - spot.x) / k) as f32, y1: ((y1 - spot.y) / k) as f32 };
                let picture = self.picture(a.page, area, k.max(SHARP), cx);
                self.copying = cx.spawn(async move |view, cx| {
                    let Ok(png) = picture.await else { return };
                    let _ = view.update(cx, |_, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_image(&gpui::Image::from_bytes(gpui::ImageFormat::Png, png)));
                        cx.emit(PdfEvent::PictureCopied);
                    });
                });
            }
            _ => {}
        }
    }

    /// Draws a part of a page, in points from its top left corner, with `scale` pixels to a point, or fewer when that is too many for a
    /// picture. Gives a PNG, in the page's own colors whatever paper it shows on.
    pub fn picture(&self, page: usize, area: Rect, scale: f64, cx: &mut Context<Self>) -> Task<Result<Vec<u8>, Error>> {
        let Some(doc) = self.document().cloned() else { return Task::ready(Err(Error::Unreadable)) };
        if page >= self.page_count() { return Task::ready(Err(Error::NoSuchPage)); }
        let (w, h) = self.layout.size_of(page);
        let within = |v: f32, most: f64| f64::from(v).clamp(0.0, most);
        let (x0, y0, x1, y1) = (within(area.x0, w), within(area.y0, h), within(area.x1, w), within(area.y1, h));
        if x1 <= x0 || y1 <= y0 { return Task::ready(Err(Error::NoSuchPage)); }
        let scale = scale.min((MAX_PICTURE / ((x1 - x0) * (y1 - y0))).sqrt());
        let pixels = |from: f64, to: f64| ((from * scale).floor() as u32, ((to - from) * scale).round().max(1.0) as u32);
        let ((x, width), (y, height)) = (pixels(x0, x1), pixels(y0, y1));
        let png = self.workers.run_untimed(move || {
            let drawn = doc.render_tile(page, scale, Tile { x, y, width, height })?;
            let mut out = Cursor::new(Vec::new());
            let image = RgbaImage::from_raw(drawn.width, drawn.height, drawn.rgba).ok_or(Error::Internal)?;
            image::DynamicImage::from(image).to_rgb8().write_to(&mut out, image::ImageFormat::Png).map_err(|_| Error::Internal)?;
            Ok(out.into_inner())
        });
        cx.foreground_executor().spawn(async move { png.await.unwrap_or(Err(Error::Internal)) })
    }

    /// The box being drawn, in device pixels.
    pub(crate) fn drawn_box(&self) -> Option<(Spot, Hsla)> {
        let Drag::Box { from, to, .. } = self.drag else { return None };
        Some((Spot { x: from.0.min(to.0), y: from.1.min(to.1), w: (from.0 - to.0).abs(), h: (from.1 - to.1).abs() }, self.theme.selection))
    }

    pub(crate) fn cursor(&self) -> CursorStyle {
        if self.drawing_tool() { return CursorStyle::Crosshair; }
        match (self.drag, self.over, self.tool) {
            (Drag::Pan { .. }, ..) => CursorStyle::ClosedHand,
            (Drag::Box { .. }, ..) => CursorStyle::Crosshair,
            (_, Over::Link { .. } | Over::Field { .. }, Tool::Text | Tool::Hand) => CursorStyle::PointingHand,
            (_, _, Tool::Magnify) => CursorStyle::Crosshair,
            (_, Over::Bar, _) => CursorStyle::Arrow,
            (_, _, Tool::EditPicture) => match self.over_corner() {
                Some(true) => CursorStyle::ResizeUpLeftDownRight,
                Some(false) => CursorStyle::ResizeUpRightDownLeft,
                None if self.over_picture() => CursorStyle::PointingHand,
                None => CursorStyle::Arrow,
            },
            (_, _, Tool::Hand) => CursorStyle::OpenHand,
            (_, _, Tool::Zoom | Tool::Picture | Tool::Measure | Tool::Redact) => CursorStyle::Crosshair,
            (_, Over::Text, Tool::Text | Tool::EditText) => CursorStyle::IBeam,
            _ => CursorStyle::Arrow,
        }
    }

    /// Where the reader is now. `None` without a document.
    pub fn place(&self) -> Option<PdfPlace> {
        self.document()?;
        let at = self.layout.mark_at(0.0, 0.0);
        let page = self.layout.current();
        // Next to a page of its row, the corner may be on another one.
        let (x, y) = if at.page == page { (at.x, at.y) } else { (0.0, 0.0) };
        Some(PdfPlace { page, x, y, zoom: self.layout.zoom, fit: self.layout.fit, flow: self.layout.flow() })
    }

    /// Goes back to where a reader was. Call it any time after [`PdfEvent::Opened`]; a place from another file, or from one that has changed
    /// since, does no harm.
    pub fn go_to_place(&mut self, place: PdfPlace, cx: &mut Context<Self>) {
        self.start = None;
        self.returning = Some(place);
        cx.notify();
    }

    /// Follows `go_to_place` once the view has a size.
    /// Lays colors over areas of pages, in place of those given before. They have to let the page through.
    pub fn set_tints(&mut self, tints: Vec<(usize, Rect, Hsla)>, cx: &mut Context<Self>) {
        self.tints = tints;
        cx.notify();
    }

    /// Scrolls until `area` of a page is well inside the view.
    pub fn show_area(&mut self, page: usize, area: Rect, cx: &mut Context<Self>) {
        if page >= self.page_count() { return; }
        self.read_from(page);
        self.layout.reveal(page, area);
        self.moved(cx);
    }

    /// What is a third down the view, where readers look: the page, and how far down on it.
    pub(crate) fn line_of_sight(&self) -> (usize, f32) {
        let m = self.layout.mark_at(self.layout.vw / 2.0, self.layout.vh / 3.0);
        (m.page, m.y)
    }

    /// Scrolls up or down until `y` on a page is there.
    pub(crate) fn bring_to_sight(&mut self, page: usize, y: f32, cx: &mut Context<Self>) {
        if page >= self.page_count() { return; }
        let y = y.clamp(0.0, self.layout.size_of(page).1 as f32);
        if self.layout.flow().paged && !self.layout.visible_pages().contains(&page) { self.layout.go_to(page); }
        let at = self.layout.area_spot(page, Rect { x0: 0.0, y0: y, x1: 0.0, y1: y }).y;
        self.layout.scroll(0.0, at - self.layout.vh / 3.0);
        self.moved(cx);
    }

    pub(super) fn settle_in(&mut self) {
        let Some(place) = self.returning.take() else { return };
        self.layout.set_flow(place.flow);
        match place.fit {
            Fit::Free => self.layout.zoom_to(if place.zoom.is_finite() { place.zoom } else { 1.0 }, 0.0, 0.0),
            Fit::Width => self.layout.fit_width(),
            Fit::Page => self.layout.fit_page(),
        }
        if place.page >= self.page_count() { return; }
        self.layout.go_to(place.page);
        if place.y.is_finite() && place.y > 0.0 { self.layout.go_to_mark(Mark { page: place.page, x: 0.0, y: place.y }); }
        if place.x.is_finite() && place.fit == Fit::Free {
            let at = self.layout.page_spot(place.page);
            self.layout.scroll(at.x + f64::from(place.x) * self.layout.scale(), 0.0);
        }
    }
}
