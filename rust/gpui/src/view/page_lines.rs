//! A box to put a header, a footer, a watermark or page numbers on all pages or the chosen ones, with a look at what comes of it.

use blood_pdf::{LinePlace, NewFile, PageLine};
use gpui::{img, AnyElement};

use super::{look::image_of, *};

/// The words of that box.
#[derive(Debug, Clone, PartialEq)]
pub struct PageLineWords {
    /// On the button over the list of pages that opens the box. Keep it short.
    pub open: SharedString,
    pub title: SharedString,
    /// In the empty box for the text.
    pub text: SharedString,
    pub page_number: SharedString,
    pub page_count: SharedString,
    pub top_left: SharedString,
    pub top: SharedString,
    pub top_right: SharedString,
    /// Large, across the page.
    pub middle: SharedString,
    pub bottom_left: SharedString,
    pub bottom: SharedString,
    pub bottom_right: SharedString,
    /// What a screen reader calls the signs that change the size.
    pub smaller: SharedString,
    pub larger: SharedString,
    pub black: SharedString,
    pub gray: SharedString,
    pub red: SharedString,
    pub bold: SharedString,
    pub slanted: SharedString,
    pub pale: SharedString,
    pub under: SharedString,
    pub not_first: SharedString,
    pub on_all: SharedString,
    /// `{count}`.
    pub on_chosen: SharedString,
    /// No font has the letters.
    pub no_font: SharedString,
    pub cancel: SharedString,
    pub add: SharedString,
}

impl Default for PageLineWords {
    fn default() -> Self {
        Self {
            open: "Add text".into(),
            title: "Header, footer or watermark".into(),
            text: "Text".into(),
            page_number: "Page number".into(),
            page_count: "Number of pages".into(),
            top_left: "Top left".into(),
            top: "Top".into(),
            top_right: "Top right".into(),
            middle: "Watermark".into(),
            bottom_left: "Bottom left".into(),
            bottom: "Bottom".into(),
            bottom_right: "Bottom right".into(),
            smaller: "Smaller".into(),
            larger: "Larger".into(),
            black: "Black".into(),
            gray: "Gray".into(),
            red: "Red".into(),
            bold: "Bold".into(),
            slanted: "Slanted".into(),
            pale: "See-through".into(),
            under: "Behind the page".into(),
            not_first: "Not on the first page".into(),
            on_all: "On all pages".into(),
            on_chosen: "On the {count} chosen pages".into(),
            no_font: "No font here has these letters.".into(),
            cancel: "Cancel".into(),
            add: "Add".into(),
        }
    }
}

const COLORS: [u32; 3] = [0, 0x808080, 0xc81e1e];
const PALE: f32 = 0.25;
/// How wide the box is, and how high the page in it.
const WIDTH: f32 = 420.0;
const SHOWN: f32 = 200.0;

pub(super) struct LineBox {
    text: Entity<Input>,
    line: PageLine,
    /// The pages chosen when it opened, or none for all.
    chosen: Vec<usize>,
    not_first: bool,
    shown: Option<Arc<RenderImage>>,
    trouble: bool,
    /// A picture is being made, and another is due after it.
    making: bool,
    again: bool,
    _typed: Subscription,
}

impl LineBox {
    fn pages(&self, count: usize) -> Vec<usize> {
        let all = if self.chosen.is_empty() { (0..count).collect() } else { self.chosen.clone() };
        all.into_iter().filter(|p| *p < count && !(self.not_first && *p == 0)).collect()
    }

    fn put(&mut self, place: LinePlace) {
        let text = std::mem::take(&mut self.line.text);
        // What was chosen for one edge holds for the others too.
        if (place == LinePlace::Middle) == (self.line.place == LinePlace::Middle) { self.line = PageLine { text, place, ..self.line.clone() }; return; }
        self.line = if place == LinePlace::Middle { PageLine::watermark(&text) } else { PageLine::at(place, &text) };
    }
}

impl PdfView {
    /// Puts `line` on `pages`, counted from 0. Can be undone like a change of the pages.
    pub fn add_page_line(&mut self, pages: Vec<usize>, line: PageLine, window: &mut Window, cx: &mut Context<Self>) {
        if pages.is_empty() || line.text.trim().is_empty() { return; }
        let chosen = self.chosen_pages().into_iter().collect();
        self.rearrange(move |doc| NewFile::new().all(doc).line(doc, pages, line), chosen, self.current_page(), window, cx);
    }

