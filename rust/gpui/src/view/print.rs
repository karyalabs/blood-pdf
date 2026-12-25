//! The box that asks how to print.

use gpui::AnyElement;

use super::*;
use crate::printer::{page_list, printers, PrintJob, Printer, Sides};

/// The words of the box that asks how to print.
#[derive(Debug, Clone, PartialEq)]
pub struct PrintWords {
    pub printer: SharedString,
    pub pages: SharedString,
    /// In the empty box for pages.
    pub which: SharedString,
    pub this_page: SharedString,
    pub copies: SharedString,
    pub sides: SharedString,
    /// Sides as the printer has them.
    pub any_side: SharedString,
    pub one_side: SharedString,
    pub long_edge: SharedString,
    /// Both sides, for sheets that turn upward.
    pub short_edge: SharedString,
    /// How many pages go on each side of a sheet.
    pub per_side: SharedString,
    pub size: SharedString,
    pub fit: SharedString,
    pub true_size: SharedString,
    pub color: SharedString,
    pub as_it_is: SharedString,
    pub gray: SharedString,
    pub cancel: SharedString,
    pub print: SharedString,
    pub not_allowed: SharedString,
    pub looking: SharedString,
    pub none: SharedString,
    pub bad_pages: SharedString,
    pub sending: SharedString,
    pub failed: SharedString,
}

