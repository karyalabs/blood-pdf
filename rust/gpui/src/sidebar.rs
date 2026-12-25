//! A list beside the pages: small pictures of them, the document's bookmarks, its layers, the comments on them, the files it carries, or what a
//! search found.

use std::collections::HashSet;

use gpui::{
    div, img, prelude::*, px, uniform_list, AnyElement, App, Context, Entity, ExternalPaths, FocusHandle, Focusable, FontWeight, Role, ScrollStrategy, SharedString, Subscription, UniformListScrollHandle,
    Window,
};

use crate::view::{actions, Choose, PdfEvent, PdfTheme, PdfView, PdfWords};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel { Pages, Outline, Layers, Comments, Files, Hits }

impl Panel {
    fn title(self, words: &PdfWords) -> SharedString {
        match self {
            Panel::Pages => &words.pages,
            Panel::Outline => &words.outline,
            Panel::Layers => &words.layers,
            Panel::Files => &words.attachments,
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
    focus: FocusHandle,
    _subscriptions: [Subscription; 2],
}

impl Focusable for PdfSidebar {
    fn focus_handle(&self, _: &App) -> FocusHandle { self.focus.clone() }
}

/// The pages being dragged, and what shows of them under the pointer.
#[derive(Clone)]
struct DraggedPages {
    pages: Vec<usize>,
    name: SharedString,
    theme: PdfTheme,
}

impl DraggedPages {
    /// Further down they go behind the page they are let go on, so that they can become the last.
    fn go_behind(&self, page: usize) -> bool { self.pages.iter().all(|p| *p < page) }
}

impl Render for DraggedPages {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().px_2().py_1().rounded_md().bg(self.theme.panel).text_color(self.theme.text).text_sm().border_1().border_color(self.theme.border).child(self.name.clone())
    }
}

/// A button over a list.
struct Tool {
    id: &'static str,
    name: SharedString,
    /// Whether there is something for it to do.
    on: bool,
    act: fn(&mut PdfView, &mut Window, &mut Context<PdfView>),
}

/// The room for a small picture, in points.
const THUMB: (f32, f32) = (128.0, 150.0);

impl PdfSidebar {
    pub fn new(pdf: Entity<PdfView>, cx: &mut Context<Self>) -> Self {
        let subscriptions = [
            cx.observe(&pdf, |_, _, cx| cx.notify()),
            cx.subscribe(&pdf, |side, _, event, cx| match event {
                PdfEvent::Opened => side.begin(cx),
                // The bookmarks may be fewer, but the reader stays with the list of pages.
                PdfEvent::PagesChanged => {
                    side.close_bookmarks(cx);
                    side.fold(cx);
                }
                _ => {}
            }),
        ];
        let mut side = Self {
            pdf, panel: Panel::Pages, closed: HashSet::new(), entries: Vec::new(), scroll: UniformListScrollHandle::new(), followed: None,
            focus: cx.focus_handle(), _subscriptions: subscriptions,
        };
        side.begin(cx);
        side
    }

