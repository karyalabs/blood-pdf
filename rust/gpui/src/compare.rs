//! Two versions of a document side by side, with a list of what is different.

use std::{
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc,
    },
    time::Duration,
};

use blood_pdf::{compare, Change, ChangeKind, CompareOptions, Comparison, Place, Rect, Version};
use gpui::{
    div, prelude::*, px, uniform_list, AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable, Hsla, Role, ScrollStrategy, SharedString,
    Subscription, Task, UniformListScrollHandle, Window,
};

use crate::view::{actions, PdfEvent, PdfTheme, PdfView};

/// The words of a [`PdfCompare`], English unless the host sets others. `{…}` stands for what is put in there.
#[derive(Debug, Clone, PartialEq)]
pub struct CompareWords {
    /// Over the two versions, for the host to put file names in.
    pub old: SharedString,
    pub new: SharedString,
    /// While it works: `{percent}`.
    pub comparing: SharedString,
    pub failed: SharedString,
    pub no_differences: SharedString,
    /// `{count}`.
    pub differences: SharedString,
    pub one_difference: SharedString,
    /// Pages of which nothing is known: `{count}`.
    pub unread: SharedString,
    pub previous: SharedString,
    pub next: SharedString,
    /// What happened, before the page.
    pub added: SharedString,
    pub removed: SharedString,
    pub replaced: SharedString,
    pub moved: SharedString,
    pub restyled: SharedString,
    pub resized: SharedString,
    pub page_added: SharedString,
    pub page_removed: SharedString,
    pub page_moved: SharedString,
    /// In place of the words of a change that is not one of text.
    pub drawing: SharedString,
    /// Where it is, `{page}`, and how many pages more have the same, `{more}`.
    pub on_page: SharedString,
    pub on_pages: SharedString,
}

impl Default for CompareWords {
    fn default() -> Self {
        Self {
            old: "Before".into(),
            new: "After".into(),
            comparing: "Comparing, {percent}%".into(),
            failed: "These files cannot be compared.".into(),
            no_differences: "No differences".into(),
            differences: "{count} differences".into(),
            one_difference: "1 difference".into(),
            unread: "Pages that cannot be read: {count}".into(),
            previous: "Previous difference".into(),
            next: "Next difference".into(),
            added: "Added".into(),
            removed: "Removed".into(),
            replaced: "Changed".into(),
            moved: "Moved".into(),
            restyled: "Looks different".into(),
            resized: "Page size".into(),
            page_added: "Page added".into(),
            page_removed: "Page removed".into(),
            page_moved: "Page moved".into(),
            drawing: "Picture or drawing".into(),
            on_page: "page {page}".into(),
            on_pages: "page {page} and {more} more".into(),
        }
    }
}

enum Work {
    /// One of the views has no document yet.
    Waiting,
    /// How much is done, in thousandths, and what stops it.
    Busy { done: Arc<AtomicU32>, stop: Arc<AtomicBool> },
    Failed,
    Done(Comparison),
}

/// Shows two [`PdfView`]s side by side, marks in both what is different, and lists it. Scrolling or zooming one takes the other along, so that
/// the same lines stay next to each other. It fills the element it is put in, in the colors of the new version's view. The views are the
/// host's, which can go on using them; it hears what the reader chose from a [`PdfCompare`]'s own `usize` events, the number of a change.
///
/// ```no_run
/// # fn f(old: Vec<u8>, new: Vec<u8>, window: &mut gpui::Window, cx: &mut gpui::App) {
/// use gpui::AppContext as _;
/// use blood_pdf_gpui::{PdfCompare, PdfView};
/// let old = cx.new(|cx| PdfView::new(old, window, cx));
/// let new = cx.new(|cx| PdfView::new(new, window, cx));
/// let compare = cx.new(|cx| PdfCompare::new(old, new, cx));
/// # }
/// ```
pub struct PdfCompare {
    /// The old and the new version.
    sides: [Entity<PdfView>; 2],
    words: CompareWords,
    options: CompareOptions,
    work: Work,
    current: Option<usize>,
    together: bool,
    /// Where each view was when it was last looked at: page, height and zoom.
    seen: [(usize, f32, f64); 2],
    list: UniformListScrollHandle,
    focus: FocusHandle,
    task: Task<()>,
    _subscriptions: [Subscription; 4],
}

impl EventEmitter<usize> for PdfCompare {}

impl Focusable for PdfCompare {
    fn focus_handle(&self, _: &App) -> FocusHandle { self.focus.clone() }
}

