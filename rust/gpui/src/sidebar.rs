//! A list beside the pages: small pictures of them, the document's bookmarks, its layers, the comments on them, or what a search found.

use std::collections::HashSet;

use gpui::{
    div, img, prelude::*, px, uniform_list, AnyElement, App, Context, Entity, FontWeight, ScrollStrategy, SharedString, Subscription, UniformListScrollHandle,
    Window,
};

use crate::view::{PdfEvent, PdfView, PdfWords};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel { Pages, Outline, Layers, Comments, Hits }

impl Panel {
    fn title(self, words: &PdfWords) -> SharedString {
        match self {
            Panel::Pages => &words.pages,
            Panel::Outline => &words.outline,
            Panel::Layers => &words.layers,
            Panel::Comments => &words.marks.comments,
            Panel::Hits => &words.results,
        }
        .clone()
    }
}

/// Lists the parts of what a [`PdfView`] shows, and goes to the one that is clicked. It fills the element it is put in, in the view's
/// colors; 200 points wide is enough. Put it in the same window as the view.
pub struct PdfSidebar {
    pdf: Entity<PdfView>,
    panel: Panel,
    /// Bookmarks whose children are hidden.
    closed: HashSet<usize>,
    /// The bookmarks that show, once those are left out.
    entries: Vec<usize>,
    scroll: UniformListScrollHandle,
    /// The page or the hit last scrolled to.
    followed: Option<usize>,
    _subscriptions: [Subscription; 2],
}

/// The room for a small picture, in points.
const THUMB: (f32, f32) = (128.0, 150.0);

impl PdfSidebar {
    pub fn new(pdf: Entity<PdfView>, cx: &mut Context<Self>) -> Self {
        let subscriptions = [
            cx.observe(&pdf, |_, _, cx| cx.notify()),
            cx.subscribe(&pdf, |side, _, event, cx| if *event == PdfEvent::Opened { side.begin(cx) }),
        ];
        let mut side = Self {
            pdf, panel: Panel::Pages, closed: HashSet::new(), entries: Vec::new(), scroll: UniformListScrollHandle::new(), followed: None,
            _subscriptions: subscriptions,
        };
        side.begin(cx);
        side
    }

    /// Starts with what the document that was just opened has.
    fn begin(&mut self, cx: &mut Context<Self>) {
        let pdf = self.pdf.read(cx);
        let outline = pdf.outline();
        let parent = |i: usize| outline.get(i + 1).is_some_and(|next| next.depth > outline[i].depth);
        self.closed = (0..outline.len()).filter(|&i| parent(i) && !outline[i].open).collect();
        use blood_pdf::SidePanel as Asked;
        self.panel = match pdf.opening().map(|o| o.panel) {
            Some(Asked::Thumbnails) => Panel::Pages,
            Some(Asked::Layers) if !pdf.layers().is_empty() => Panel::Layers,
            _ if outline.len() > 1 => Panel::Outline,
            _ => Panel::Pages,
        };
        self.fold(cx);
        self.followed = None;
        cx.notify();
    }

    /// Works out which bookmarks show.
    fn fold(&mut self, cx: &App) {
        self.entries.clear();
        let mut under: Option<usize> = None;
        for (i, item) in self.pdf.read(cx).outline().iter().enumerate() {
            if under.is_some_and(|depth| item.depth > depth) { continue; }
            under = self.closed.contains(&i).then_some(item.depth);
            self.entries.push(i);
        }
    }

    pub fn panel(&self) -> Panel { self.panel }

    /// The lists that have something in them now.
    pub fn panels(&self, cx: &App) -> Vec<Panel> {
        let pdf = self.pdf.read(cx);
        let there = [(Panel::Pages, true), (Panel::Outline, !pdf.outline().is_empty()), (Panel::Layers, !pdf.layers().is_empty()), (Panel::Comments, pdf.annotating() || self.panel == Panel::Comments || pdf.has_comments()), (Panel::Hits, pdf.hit_count() > 0)];
        there.into_iter().filter(|p| p.1).map(|p| p.0).collect()
    }

    pub fn show(&mut self, panel: Panel, cx: &mut Context<Self>) {
        if self.panel == panel { return; }
        self.panel = panel;
        self.scroll = UniformListScrollHandle::new();
        self.followed = None;
        cx.notify();
    }