    /// Starts with what the document that was just opened has.
    fn begin(&mut self, cx: &mut Context<Self>) {
        self.close_bookmarks(cx);
        let pdf = self.pdf.read(cx);
        let outline = pdf.outline();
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

    /// Hides what is under the bookmarks that the document has closed.
    fn close_bookmarks(&mut self, cx: &App) {
        let outline = self.pdf.read(cx).outline();
        let parent = |i: usize| outline.get(i + 1).is_some_and(|next| next.depth > outline[i].depth);
        self.closed = (0..outline.len()).filter(|&i| parent(i) && !outline[i].open).collect();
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
        let there = [(Panel::Pages, true), (Panel::Outline, !pdf.outline().is_empty()), (Panel::Layers, !pdf.layers().is_empty()), (Panel::Comments, pdf.annotating() || self.panel == Panel::Comments || pdf.has_comments()), (Panel::Files, !pdf.attachments().is_empty() || pdf.can_change_pages()), (Panel::Hits, pdf.hit_count() > 0)];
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
            let chosen = pdf.is_chosen(page);
            // A chosen page takes the others along.
            let pages = if chosen { pdf.chosen_pages() } else { vec![page] };
            let name = match pages.len() { 1 => pdf.words().page(&pdf.page_name(page)).into(), n => SharedString::from(format!("{}: {n}", pdf.words().pages)) };
            let dragged = DraggedPages { pages, name, theme };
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
                .when(chosen, |d| d.bg(theme.selection))
                .when(!chosen, |d| d.hover(|s| s.bg(theme.text.opacity(0.08))))
                .when(pdf.can_change_pages(), |d| {
                    d.on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
                        .drag_over::<DraggedPages>(move |s, dragged, _, _| {
                            let s = s.border_color(theme.text);
                            if dragged.go_behind(page) { s.border_b_2() } else { s.border_t_2() }
                        })
                        .on_drop(cx.listener(move |side, dragged: &DraggedPages, window, cx| {
                            let before = if dragged.go_behind(page) { page + 1 } else { page };
                            side.pdf.update(cx, |pdf, cx| pdf.move_pages(&dragged.pages, before, window, cx));
                        }))
                        // Files from elsewhere go in front of the page.
                        .drag_over::<ExternalPaths>(move |s, _, _, _| s.border_color(theme.text).border_t_2())
                        .on_drop(cx.listener(move |side, files: &ExternalPaths, window, cx| {
                            side.pdf.update(cx, |pdf, cx| pdf.insert_files(files.paths().to_vec(), page, window, cx));
                        }))
                })
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .child(div().border_2().border_color(if current { gpui::Hsla { a: 1.0, ..theme.selection } } else { theme.border }).children(picture)),
                )
                .child(div().h(px(20.0)).text_xs().when(current, |d| d.font_weight(FontWeight::BOLD)).child(pdf.page_name(page)))
                .on_click(cx.listener(move |side, event: &gpui::ClickEvent, window, cx| {
                    window.focus(&side.focus, cx);
                    let held = event.modifiers();
                    let how = if held.shift { Choose::Through } else if held.secondary(cx) { Choose::Also } else { Choose::Only };
                    side.pdf.update(cx, |pdf, cx| {
                        pdf.choose_page(page, how, cx);
                        if how == Choose::Only { pdf.go_to_page(page, cx); }
                    });
                }))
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

    fn file_rows(&self, rows: std::ops::Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let pdf = self.pdf.read(cx);
        let theme = *pdf.theme();
        rows.filter_map(|i| {
            let file = pdf.attachments().get(i)?;
            let more = if file.description.is_empty() || file.description == file.name { size_words(file.size) } else { format!("{} · {}", size_words(file.size), file.description) };
            let row = div()
                .id(i)
                .w_full()
                .h(px(44.0))
                .px_2()
                .flex()
                .items_center()
                .cursor_pointer()
                .hover(|s| s.bg(theme.text.opacity(0.08)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(file.name.clone()))
                        .child(div().text_xs().truncate().text_color(theme.text.opacity(0.7)).child(more)),
                )
                .when(pdf.can_change_pages(), |d| {
                    let remove = div().id("remove").role(Role::Button).aria_label(pdf.words().remove_attachment.clone()).flex_none().px_2().rounded_md().hover(|s| s.bg(theme.text.opacity(0.16)));
                    d.child(remove.child("×").on_click(cx.listener(move |side, _, window, cx| {
                        cx.stop_propagation();
                        side.pdf.update(cx, |pdf, cx| pdf.remove_attachment(i, window, cx));
                    })))
                })
                .on_click(cx.listener(move |side, _, _, cx| side.pdf.update(cx, |pdf, cx| pdf.take_attachment(i, cx))));
            Some(row.into_any_element())
        })
        .collect()
    }

    /// The buttons over the list of pages.
    fn page_tools(&self, cx: &mut Context<Self>) -> AnyElement {
        let pdf = self.pdf.read(cx);
        let words = pdf.words().clone();
        let (some, all) = (!pdf.chosen_pages().is_empty(), pdf.chosen_pages().len() == pdf.page_count());
        let change = [
            Tool { id: "turn-pages", name: words.turn_pages, on: some, act: |pdf, window, cx| pdf.turn_pages(&pdf.chosen_pages(), 1, window, cx) },
            Tool { id: "delete-pages", name: words.delete_pages, on: some && !all, act: |pdf, window, cx| pdf.delete_pages(&pdf.chosen_pages(), window, cx) },
            Tool { id: "take-pages", name: words.take_pages, on: some, act: |pdf, window, cx| pdf.take_pages(window, cx) },
        ];
        let add = [
            Tool { id: "insert-file", name: words.insert_file, on: true, act: PdfView::ask_to_insert },
            Tool { id: "insert-blank", name: words.insert_blank, on: true, act: |pdf, window, cx| pdf.insert_blank_page(pdf.insertion_point(), window, cx) },
            Tool { id: "page-line", name: words.page_lines.open, on: true, act: PdfView::show_page_line },
        ];
        let steps = self.step_tools(cx);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .child(self.tool_row(change.into_iter().chain(steps).collect(), cx))
            .child(self.tool_row(add.into(), cx))
            .into_any_element()
    }

    /// The buttons over the list of attached files.
    fn file_tools(&self, cx: &mut Context<Self>) -> AnyElement {
        let attach = Tool { id: "attach-file", name: self.pdf.read(cx).words().attach_file.clone(), on: true, act: PdfView::ask_to_attach };
        let tools = std::iter::once(attach).chain(self.step_tools(cx)).collect();
        self.tool_row(tools, cx).into_any_element()
    }

    /// The buttons over the list of comments.
    fn comment_tools(&self, cx: &mut Context<Self>) -> AnyElement {
        let pdf = self.pdf.read(cx);
        let words = &pdf.words().marks;
        let tools = vec![
            Tool { id: "take-comments", name: words.take.clone(), on: pdf.has_comments(), act: |pdf, _, cx| pdf.take_comments(cx) },
            Tool { id: "bring-comments", name: words.bring.clone(), on: pdf.can_comment(), act: |pdf, _, cx| pdf.ask_for_comments(cx) },
        ];
        self.tool_row(tools, cx).into_any_element()
    }

    fn step_tools(&self, cx: &App) -> [Tool; 2] {
        let pdf = self.pdf.read(cx);
        [
            Tool { id: "undo-pages", name: pdf.words().undo.clone(), on: pdf.can_undo_pages(), act: |pdf, _, cx| pdf.undo_pages(cx) },
            Tool { id: "redo-pages", name: pdf.words().redo.clone(), on: pdf.can_redo_pages(), act: |pdf, _, cx| pdf.redo_pages(cx) },
        ]
    }

    fn tool_row(&self, tools: Vec<Tool>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = *self.pdf.read(cx).theme();
        let buttons = tools.into_iter().map(|Tool { id, name, on, act }| {
            div()
                .id(id)
                .role(Role::Button)
                .px_1()
                .py_1()
                .rounded_md()
                .text_xs()
                .child(name)
                .when(!on, |d| d.text_color(theme.text.opacity(0.4)))
                .when(on, |d| {
                    d.cursor_pointer().hover(|s| s.bg(theme.text.opacity(0.08))).on_click(cx.listener(move |side, _, window, cx| {
                        side.pdf.update(cx, |pdf, cx| act(pdf, window, cx));
                    }))
                })
        });
        div().flex().flex_none().justify_between().px_1().border_b_1().border_color(theme.border).children(buttons)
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
            let what = if depth > 0 { words.answer.to_string() } else { format!("{} · {}", pdf.words().page(&pdf.page_name(page)), words.name(a, &pdf.words().handwriting.title)) };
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

/// A size in bytes as people say it.
fn size_words(bytes: u64) -> String {
    match bytes {
        0..1000 => format!("{bytes} B"),
        1000..1_000_000 => format!("{:.0} KB", bytes as f64 / 1e3),
        _ => format!("{:.1} MB", bytes as f64 / 1e6),
    }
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
            Panel::Files => pdf.attachments().len(),
            Panel::Hits => pdf.hit_count(),
        };
        let none = pdf.words().marks.no_comments.clone();
        let changing = pdf.can_change_pages();
        let tools = match self.panel {
            Panel::Pages if changing => Some(self.page_tools(cx)),
            Panel::Files if changing => Some(self.file_tools(cx)),
            Panel::Comments => Some(self.comment_tools(cx)),
            _ => None,
        };
        let pdf = self.pdf.read(cx);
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
            .key_context("PdfSidebar")
            .track_focus(&self.focus)
            .on_action(cx.listener(|side, _: &actions::DeletePages, window, cx| side.pdf.update(cx, |pdf, cx| pdf.delete_pages(&pdf.chosen_pages(), window, cx))))
            .on_action(cx.listener(|side, _: &actions::UndoPages, _, cx| side.pdf.update(cx, |pdf, cx| pdf.undo_pages(cx))))
            .on_action(cx.listener(|side, _: &actions::RedoPages, _, cx| side.pdf.update(cx, |pdf, cx| pdf.redo_pages(cx))))
            .on_action(cx.listener(|side, _: &actions::ChooseAllPages, _, cx| side.pdf.update(cx, |pdf, cx| pdf.choose_all_pages(cx))))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.panel)
            .text_color(theme.text)
            .text_sm()
            // Files let go beside the rows go to the end of the list.
            .when(changing && matches!(panel, Panel::Pages | Panel::Files), |d| {
                d.on_drop(cx.listener(move |side, files: &ExternalPaths, window, cx| {
                    let files = files.paths().to_vec();
                    side.pdf.update(cx, |pdf, cx| if panel == Panel::Files { pdf.attach_files(files, window, cx) } else { pdf.insert_files(files, pdf.page_count(), window, cx) });
                }))
            })
            .child(div().flex().flex_none().flex_wrap().border_b_1().border_color(theme.border).children(tabs))
            .children(tools)
            .when(panel == Panel::Comments && count == 0, |d| d.child(div().flex_none().p_2().text_color(theme.text.opacity(0.7)).child(none)))
            .child(
                uniform_list(
                    ("list", panel as usize),
                    count,
                    cx.processor(move |side: &mut Self, rows, window, cx| match panel {
                        Panel::Pages => side.page_rows(rows, window, cx),
                        Panel::Outline => side.outline_rows(rows, cx),
                        Panel::Layers => side.layer_rows(rows, cx),
                        Panel::Files => side.file_rows(rows, cx),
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
