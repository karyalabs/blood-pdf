//! Filling in a form.

use std::{collections::VecDeque, sync::{Arc, Mutex, MutexGuard, PoisonError}};

use blood_pdf::{AnnotationId, Document, Error, Field, FieldId, FieldKind, FieldValue, Rect, Request};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, Focusable, MouseButton, Subscription, Task, Window};

use crate::{
    input::{Input, InputEvent},
    view::{PdfEvent, PdfView},
};

/// Whether the reader can change a field here, or press it.
pub(crate) fn can_fill(f: &Field) -> bool {
    f.id.is_some() && !f.read_only && f.kind != FieldKind::Signature
}

/// Text of several lines as one, with a sign where each line ends, and back.
pub(crate) fn one_line(text: &str) -> String { text.replace('\n', "↵") }

pub(crate) fn many_lines(text: &str) -> String { text.replace('↵', "\n") }

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(PoisonError::into_inner) }

/// Pages whose annotations changed, with the number of one that is new.
pub(crate) type Touched = Vec<(usize, Option<AnnotationId>)>;

enum Edit {
    /// A value for a field, or a press on a button.
    Field(FieldId, Option<FieldValue>),
    Marks(Box<dyn FnOnce(&Document) -> Result<Touched, Error> + Send>),
}

/// Edits on their way to the document. Whichever job runs first puts in all of them, in order, so nothing that is
/// asked of the document later misses one.
#[derive(Clone, Default)]
pub(crate) struct Edits(Arc<EditsInner>);

#[derive(Default)]
struct EditsInner {
    waiting: Mutex<VecDeque<Edit>>,
    turn: Mutex<()>,
    /// What came of edits to annotations, whichever job put them in.
    touched: Mutex<Touched>,
}

impl Edits {
    fn push(&self, edit: Edit) { lock(&self.0.waiting).push_back(edit); }

    pub fn touched(&self) -> Touched { std::mem::take(&mut lock(&self.0.touched)) }

    pub fn put(&self, doc: &Document) -> Result<(), Error> {
        let _turn = lock(&self.0.turn);
        let mut out = Ok(());
        loop {
            let Some(edit) = lock(&self.0.waiting).pop_front() else { return out };
            out = out.and(match edit {
                Edit::Field(id, Some(value)) => doc.set_field(id, value),
                Edit::Field(id, None) => doc.press(id),
                Edit::Marks(change) => change(doc).map(|touched| lock(&self.0.touched).extend(touched)),
            });
        }
    }
}

/// The field the reader is in.
pub(crate) struct Filling {
    pub page: usize,
    pub field: Field,
    /// Where text is typed; `None` for a choice that only takes what it offers.
    input: Option<(Entity<Input>, Subscription)>,
}

#[derive(Default)]
pub(crate) struct Form {
    pub open: Option<Filling>,
    edits: Edits,
    edited: bool,
}

impl Form {
    pub fn push_marks(&self, change: Box<dyn FnOnce(&Document) -> Result<Touched, Error> + Send>) -> Edits {
        self.edits.push(Edit::Marks(change));
        self.edits.clone()
    }

    pub fn set_edited(&mut self) { self.edited = true; }
}

impl PdfView {
    /// Whether something was filled in or annotated since the document was opened or [`PdfView::mark_saved`] was called.
    pub fn is_edited(&self) -> bool { self.form.edited }

    /// Tells the view that the host has stored what [`PdfView::save`] gave it.
    pub fn mark_saved(&mut self, cx: &mut Context<Self>) {
        self.form.edited = false;
        cx.notify();
    }

    /// The file with what was filled in and annotated, the field the reader is in included. It is written on another thread.
    pub fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Task<Result<Vec<u8>, Error>> {
        self.write_file(Document::save, window, cx)
    }

    /// Runs `write` on another thread, once everything typed is in the document.
    pub(crate) fn write_file(
        &mut self, write: impl FnOnce(&Document) -> Result<Vec<u8>, Error> + Send + 'static, window: &mut Window, cx: &mut Context<Self>,
    ) -> Task<Result<Vec<u8>, Error>> {
        self.leave_field(window, cx);
        self.end_writing(true, window, cx);
        self.commit_line(cx);
        let Some(doc) = self.document().cloned() else { return Task::ready(Err(Error::Unreadable)) };
        let edits = self.form.edits.clone();
        let file = self.workers.run_untimed(move || {
            // An edit that did not take has been told of already.
            let _ = edits.put(&doc);
            write(&doc)
        });
        cx.foreground_executor().spawn(async move { file.await.unwrap_or(Err(Error::Internal)) })
    }

    /// Whether the reader is in a field. What is typed there is not in the document before [`PdfView::leave_field`].
    pub fn in_field(&self) -> bool { self.form.open.is_some() }

