//! Several documents in one window, one of them showing at a time.

use gpui::{
    div, prelude::*, px, AnyView, Context, Entity, EntityId, EventEmitter, FocusHandle, Focusable, MouseButton, Role, ScrollHandle, SharedString, Subscription, Window, App,
};

use crate::view::{actions, PdfView};

/// The words of a [`PdfTabs`], for screen readers.
#[derive(Debug, Clone, PartialEq)]
pub struct TabWords {
    /// The button on a tab: `{name}`.
    pub close: SharedString,
    /// The name of a tab whose document has changes that are not saved: `{name}`.
    pub edited: SharedString,
}

impl Default for TabWords {
    fn default() -> Self { Self { close: "Close {name}".into(), edited: "{name}, not saved".into() } }
}

/// What a host may want to react to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabsEvent {
    /// Another document shows, or none.
    Shown,
    /// The reader wants to close a document that has changes. It stays open: ask what to do with them, then call [`PdfTabs::close`].
    CloseAsked(EntityId),
    /// A document is gone from the tabs.
    Closed(EntityId),
}

struct Tab {
    name: SharedString,
    pdf: Entity<PdfView>,
    /// What shows, which is `pdf` or something around it.
    shown: AnyView,
    _news: Subscription,
}

/// A row of tabs over the document that shows. Each keeps its place, its search and its changes while another one shows. The row hides while
/// there is one document alone, and during a presentation.
pub struct PdfTabs {
    tabs: Vec<Tab>,
    active: usize,
    words: TabWords,
    scroll: ScrollHandle,
    focus: FocusHandle,
}

impl EventEmitter<TabsEvent> for PdfTabs {}

impl PdfTabs {
    pub fn new(cx: &mut Context<Self>) -> Self { Self { tabs: Vec::new(), active: 0, words: TabWords::default(), scroll: ScrollHandle::new(), focus: cx.focus_handle() } }

    pub fn set_words(&mut self, words: TabWords, cx: &mut Context<Self>) { self.words = words; cx.notify(); }

    /// Adds a document behind the one that shows, and shows it. `name` is mostly the name of its file.
    pub fn add(&mut self, name: impl Into<SharedString>, pdf: Entity<PdfView>, window: &mut Window, cx: &mut Context<Self>) {
        let shown = pdf.clone().into();
        self.add_within(name, pdf, shown, window, cx);
    }

    /// Like [`PdfTabs::add`], for a host that puts something around each document, such as a toolbar and a [`PdfSidebar`](crate::PdfSidebar).
    /// `shown` is the view with all of that, and `pdf` in it.
    pub fn add_within(&mut self, name: impl Into<SharedString>, pdf: Entity<PdfView>, shown: AnyView, window: &mut Window, cx: &mut Context<Self>) {
        let news = cx.observe(&pdf, |_, _, cx| cx.notify());
        let at = if self.tabs.is_empty() { 0 } else { self.active + 1 };
        self.tabs.insert(at, Tab { name: name.into(), pdf, shown, _news: news });
        self.turn_to(at, window, cx);
    }

    /// The documents, from left to right.
    pub fn documents(&self) -> impl Iterator<Item = &Entity<PdfView>> { self.tabs.iter().map(|t| &t.pdf) }

    /// The one that shows.
    pub fn active(&self) -> Option<&Entity<PdfView>> { self.tabs.get(self.active).map(|t| &t.pdf) }

    fn place(&self, pdf: EntityId) -> Option<usize> { self.tabs.iter().position(|t| t.pdf.entity_id() == pdf) }

    /// Shows a document that is there, and gives it the keyboard.
    pub fn show(&mut self, pdf: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(at) = self.place(pdf).filter(|&at| at != self.active) { self.turn_to(at, window, cx); }
    }

    /// Shows the next document, or the one before it when `back` is set, and goes around at the ends.
    pub fn step(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let n = self.tabs.len();
        if n > 1 { self.turn_to((self.active + if back { n - 1 } else { 1 }) % n, window, cx); }
    }

    fn turn_to(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        // Nobody could see what is read.
        if let Some(before) = self.tabs.get(self.active).filter(|_| at != self.active) { before.pdf.update(cx, |pdf, cx| if pdf.reading_aloud() { pdf.stop_aloud(cx) }); }
        self.active = at;
        match self.tabs.get(at) { Some(tab) => window.focus(&tab.pdf.focus_handle(cx), cx), None => window.focus(&self.focus, cx) }
        self.scroll.scroll_to_item(at);
        cx.emit(TabsEvent::Shown);
        cx.notify();
    }

