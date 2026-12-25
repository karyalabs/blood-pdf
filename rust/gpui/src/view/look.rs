//! How the pages are looked at: side by side or one at a time, turned, on dark paper, with layers off, on the whole screen.

use blood_pdf::{Layer, Opening, PageLayout, Target};

use super::*;
use crate::layout::{Across, Flow};

/// The paper pages are shown on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Paper {
    /// Pages as they are.
    #[default]
    White,
    /// Light text on dark paper. Colors keep their hue, so red stays red; pictures change too.
    Night,
    Sepia,
    /// Colors of the host's own, as 0xRRGGBB. With paper darker than the ink, light and dark trade places.
    Own { paper: u32, ink: u32 },
}

impl Paper {
    pub(crate) fn colors(self) -> Option<(u32, u32)> {
        match self {
            Paper::White => None,
            Paper::Night => Some((0x2b2d31, 0xe3e4e8)),
            Paper::Sepia => Some((0xf6eedb, 0x4a3b2c)),
            Paper::Own { paper, ink } => Some((paper, ink)),
        }
    }
}

/// What a presentation puts back when it ends.
pub(super) struct Before {
    flow: Flow,
    fit: Fit,
    zoom: f64,
    /// The view itself put the window on the whole screen.
    grown: bool,
}

/// How far to go on past the end of a page, in points, before the next one shows.
const PUSH: f64 = 80.0;
/// A wheel or a trackpad goes on for a while after a page has turned.
const SETTLE: Duration = Duration::from_millis(250);

/// The way past the end of a page shown alone.
#[derive(Default)]
pub(super) struct Push {
    far: f64,
    turned: Option<Instant>,
}

impl PdfView {
    pub fn flow(&self) -> Flow { self.layout.flow() }

    /// Shows pages side by side, or one row at a time. It holds for files opened later too, unless they ask for something else.
    pub fn set_flow(&mut self, flow: Flow, cx: &mut Context<Self>) {
        self.flow = flow;
        self.layout.set_flow(flow);
        self.moved(cx);
    }

    /// Goes to the next page, or the next pair of them.
    pub fn next_page(&mut self, cx: &mut Context<Self>) {
        self.layout.step_row(true);
        self.read_from(self.layout.current());
        self.moved(cx);
    }

    pub fn previous_page(&mut self, cx: &mut Context<Self>) {
        self.layout.step_row(false);
        self.read_from(self.layout.current());
        self.moved(cx);
    }

    /// Whether a page shows as current: it is in the row the reader is on.
    pub fn is_current(&self, page: usize) -> bool { self.layout.beside(self.layout.current()).contains(&page) }

    pub fn paper(&self) -> Paper { self.paper }

    pub fn set_paper(&mut self, paper: Paper, cx: &mut Context<Self>) {
        if self.paper == paper { return; }
        self.paper = paper;
        self.redraw(cx);
    }

    /// Turns all pages clockwise by quarter turns, or back when `quarters` is negative. The file does not change.
    pub fn turn(&mut self, quarters: i32, cx: &mut Context<Self>) {
        let Some(doc) = self.document() else { return };
        doc.turn_view(quarters);
        // What was read lies elsewhere now. Nothing is drawn until the new sizes are here.
        self.refresh(cx);
        self.turning = true;
        self.turns += 1;
        self.marking.turned();
        self.measuring.turned();
        self.redacting.forget();
        let sizes = |doc: &Document| (0..doc.page_count()).map(|i| doc.page_size(i).unwrap_or((612.0, 792.0))).collect::<Vec<_>>();
        self.answer(cx, sizes, |view, sizes, cx| {
            view.turning = false;
            view.selection = None;
            view.trash.extend(view.tiles.drain().map(|t| t.1.image));
            view.trash.extend(view.thumbs.drain().map(|t| t.1.image));
            if let Some(sizes) = sizes { view.layout.set_sizes(sizes); }
            view.aloud_turned(cx);
            view.moved(cx);
        });
    }