    /// Goes into a field: turns a box over, or opens a place to type or pick in.
    pub(crate) fn enter_field(&mut self, page: usize, field: Field, click: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_field(window, cx);
        if matches!(field.kind, FieldKind::Check | FieldKind::Radio) && click {
            let on = field.kind == FieldKind::Radio || !field.on;
            // The page is read again soon; a second click may come before that.
            if let Some(f) = self.pages.get_mut(&page).and_then(|p| p.fields.iter_mut().find(|f| f.id == field.id && f.area == field.area)) { f.on = on; }
            return self.fill(&field, Some(FieldValue::On(on)), cx);
        }
        if field.kind == FieldKind::Button && click { return self.fill(&field, None, cx); }
        let types = field.kind == FieldKind::Text || (field.kind == FieldKind::Combo && field.editable);
        let input = types.then(|| {
            let input = cx.new(|cx| Input::new("", field.password, cx));
            input.update(cx, |input, cx| input.set_text(&one_line(&field.value), cx));
            let events = cx.subscribe_in(&input, window, |view, _, event, window, cx| match event {
                InputEvent::Changed => {}
                InputEvent::Submitted { .. } => view.leave_field(window, cx),
                InputEvent::Moved { back } => view.next_field(!back, window, cx),
                InputEvent::Cancelled => view.drop_field(window, cx),
            });
            window.focus(&input.focus_handle(cx), cx);
            (input, events)
        });
        self.form.open = Some(Filling { page, field, input });
        cx.notify();
    }