impl Drop for PdfCompare {
    fn drop(&mut self) { self.stop(); }
}

/// How much of the page's color a mark lets through, and that of the change the reader is at.
const FAINT: f32 = 0.25;
const STRONG: f32 = 0.5;

/// A color and a sign, since not everybody tells the colors apart.
fn look_of(kind: ChangeKind) -> (u32, &'static str) {
    match kind {
        ChangeKind::Added | ChangeKind::DrawingAdded | ChangeKind::PageAdded => (0x22c55e, "+"),
        ChangeKind::Removed | ChangeKind::DrawingRemoved | ChangeKind::PageRemoved => (0xef4444, "−"),
        ChangeKind::Replaced | ChangeKind::DrawingChanged | ChangeKind::PageResized => (0xf59e0b, "≠"),
        ChangeKind::Moved | ChangeKind::DrawingMoved | ChangeKind::PageMoved => (0x3b82f6, "→"),
        ChangeKind::Restyled => (0xa855f7, "A"),
    }
}

/// The colored areas of a change on one side.
fn tints<'a>(places: &'a [Place], color: Hsla) -> impl Iterator<Item = (usize, Rect, Hsla)> + 'a {
    // Where something is missing there is a thin line.
    let area = |r: &Rect| if r.x1 > r.x0 { *r } else { Rect { x0: r.x0 - 0.75, x1: r.x0 + 0.75, ..*r } };
    places.iter().flat_map(move |p| p.areas.iter().filter(|r| r.y1 > r.y0).map(move |r| (p.page, area(r), color)))
}

impl PdfCompare {
    pub fn new(old: Entity<PdfView>, new: Entity<PdfView>, cx: &mut Context<Self>) -> Self {
        let event = |me: &mut Self, _: Entity<PdfView>, event: &PdfEvent, cx: &mut Context<Self>| {
            if matches!(event, PdfEvent::Opened | PdfEvent::PagesChanged | PdfEvent::Edited) { me.start(cx) }
        };
        let subscriptions = [
            cx.observe(&old, |me, _, cx| me.follow(0, cx)),
            cx.observe(&new, |me, _, cx| me.follow(1, cx)),
            cx.subscribe(&old, event),
            cx.subscribe(&new, event),
        ];
        // In tests everything runs on one thread.
        let threads = if cfg!(test) { 1 } else { CompareOptions::default().threads };
        let mut me = Self {
            sides: [old, new], words: CompareWords::default(), options: CompareOptions { threads, ..CompareOptions::default() }, work: Work::Waiting, current: None,
            together: true, seen: [(0, 0.0, 0.0); 2], list: UniformListScrollHandle::new(), focus: cx.focus_handle(), task: Task::ready(()), _subscriptions: subscriptions,
        };
        me.start(cx);
        me
    }

    pub fn set_words(&mut self, words: CompareWords, cx: &mut Context<Self>) {
        self.words = words;
        cx.notify();
    }

    /// Compares again with other options.
    pub fn set_options(&mut self, options: CompareOptions, cx: &mut Context<Self>) {
        if options == self.options { return; }
        self.options = options;
        self.start(cx);
    }

    /// Whether scrolling and zooming one version takes the other along.
    pub fn set_together(&mut self, together: bool, cx: &mut Context<Self>) {
        self.together = together;
        cx.notify();
    }

    /// What was found, once it is.
    pub fn comparison(&self) -> Option<&Comparison> { if let Work::Done(found) = &self.work { Some(found) } else { None } }

    pub fn current(&self) -> Option<usize> { self.current }

    fn changes(&self) -> &[Change] { self.comparison().map_or(&[], |c| &c.changes) }

    fn stop(&self) { if let Work::Busy { stop, .. } = &self.work { stop.store(true, Ordering::Relaxed); } }

