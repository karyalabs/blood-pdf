//! The box that asks how to print.

use gpui::AnyElement;

use super::*;
use crate::printer::{page_list, printers, PrintJob, Printer, Sides};

/// What the reader has chosen so far.
pub(super) struct PrintBox {
    /// `None` until the system has said.
    printers: Option<Vec<Printer>>,
    job: PrintJob,
    /// Typed pages; empty for all.
    pages: Entity<Input>,
    /// It is on its way to the printer.
    busy: bool,
    trouble: Option<String>,
    _events: Subscription,
}

/// What a sheet can hold.
const PER_SHEET: [u32; 6] = [1, 2, 4, 6, 9, 16];

impl PdfView {
    /// Whether the document's author lets readers print it.
    pub fn may_print(&self) -> bool { self.rights.print }

    /// What the document's author lets readers do.
    pub fn permissions(&self) -> blood_pdf::Permissions { self.rights }

    /// Asks how to print, in a box over the pages, and prints. A host with a print dialog of its own wants [`PdfView::print_copy`].
    pub fn show_print(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.document().is_none() || self.print.is_some() { return; }
        self.leave_field(window, cx);
        if self.presenting() { self.end_presentation(window, cx); }
        let pages = cx.new(|cx| Input::new("All, or 1-3, 7", false, cx));
        let events = cx.subscribe_in(&pages, window, |view, _, event, window, cx| match event {
            InputEvent::Submitted { .. } => view.print_now(window, cx),
            InputEvent::Cancelled => view.close_print(window, cx),
            InputEvent::Changed => view.say(None, cx),
            InputEvent::Moved { .. } => {}
        });
        window.focus(&pages.focus_handle(cx), cx);
        // Some programs write "untitled" when nobody gave them a title.
        let title = if self.info.title.trim().eq_ignore_ascii_case("untitled") { String::new() } else { self.info.title.clone() };
        let job = PrintJob { title, ..PrintJob::default() };
        let found = self.may_print().then(|| self.workers.run(printers));
        self.print = Some(PrintBox { printers: None, job, pages, busy: false, trouble: None, _events: events });
        cx.notify();
        let Some(found) = found else { return };
        cx.spawn(async move |view, cx| {
            let found = found.await.unwrap_or_default();
            let _ = view.update(cx, |view, cx| {
                let Some(ask) = &mut view.print else { return };
                if let Some(first) = found.first() { ask.job.printer = first.name.clone(); }
                ask.printers = Some(found);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn close_print(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.print.take().is_none() { return; }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// The document for a program that prints: with what was filled in, and without a password. Ask [`PdfView::may_print`] first, and do
    /// not keep it.
    pub fn print_copy(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Task<Result<Vec<u8>, Error>> {
        self.write_file(Document::print_copy, window, cx)
    }

    fn say(&mut self, trouble: Option<String>, cx: &mut Context<Self>) {
        if let Some(ask) = &mut self.print { ask.trouble = trouble; }
        cx.notify();
    }

    fn print_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.page_count();
        let Some(ask) = &mut self.print else { return };
        if ask.busy || ask.printers.as_ref().is_none_or(|p| p.is_empty()) { return; }
        let Some(pages) = page_list(ask.pages.read(cx).text(), count) else {
            return self.say(Some(format!("Pages go from 1 to {count}, as in 1-3, 7.")), cx);
        };
        ask.job.pages = pages;
        ask.busy = true;
        ask.trouble = None;
        let job = ask.job.clone();
        let copy = self.print_copy(window, cx);
        cx.notify();
        cx.spawn_in(window, async move |view, cx| {
            let sent = match copy.await {
                Ok(pdf) => {
                    let Ok(sent) = view.update(cx, |view, _| view.workers.run(move || job.send(&pdf).map_err(|e| e.to_string()))) else { return };
                    sent.await.unwrap_or_else(|_| Err(Error::Internal.to_string()))
                }
                Err(e) => Err(e.to_string()),
            };
            let _ = view.update_in(cx, |view, window, cx| match sent {
                Ok(()) => {
                    view.close_print(window, cx);
                    cx.emit(PdfEvent::Printed);
                }
                Err(e) => {
                    if let Some(ask) = &mut view.print { ask.busy = false; }
                    view.say(Some(format!("Not printed: {e}")), cx);
                }
            });
        })
        .detach();
    }

    #[cfg(test)]
    pub(super) fn pretend_printer(&mut self, name: &str, cx: &mut Context<Self>) {
        if let Some(ask) = &mut self.print { ask.printers = Some(vec![Printer { name: name.into(), default: true }]); }
        cx.notify();
    }

    #[cfg(test)]
    pub(super) fn print_trouble(&self) -> Option<String> { self.print.as_ref()?.trouble.clone() }

    fn choose(&mut self, change: impl FnOnce(&mut PrintJob), cx: &mut Context<Self>) {
        if let Some(ask) = &mut self.print { change(&mut ask.job); }
        cx.notify();
    }

    pub(super) fn print_box(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ask = self.print.as_ref()?;
        let theme = self.theme;
        let row = |name: &'static str| div().flex().items_center().gap_1().child(div().w(px(90.0)).flex_none().child(name));
        let panel = div().w(px(440.0)).max_w_full().max_h_full().flex().flex_col().gap_3().p_4().rounded_lg().bg(theme.panel).border_1().border_color(theme.border).occlude();
        let cancel = self.button("cancel-print", "Cancel", cx, |v, window, cx| v.close_print(window, cx));
        let end = |d: gpui::Div| div().absolute().size_full().flex().items_center().justify_center().occlude().child(d).into_any_element();
        let trouble = match &ask.printers {
            _ if !self.may_print() => Some("The author of this document does not allow printing it."),
            None => Some("Looking for printers"),
            Some(found) if found.is_empty() => Some("No printer was found on this computer."),
            _ => None,
        };
        if let Some(text) = trouble { return Some(end(panel.child(text).child(div().flex().justify_end().child(cancel)))); }
        let job = &ask.job;
        let printers = ask.printers.iter().flatten().enumerate().map(|(i, p)| {
            let name = p.name.clone();
            div()
                .id(("printer", i))
                .px_2()
                .rounded_md()
                .cursor_pointer()
                .truncate()
                .map(|d| if p.name == job.printer { d.bg(theme.selection) } else { d.hover(move |s| s.bg(theme.text.opacity(0.12))) })
                .child(p.name.replace('_', " "))
                .on_click(cx.listener(move |v, _, _, cx| v.choose(|job| job.printer = name.clone(), cx)))
        });
        let printers = div().id("printers").flex_1().min_w_0().max_h(px(110.0)).overflow_y_scroll().children(printers);
        let sides = [("any-side", "As set up", Sides::Any), ("one-side", "One", Sides::One), ("long-edge", "Both", Sides::LongEdge), ("short-edge", "Both, turned up", Sides::ShortEdge)];
        let sheets = PER_SHEET.map(|n| {
            let id = ["on-1", "on-2", "on-4", "on-6", "on-9", "on-16"][PER_SHEET.iter().position(|&x| x == n).unwrap_or(0)];
            self.switch(id, &id[3..], job.per_sheet == n, cx, move |v, cx| v.choose(|job| job.per_sheet = n, cx))
        });
        let body = panel
            .child(row("Printer").items_start().child(printers))
            .child(row("Pages").child(self.field(&ask.pages, px(200.0))).child(self.button("this-page", "This page", cx, |v, _, cx| {
                let page = (v.current_page() + 1).to_string();
                if let Some(ask) = &v.print { ask.pages.update(cx, |input, cx| input.set_text(&page, cx)); }
                v.say(None, cx);
            })))
            .child(
                row("Copies")
                    .child(self.button("fewer", "−", cx, |v, _, cx| v.choose(|job| job.copies = job.copies.max(2) - 1, cx)))
                    .child(div().w(px(32.0)).text_center().child(job.copies.to_string()))
                    .child(self.button("more", "+", cx, |v, _, cx| v.choose(|job| job.copies = (job.copies + 1).min(999), cx))),
            )
            .child(row("Sides").children(sides.map(|(id, label, to)| self.switch(id, label, job.sides == to, cx, move |v, cx| v.choose(|job| job.sides = to, cx)))))
            .child(row("Per side").children(sheets))
            .child(
                row("Size")
                    .child(self.switch("fit-paper", "Fit the paper", job.fit, cx, |v, cx| v.choose(|job| job.fit = true, cx)))
                    .child(self.switch("true-size", "True size", !job.fit, cx, |v, cx| v.choose(|job| job.fit = false, cx))),
            )
            .child(
                row("Color")
                    .child(self.switch("in-color", "As it is", !job.gray, cx, |v, cx| v.choose(|job| job.gray = false, cx)))
                    .child(self.switch("in-gray", "Gray", job.gray, cx, |v, cx| v.choose(|job| job.gray = true, cx))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().child(if ask.busy { "Sending it to the printer".to_string() } else { ask.trouble.clone().unwrap_or_default() }))
                    .child(cancel)
                    .child(self.button("print", "Print", cx, |v, window, cx| v.print_now(window, cx))),
            );
        Some(end(body))
    }
}