    /// The parts of the document that can be switched off.
    pub fn layers(&self) -> &[Layer] { &self.layers }

    pub fn show_layer(&mut self, i: usize, shown: bool, cx: &mut Context<Self>) {
        let (Some(layer), State::Open(doc)) = (self.layers.get_mut(i), &self.state) else { return };
        layer.shown = shown;
        doc.show_layer(i, shown);
        self.refresh(cx);
    }

    /// How the document asks to be opened. The view follows the layout and the place to start; the rest is up to the host.
    pub fn opening(&self) -> Option<&Opening> { self.asked.as_ref() }

    /// Follows what the document that was just opened asks for.
    pub(super) fn begin(&mut self) {
        let Some(asked) = &self.asked else { return };
        let mut flow = self.flow;
        flow.right_to_left |= asked.right_to_left;
        (flow.across, flow.paged) = match asked.layout {
            PageLayout::Any => (flow.across, flow.paged),
            PageLayout::OnePage => (Across::One, true),
            PageLayout::Column => (Across::One, false),
            PageLayout::TwoColumns => (Across::Two, false),
            PageLayout::BookColumns => (Across::Book, false),
            PageLayout::TwoPages => (Across::Two, true),
            PageLayout::BookPages => (Across::Book, true),
        };
        self.layout.set_flow(flow);
        // Only the place: how large pages show is the reader's choice, and many files ask for a size nobody chose.
        if let Target::Page(to) = asked.start { self.start = Some(blood_pdf::Destination { fit: blood_pdf::Fit::Keep, ..to }); }
    }

    pub fn presenting(&self) -> bool { self.before.is_some() }

    /// Shows one page at a time on the whole screen, and a click or a key turns to the next. Escape ends it. The host hears
    /// [`PdfEvent::Presenting`], and should hide what it has around the view.
    pub fn present(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.presenting() || self.document().is_none() { return; }
        self.leave_field(window, cx);
        self.set_reading(false, cx);
        self.finding = false;
        let grown = !window.is_fullscreen();
        if grown { window.toggle_fullscreen(); }
        self.before = Some(Before { flow: self.layout.flow(), fit: self.layout.fit, zoom: self.layout.zoom, grown });
        self.selection = None;
        self.layout.bare = true;
        self.layout.fit = Fit::Page;
        self.layout.set_flow(Flow { paged: true, ..self.layout.flow() });
        window.focus(&self.focus, cx);
        self.start_slide(cx);
        cx.emit(PdfEvent::Presenting(true));
        self.moved(cx);
    }