    fn start(&mut self, cx: &mut Context<Self>) {
        self.stop();
        self.current = None;
        self.work = Work::Waiting;
        for side in self.sides.clone() { side.update(cx, |view, cx| view.set_tints(Vec::new(), cx)); }
        cx.notify();
        let (Some(old), Some(new)) = (self.sides[0].read(cx).document().cloned(), self.sides[1].read(cx).document().cloned()) else { return };
        let (done, stop, options) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false)), self.options);
        self.work = Work::Busy { done: done.clone(), stop: stop.clone() };
        let found = self.sides[1].read(cx).workers.run_untimed(move || {
            compare(&old, &new, options, &|part| {
                done.fetch_max((part * 1000.0) as u32, Ordering::Relaxed);
                !stop.load(Ordering::Relaxed)
            })
        });
        let ticks = cx.spawn(async move |me, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(150)).await;
                if me.update(cx, |_, cx| cx.notify()).is_err() { return; }
            }
        });
        self.task = cx.spawn(async move |me, cx| {
            let found = found.await.ok().flatten();
            drop(ticks);
            let _ = me.update(cx, |me, cx| {
                me.work = found.map_or(Work::Failed, Work::Done);
                me.paint(cx);
                me.align(1, cx);
                cx.notify();
            });
        });
    }

    /// Colors both versions.
    fn paint(&self, cx: &mut Context<Self>) {
        for (i, side) in self.sides.iter().enumerate() {
            let mut all = Vec::new();
            for (at, change) in self.changes().iter().enumerate() {
                // A page that is there in both is not to be read through color.
                if matches!(change.kind, ChangeKind::PageResized | ChangeKind::PageMoved) && self.current != Some(at) { continue; }
                let color = Hsla::from(gpui::rgb(look_of(change.kind).0)).opacity(if self.current == Some(at) { STRONG } else { FAINT });
                all.extend(tints(if i == 0 { &change.old } else { &change.new }, color));
            }
            side.update(cx, |view, cx| view.set_tints(all, cx));
        }
    }

    /// Goes to a change, in both versions.
    pub fn go_to(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(change) = self.changes().get(i) else { return };
        let places = [change.old.first(), change.new.first()].map(|p| p.and_then(|p| Some((p.page, *p.areas.first()?))));
        self.current = Some(i);
        self.list.scroll_to_item(i, ScrollStrategy::Center);
        for (side, place) in self.sides.clone().iter().zip(places) {
            let Some((page, area)) = place else { continue };
            // Of a passage longer than the view, the start.
            let area = Rect { y1: area.y1.min(area.y0 + 40.0), ..area };
            side.update(cx, |view, cx| view.show_area(page, area, cx));
        }
        self.seen = [self.stand(0, cx), self.stand(1, cx)];
        self.paint(cx);
        cx.emit(i);
        cx.notify();
    }

    pub fn next(&mut self, cx: &mut Context<Self>) {
        let count = self.changes().len();
        if count > 0 { self.go_to(self.current.map_or(0, |c| (c + 1) % count), cx); }
    }

    pub fn previous(&mut self, cx: &mut Context<Self>) {
        let count = self.changes().len();
        if count > 0 { self.go_to(self.current.map_or(count - 1, |c| (c + count - 1) % count), cx); }
    }

    fn stand(&self, side: usize, cx: &App) -> (usize, f32, f64) {
        let view = self.sides[side].read(cx);
        let (page, y) = view.line_of_sight();
        (page, y, view.zoom())
    }

    /// One of the versions may have moved.
    fn follow(&mut self, side: usize, cx: &mut Context<Self>) {
        cx.notify();
        let (now, was) = (self.stand(side, cx), self.seen[side]);
        if now == was { return; }
        self.seen[side] = now;
        if !self.together || self.comparison().is_none() { return; }
        if now.2 != was.2 {
            self.sides[1 - side].update(cx, |view, cx| if view.zoom() != now.2 { view.set_zoom(now.2, cx) });
        }
        self.align(side, cx);
    }

    /// Brings the other version to what `side` shows.
    fn align(&mut self, side: usize, cx: &mut Context<Self>) {
        if !self.together { return; }
        let Some(found) = self.comparison() else { return };
        let (page, y, _) = self.stand(side, cx);
        let (page, y) = found.across(if side == 0 { Version::Old } else { Version::New }, page, y);
        self.sides[1 - side].update(cx, |view, cx| view.bring_to_sight(page, y, cx));
        self.seen = [self.stand(0, cx), self.stand(1, cx)];
    }

    fn rows(&self, rows: std::ops::Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = *self.sides[1].read(cx).theme();
        let words = &self.words;
        rows.filter_map(|i| {
            let change = self.changes().get(i)?;
            let (color, sign) = look_of(change.kind);
            let what = match change.kind {
                ChangeKind::Added | ChangeKind::DrawingAdded => &words.added,
                ChangeKind::Removed | ChangeKind::DrawingRemoved => &words.removed,
                ChangeKind::Replaced | ChangeKind::DrawingChanged => &words.replaced,
                ChangeKind::Moved | ChangeKind::DrawingMoved => &words.moved,
                ChangeKind::Restyled => &words.restyled,
                ChangeKind::PageAdded => &words.page_added,
                ChangeKind::PageRemoved => &words.page_removed,
                ChangeKind::PageMoved => &words.page_moved,
                ChangeKind::PageResized => &words.resized,
            };
            // What is gone is on a page of the old version.
            let gone = matches!(change.kind, ChangeKind::Removed | ChangeKind::DrawingRemoved | ChangeKind::PageRemoved);
            let (places, view) = if gone { (&change.old, &self.sides[0]) } else { (&change.new, &self.sides[1]) };
            let page = view.read(cx).page_name(places.first().map_or(0, |p| p.page));
            let place = match places.len() {
                0 | 1 => words.on_page.replace("{page}", &page),
                n => words.on_pages.replace("{page}", &page).replace("{more}", &(n - 1).to_string()),
            };
            let flat = |text: &str| text.chars().take(120).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
            let text = match (change.old_text.is_empty(), change.new_text.is_empty()) {
                (true, true) => words.drawing.to_string(),
                (false, false) if change.old_text != change.new_text => format!("{} → {}", flat(&change.old_text), flat(&change.new_text)),
                (true, _) | (false, false) => flat(&change.new_text),
                _ => flat(&change.old_text),
            };
            let head = SharedString::from(format!("{what}, {place}"));
            let row = div()
                .id(i)
                .role(Role::ListItem)
                .aria_label(SharedString::from(format!("{head}: {text}")))
                .w_full()
                .h(px(48.0))
                .px_2()
                .flex()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .when(self.current == Some(i), |d| d.bg(theme.selection))
                .hover(|s| s.bg(theme.text.opacity(0.08)))
                .child(div().flex_none().size(px(18.0)).rounded_sm().bg(gpui::rgb(color)).text_color(gpui::white()).text_xs().flex().items_center().justify_center().child(sign))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_xs().text_color(theme.text.opacity(0.7)).truncate().child(head))
                        .child(div().truncate().child(SharedString::from(text))),
                )
                .on_click(cx.listener(move |me, _, _, cx| me.go_to(i, cx)));
            Some(row.into_any_element())
        })
        .collect()
    }

    fn summary(&self) -> SharedString {
        let words = &self.words;
        match &self.work {
            Work::Waiting => "".into(),
            Work::Busy { done, .. } => words.comparing.replace("{percent}", &(done.load(Ordering::Relaxed) / 10).to_string()).into(),
            Work::Failed => words.failed.clone(),
            Work::Done(found) => match found.changes.len() {
                0 => words.no_differences.clone(),
                1 => words.one_difference.clone(),
                n => words.differences.replace("{count}", &n.to_string()).into(),
            },
        }
    }

    fn step(&self, id: &'static str, sign: &'static str, name: SharedString, theme: PdfTheme, cx: &mut Context<Self>, act: fn(&mut Self, &mut Context<Self>)) -> impl IntoElement {
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(name)
            .px_2()
            .rounded_md()
            .cursor_pointer()
            .hover(move |s| s.bg(theme.text.opacity(0.12)))
            .child(sign)
            .on_click(cx.listener(move |me, _, _, cx| act(me, cx)))
    }
}

