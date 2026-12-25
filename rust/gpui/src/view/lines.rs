//! Changing the words of a page: a click on a line opens a box with its text.

use std::{collections::BTreeMap, sync::Mutex};

use blood_pdf::{LineBar, LineChange, TextLine};
use gpui::AnyElement;

use super::{marks::Sketch, *};

/// The words around changing text.
#[derive(Debug, Clone, PartialEq)]
pub struct LineWords {
    pub hint: SharedString,
    /// In the empty box. A line without text goes away.
    pub placeholder: SharedString,
    /// The line's font does not have some of what was typed: `{letters}`.
    pub lacks: SharedString,
    /// Why a line cannot change; see [`LineBar`].
    pub shared: SharedString,
    pub unseen: SharedString,
    pub leftward: SharedString,
    pub unknown: SharedString,
    /// The line cannot say what was typed.
    pub refused: SharedString,
    /// The switch for words that go on to the next line; see [`PdfView::set_text_flows`].
    pub flows: SharedString,
    /// The page has no room for another line.
    pub no_room: SharedString,
    pub undo: SharedString,
    pub redo: SharedString,
}

impl Default for LineWords {
    fn default() -> Self {
        Self {
            hint: "Click a line to change its words".into(),
            placeholder: "Nothing: the line goes away".into(),
            lacks: "The font of this line does not have: {letters}".into(),
            shared: "This text is part of a drawing and cannot be changed".into(),
            unseen: "This text does not show, so it cannot be changed. The page may be a scan".into(),
            leftward: "Text that runs from right to left cannot be changed yet".into(),
            unknown: "This file does not say which letters these are, so they cannot be changed".into(),
            refused: "This line cannot be changed like that".into(),
            flows: "Wrap to next line".into(),
            no_room: "There is no room for another line here. Without wrapping, the line can still get longer".into(),
            undo: "Undo".into(),
            redo: "Redo".into(),
        }
    }
}

/// The box with the text of a line.
struct LineBox {
    line: TextLine,
    input: Entity<Input>,
    /// The change is on its way.
    busy: bool,
    _events: Subscription,
}

#[derive(Default)]
pub(super) struct Retyping {
    /// The lines of the pages read so far.
    pages: BTreeMap<usize, Vec<TextLine>>,
    asked: Option<usize>,
    /// The page and the point of a click whose page is not read yet.
    click: Option<(usize, (f32, f32))>,
    /// Where the pointer is: the page and the point.
    pointer: Option<(usize, (f32, f32))>,
    /// The line under the pointer: its page, and its number there.
    over: Option<(usize, usize)>,
    open: Option<LineBox>,
    /// Lines get longer in place of going on to the next.
    unbroken: bool,
    note: Option<SharedString>,
    /// Whether the keyboard has to go to the box, or back to the pages, when the view shows next.
    focus: Option<bool>,
}

impl Retyping {
    /// Drops the box and what was read. The keyboard goes back to the pages.
    pub fn forget(&mut self) { *self = Self { unbroken: self.unbroken, focus: self.open.is_some().then_some(false).or(self.focus.filter(|on| !on)), ..Self::default() }; }

    /// The answer of a job that is out will not come, and lines may lie elsewhere.
    pub fn interrupted(&mut self) { (self.asked, self.over) = (None, None); self.pages.clear(); }
}

/// Whether a point is on a line, or `slack` points beside it.
fn is_on(line: &TextLine, (x, y): (f32, f32), slack: f32) -> bool {
    let [a, b, c, _] = line.corners;
    let side = |to: (f32, f32)| {
        let (dx, dy) = (to.0 - a.0, to.1 - a.1);
        let long = dx.hypot(dy).max(1e-3);
        let at = ((x - a.0) * dx + (y - a.1) * dy) / long;
        at >= -slack && at <= long + slack
    };
    side(b) && side(c)
}

/// The box around a line that may run in any direction.
fn area_of(line: &TextLine) -> Rect {
    let all = |f: fn(f32, f32) -> f32, side: fn(&(f32, f32)) -> f32| line.corners.iter().map(side).reduce(f).unwrap_or(0.0);
    Rect { x0: all(f32::min, |p| p.0), y0: all(f32::min, |p| p.1), x1: all(f32::max, |p| p.0), y1: all(f32::max, |p| p.1) }
}

impl PdfView {
    /// Whether the document lets its reader change the words on its pages.
    pub fn can_edit_text(&self) -> bool { self.document().is_some() && self.rights.change }

    /// Why the last line that the reader clicked cannot change, or what its font lacks. The view shows it too.
    pub fn text_note(&self) -> Option<&SharedString> { self.retyping.note.as_ref() }

    /// Whether words that no longer fit on a changed line go on to the next one of the paragraph, as they do at first.
    pub fn text_flows(&self) -> bool { !self.retyping.unbroken }

    pub fn set_text_flows(&mut self, on: bool, cx: &mut Context<Self>) { self.retyping.unbroken = !on; self.retyping.note = None; cx.notify(); }