    fn page_rows(&self, rows: std::ops::Range<usize>, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let k = f64::from(window.scale_factor());
        self.pdf.update(cx, |pdf, cx| pdf.want_thumbnails(rows.clone(), f64::from(THUMB.0) * k, f64::from(THUMB.1) * k, cx));
        let pdf = self.pdf.read(cx);
        let theme = *pdf.theme();
        rows.map(|page| {
            let picture = pdf.thumbnail(page).map(|image| {
                let size = image.size(0);
                img(image).w(px(size.width.0 as f32 / k as f32)).h(px(size.height.0 as f32 / k as f32))
            });
            let current = pdf.is_current(page);
            div()
                .id(page)
                .w_full()
                .h(px(THUMB.1 + 36.0))
                .pt_2()
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .cursor_pointer()
                .hover(|s| s.bg(theme.text.opacity(0.08)))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .child(div().border_2().border_color(if current { gpui::Hsla { a: 1.0, ..theme.selection } } else { theme.border }).children(picture)),
                )
                .child(div().h(px(20.0)).text_xs().when(current, |d| d.font_weight(FontWeight::BOLD)).child(pdf.page_name(page)))
                .on_click(cx.listener(move |side, _, _, cx| side.pdf.update(cx, |pdf, cx| pdf.go_to_page(page, cx))))
                .into_any_element()
        })
        .collect()
    }

    fn outline_rows(&self, rows: std::ops::Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let pdf = self.pdf.read(cx);
        let theme = *pdf.theme();
        let outline = pdf.outline();
        rows.filter_map(|row| {
            let i = *self.entries.get(row)?;
            let item = outline.get(i)?;
            let parent = outline.get(i + 1).is_some_and(|next| next.depth > item.depth);
            let mark = if !parent { "" } else if self.closed.contains(&i) { "▸" } else { "▾" };
            let target = item.target.clone();
            let row = div()
                .id(i)
                .w_full()
                .py_1()
                .pr_2()
                .pl(px(6.0 + 12.0 * item.depth.min(8) as f32))
                .flex()
                .cursor_pointer()
                .hover(|s| s.bg(theme.text.opacity(0.08)))
                .child(div().id("fold").w(px(16.0)).flex_none().child(mark).when(parent, |d| {
                    d.on_click(cx.listener(move |side, _, _, cx| {
                        if !side.closed.remove(&i) { side.closed.insert(i); }
                        side.fold(cx);
                        cx.stop_propagation();
                        cx.notify();
                    }))
                }))
                .child(div().flex_1().min_w_0().truncate().when(item.bold, |d| d.font_weight(FontWeight::BOLD)).when(item.italic, |d| d.italic()).child(item.title.clone()))
                .on_click(cx.listener(move |side, _, window, cx| side.pdf.update(cx, |pdf, cx| pdf.follow(&target, window, cx))));
            Some(row.into_any_element())
        })
        .collect()
    }

    fn layer_rows(&self, rows: std::ops::Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let pdf = self.pdf.read(cx);
        let theme = *pdf.theme();
        rows.filter_map(|i| {
            let layer = pdf.layers().get(i)?;
            let shown = layer.shown;
            let row = div()
                .id(i)
                .w_full()
                .py_1()
                .px_2()
                .flex()
                .gap_2()
                .cursor_pointer()
                .hover(|s| s.bg(theme.text.opacity(0.08)))
                .child(div().w(px(16.0)).flex_none().child(if shown { "☑" } else { "☐" }))
                .child(div().flex_1().min_w_0().truncate().when(!shown, |d| d.text_color(theme.text.opacity(0.6))).child(layer.name.clone()))
                .on_click(cx.listener(move |side, _, _, cx| side.pdf.update(cx, |pdf, cx| pdf.show_layer(i, !shown, cx))));
            Some(row.into_any_element())
        })
        .collect()
    }

    fn hit_rows(&self, rows: std::ops::Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let pdf = self.pdf.read(cx);
        let theme = *pdf.theme();
        rows.filter_map(|i| {
            let hit = pdf.hit(i)?;
            let row = div()
                .id(i)
                .w_full()
                .h(px(44.0))
                .px_2()
                .flex()
                .flex_col()
                .justify_center()
                .cursor_pointer()
                .when(pdf.current_hit() == Some(i), |d| d.bg(theme.selection))
                .hover(|s| s.bg(theme.text.opacity(0.08)))
                .child(div().text_xs().text_color(theme.text.opacity(0.7)).child(pdf.words().page(&pdf.page_name(hit.page))))
                .child(
                    div()
                        .flex()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        // The end of what comes before is what matters.
                        .child(SharedString::from(tail(&hit.before, 10)))
                        .child(div().flex_none().bg(theme.hit).child(hit.found))
                        .child(SharedString::from(hit.after)),
                )
                .on_click(cx.listener(move |side, _, _, cx| side.pdf.update(cx, |pdf, cx| pdf.go_to_hit(i, cx))));
            Some(row.into_any_element())
        })
        .collect()
    }

    fn comment_rows(&self, rows: std::ops::Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let pdf = self.pdf.read(cx);
        let theme = *pdf.theme();
        let picked = pdf.picked_annotation().map(|(page, a)| (page, a.id));
        let words = &pdf.words().marks;
        let comments = pdf.comments();
        rows.filter_map(|i| {
            let &(page, a, depth) = comments.get(i)?;
            let id = a.id?;
            let what = if depth > 0 { words.answer.to_string() } else { format!("{} · {}", pdf.words().page(&pdf.page_name(page)), words.kind(a.kind)) };
            let head = if a.author.is_empty() { what } else { format!("{what} · {}", a.author) };
            let row = div()
                .id(i)
                .w_full()
                .h(px(44.0))
                .pr_2()
                .pl(px(8.0 + 12.0 * depth.min(5) as f32))
                .flex()
                .flex_col()
                .justify_center()
                .cursor_pointer()
                .when(picked == Some((page, a.id)), |d| d.bg(theme.selection))
                .hover(|s| s.bg(theme.text.opacity(0.08)))
                .child(div().text_xs().truncate().text_color(theme.text.opacity(0.7)).child(head))
                .child(div().truncate().child(a.text.replace('\n', " ")))
                .on_click(cx.listener(move |side, _, _, cx| side.pdf.update(cx, |pdf, cx| pdf.go_to_annotation(page, id, cx))));
            Some(row.into_any_element())
        })
        .collect()
    }

    /// Keeps the current page or hit in sight as the reader moves on.
    fn keep_up(&mut self, cx: &App) {
        let pdf = self.pdf.read(cx);
        let now = match self.panel {
            Panel::Pages => Some(pdf.current_page()),
            Panel::Hits => pdf.current_hit(),
            _ => None,
        };
        if now == self.followed { return; }
        self.followed = now;
        if let Some(i) = now { self.scroll.scroll_to_item(i, ScrollStrategy::Nearest); }
    }
}