impl Render for PdfCompare {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *self.sides[1].read(cx).theme();
        let count = self.changes().len();
        let unread = self.comparison().map_or(0, |c| c.unread.0.len() + c.unread.1.len());
        let title = |name: &SharedString| div().flex_none().px_2().py_1().truncate().bg(theme.panel).border_b_1().border_color(theme.border).child(name.clone());
        let version = |i: usize, name: &SharedString| {
            div().flex_1().min_w_0().h_full().flex().flex_col().border_r_1().border_color(theme.border).child(title(name)).child(div().flex_1().min_h_0().child(self.sides[i].clone()))
        };
        div()
            .size_full()
            .flex()
            .key_context("PdfCompare")
            .track_focus(&self.focus)
            .bg(theme.panel)
            .text_color(theme.text)
            .text_sm()
            .on_action(cx.listener(|me, _: &actions::NextDifference, _, cx| me.next(cx)))
            .on_action(cx.listener(|me, _: &actions::PreviousDifference, _, cx| me.previous(cx)))
            .child(version(0, &self.words.old))
            .child(version(1, &self.words.new))
            .child(
                div()
                    .w(px(260.0))
                    .h_full()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .px_2()
                            .py_1()
                            .border_b_1()
                            .border_color(theme.border)
                            .child(div().flex_1().truncate().child(self.summary()))
                            .when(count > 0, |d| {
                                d.child(self.step("previous-difference", "‹", self.words.previous.clone(), theme, cx, Self::previous))
                                    .child(self.step("next-difference", "›", self.words.next.clone(), theme, cx, Self::next))
                            }),
                    )
                    .when(unread > 0, |d| d.child(div().flex_none().px_2().py_1().child(SharedString::from(self.words.unread.replace("{count}", &unread.to_string())))))
                    .child(
                        uniform_list("differences", count, cx.processor(|me: &mut Self, rows, _, cx| me.rows(rows, cx)))
                            .track_scroll(&self.list)
                            .flex_1(),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::tests::pdf;
    use gpui::{size, TestAppContext, VisualTestContext};

    fn text(lines: &[&str]) -> String {
        let shown: String = lines.iter().map(|l| format!("({l}) Tj 0 -20 Td ")).collect();
        format!("BT /F 10 Tf 10 180 Td {shown}ET")
    }

    fn show<'a>(old: &[String], new: &[String], cx: &'a mut TestAppContext) -> (Entity<PdfCompare>, &'a mut VisualTestContext) {
        cx.update(crate::init);
        let file = |pages: &[String]| pdf(&pages.iter().map(|p| (p.as_str(), "")).collect::<Vec<_>>(), "");
        let (old, new) = (file(old), file(new));
        let (view, cx) = cx.add_window_view(|window, cx| {
            let old = cx.new(|cx| PdfView::new(old, window, cx));
            let new = cx.new(|cx| PdfView::new(new, window, cx));
            PdfCompare::new(old, new, cx)
        });
        cx.simulate_resize(size(px(860.0), px(300.0)));
        cx.run_until_parked();
        (view, cx)
    }