impl Default for PrintWords {
    fn default() -> Self {
        Self {
            printer: "Printer".into(),
            pages: "Pages".into(),
            which: "All, or 1-3, 7".into(),
            this_page: "This page".into(),
            copies: "Copies".into(),
            sides: "Sides".into(),
            any_side: "As set up".into(),
            one_side: "One".into(),
            long_edge: "Both".into(),
            short_edge: "Both, turned up".into(),
            per_side: "Per side".into(),
            size: "Size".into(),
            fit: "Fit the paper".into(),
            true_size: "True size".into(),
            color: "Color".into(),
            as_it_is: "As it is".into(),
            gray: "Gray".into(),
            cancel: "Cancel".into(),
            print: "Print".into(),
            not_allowed: "The author of this document does not allow printing it.".into(),
            looking: "Looking for printers".into(),
            none: "No printer was found on this computer.".into(),
            bad_pages: "Pages go from 1 to {count}, as in 1-3, 7.".into(),
            sending: "Sending it to the printer".into(),
            failed: "Not printed: {reason}".into(),
        }
    }
}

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
        let which = self.words.print.which.clone();
        let pages = cx.new(|cx| Input::new(which, false, cx));
        let events = cx.subscribe_in(&pages, window, |view, _, event, window, cx| match event {
            InputEvent::Submitted { .. } => view.print_now(window, cx),
            InputEvent::Cancelled => view.close_print(window, cx),
            InputEvent::Changed => view.say(None, cx),
            InputEvent::Moved { .. } => {}
        });
        // Some programs write "untitled" when nobody gave them a title.
        let title = if self.info.title.trim().eq_ignore_ascii_case("untitled") { String::new() } else { self.info.title.clone() };
        let job = PrintJob { title, ..PrintJob::default() };
        let found = self.may_print().then(|| self.workers.run_untimed(printers));
        self.print = Some(PrintBox { printers: None, job, pages, busy: false, trouble: None, _events: events });
        cx.notify();
        let Some(found) = found else { return };
        // The box for pages shows only once there are printers. Until then the pages keep the keyboard, so that Escape works and a host
        // does not see the focus go to something that is not there.
        cx.spawn_in(window, async move |view, cx| {
            let found = found.await.unwrap_or_default();
            let _ = view.update_in(cx, |view, window, cx| view.offer(found, window, cx));
        })
        .detach();
    }

    /// The system has said which printers there are.
    fn offer(&mut self, found: Vec<Printer>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ask) = &mut self.print else { return };
        if let Some(first) = found.first() {
            ask.job.printer = first.name.clone();
            window.focus(&ask.pages.focus_handle(cx), cx);
        }
        ask.printers = Some(found);
        cx.notify();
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
            return self.say(Some(self.words.print.bad_pages.replace("{count}", &count.to_string())), cx);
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
                    let Ok(sent) = view.update(cx, |view, _| view.workers.run_untimed(move || job.send(&pdf).map_err(|e| e.to_string()))) else { return };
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
                    view.say(Some(view.words.print.failed.replace("{reason}", &e)), cx);
                }
            });
        })
        .detach();
    }

    #[cfg(test)]
    pub(super) fn pretend_printer(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.offer(vec![Printer { name: name.into(), default: true }], window, cx);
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
        let words = self.words.print.clone();
        let row = |name: &SharedString| div().flex().items_center().gap_1().child(div().w(px(90.0)).flex_none().child(name.clone()));
        let panel = div().w(px(440.0)).max_w_full().max_h_full().flex().flex_col().gap_3().p_4().rounded_lg().bg(theme.panel).border_1().border_color(theme.border).occlude();
        let cancel = self.button("cancel-print", words.cancel.clone(), cx, |v, window, cx| v.close_print(window, cx));
        // A click on a button leaves the keyboard where it is.
        let end = |d: gpui::Div| {
            div().absolute().size_full().flex().items_center().justify_center().occlude().child(d)
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default()).into_any_element()
        };
        let trouble = match &ask.printers {
            _ if !self.may_print() => Some(&words.not_allowed),
            None => Some(&words.looking),
            Some(found) if found.is_empty() => Some(&words.none),
            _ => None,
        };
        if let Some(text) = trouble { return Some(end(panel.child(text.clone()).child(div().flex().justify_end().child(cancel)))); }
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
        let sides = [("any-side", &words.any_side, Sides::Any), ("one-side", &words.one_side, Sides::One), ("long-edge", &words.long_edge, Sides::LongEdge), ("short-edge", &words.short_edge, Sides::ShortEdge)];
        let sheets = PER_SHEET.map(|n| {
            let id = ["on-1", "on-2", "on-4", "on-6", "on-9", "on-16"][PER_SHEET.iter().position(|&x| x == n).unwrap_or(0)];
            self.switch(id, &id[3..], job.per_sheet == n, cx, move |v, cx| v.choose(|job| job.per_sheet = n, cx))
        });
        let body = panel
            .child(row(&words.printer).items_start().child(printers))
            .child(row(&words.pages).child(self.field(&ask.pages, px(200.0))).child(self.button("this-page", words.this_page.clone(), cx, |v, _, cx| {
                let page = (v.current_page() + 1).to_string();
                if let Some(ask) = &v.print { ask.pages.update(cx, |input, cx| input.set_text(&page, cx)); }
                v.say(None, cx);
            })))
            .child(
                row(&words.copies)
                    .child(self.button("fewer", "−", cx, |v, _, cx| v.choose(|job| job.copies = job.copies.max(2) - 1, cx)))
                    .child(div().w(px(32.0)).text_center().child(job.copies.to_string()))
                    .child(self.button("more", "+", cx, |v, _, cx| v.choose(|job| job.copies = (job.copies + 1).min(999), cx))),
            )
            .child(row(&words.sides).children(sides.map(|(id, label, to)| self.switch(id, label.clone(), job.sides == to, cx, move |v, cx| v.choose(|job| job.sides = to, cx)))))
            .child(row(&words.per_side).children(sheets))
            .child(
                row(&words.size)
                    .child(self.switch("fit-paper", words.fit.clone(), job.fit, cx, |v, cx| v.choose(|job| job.fit = true, cx)))
                    .child(self.switch("true-size", words.true_size.clone(), !job.fit, cx, |v, cx| v.choose(|job| job.fit = false, cx))),
            )
            .child(
                row(&words.color)
                    .child(self.switch("in-color", words.as_it_is.clone(), !job.gray, cx, |v, cx| v.choose(|job| job.gray = false, cx)))
                    .child(self.switch("in-gray", words.gray.clone(), job.gray, cx, |v, cx| v.choose(|job| job.gray = true, cx))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().child(if ask.busy { words.sending.to_string() } else { ask.trouble.clone().unwrap_or_default() }))
                    .child(cancel)
                    .child(self.button("print", words.print.clone(), cx, |v, window, cx| v.print_now(window, cx))),
            );
        Some(end(body))
    }
}
