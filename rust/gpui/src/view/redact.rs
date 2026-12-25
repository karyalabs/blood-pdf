//! Taking content out of pages for good. The reader marks what has to go, which changes nothing yet, and then has all of it removed at once.

use blood_pdf::NewFile;

use super::{marks::Sketch, *};

/// The words of the bar that shows while something can be marked.
#[derive(Debug, Clone, PartialEq)]
pub struct RedactWords {
    pub hint: SharedString,
    /// How many places are marked: `{count}`.
    pub marked: SharedString,
    pub selection: SharedString,
    pub results: SharedString,
    pub clear: SharedString,
    pub apply: SharedString,
}

impl Default for RedactWords {
    fn default() -> Self {
        Self {
            hint: "Draw boxes around what has to go".into(),
            marked: "Marked: {count}".into(),
            selection: "Mark selected text".into(),
            results: "Mark results".into(),
            clear: "Clear marks".into(),
            apply: "Remove for good".into(),
        }
    }
}

/// What the bar paints over places that were cleared.
const BLACK: u32 = 0;
const FRAME: u32 = 0xdc2626;

#[derive(Default)]
pub(super) struct Redacting {
    marks: Vec<(usize, Rect)>,
}

impl Redacting {
    /// Drops the marks. Returns whether there were any.
    pub fn forget(&mut self) -> bool { !std::mem::take(&mut self.marks).is_empty() }
}

impl PdfView {
    /// Whether the document lets its reader change what is on the pages.
    pub fn can_redact(&self) -> bool { self.document().is_some() && self.rights.change }

    /// What is marked to be removed: the page and the area, in points from the page's top left corner as shown.
    pub fn redaction_marks(&self) -> &[(usize, Rect)] { &self.redacting.marks }

    /// Marks an area to be removed.
    pub fn mark_redaction(&mut self, page: usize, area: Rect, cx: &mut Context<Self>) {
        if page >= self.page_count() || !self.can_redact() || area.x1 <= area.x0 || area.y1 <= area.y0 { return; }
        self.redacting.marks.push((page, area));
        cx.notify();
    }

    pub fn clear_redaction_marks(&mut self, cx: &mut Context<Self>) {
        self.redacting.forget();
        cx.notify();
    }

    /// Marks the selected text.
    pub fn mark_selection_for_redaction(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.selection.filter(|_| self.can_redact()) else { return };
        self.selection = None;
        self.mark_text(move |doc| s.pages(doc.page_count()).collect(), move |_, page, text| vec![s.of(page, text)], cx);
    }

    /// Marks everything the search found so far.
    pub fn mark_results_for_redaction(&mut self, cx: &mut Context<Self>) {
        if !self.can_redact() || !self.finding { return; }
        let hits: Vec<_> = (0..self.finder.count()).filter_map(|i| self.finder.hit(i).cloned()).collect();
        let mut pages: Vec<usize> = hits.iter().map(|h| h.page).collect();
        pages.dedup();
        self.mark_text(move |_| pages, move |_, page, _| hits.iter().filter(|h| h.page == page).map(|h| h.range.clone()).collect(), cx);
    }

    fn mark_text(
        &mut self, pages: impl FnOnce(&Document) -> Vec<usize> + Send + 'static,
        ranges: impl Fn(&Document, usize, &PageText) -> Vec<Range<usize>> + Send + 'static, cx: &mut Context<Self>,
    ) {
        let find = move |doc: &Document| {
            let mut out = Vec::new();
            for page in pages(doc) {
                let Ok(text) = doc.text(page) else { continue };
                for range in ranges(doc, page, &text) { out.extend(text.rects(range).into_iter().filter(|r| r.x1 > r.x0 && r.y1 > r.y0).map(|r| (page, r))); }
            }
            out
        };
        self.answer(cx, find, |view, found, cx| {
            for mark in found.unwrap_or_default() { if !view.redacting.marks.contains(&mark) { view.redacting.marks.push(mark); } }
            cx.notify();
        });
    }