/// The last `most` characters of `s`.
fn tail(s: &str, most: usize) -> String {
    let from = s.char_indices().rev().take(most).last().map_or(s.len(), |c| c.0);
    if from > 0 { format!("…{}", &s[from..]) } else { s.to_string() }
}

impl Render for PdfSidebar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panels = self.panels(cx);
        // A search that is over leaves nothing to list.
        if !panels.contains(&self.panel) { self.show(Panel::Pages, cx); }
        self.keep_up(cx);
        if self.panel == Panel::Comments { self.pdf.update(cx, |pdf, cx| pdf.read_comments(cx)); }
        let pdf = self.pdf.read(cx);
        let theme = *pdf.theme();
        let count = match self.panel {
            Panel::Pages => pdf.page_count(),
            Panel::Outline => self.entries.len(),
            Panel::Layers => pdf.layers().len(),
            Panel::Comments => pdf.comments().len(),
            Panel::Hits => pdf.hit_count(),
        };
        let none = pdf.words().marks.no_comments.clone();
        let panel = self.panel;
        let tabs = panels.into_iter().map(|p| {
            div()
                .id(("panel", p as usize))
                .px_2()
                .py_1()
                .cursor_pointer()
                .border_b_2()
                .border_color(if p == panel { theme.text } else { theme.text.opacity(0.0) })
                .child(p.title(pdf.words()))
                .on_click(cx.listener(move |side, _, _, cx| side.show(p, cx)))
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.panel)
            .text_color(theme.text)
            .text_sm()
            .child(div().flex().flex_none().border_b_1().border_color(theme.border).children(tabs))
            .when(panel == Panel::Comments && count == 0, |d| d.child(div().flex_none().p_2().text_color(theme.text.opacity(0.7)).child(none)))
            .child(
                uniform_list(
                    ("list", panel as usize),
                    count,
                    cx.processor(move |side: &mut Self, rows, window, cx| match panel {
                        Panel::Pages => side.page_rows(rows, window, cx),
                        Panel::Outline => side.outline_rows(rows, cx),
                        Panel::Layers => side.layer_rows(rows, cx),
                        Panel::Comments => side.comment_rows(rows, cx),
                        Panel::Hits => side.hit_rows(rows, cx),
                    }),
                )
                .track_scroll(&self.scroll)
                .flex_1()
                .min_h_0(),
            )
    }
}