    /// Closes a document, or only asks the host with [`TabsEvent::CloseAsked`] when it has changes. The reader's button and key do this.
    pub fn ask_to_close(&mut self, pdf: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.place(pdf) else { return };
        if self.tabs[at].pdf.read(cx).is_edited() { cx.emit(TabsEvent::CloseAsked(pdf)); } else { self.close(pdf, window, cx); }
    }

    /// Closes a document with all its changes.
    pub fn close(&mut self, pdf: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.place(pdf) else { return };
        let gone = self.tabs.remove(at);
        gone.pdf.update(cx, |pdf, cx| if pdf.reading_aloud() { pdf.stop_aloud(cx) });
        if at < self.active { self.active -= 1; } else if at == self.active {
            // The one behind it, or the last.
            self.active = at.min(self.tabs.len().saturating_sub(1));
            self.turn_to(self.active, window, cx);
        }
        cx.emit(TabsEvent::Closed(pdf));
        cx.notify();
    }
}

impl Focusable for PdfTabs {
    fn focus_handle(&self, cx: &App) -> FocusHandle { self.active().map_or(self.focus.clone(), |pdf| pdf.focus_handle(cx)) }
}

impl Render for PdfTabs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.tabs.get(self.active);
        let row = shown.filter(|t| self.tabs.len() > 1 && !t.pdf.read(cx).presenting()).map(|active| {
            let theme = *active.pdf.read(cx).theme();
            let tabs: Vec<_> = self.tabs.iter().enumerate().map(|(i, tab)| {
                let (id, on, edited) = (tab.pdf.entity_id(), i == self.active, tab.pdf.read(cx).is_edited());
                let name = if edited { self.words.edited.replace("{name}", &tab.name).into() } else { tab.name.clone() };
                let close = div()
                    .id("close")
                    .debug_selector(move || format!("close-tab-{i}"))
                    .role(Role::Button)
                    .aria_label(self.words.close.replace("{name}", &tab.name))
                    .flex_none()
                    .px_1()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(move |s| s.bg(theme.text.opacity(0.15)))
                    .child("×")
                    .on_click(cx.listener(move |tabs, _, window, cx| { cx.stop_propagation(); tabs.ask_to_close(id, window, cx); }));
                div()
                    .id(("tab", id))
                    .debug_selector(move || format!("tab-{i}"))
                    .role(Role::Tab)
                    .aria_label(name)
                    .aria_selected(on)
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .max_w(px(220.0))
                    .pl_3()
                    .pr_1()
                    .py_1()
                    .border_r_1()
                    .border_color(theme.border)
                    .cursor_pointer()
                    .when(on, |d| d.bg(theme.background))
                    .when(!on, |d| d.text_color(theme.text.opacity(0.7)).hover(move |s| s.bg(theme.text.opacity(0.08))))
                    // Always there, so that a tab keeps its width.
                    .child(div().flex_none().w(px(8.0)).when(edited, |d| d.child("•")))
                    .child(div().min_w_0().truncate().child(tab.name.clone()))
                    .child(close)
                    .on_click(cx.listener(move |tabs, _, window, cx| tabs.show(id, window, cx)))
                    .on_mouse_down(MouseButton::Middle, cx.listener(move |tabs, _, window, cx| tabs.ask_to_close(id, window, cx)))
            }).collect();
            div()
                .id("tabs")
                .role(Role::TabList)
                .track_scroll(&self.scroll)
                .flex()
                .flex_none()
                .overflow_x_scroll()
                .bg(theme.panel)
                .text_color(theme.text)
                .text_sm()
                .border_b_1()
                .border_color(theme.border)
                .children(tabs)
        });
        div()
            .key_context("PdfTabs")
            .track_focus(&self.focus)
            .on_action(cx.listener(|tabs, _: &actions::NextTab, window, cx| tabs.step(false, window, cx)))
            .on_action(cx.listener(|tabs, _: &actions::PreviousTab, window, cx| tabs.step(true, window, cx)))
            .on_action(cx.listener(|tabs, _: &actions::CloseTab, window, cx| if let Some(id) = tabs.active().map(|p| p.entity_id()) { tabs.ask_to_close(id, window, cx) }))
            .size_full()
            .flex()
            .flex_col()
            .children(row)
            .children(shown.map(|t| div().flex_1().min_h_0().child(t.shown.clone())))
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use super::*;
    use crate::view::tests::sample;
    use gpui::{size, Modifiers, TestAppContext, VisualTestContext};

    type Events = Rc<RefCell<Vec<TabsEvent>>>;

    /// Three documents, of which the last shows.
    fn show(cx: &mut TestAppContext) -> (Entity<PdfTabs>, Vec<Entity<PdfView>>, Events, &mut VisualTestContext) {
        cx.update(crate::init);
        let (tabs, cx) = cx.add_window_view(|_, cx| PdfTabs::new(cx));
        let events = Events::default();
        let docs = cx.update(|window, cx| {
            let events = events.clone();
            cx.subscribe(&tabs, move |_, event: &TabsEvent, _| events.borrow_mut().push(*event)).detach();
            ["a.pdf", "b.pdf", "c.pdf"].map(|name| {
                let pdf = cx.new(|cx| PdfView::new(sample(), window, cx));
                tabs.update(cx, |tabs, cx| tabs.add(name, pdf.clone(), window, cx));
                pdf
            }).to_vec()
        });
        cx.simulate_resize(size(px(600.0), px(300.0)));
        cx.run_until_parked();
        events.borrow_mut().clear();
        (tabs, docs, events, cx)
    }

    fn press(id: &'static str, cx: &mut VisualTestContext) {
        let at = cx.debug_bounds(id).unwrap_or_else(|| panic!("no {id}")).center();
        cx.simulate_mouse_move(at, None, Modifiers::none());
        cx.simulate_click(at, Modifiers::none());
        cx.run_until_parked();
    }

    fn active(tabs: &Entity<PdfTabs>, cx: &mut VisualTestContext) -> Option<Entity<PdfView>> { tabs.read_with(cx, |t, _| t.active().cloned()) }

    #[gpui::test]
    fn each_document_keeps_its_place_and_gets_the_keys(cx: &mut TestAppContext) {
        let (tabs, docs, events, cx) = show(cx);
        assert_eq!(active(&tabs, cx), Some(docs[2].clone()));
        cx.simulate_keystrokes("end");
        cx.run_until_parked();
        press("tab-0", cx);
        assert_eq!((active(&tabs, cx), events.borrow().as_slice()), (Some(docs[0].clone()), &[TabsEvent::Shown][..]));
        let pages = |cx: &mut VisualTestContext| docs.iter().map(|d| d.read_with(cx, |d, _| d.current_page())).collect::<Vec<_>>();
        assert_eq!(pages(cx), [0, 0, 2]);
        // Around at the ends, and the keys go to what shows.
        cx.simulate_keystrokes("ctrl-shift-tab");
        assert_eq!(active(&tabs, cx), Some(docs[2].clone()));
        cx.simulate_keystrokes("ctrl-tab ctrl-tab end");
        cx.run_until_parked();
        assert_eq!((active(&tabs, cx), pages(cx)), (Some(docs[1].clone()), vec![0, 2, 2]));
    }

    #[gpui::test]
    fn a_document_with_changes_is_not_closed_unasked(cx: &mut TestAppContext) {
        let (tabs, docs, events, cx) = show(cx);
        let ids: Vec<EntityId> = docs.iter().map(|d| d.entity_id()).collect();
        let area = blood_pdf::Rect { x0: 20.0, y0: 30.0, x1: 60.0, y1: 50.0 };
        docs[0].update(cx, |d, cx| d.add_annotation(0, blood_pdf::Annotation::new(blood_pdf::AnnotationKind::Rectangle, area), cx));
        cx.run_until_parked();
        press("close-tab-0", cx);
        assert_eq!(events.borrow().as_slice(), [TabsEvent::CloseAsked(ids[0])]);
        assert_eq!((tabs.read_with(cx, |t, _| t.documents().count()), active(&tabs, cx)), (3, Some(docs[2].clone())));
        cx.update(|window, cx| tabs.update(cx, |t, cx| t.close(ids[0], window, cx)));
        cx.run_until_parked();
        // What shows stays.
        assert_eq!(active(&tabs, cx), Some(docs[2].clone()));
        cx.simulate_keystrokes(command!("w"));
        cx.run_until_parked();
        assert_eq!(active(&tabs, cx), Some(docs[1].clone()));
        // One alone needs no row.
        assert!(cx.debug_bounds("tab-0").is_none());
        cx.simulate_keystrokes(command!("w"));
        cx.run_until_parked();
        assert_eq!(active(&tabs, cx), None);
        assert_eq!(events.borrow().iter().filter(|e| matches!(e, TabsEvent::Closed(_))).count(), 3);
    }
}