    /// Opens the box in which the reader makes a header, a footer, a watermark or page numbers. A view with controls of the host's shows it too. They go on the
    /// pages chosen in the sidebar, if any, or else on all.
    pub fn show_page_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_change_pages() || self.presenting() { return; }
        self.end_writing(true, window, cx);
        let text = cx.new(|cx| Input::new(self.words.page_lines.text.clone(), false, cx));
        let typed = cx.subscribe_in(&text, window, |view, text, event: &InputEvent, window, cx| match event {
            InputEvent::Changed => { let text = text.read(cx).text().to_string(); view.change_line_box(|b| b.line.text = text, cx) }
            InputEvent::Submitted { .. } => view.take_page_line(window, cx),
            InputEvent::Cancelled => view.close_page_line(window, cx),
            InputEvent::Moved { .. } => {}
        });
        window.focus(&text.focus_handle(cx), cx);
        let line = PageLine::at(LinePlace::Bottom, "");
        self.line_box = Some(LineBox { text, line, chosen: self.chosen_pages(), not_first: false, shown: None, trouble: false, making: false, again: false, _typed: typed });
        self.look_at_line(cx);
        cx.notify();
    }

    /// Whether that box is open.
    pub fn showing_page_line(&self) -> bool { self.line_box.is_some() }

    pub fn close_page_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.line_box = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn change_line_box(&mut self, change: impl FnOnce(&mut LineBox), cx: &mut Context<Self>) {
        if let Some(b) = &mut self.line_box { change(b); }
        self.look_at_line(cx);
        cx.notify();
    }

    /// Adds a word such as `{page}` to the text.
    fn add_to_line(&mut self, word: &str, cx: &mut Context<Self>) {
        let Some(b) = &self.line_box else { return };
        b.text.clone().update(cx, |input, cx| { let text = format!("{}{word}", input.text()); input.set_text(&text, cx) });
        let text = b.text.read(cx).text().to_string();
        self.change_line_box(|b| b.line.text = text, cx);
    }

    fn take_page_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.page_count();
        let Some(b) = self.line_box.as_ref().filter(|b| !b.trouble && !b.line.text.trim().is_empty()) else { return };
        let (pages, line) = (b.pages(count), b.line.clone());
        if pages.is_empty() { return; }
        self.close_page_line(window, cx);
        self.add_page_line(pages, line, window, cx);
    }

    /// Draws the page that shows, or the first that gets the line, with it.
    fn look_at_line(&mut self, cx: &mut Context<Self>) {
        let (count, current) = (self.page_count(), self.current_page());
        let (Some(doc), Some(b)) = (self.document().cloned(), self.line_box.as_mut()) else { return };
        if std::mem::replace(&mut b.making, true) { b.again = true; return; }
        let pages = b.pages(count);
        let page = if pages.contains(&current) { current } else { pages.first().copied().unwrap_or(current) };
        let (line, on) = (b.line.clone(), pages.contains(&page));
        let done = self.workers.run_untimed(move || {
            let made = if on && !line.text.trim().is_empty() { doc.reopen(NewFile::new().page(&doc, page).line(&doc, [page], line).save()?)? } else { doc.clone() };
            let page = if made.page_count() == doc.page_count() { page } else { 0 };
            // Twice as fine as it shows, for sharp screens.
            let (w, h) = made.page_size(page)?;
            image_of(made.render(page, f64::from(SHOWN) * 2.0 / h.max(w).max(1.0))?, Paper::White)
        });
        cx.spawn(async move |view, cx| {
            let made = done.await.unwrap_or(Err(Error::Internal));
            let _ = view.update(cx, |view, cx| {
                let Some(b) = view.line_box.as_mut() else { return };
                b.making = false;
                b.trouble = made == Err(Error::Unsupported);
                if let Ok(image) = made { b.shown = Some(image); }
                if std::mem::take(&mut b.again) { view.look_at_line(cx); }
                cx.notify();
            });
        })
        .detach();
    }

    /// The box.
    pub(super) fn page_line_box(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let b = self.line_box.as_ref()?;
        let (theme, words, line) = (self.theme, self.words.page_lines.clone(), &b.line);
        let row = || div().flex().flex_wrap().items_center().gap_1();
        let places = [
            ("line-top-left", words.top_left, LinePlace::TopLeft), ("line-top", words.top, LinePlace::Top), ("line-top-right", words.top_right, LinePlace::TopRight),
            ("line-bottom-left", words.bottom_left, LinePlace::BottomLeft), ("line-bottom", words.bottom, LinePlace::Bottom), ("line-bottom-right", words.bottom_right, LinePlace::BottomRight),
            ("line-middle", words.middle, LinePlace::Middle),
        ].map(|(id, name, place)| self.switch(id, name, line.place == place, cx, move |v, cx| v.change_line_box(|b| b.put(place), cx)).into_any_element());
        let [first, second, third, fourth, fifth, sixth, middle_one] = places;
        let places = div().flex().flex_col().gap_1().child(row().children([first, second, third])).child(row().children([fourth, fifth, sixth])).child(row().child(middle_one));
        let colors = [("line-black", words.black), ("line-gray", words.gray), ("line-red", words.red)].into_iter().zip(COLORS)
            .map(|((id, name), color)| self.switch(id, name, line.color == color, cx, move |v, cx| v.change_line_box(|b| b.line.color = color, cx))).collect::<Vec<_>>();
        let middle = line.place == LinePlace::Middle;
        // A watermark is as large as fits.
        let resize = |by: f32| move |v: &mut Self, _: &mut Window, cx: &mut Context<Self>| v.change_line_box(|b| b.line.size = (b.line.size + by).clamp(4.0, 72.0), cx);
        let size = row()
            .child(self.button("line-smaller", "−", cx, resize(-1.0)).aria_label(words.smaller))
            .child(format!("{} pt", line.size))
            .child(self.button("line-larger", "+", cx, resize(1.0)).aria_label(words.larger));
        let looks = row()
            .when(!middle, |d| d.child(size))
            .children(colors)
            .child(self.switch("line-bold", words.bold, line.bold, cx, |v, cx| v.change_line_box(|b| b.line.bold = !b.line.bold, cx)))
            .child(self.switch("line-pale", words.pale, line.opacity < 1.0, cx, |v, cx| v.change_line_box(|b| b.line.opacity = if b.line.opacity < 1.0 { 1.0 } else { PALE }, cx)))
            .when(middle, |d| d.child(self.switch("line-slanted", words.slanted, line.angle != 0.0, cx, |v, cx| v.change_line_box(|b| b.line.angle = if b.line.angle != 0.0 { 0.0 } else { 45.0 }, cx))))
            .child(self.switch("line-under", words.under, line.under, cx, |v, cx| v.change_line_box(|b| b.line.under = !b.line.under, cx)));
        let on = if b.chosen.is_empty() { words.on_all } else { words.on_chosen.replace("{count}", &b.chosen.len().to_string()).into() };
        let ready = !b.trouble && !line.text.trim().is_empty() && !b.pages(self.page_count()).is_empty();
        let shown = div().h(px(SHOWN)).flex().items_center().justify_center()
            .children(b.shown.clone().map(|image| img(image).max_w_full().max_h_full().object_fit(gpui::ObjectFit::Contain)));
        let panel = div().w(px(WIDTH + 34.0)).max_w_full().max_h_full().flex().flex_col().gap_2().p_4().rounded_lg().bg(theme.panel).border_1().border_color(theme.border)
            .id("page-line").overflow_y_scroll()
            .child(div().font_weight(gpui::FontWeight::BOLD).child(words.title))
            .child(self.field(&b.text, px(WIDTH)))
            .child(
                row().child(self.button("line-number", words.page_number, cx, |v, _, cx| v.add_to_line("{page}", cx)))
                    .child(self.button("line-count", words.page_count, cx, |v, _, cx| v.add_to_line("{pages}", cx))),
            )
            .child(places)
            .child(looks)
            .child(row().child(div().px_2().child(on)).child(self.switch("line-not-first", words.not_first, b.not_first, cx, |v, cx| v.change_line_box(|b| b.not_first = !b.not_first, cx))))
            .child(shown)
            .child(
                row().child(div().flex_1().child(if b.trouble { words.no_font } else { "".into() }))
                    .child(self.button("cancel-line", words.cancel, cx, |v, window, cx| v.close_page_line(window, cx)))
                    .child(div().when(!ready, |d| d.opacity(0.4)).child(self.button("add-line", words.add, cx, |v, window, cx| v.take_page_line(window, cx)))),
            );
        Some(div().absolute().size_full().flex().items_center().justify_center().occlude().child(panel).into_any_element())
    }
}