    /// Whether the box with the text of a line is open.
    pub fn editing_line(&self) -> bool { self.retyping.open.is_some() }

    fn line_words(&self, bar: LineBar) -> SharedString {
        let words = &self.words.lines;
        match bar { LineBar::Shared => &words.shared, LineBar::Unseen => &words.unseen, LineBar::Leftward => &words.leftward, LineBar::Unknown => &words.unknown }.clone()
    }

    fn line_at(&self, page: usize, at: (f32, f32)) -> Option<usize> {
        let slack = (3.0 * self.layout.backing / self.layout.scale().max(1e-6)) as f32;
        let lines = self.retyping.pages.get(&page)?;
        // The nearest to its middle, where two lie close.
        let off = |l: &TextLine| { let r = area_of(l); ((r.y0 + r.y1) / 2.0 - at.1).abs() };
        (0..lines.len()).filter(|&i| is_on(&lines[i], at, slack)).min_by(|&a, &b| off(&lines[a]).total_cmp(&off(&lines[b])))
    }

    fn read_lines(&mut self, page: usize, cx: &mut Context<Self>) {
        if self.retyping.pages.contains_key(&page) || self.retyping.asked == Some(page) { return; }
        self.retyping.asked = Some(page);
        self.answer(cx, move |doc| doc.lines(page), move |view, lines, cx| {
            if view.retyping.asked == Some(page) { view.retyping.asked = None; }
            // A page that cannot be read has none.
            view.retyping.pages.insert(page, lines.and_then(Result::ok).unwrap_or_default());
            if let Some((on, at)) = view.retyping.click.take_if(|c| c.0 == page) { view.open_line(on, at, cx); }
            view.retyping.over = view.line_under();
            cx.notify();
        });
    }

    fn line_under(&self) -> Option<(usize, usize)> { self.retyping.pointer.and_then(|(page, at)| Some((page, self.line_at(page, at)?))) }

    /// The pointer moved over the pages with the tool for text.
    pub(super) fn hover_line(&mut self, x: f64, y: f64, cx: &mut Context<Self>) {
        let m = self.layout.mark_at(x, y);
        self.read_lines(m.page, cx);
        self.retyping.pointer = Some((m.page, (m.x, m.y)));
        let over = self.line_under();
        if over != self.retyping.over { self.retyping.over = over; cx.notify(); }
    }

    /// Takes a press with the tool for text. It ends what is being typed, or opens the line there.
    pub(super) fn press_line(&mut self, x: f64, y: f64, cx: &mut Context<Self>) {
        self.selection = None;
        self.retyping.note = None;
        if self.commit_line(cx) { return; }
        let m = self.layout.mark_at(x, y);
        if self.retyping.pages.contains_key(&m.page) { return self.open_line(m.page, (m.x, m.y), cx); }
        self.retyping.click = Some((m.page, (m.x, m.y)));
        self.read_lines(m.page, cx);
    }

    fn open_line(&mut self, page: usize, at: (f32, f32), cx: &mut Context<Self>) {
        cx.notify();
        let Some(line) = self.line_at(page, at).and_then(|i| self.retyping.pages.get(&page)?.get(i)).cloned() else { return };
        if let Some(bar) = line.bar { self.retyping.note = Some(self.line_words(bar)); return; }
        let input = cx.new(|cx| Input::new(self.words.lines.placeholder.clone(), false, cx));
        input.update(cx, |input, cx| input.set_text(&line.text, cx));
        let events = cx.subscribe(&input, |view, _, event, cx| match event {
            InputEvent::Changed => { if view.retyping.note.take().is_some() { cx.notify(); } }
            InputEvent::Moved { .. } => {}
            InputEvent::Submitted { .. } => { view.commit_line(cx); }
            InputEvent::Cancelled => view.close_line(cx),
        });
        self.retyping.open = Some(LineBox { line, input, busy: false, _events: events });
        self.retyping.focus = Some(true);
    }

    pub(super) fn close_line(&mut self, cx: &mut Context<Self>) {
        if self.retyping.open.take().is_some() { self.retyping.focus = Some(false); }
        self.retyping.note = None;
        cx.notify();
    }

