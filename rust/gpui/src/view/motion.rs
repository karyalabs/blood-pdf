//! Pages that move by themselves: slowly down while someone reads, and one after the other in a presentation.

use super::*;

/// The slowest and the fastest that pages scroll by themselves, in points a second, and how much faster or slower a key makes them.
const SLOWEST: f64 = 5.0;
const FASTEST: f64 = 2000.0;
const FASTER: f64 = 1.25;
/// How fast they start.
const READING: f64 = 40.0;
/// No page of a presentation goes by faster.
const SHORTEST: Duration = Duration::from_millis(100);

#[derive(Default)]
pub(super) struct Motion {
    /// Points a second, down the pages.
    speed: Option<f64>,
    last: Option<Instant>,
    /// What is left of the last step: the view moves by whole pixels.
    rest: f64,
    /// How long a page of a presentation shows, and the wait for its end.
    slide: Option<Duration>,
    wait: Option<Task<()>>,
}

impl PdfView {
    /// How fast the pages scroll by themselves, in points a second.
    pub fn auto_scroll(&self) -> Option<f64> { self.motion.speed }

    /// Scrolls the pages by themselves at this speed, in points a second, until their end or until Escape. Up and Down change the speed.
    pub fn set_auto_scroll(&mut self, speed: Option<f64>, cx: &mut Context<Self>) {
        self.motion.speed = speed.filter(|s| s.is_finite()).map(|s| s.clamp(SLOWEST, FASTEST));
        self.motion.last = None;
        self.motion.rest = 0.0;
        cx.notify();
    }

    pub(super) fn toggle_auto_scroll(&mut self, cx: &mut Context<Self>) {
        let speed = if self.motion.speed.is_some() { None } else { Some(READING) };
        self.set_auto_scroll(speed, cx);
    }

    /// Ends the scrolling. Returns whether there was any.
    pub(super) fn motion_stops(&mut self, cx: &mut Context<Self>) -> bool {
        let on = self.motion.speed.is_some();
        if on { self.set_auto_scroll(None, cx); }
        on
    }

    /// Makes pages that scroll by themselves faster or slower. Returns whether they do.
    pub(super) fn change_speed(&mut self, faster: bool, cx: &mut Context<Self>) -> bool {
        let Some(speed) = self.motion.speed else { return false };
        self.motion.speed = Some((if faster { speed * FASTER } else { speed / FASTER }).clamp(SLOWEST, FASTEST));
        cx.notify();
        true
    }

    /// Moves the pages on by the time since the last frame, and asks for the next one.
    pub(super) fn roll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(speed) = self.motion.speed else { return };
        let now = Instant::now();
        // After a pause, such as a window that was hidden, it goes on from where it was.
        let passed = self.motion.last.replace(now).map_or(0.0, |t| (now - t).as_secs_f64().min(0.1));
        if self.dragging() { return window.request_animation_frame(); }
        self.advance(speed * passed, cx);
        if self.motion.speed.is_some() { window.request_animation_frame(); }
    }

    /// Moves the pages on by `points`. At the end of the document it is over.
    pub(super) fn advance(&mut self, points: f64, cx: &mut Context<Self>) {
        let way = self.motion.rest + points * self.layout.backing;
        let step = way.floor();
        self.motion.rest = way - step;
        if step < 1.0 { return; }
        let from = self.layout.y;
        self.layout.scroll(0.0, step);
        if self.layout.y == from && !(self.layout.flow().paged && self.layout.step_row(true)) { self.motion.speed = None; }
        self.tell(cx);
    }

    /// What [`PdfView::set_slide_time`] set.
    pub fn slide_time(&self) -> Option<Duration> { self.motion.slide }

    /// Turns the pages of a presentation by themselves, whatever times the file has. `None` goes back to the file's. A page that the reader turns to shows for the whole time too.
    pub fn set_slide_time(&mut self, time: Option<Duration>, cx: &mut Context<Self>) {
        self.motion.slide = time.map(|t| t.max(SHORTEST));
        self.start_slide(cx);
    }

    /// Begins the time of the page that shows now.
    pub(super) fn start_slide(&mut self, cx: &mut Context<Self>) {
        self.motion.wait = None;
        if !self.presenting() { return; }
        if let Some(time) = self.motion.slide { return self.wait(time, cx); }
        let page = self.current_page();
        self.answer(cx, move |doc| doc.page_time(page), move |view, time, cx| {
            let still = view.presenting() && view.current_page() == page && view.motion.slide.is_none();
            if let Some(Ok(Some(time))) = time.filter(|_| still) { view.wait(time.max(SHORTEST), cx); }
        });
    }

    fn wait(&mut self, time: Duration, cx: &mut Context<Self>) {
        self.motion.wait = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(time).await;
            // This begins the next wait, and lets go of this one, which has nothing left to do.
            let _ = view.update(cx, |view, cx| view.flip(true, cx));
        }));
    }
}