    pub fn end_presentation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(before) = self.before.take() else { return };
        if before.grown && window.is_fullscreen() { window.toggle_fullscreen(); }
        self.layout.bare = false;
        (self.layout.fit, self.layout.zoom) = (before.fit, before.zoom);
        self.layout.set_flow(before.flow);
        self.start_slide(cx);
        cx.emit(PdfEvent::Presenting(false));
        self.moved(cx);
    }

    /// Turns the page of a presentation. Returns false when there is none.
    pub(super) fn flip(&mut self, forward: bool, cx: &mut Context<Self>) -> bool {
        if !self.presenting() { return false; }
        self.layout.step_row(forward);
        self.start_slide(cx);
        self.moved(cx);
        true
    }

    /// Scrolls down by device pixels. Where pages show one at a time, going on past the end turns the page.
    pub(super) fn scroll_on(&mut self, dx: f64, dy: f64, by_key: bool, cx: &mut Context<Self>) {
        if self.scroll_text(dy, cx) { return; }
        let edge = dy != 0.0 && self.layout.flow().paged && self.layout.at_edge(dy > 0.0);
        self.layout.scroll(dx, dy);
        if edge {
            let now = Instant::now();
            let settling = self.push.turned.is_some_and(|t| now - t < SETTLE);
            if self.push.far * dy < 0.0 || settling { self.push.far = 0.0; }
            if settling && !by_key {
                self.push.turned = Some(now);
            } else {
                self.push.far += dy;
                if by_key || self.push.far.abs() >= PUSH * self.layout.backing {
                    self.push = Push { far: 0.0, turned: Some(now) };
                    if self.layout.step_row(dy > 0.0) && dy < 0.0 { self.layout.go_to_end(); }
                }
            }
        } else { self.push.far = 0.0; }
        self.moved(cx);
    }

    /// Behind the pages.
    pub(crate) fn backdrop(&self) -> Hsla { if self.presenting() { gpui::black() } else { self.theme.background } }

    /// A page before it is drawn, and what is written on it.
    pub(crate) fn sheet(&self) -> (Hsla, Hsla) {
        let (paper, ink) = self.paper.colors().unwrap_or((0xffffff, 0));
        (gpui::rgb(paper).into(), gpui::rgb(ink).into())
    }

    // Small pictures of the pages, for a list of them.

    /// Page `page` drawn small, as [`PdfView::want_thumbnails`] asked for. A page that changed keeps its old picture until the new one is there.
    pub fn thumbnail(&self, page: usize) -> Option<Arc<RenderImage>> { self.thumbs.get(&page).map(|t| t.image.clone()) }

    /// Asks for small pictures of `pages`, none larger than `width` by `height` pixels. The view tells its observers when one is there.
    /// Call it with the pages a list shows whenever they change; a new call takes the place of the one before.
    pub fn want_thumbnails(&mut self, pages: Range<usize>, width: f64, height: f64, cx: &mut Context<Self>) {
        self.thumbs_wanted = (pages, width, height);
        self.pump(cx);
    }

    pub(super) fn wanted_thumb(&self) -> Option<usize> {
        let (pages, w, h) = &self.thumbs_wanted;
        if *w < 1.0 || *h < 1.0 { return None; }
        pages.clone().take(MAX_THUMBS / 2).find(|p| {
            *p < self.page_count() && self.thumb_drawing != Some(*p) && !self.failed.contains_key(p) && self.thumbs.get(p).is_none_or(|t| t.epoch != self.epoch)
        })
    }

    pub(super) fn draw_thumb(&mut self, page: usize, cx: &mut Context<Self>) {
        let (_, w, h) = self.thumbs_wanted;
        let (pw, ph) = self.layout.size_of(page);
        let scale = (w / pw).min(h / ph);
        let paper = self.paper;
        self.thumb_drawing = Some(page);
        self.answer(cx, move |doc| image_of(doc.render(page, scale)?, paper), move |view, image, cx| {
            view.thumb_drawing = None;
            match image.unwrap_or(Err(Error::Internal)) {
                Ok(image) => {
                    let old = view.thumbs.insert(page, Drawn { image, epoch: view.epoch, used: view.frame });
                    view.trash.extend(old.map(|t| t.image));
                }
                Err(e) => { view.failed.insert(page, e); }
            }
            if view.thumbs.len() > MAX_THUMBS {
                let near = view.thumbs_wanted.0.clone();
                let far = view.thumbs.keys().copied().max_by_key(|p| p.abs_diff(near.start).min(p.abs_diff(near.end)));
                view.trash.extend(far.and_then(|p| view.thumbs.remove(&p)).map(|t| t.image));
            }
            cx.notify();
        });
    }
}

/// Small pictures of pages kept.
const MAX_THUMBS: usize = 300;

/// Drawn pixels as GPUI takes them.
pub(crate) fn image_of(mut bitmap: blood_pdf::Bitmap, paper: Paper) -> Result<Arc<RenderImage>, Error> {
    if let Some((paper, ink)) = paper.colors() { bitmap.recolor(paper, ink); }
    // GPUI takes BGRA. Pages are opaque, so premultiplied or not is the same.
    for p in bitmap.rgba.chunks_exact_mut(4) { p.swap(0, 2); }
    let pixels = RgbaImage::from_raw(bitmap.width, bitmap.height, bitmap.rgba).ok_or(Error::Internal)?;
    Ok(Arc::new(RenderImage::new(vec![Frame::new(pixels)])))
}