    /// Leaves the open field without its changes.
    pub(crate) fn drop_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.open.take().is_none() { return; }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Leaves the open field and keeps what was typed.
    pub fn leave_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &self.form.open else { return };
        let typed = open.input.as_ref().map(|i| many_lines(i.0.read(cx).text())).filter(|t| *t != open.field.value);
        let field = open.field.clone();
        self.drop_field(window, cx);
        if let Some(text) = typed { self.fill(&field, Some(FieldValue::Text(text)), cx); }
    }

    /// Puts a value in a field, or presses a button without one.
    fn fill(&mut self, field: &Field, value: Option<FieldValue>, cx: &mut Context<Self>) {
        let (Some(id), Some(doc)) = (field.id, self.document().cloned()) else { return };
        self.form.edits.push(Edit::Field(id, value));
        self.form.edited = true;
        let (edits, document) = (self.form.edits.clone(), self.opened);
        let done = self.workers.run_untimed(move || edits.put(&doc));
        cx.spawn(async move |view, cx| {
            let done = done.await.unwrap_or(Err(Error::Internal));
            let _ = view.update(cx, |view, cx| {
                if view.opened != document { return; }
                // Drawn again even when it failed, for what the page shows is what the document holds.
                view.redraw(cx);
                cx.emit(done.map_or_else(PdfEvent::NotFilled, |_| PdfEvent::Edited));
                view.serve(cx);
            });
        })
        .detach();
    }

    /// Goes to a page the form asks for, and leaves the rest to the host.
    pub(crate) fn serve(&mut self, cx: &mut Context<Self>) {
        for request in self.document().map(Document::take_requests).unwrap_or_default() {
            match request {
                Request::Page(page) if page < self.page_count() => self.go_to_page(page, cx),
                Request::Page(_) | Request::Focus(_) => {}
                other => cx.emit(PdfEvent::Asked(other)),
            }
        }
    }

    /// Goes to the next field the reader can fill in, or the one before, on whichever page it is.
    pub(crate) fn next_field(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &self.form.open else { return };
        let (from, id, area) = (open.page, open.field.id, open.field.area);
        self.leave_field(window, cx);
        let Some(doc) = self.document().cloned() else { return };
        let (edits, document) = (self.form.edits.clone(), self.opened);
        let next = self.workers.run_untimed(move || {
            let _ = edits.put(&doc);
            let pages: Vec<usize> = if forward { (from..doc.page_count()).collect() } else { (0..=from).rev().collect() };
            pages.into_iter().find_map(|page| {
                let mut fields = doc.fields(page).ok()?;
                if !forward { fields.reverse(); }
                let past = fields.iter().position(|f| page == from && f.id == id && f.area == area).map_or(0, |i| i + 1);
                fields.into_iter().skip(past).find(can_fill).map(|f| (page, f))
            })
        });
        self.hopping = cx.spawn_in(window, async move |view, cx| {
            let Ok(Some((page, field))) = next.await else { return };
            let _ = view.update_in(cx, |view, window, cx| {
                if view.opened != document { return; }
                view.layout.reveal(page, field.area);
                view.enter_field(page, field, false, window, cx);
                view.moved(cx);
            });
        });
    }

    /// Turns over the box the keyboard is in, or presses the button. Returns whether it is in one.
    pub(crate) fn toggle_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(open) = self.form.open.as_ref().filter(|o| matches!(o.field.kind, FieldKind::Check | FieldKind::Radio | FieldKind::Button)) else { return false };
        let (page, mut field) = (open.page, open.field.clone());
        self.enter_field(page, field.clone(), true, window, cx);
        // The keyboard stays there.
        field.on = field.kind == FieldKind::Radio || !field.on;
        self.enter_field(page, field, false, window, cx);
        true
    }

    /// Moves up or down the rows of an open choice. Returns whether one is open.
    pub(crate) fn move_row(&mut self, down: bool, cx: &mut Context<Self>) -> bool {
        let Some(field) = self.form.open.as_ref().map(|o| &o.field).filter(|f| matches!(f.kind, FieldKind::List | FieldKind::Combo)) else {
            return false;
        };
        let last = field.options.len().saturating_sub(1);
        let row = match field.picked.first() {
            Some(&row) => if down { (row + 1).min(last) } else { row.saturating_sub(1) },
            None => 0,
        };
        if row < field.options.len() && field.picked != [row] { self.pick(vec![row], cx); }
        true
    }

    fn pick(&mut self, rows: Vec<usize>, cx: &mut Context<Self>) {
        let Some(open) = &mut self.form.open else { return };
        open.field.picked = rows.clone();
        if let Some(row) = rows.first().filter(|_| open.input.is_some()).and_then(|&r| open.field.options.get(r)) {
            open.field.value = row.clone();
            let input = open.input.as_ref().map(|i| i.0.clone());
            let row = one_line(row);
            if let Some(input) = input { input.update(cx, |input, cx| input.set_text(&row, cx)); }
        }
        let field = open.field.clone();
        self.fill(&field, Some(FieldValue::Picked(rows)), cx);
        cx.notify();
    }

    fn click_row(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &self.form.open else { return };
        if !open.field.several {
            self.pick(vec![row], cx);
            return self.leave_field(window, cx);
        }
        let mut rows = open.field.picked.clone();
        match rows.iter().position(|&r| r == row) {
            Some(i) => { rows.remove(i); }
            None => { rows.push(row); rows.sort_unstable(); }
        }
        self.pick(rows, cx);
    }

    /// What lies over the page while the reader is in a field.
    pub(crate) fn field_box(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.form.open.as_ref()?;
        if open.page >= self.page_count() { return None; }
        let k = self.layout.backing;
        let s = self.layout.area_spot(open.page, open.field.area);
        let at = |v: f64| px((v / k) as f32);
        let (width, height) = (s.w / k, s.h / k);
        let row = 22.0;
        let theme = *self.theme();
        let choice = matches!(open.field.kind, FieldKind::List | FieldKind::Combo) && !open.field.options.is_empty();
        let tall = (open.field.options.len() as f64 * row).min(8.0 * row) + 2.0;
        // The rows go under the field, or over it when there is no room there.
        let below = s.y + s.h + tall * k <= self.layout.vh || s.y < tall * k;
        let mark = div().absolute().left(at(s.x)).top(at(s.y)).w(at(s.w)).h(at(s.h)).border_2().border_color(theme.selection.alpha(1.0));
        let typed = open.input.as_ref().map(|(input, _)| {
            div().size_full().px_1().overflow_hidden().bg(gpui::white()).text_color(gpui::black())
                .text_size(px((height * 0.6).clamp(8.0, 18.0) as f32))
                .line_height(px((height * 0.85).clamp(10.0, 24.0) as f32))
                .occlude()
                .child(input.clone())
        });
        let rows = choice.then(|| {
            let hover = theme.text.opacity(0.12);
            div()
                .id("rows")
                .absolute()
                .left(at(s.x))
                .top(if below { at(s.y + s.h) } else { at(s.y - tall * k) })
                .w(px(width.max(120.0) as f32))
                .h(px(tall as f32))
                .overflow_y_scroll()
                .bg(theme.panel)
                .border_1()
                .border_color(theme.border)
                .occlude()
                // The keyboard stays in the field.
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .children(open.field.options.iter().enumerate().map(|(i, option)| {
                    div()
                        .id(i)
                        .h(px(row as f32))
                        .px_1()
                        .truncate()
                        .cursor_pointer()
                        .when(open.field.picked.contains(&i), |d| d.bg(theme.selection))
                        .hover(move |s| s.bg(hover))
                        .child(option.clone())
                        .on_click(cx.listener(move |view, _, window, cx| view.click_row(i, window, cx)))
                }))
        });
        Some(div().absolute().size_full().overflow_hidden().child(mark.children(typed)).children(rows).into_any_element())
    }

    /// The fields of a page that can be filled in, to tint them.
    pub(crate) fn fillable(&self, page: usize) -> Vec<Rect> {
        self.pages.get(&page).map_or(Vec::new(), |p| p.fields.iter().filter(|f| can_fill(f) && f.kind != FieldKind::Button).map(|f| f.area).collect())
    }
}