    /// Removes what is marked: letters, pixels and drawings, also hidden ones, and annotations that reach in. `color`, 0xRRGGBB, is painted there.
    /// The view then shows the new file, as after a change of the pages, and tells of [`PdfEvent::PagesChanged`]. [`PdfView::undo_pages`]
    /// takes it back while the view is open; the file that [`PdfView::save`] gives has nothing of what was removed. It also goes without
    /// attachments, scripts of the whole document and tags, as [`NewFile::redact`] says.
    pub fn apply_redactions(&mut self, color: Option<u32>, window: &mut Window, cx: &mut Context<Self>) {
        if self.redacting.marks.is_empty() || !self.can_redact() { return; }
        let marks = self.redacting.marks.clone();
        let make = move |doc: &Document| {
            let mut pages: Vec<usize> = marks.iter().map(|m| m.0).collect();
            pages.sort_unstable();
            pages.dedup();
            pages.into_iter().fold(NewFile::new().all(doc), |file, page| {
                file.redact(doc, page, marks.iter().filter(|m| m.0 == page).map(|m| m.1), color)
            })
        };
        self.rearrange(make, Default::default(), self.current_page(), window, cx);
    }

    /// The box that the reader drew, from corner to corner in device pixels.
    pub(super) fn mark_box(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, cx: &mut Context<Self>) {
        let page = self.layout.mark_at(x0, y0).page;
        let (spot, k, (w, h)) = (self.layout.page_spot(page), self.layout.scale(), self.layout.size_of(page));
        let (x, y) = (|v: f64| ((v - spot.x) / k).clamp(0.0, w) as f32, |v: f64| ((v - spot.y) / k).clamp(0.0, h) as f32);
        self.mark_redaction(page, Rect { x0: x(x0), y0: y(y0), x1: x(x1), y1: y(y1) }, cx);
    }

    /// A click on a mark takes it back.
    pub(super) fn unmark_at(&mut self, x: f64, y: f64, cx: &mut Context<Self>) {
        let at = self.layout.mark_at(x, y);
        let inside = |(page, r): &(usize, Rect)| *page == at.page && at.x >= r.x0 && at.x <= r.x1 && at.y >= r.y0 && at.y <= r.y1;
        if let Some(i) = self.redacting.marks.iter().rposition(inside) { self.redacting.marks.remove(i); }
        cx.notify();
    }

    pub(super) fn redaction_frames(&self) -> impl Iterator<Item = Sketch> + '_ {
        let color = gpui::rgb(FRAME).into();
        self.redacting.marks.iter().map(move |&(page, area)| Sketch::Box { page, area, round: false, color, filled: false })
    }

    pub(super) fn redact_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let words = self.words.redact.clone();
        let count = self.redacting.marks.len();
        let says = if count == 0 { words.hint } else { words.marked.replace("{count}", &count.to_string()).into() };
        let selected = self.selection.is_some_and(|s| s.all || s.anchor != s.head);
        div().flex().flex_none().flex_wrap().items_center().gap_1().p_1().bg(self.theme.panel).border_b_1().border_color(self.theme.border)
            .child(div().px_2().child(says))
            .when(selected, |d| d.child(self.button("redact-selection", words.selection, cx, |view, _, cx| view.mark_selection_for_redaction(cx))))
            .when(self.finding && self.finder.count() > 0, |d| d.child(self.button("redact-results", words.results, cx, |view, _, cx| view.mark_results_for_redaction(cx))))
            .when(count > 0, |d| {
                d.child(self.button("redact-clear", words.clear, cx, |view, _, cx| view.clear_redaction_marks(cx)))
                    .child(self.button("redact-apply", words.apply, cx, |view, window, cx| view.apply_redactions(Some(BLACK), window, cx)))
            })
    }
}