    #[gpui::test]
    fn differences_are_listed_and_gone_to(cx: &mut TestAppContext) {
        let one = text(&["The quick brown fox", "jumps over it"]);
        let two = text(&["A second page here", "with two more lines"]);
        let (view, cx) = show(&[one.clone(), two.clone()], &[one, text(&["A second page here", "with three more lines"])], cx);
        let change = view.read_with(cx, |v, _| v.comparison().unwrap().changes.clone());
        assert_eq!(change.iter().map(|c| (c.kind, c.old_text.as_str(), c.new_text.as_str())).collect::<Vec<_>>(), [(ChangeKind::Replaced, "two", "three")]);
        cx.update(|window, cx| window.focus(&view.focus_handle(cx), cx));
        cx.simulate_keystrokes("f8");
        cx.run_until_parked();
        view.read_with(cx, |v, cx| {
            assert_eq!(v.current(), Some(0));
            for side in &v.sides { assert_eq!((side.read(cx).current_page(), side.read(cx).highlights(1).len()), (1, 1)); }
        });
    }

    #[gpui::test]
    fn scrolling_one_takes_the_other_along(cx: &mut TestAppContext) {
        let page = |i: usize| text(&[&format!("Heading number{i} alone"), &format!("body{i} of this{i} page{i}")]);
        let old: Vec<String> = (0..4).map(page).collect();
        let mut new = old.clone();
        new.insert(1, text(&["Wholly unlike others", "completely fresh material"]));
        let (view, cx) = show(&old, &new, cx);
        let sides = view.read_with(cx, |v, _| v.sides.clone());
        assert_eq!(view.read_with(cx, |v, _| v.changes().iter().map(|c| c.kind).collect::<Vec<_>>()), [ChangeKind::PageAdded]);
        let scroll = |side: usize, page: usize, cx: &mut VisualTestContext| {
            sides[side].update(cx, |v, cx| v.bring_to_sight(page, 40.0, cx));
            cx.run_until_parked();
            [0, 1].map(|i| sides[i].read_with(cx, |v, _| v.line_of_sight().0))
        };
        assert_eq!(scroll(1, 3, cx), [2, 3]);
        assert_eq!(scroll(0, 1, cx), [1, 2]);
        // Each on its own.
        view.update(cx, |v, cx| v.set_together(false, cx));
        assert_eq!(scroll(1, 4, cx), [1, 4]);
    }

    #[gpui::test]
    fn the_same_file_has_no_differences(cx: &mut TestAppContext) {
        let one = text(&["The same", "all over"]);
        let (view, cx) = show(&[one.clone()], &[one], cx);
        assert_eq!(view.read_with(cx, |v, _| v.summary()), "No differences");
        cx.simulate_keystrokes("f8");
        assert_eq!(view.read_with(cx, |v, _| v.current()), None);
    }
}