    /// Puts what was typed on the page. The box stays until that is done, and when the font lacks a letter. Returns whether anything was typed.
    pub(crate) fn commit_line(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(open) = &mut self.retyping.open else { return false };
        if open.busy { return true; }
        let (line, text) = (open.line.clone(), open.input.read(cx).text().trim_end().to_string());
        if text == line.text { self.close_line(cx); return false; }
        open.busy = true;
        let came = Arc::new(Mutex::new(None));
        let tell = came.clone();
        let flows = self.text_flows();
        let change = move |doc: &Document| {
            let change = if flows { doc.flow_line(&line, &text) } else { doc.change_line(&line, &text) }?;
            let touched = if change == LineChange::Done { vec![(line.page, None)] } else { Vec::new() };
            *tell.lock().unwrap_or_else(|e| e.into_inner()) = Some(change);
            Ok(touched)
        };
        self.edit_marks_then(cx, change, move |view, _, cx| {
            let came = came.lock().unwrap_or_else(|e| e.into_inner()).take();
            if came == Some(LineChange::Done) {
                view.close_line(cx);
                view.refresh(cx);
                return cx.emit(PdfEvent::Edited);
            }
            view.retyping.note = Some(match came {
                Some(LineChange::Lacks(letters)) => {
                    let letters: Vec<String> = letters.chars().map(String::from).collect();
                    view.words.lines.lacks.replace("{letters}", &letters.join("  ")).into()
                }
                Some(LineChange::NoRoom) => view.words.lines.no_room.clone(),
                _ => view.words.lines.refused.clone(),
            });
            if let Some(open) = &mut view.retyping.open { open.busy = false; }
            cx.notify();
        });
        true
    }

    /// Gives the keyboard to the box that opened, or back to the pages.
    pub(super) fn focus_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match (self.retyping.focus.take(), &self.retyping.open) {
            (Some(true), Some(open)) => window.focus(&open.input.focus_handle(cx), cx),
            (Some(_), None) => window.focus(&self.focus, cx),
            _ => {}
        }
    }

    /// The frame of the line that is open, or under the pointer.
    pub(super) fn line_frame(&self) -> Option<Sketch> {
        if self.tool != Tool::EditText { return None; }
        let line = match &self.retyping.open {
            Some(open) => &open.line,
            None => { let (page, i) = self.retyping.over?; self.retyping.pages.get(&page)?.get(i).filter(|l| l.bar.is_none())? }
        };
        let [a, b, c, d] = line.corners;
        Some(Sketch::Path { page: line.page, points: vec![a, b, d, c, a], color: self.theme.selection.alpha(1.0) })
    }

    pub(super) fn line_note(&self) -> Option<SharedString> { self.retyping.note.clone().filter(|_| self.tool == Tool::EditText && self.retyping.open.is_none()) }

    /// The box, under its line or over it.
    pub(super) fn line_box(&self) -> Option<AnyElement> {
        let open = self.retyping.open.as_ref().filter(|o| o.line.page < self.page_count())?;
        let k = self.layout.backing;
        let s = self.layout.area_spot(open.line.page, area_of(&open.line));
        let (vw, vh) = (self.layout.vw / k, self.layout.vh / k);
        let width = (s.w / k * 1.15).max(260.0).min(vw - 16.0);
        let height = if self.retyping.note.is_some() { 52.0 } else { 28.0 };
        let left = (s.x / k - 8.0).min(vw - width).max(0.0);
        let below = (s.y + s.h) / k + 4.0;
        let top = if below + height <= vh { below } else { (s.y / k - height - 4.0).max(0.0) };
        let look = open.line.look;
        let field = div().h(px(26.0)).when(look.bold, |d| d.font_weight(gpui::FontWeight::BOLD)).when(look.italic, |d| d.italic()).child(open.input.clone());
        let panel = div().absolute().left(px(left as f32)).top(px(top as f32)).w(px(width as f32)).px_2().rounded_md().border_1().debug_selector(|| "line-box".into());
        let panel = panel.border_color(self.theme.selection.alpha(1.0)).bg(self.theme.panel).occlude().child(field);
        Some(panel.children(self.retyping.note.clone().map(|note| div().debug_selector(|| "line-note".into()).pb_1().text_xs().child(note))).into_any_element())
    }

    pub(super) fn line_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let words = self.words.lines.clone();
        let (undo, redo) = self.can_undo();
        div().flex().flex_none().flex_wrap().items_center().gap_1().p_1().bg(self.theme.panel).border_b_1().border_color(self.theme.border)
            .child(div().px_2().child(words.hint))
            .child(self.switch("line-flows", words.flows, self.text_flows(), cx, |view, cx| view.set_text_flows(!view.text_flows(), cx)))
            .when(undo, |d| d.child(self.button("undo-line", words.undo, cx, |view, _, cx| view.undo(cx))))
            .when(redo, |d| d.child(self.button("redo-line", words.redo, cx, |view, _, cx| view.redo(cx))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turned_line_is_hit_along_its_own_direction() {
        let mut line = Document::open(crate::view::tests::sample()).unwrap().lines(0).unwrap().remove(0);
        // Up the page, 100 points long and 10 high.
        line.corners = [(50.0, 200.0), (50.0, 100.0), (60.0, 200.0), (60.0, 100.0)];
        assert!(is_on(&line, (55.0, 150.0), 0.0) && is_on(&line, (48.0, 150.0), 3.0));
        assert!(!is_on(&line, (70.0, 150.0), 3.0) && !is_on(&line, (55.0, 210.0), 3.0));
        assert_eq!(area_of(&line), Rect { x0: 50.0, y0: 100.0, x1: 60.0, y1: 200.0 });
    }
}
