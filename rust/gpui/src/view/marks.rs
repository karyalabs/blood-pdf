//! Annotating: the tools, the annotation that is picked, what is written in it, and the list of comments.

use std::{
    collections::BTreeMap,
    time::{SystemTime, UNIX_EPOCH},
};

use blood_pdf::{Annotation, AnnotationId, AnnotationKind, LineEnd};
use gpui::AnyElement;

use super::*;
use crate::form::{many_lines, one_line, Touched};

/// What a drag on a page does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MarkTool {
    /// Selects text, and picks and moves annotations.
    #[default]
    Select,
    Highlight, Underline, StrikeOut, Note, Text, Draw, Rectangle, Ellipse, Line, Arrow, Stamp,
    /// Puts down a signature written by hand, see [`PdfView::show_handwriting`]. The bar has a button for that instead, so [`MarkTool::ALL`]
    /// goes without.
    Handwritten,
}

impl MarkTool {
    pub const ALL: [MarkTool; 12] = {
        use MarkTool::*;
        [Select, Highlight, Underline, StrikeOut, Note, Text, Draw, Rectangle, Ellipse, Line, Arrow, Stamp]
    };

    fn kind(self) -> Option<AnnotationKind> {
        Some(match self {
            MarkTool::Select => return None,
            MarkTool::Highlight => AnnotationKind::Highlight,
            MarkTool::Underline => AnnotationKind::Underline,
            MarkTool::StrikeOut => AnnotationKind::StrikeOut,
            MarkTool::Note => AnnotationKind::Note,
            MarkTool::Text => AnnotationKind::FreeText,
            MarkTool::Draw => AnnotationKind::Ink,
            MarkTool::Rectangle => AnnotationKind::Rectangle,
            MarkTool::Ellipse => AnnotationKind::Ellipse,
            MarkTool::Line | MarkTool::Arrow => AnnotationKind::Line,
            MarkTool::Stamp | MarkTool::Handwritten => AnnotationKind::Stamp,
        })
    }
}

/// The words around annotations.
#[derive(Debug, Clone, PartialEq)]
pub struct MarkWords {
    /// Names of the tools, in the order of [`MarkTool::ALL`].
    pub tools: [SharedString; 12],
    pub undo: SharedString,
    pub redo: SharedString,
    pub write: SharedString,
    pub answer: SharedString,
    pub delete: SharedString,
    /// Taking the comments out as a file, and bringing some in.
    pub take: SharedString,
    pub bring: SharedString,
    /// The name of the list, and what it says when it is empty.
    pub comments: SharedString,
    pub no_comments: SharedString,
    /// An annotation that is none of the tools' kinds.
    pub other: SharedString,
    /// In the empty box for text.
    pub placeholder: SharedString,
    /// What new stamps say.
    pub stamp: SharedString,
}

impl Default for MarkWords {
    fn default() -> Self {
        Self {
            tools: ["Select", "Highlight", "Underline", "Strike", "Note", "Text", "Draw", "Box", "Oval", "Line", "Arrow", "Stamp"].map(Into::into),
            undo: "Undo".into(),
            redo: "Redo".into(),
            write: "Edit text".into(),
            answer: "Answer".into(),
            delete: "Delete".into(),
            take: "Export".into(),
            bring: "Import".into(),
            comments: "Comments".into(),
            no_comments: "No comments".into(),
            other: "Annotation".into(),
            placeholder: "Write here".into(),
            stamp: "Approved".into(),
        }
    }
}

impl MarkWords {
    /// What `a` is called, with `handwritten` for a signature written by hand.
    pub(crate) fn name(&self, a: &Annotation, handwritten: &SharedString) -> SharedString { if is_handwritten(a) { handwritten.clone() } else { self.kind(a.kind) } }

    /// What an annotation of some kind is called.
    pub fn kind(&self, kind: AnnotationKind) -> SharedString {
        let kind = if kind == AnnotationKind::Squiggly { AnnotationKind::Underline } else { kind };
        MarkTool::ALL.iter().position(|t| t.kind() == Some(kind)).map_or(self.other.clone(), |i| self.tools[i].clone())
    }
}

/// The colors the bar offers.
const COLORS: [u32; 6] = [0xffd400, 0x4ade80, 0x60a5fa, 0xf472b6, 0xe02424, 0x18181b];
/// Letters of a text box in the color of a highlighter could not be read.
const YELLOW: u32 = COLORS[0];
const BLACK: u32 = COLORS[5];

/// A drag that draws, moves or resizes, in points on its page.
#[derive(Clone, Copy)]
struct Grab {
    page: usize,
    from: (f32, f32),
    to: (f32, f32),
    resize: bool,
}

/// The box for the text of an annotation, which is new when it has no number.
struct Writing {
    page: usize,
    annotation: Annotation,
    input: Entity<Input>,
    _events: Subscription,
}

pub(super) struct Marking {
    shown: bool,
    pub tool: MarkTool,
    color: u32,
    author: String,
    picked: Option<(usize, AnnotationId)>,
    grab: Option<Grab>,
    stroke: Vec<(f32, f32)>,
    /// The marked text the button went down on. A click picks the mark, and a drag selects the text.
    under: Option<(usize, AnnotationId)>,
    writing: Option<Writing>,
    /// The annotations of the pages read so far.
    pages: BTreeMap<usize, Vec<Annotation>>,
    /// The list's way through the pages: all before this one are read.
    listed: usize,
    listing: bool,
    can: (bool, bool),
}

impl Default for Marking {
    fn default() -> Self {
        Self {
            shown: false, tool: MarkTool::Select, color: YELLOW, author: String::new(), picked: None, grab: None, stroke: Vec::new(), under: None, writing: None,
            pages: BTreeMap::new(), listed: 0, listing: false, can: (false, false),
        }
    }
}

impl Marking {
    /// Forgets the document, but not what the reader chose.
    pub fn forget(&mut self) {
        *self = Self { shown: self.shown, tool: self.tool, color: self.color, author: std::mem::take(&mut self.author), ..Self::default() };
    }

    /// Pages were turned, so everything lies elsewhere.
    pub fn turned(&mut self) {
        (self.grab, self.writing, self.listed, self.listing) = (None, None, 0, false);
        self.pages.clear();
    }

    /// The answer of a job that is out will not come.
    pub fn interrupted(&mut self) { self.listing = false; }

    pub fn read(&mut self, page: usize, list: Vec<Annotation>) { self.pages.insert(page, list); }
}

/// What the pages show of all this while a frame is painted.
pub(crate) enum Sketch {
    Box { page: usize, area: Rect, round: bool, color: Hsla, filled: bool },
    Path { page: usize, points: Vec<(f32, f32)>, color: Hsla },
}

fn on_text(kind: AnnotationKind) -> bool {
    matches!(kind, AnnotationKind::Highlight | AnnotationKind::Underline | AnnotationKind::Squiggly | AnnotationKind::StrikeOut)
}

fn can_resize(a: &Annotation) -> bool {
    !a.locked && !on_text(a.kind) && !matches!(a.kind, AnnotationKind::Note | AnnotationKind::File | AnnotationKind::Caret)
}

fn off_line((x, y): (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx * dx + dy * dy;
    let t = if len > 0.0 { (((x - a.0) * dx + (y - a.1) * dy) / len).clamp(0.0, 1.0) } else { 0.0 };
    (x - a.0 - t * dx).hypot(y - a.1 - t * dy)
}

/// Whether a point of the page is on an annotation. Answers show only in the list. A line is hit within `slack` points, and a shape
/// anywhere in its box.
fn is_on(a: &Annotation, (x, y): (f32, f32), slack: f32) -> bool {
    let r = a.area;
    if a.hidden || a.reply_to.is_some() || x < r.x0 - slack || x > r.x1 + slack || y < r.y0 - slack || y > r.y1 + slack { return false; }
    if a.points.is_empty() { return true; }
    if on_text(a.kind) {
        return a.points.iter().any(|q| {
            let within = |v: f32, side: fn(&(f32, f32)) -> f32| q.iter().map(side).fold(f32::MAX, f32::min) <= v && v <= q.iter().map(side).fold(f32::MIN, f32::max);
            within(x, |p| p.0) && within(y, |p| p.1)
        });
    }
    if !matches!(a.kind, AnnotationKind::Line | AnnotationKind::Ink | AnnotationKind::PolyLine) { return true; }
    a.points.iter().any(|s| s.windows(2).any(|w| off_line((x, y), w[0], w[1]) <= slack + a.width / 2.0))
}

fn is_handwritten(a: &Annotation) -> bool { a.subject == blood_pdf::HANDWRITTEN }

/// The box of `a` after a drag. Signatures and pictures keep their shape.
fn dragged_box(a: &Annotation, dx: f32, dy: f32, resize: bool) -> Rect {
    let r = a.area;
    if !resize || !(is_handwritten(a) || (a.kind == AnnotationKind::Stamp && a.name.is_empty())) { return dragged(r, dx, dy, resize); }
    let (w, h) = ((r.x1 - r.x0).max(0.1), (r.y1 - r.y0).max(0.1));
    let k = ((w + dx) / w).max((h + dy) / h).max(8.0 / w.max(h));
    Rect { x1: r.x0 + w * k, y1: r.y0 + h * k, ..r }
}

/// A box after it was dragged by its middle, or by its lower right corner.
fn dragged(r: Rect, dx: f32, dy: f32, resize: bool) -> Rect {
    if resize { Rect { x1: (r.x1 + dx).max(r.x0 + 6.0), y1: (r.y1 + dy).max(r.y0 + 6.0), ..r } }
    else { Rect { x0: r.x0 + dx, y0: r.y0 + dy, x1: r.x1 + dx, y1: r.y1 + dy } }
}

fn around(a: (f32, f32), b: (f32, f32)) -> Rect { Rect { x0: a.0.min(b.0), y0: a.1.min(b.1), x1: a.0.max(b.0), y1: a.1.max(b.1) } }

/// What a drag makes on a page of some size. A click alone puts down a note, a text box or a stamp of the usual size, and no shape.
fn drawn(tool: MarkTool, a: (f32, f32), b: (f32, f32), stroke: &[(f32, f32)], (width, height): (f32, f32)) -> Option<Annotation> {
    let kind = tool.kind().filter(|&k| !on_text(k))?;
    let mut area = around(a, b);
    let click = area.x1 - area.x0 < 4.0 && area.y1 - area.y0 < 4.0;
    let mut points = Vec::new();
    match kind {
        AnnotationKind::Note => area = Rect { x0: a.0, y0: a.1, x1: a.0 + 20.0, y1: a.1 + 20.0 },
        AnnotationKind::FreeText => {
            if area.x1 - area.x0 < 40.0 { area.x1 = area.x0 + 200.0; }
            if area.y1 - area.y0 < 20.0 { area.y1 = area.y0 + 20.0; }
        }
        AnnotationKind::Stamp if click => area = Rect { x0: a.0 - 70.0, y0: a.1 - 20.0, x1: a.0 + 70.0, y1: a.1 + 20.0 },
        AnnotationKind::Stamp => {}
        AnnotationKind::Ink if stroke.len() > 1 => {
            area = stroke.iter().fold(area, |r, p| Rect { x0: r.x0.min(p.0), y0: r.y0.min(p.1), x1: r.x1.max(p.0), y1: r.y1.max(p.1) });
            points.push(stroke.to_vec());
        }
        _ if click => return None,
        AnnotationKind::Line => points.push(vec![a, b]),
        _ => {}
    }
    // What a click puts down has its own size, and must not stick out of the page.
    if points.is_empty() { area = dragged(area, -(area.x1 - width).max(0.0).min(area.x0.max(0.0)), -(area.y1 - height).max(0.0).min(area.y0.max(0.0)), false); }
    let mut made = Annotation::new(kind, area);
    made.points = points;
    if !matches!(kind, AnnotationKind::Note | AnnotationKind::FreeText | AnnotationKind::Stamp) { made.width = 2.0; }
    if tool == MarkTool::Arrow { made.end = LineEnd::OpenArrow; }
    Some(made)
}

/// The box of a text box, made tall enough for its text as far as that can be told without its font.
fn room_for(a: &Annotation) -> Rect {
    let per_line = ((a.area.x1 - a.area.x0 - 6.0) / (a.size * 0.5)).max(1.0);
    let lines: f32 = a.text.split('\n').map(|l| (l.chars().count().max(1) as f32 / per_line).ceil()).sum();
    Rect { y1: a.area.y1.max(a.area.y0 + lines * a.size * 1.3 + 6.0), ..a.area }
}

/// Now, as annotations have it.
fn now() -> String { date(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())) }

fn date(seconds: u64) -> String {
    let (day, of_day) = ((seconds / 86400) as i64, seconds % 86400);
    // Counted in years that begin in March, so that a leap day comes last.
    let from_march = day + 719_468;
    let (era, in_era) = (from_march.div_euclid(146_097), from_march.rem_euclid(146_097));
    let year = (in_era - in_era / 1460 + in_era / 36_524 - in_era / 146_096) / 365;
    let in_year = in_era - (365 * year + year / 4 - year / 100);
    let m = (5 * in_year + 2) / 153;
    let month = if m < 10 { m + 3 } else { m - 9 };
    let year = year + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{:02}T{:02}:{:02}:{:02}Z", in_year - (153 * m + 2) / 5 + 1, of_day / 3600, of_day / 60 % 60, of_day % 60)
}

/// Adds the answers to `of`, or what answers nothing here, each followed by its own answers.
fn follow<'a>(list: &'a [Annotation], of: Option<AnnotationId>, depth: usize, page: usize, out: &mut Vec<(usize, &'a Annotation, usize)>) {
    // A file can nest answers without end.
    if depth > 32 { return; }
    let there = |id: AnnotationId| list.iter().any(|a| a.id == Some(id));
    for a in list.iter().filter(|a| a.reply_to.filter(|&id| there(id)) == of) {
        out.push((page, a, depth));
        if a.id.is_some() { follow(list, a.id, depth + 1, page, out); }
    }
}

impl PdfView {
    // What a host reads and does.

    /// Whether the bar with the tools shows.
    pub fn annotating(&self) -> bool { self.marking.shown }

    /// Shows the bar with the tools, or hides it and puts the tool away. A view with controls of the host's shows no bar, but the tools work.
    pub fn set_annotating(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.end_writing(true, window, cx);
        self.marking.shown = on;
        if !on { (self.marking.tool, self.marking.picked) = (MarkTool::Select, None); }
        cx.notify();
    }

    pub fn mark_tool(&self) -> MarkTool { self.marking.tool }

    /// Takes a tool. One for text marks what is selected already, if anything is.
    pub fn set_mark_tool(&mut self, tool: MarkTool, window: &mut Window, cx: &mut Context<Self>) {
        self.end_writing(true, window, cx);
        self.marking.picked = None;
        self.handwriting.forget();
        if tool == MarkTool::Handwritten { return self.show_handwriting(window, cx); }
        if tool.kind().is_some_and(on_text) && self.selection.is_some_and(|s| s.all || s.anchor != s.head) { return self.mark_selection(tool, cx); }
        self.marking.tool = tool;
        // One tool at a time.
        if tool != MarkTool::Select { self.tool = Tool::Text; }
        cx.notify();
    }

    /// The color of what is drawn next, as 0xRRGGBB.
    pub fn mark_color(&self) -> u32 { self.marking.color }

    /// Sets the color of the picked annotation and of what is drawn next.
    pub fn set_mark_color(&mut self, color: u32, cx: &mut Context<Self>) {
        self.marking.color = color;
        if let Some((page, a)) = self.picked_annotation().filter(|a| !a.1.locked) { self.change_annotation(page, Annotation { color: Some(color), ..a.clone() }, cx); }
        cx.notify();
    }

    /// The name new annotations carry. There is none at first.
    pub fn set_author(&mut self, name: impl Into<String>) { self.marking.author = name.into(); }

    /// The annotation the reader picked, and its page.
    pub fn picked_annotation(&self) -> Option<(usize, &Annotation)> {
        let (page, id) = self.marking.picked?;
        Some((page, self.marking.pages.get(&page)?.iter().find(|a| a.id == Some(id))?))
    }

    /// The annotations of the pages read so far, each followed by its answers: the page, the annotation, and how deep an answer it is.
    /// All pages are read once [`PdfSidebar`](crate::PdfSidebar) lists them or [`PdfView::read_comments`] was called.
    pub fn comments(&self) -> Vec<(usize, &Annotation, usize)> {
        let mut out = Vec::new();
        for (&page, list) in &self.marking.pages { follow(list, None, 0, page, &mut out); }
        out
    }

    /// Whether a page read so far has an annotation.
    pub fn has_comments(&self) -> bool { self.marking.pages.values().any(|l| !l.is_empty()) }

    /// Reads the annotations of the pages still missing, on another thread. The view notifies as they come in.
    pub fn read_comments(&mut self, cx: &mut Context<Self>) {
        let from = self.marking.listed;
        if self.marking.listing || self.turning || from >= self.page_count() { return; }
        self.marking.listing = true;
        let read = move |doc: &Document| {
            let begun = Instant::now();
            let mut out = Vec::new();
            for page in from..doc.page_count() {
                out.push(doc.annotations(page).unwrap_or_default());
                if begun.elapsed() > SEARCH_SLICE { break; }
            }
            out
        };
        self.answer(cx, read, move |view, lists, cx| {
            view.marking.listing = false;
            let lists = lists.unwrap_or_default();
            // A page that cannot be read has none.
            view.marking.listed = from + lists.len().max(1);
            for (i, list) in lists.into_iter().enumerate() { if !list.is_empty() { view.marking.read(from + i, list); } }
            cx.notify();
            view.read_comments(cx);
        });
    }

    /// Picks an annotation and scrolls to it.
    pub fn go_to_annotation(&mut self, page: usize, id: AnnotationId, cx: &mut Context<Self>) {
        self.marking.picked = Some((page, id));
        // An answer lies where what it answers does.
        if let Some(area) = self.picked_annotation().map(|a| a.1.area) { self.layout.reveal(page, area); }
        self.moved(cx);
    }

    /// Adds an annotation to a page. It gets the time, and the name set with [`PdfView::set_author`] unless it has one.
    pub fn add_annotation(&mut self, page: usize, mut annotation: Annotation, cx: &mut Context<Self>) {
        self.sign(&mut annotation);
        self.edit_marks(cx, move |doc| Ok(vec![(page, Some(doc.add_annotation(page, &annotation)?))]));
    }

    /// Makes the annotation of that number look and say what `annotation` does.
    pub fn change_annotation(&mut self, page: usize, mut annotation: Annotation, cx: &mut Context<Self>) {
        annotation.modified = now();
        self.edit_marks(cx, move |doc| doc.change_annotation(&annotation).map(|_| vec![(page, None)]));
    }

    /// Deletes the picked annotation and the answers to it. Returns whether there was one that can go.
    pub fn delete_picked(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((page, id)) = self.picked_annotation().and_then(|(page, a)| Some((page, a.id.filter(|_| !a.locked)?))) else { return false };
        self.marking.picked = None;
        self.edit_marks(cx, move |doc| doc.delete_annotation(id).map(|_| vec![(page, None)]));
        true
    }

    /// Whether there is a change to an annotation, a line of text or a picture to take back, and one to put back.
    pub fn can_undo(&self) -> (bool, bool) { self.marking.can }

    pub fn undo(&mut self, cx: &mut Context<Self>) { self.step_marks(cx, Document::undo_annotation); }

    pub fn redo(&mut self, cx: &mut Context<Self>) { self.step_marks(cx, Document::redo_annotation); }

    fn step_marks(&mut self, cx: &mut Context<Self>, step: fn(&Document) -> Result<Option<usize>, Error>) {
        self.edit_marks_then(cx, move |doc| Ok(step(doc)?.map(|p| (p, None)).into_iter().collect()), |view, done, cx| {
            // The words and pictures of a page may have changed.
            view.refresh(cx);
            view.drop_picked();
            cx.emit(done.map_or_else(PdfEvent::NotAnnotated, |_| PdfEvent::Edited));
        });
    }

    /// Marks the selected text with the tool for it, and drops the selection.
    pub fn mark_selection(&mut self, tool: MarkTool, cx: &mut Context<Self>) {
        let (Some(kind), Some(s)) = (tool.kind().filter(|&k| on_text(k)), self.selection.take()) else { return };
        let mut like = Annotation::mark(kind, &[], self.marking.color);
        self.sign(&mut like);
        self.edit_marks(cx, move |doc| {
            let mut touched = Vec::new();
            for page in s.pages(doc.page_count()) {
                let Ok(text) = doc.text(page) else { continue };
                let areas: Vec<Rect> = text.rects(s.of(page, &text)).into_iter().filter(|r| r.x1 > r.x0 && r.y1 > r.y0).collect();
                if areas.is_empty() { continue; }
                let Annotation { area, points, .. } = Annotation::mark(kind, &areas, 0);
                doc.add_annotation(page, &Annotation { area, points, ..like.clone() })?;
                touched.push((page, None));
            }
            Ok(touched)
        });
    }

    /// Opens the box for the text of the picked annotation, or for an answer to it.
    pub fn write_in_picked(&mut self, answer: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.end_writing(true, window, cx);
        let Some((page, a)) = self.picked_annotation() else { return };
        if a.locked && !answer { return; }
        let a = if answer { Annotation { color: a.color, reply_to: a.id, ..Annotation::new(AnnotationKind::Note, a.area) } } else { a.clone() };
        self.write_in(page, a, window, cx);
    }

    pub(super) fn sign(&self, a: &mut Annotation) {
        if a.author.is_empty() { a.author.clone_from(&self.marking.author); }
        a.created = now();
        a.modified.clone_from(&a.created);
    }

    /// Changes the document on another thread, in the order these are called, and draws what changed.
    pub(super) fn edit_marks(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&Document) -> Result<Touched, Error> + Send + 'static) {
        self.edit_marks_then(cx, edit, |_, done, cx| cx.emit(done.map_or_else(PdfEvent::NotAnnotated, |_| PdfEvent::Edited)));
    }

    /// Like `edit_marks`, with `then` in place of telling the host.
    pub(super) fn edit_marks_then(
        &mut self, cx: &mut Context<Self>, edit: impl FnOnce(&Document) -> Result<Touched, Error> + Send + 'static,
        then: impl FnOnce(&mut Self, Result<(), Error>, &mut Context<Self>) + 'static,
    ) {
        if self.held() { return; }
        let Some(doc) = self.document().cloned() else { return };
        let (edits, document) = (self.form.push_marks(Box::new(edit)), self.opened);
        let turns = self.turns;
        let done = self.workers.run_untimed(move || {
            let done = edits.put(&doc);
            let lists: Vec<_> = edits.touched().into_iter().map(|(page, id)| (page, id, doc.annotations(page).unwrap_or_default())).collect();
            (done, lists, doc.can_undo().unwrap_or_default())
        });
        cx.spawn(async move |view, cx| {
            let (done, lists, can) = done.await.unwrap_or((Err(Error::Internal), Vec::new(), (false, false)));
            let _ = view.update(cx, |view, cx| {
                if view.opened != document { return; }
                view.marking.can = can;
                if !lists.is_empty() { view.form.set_edited(); }
                for (page, id, list) in lists {
                    if view.turns == turns { view.marking.read(page, list); }
                    // An answer shows with what it answers.
                    if let Some(id) = id.filter(|_| view.marking.tool != MarkTool::Draw) { view.marking.picked = Some((page, id)); }
                }
                view.redraw(cx);
                then(view, done, cx);
            });
        })
        .detach();
        cx.notify();
    }

    // The pointer.

    pub(super) fn on_page(&self, x: f64, y: f64) -> (usize, (f32, f32)) { let m = self.layout.mark_at(x, y); (m.page, (m.x, m.y)) }

    /// The corner that resizes the picked annotation.
    fn handle(&self, area: Rect) -> Rect { self.handle_at(area.x1, area.y1) }

    /// The box around a point that can be dragged.
    pub(super) fn handle_at(&self, x: f32, y: f32) -> Rect {
        let half = (4.5 * self.layout.backing / self.dots()) as f32;
        Rect { x0: x - half, y0: y - half, x1: x + half, y1: y + half }
    }

    /// Device pixels per point.
    fn dots(&self) -> f64 { self.layout.scale().max(1e-6) }

    /// Takes a press when it is about an annotation. Returns whether it was.
    pub(super) fn press_mark(&mut self, x: f64, y: f64, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.end_writing(true, window, cx);
        self.marking.under = None;
        if self.presenting() || self.tool != Tool::Text { return false; }
        let (page, at) = self.on_page(x, y);
        let grab = Grab { page, from: at, to: at, resize: false };
        let tool = self.marking.tool;
        if tool != MarkTool::Select {
            self.marking.picked = None;
            if tool.kind().is_some_and(on_text) { return false; }
            (self.marking.stroke, self.marking.grab) = (vec![at], Some(grab));
        } else {
            let held = self.held();
            let corner = self.picked_annotation().filter(|a| !held && can_resize(a.1)).map(|a| (a.0, self.handle(a.1.area)));
            if corner.is_some_and(|(on, r)| on == page && at.0 >= r.x0 && at.0 <= r.x1 && at.1 >= r.y0 && at.1 <= r.y1) {
                self.marking.grab = Some(Grab { resize: true, ..grab });
            } else {
                let before = self.marking.picked.take();
                let slack = (4.0 * self.layout.backing / self.dots()) as f32;
                let hit = self.marking.pages.get(&page).and_then(|l| l.iter().rfind(|a| is_on(a, at, slack)));
                let Some((id, kind, locked)) = hit.and_then(|a| Some((a.id?, a.kind, a.locked))) else { return false };
                if on_text(kind) { self.marking.under = Some((page, id)); return false; }
                self.marking.picked = Some((page, id));
                // A second click on a note or a text box opens its text.
                if !held && before == Some((page, id)) && matches!(kind, AnnotationKind::Note | AnnotationKind::FreeText) { self.marking.under = before; }
                self.marking.grab = Some(Grab { page, resize: false, ..grab }).filter(|_| !locked && !held);
            }
        }
        self.selection = None;
        self.pressed = None;
        self.drag = Drag::Mark;
        cx.notify();
        true
    }

    pub(super) fn drag_mark(&mut self, x: f64, y: f64, cx: &mut Context<Self>) {
        let Some(mut grab) = self.marking.grab else { return };
        let (s, k, (w, h)) = (self.layout.page_spot(grab.page), self.dots(), self.page_points(grab.page));
        grab.to = ((((x - s.x) / k) as f32).clamp(0.0, w), (((y - s.y) / k) as f32).clamp(0.0, h));
        self.marking.grab = Some(grab);
        if self.marking.tool == MarkTool::Draw { self.marking.stroke.push(grab.to); }
        cx.notify();
    }

    pub(super) fn page_points(&self, page: usize) -> (f32, f32) { let s = self.layout.size_of(page); (s.0 as f32, s.1 as f32) }

    /// Ends a press that `press_mark` took, or picks marked text that was clicked.
    pub(super) fn release_mark(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tool = self.marking.tool;
        let under = self.marking.under.take();
        if self.drag == Drag::Mark {
            let Some(g) = self.marking.grab.take() else { return };
            let (dx, dy) = (g.to.0 - g.from.0, g.to.1 - g.from.1);
            if tool == MarkTool::Select {
                if dx.abs() + dy.abs() <= 3.0 {
                    if under.is_some() { self.write_in_picked(false, window, cx); }
                } else if let Some((page, a)) = self.picked_annotation() {
                    let area = dragged_box(a, dx, dy, g.resize);
                    // The pen's width goes with a signature's size.
                    let width = if is_handwritten(a) { a.width * (area.y1 - area.y0) / (a.area.y1 - a.area.y0).max(0.1) } else { a.width };
                    let a = Annotation { area, width, ..a.clone() };
                    self.change_annotation(page, a, cx);
                }
                return;
            }
            if tool == MarkTool::Handwritten { return self.drop_handwritten(g.page, g.from, g.to, self.page_points(g.page), cx); }
            let Some(mut made) = drawn(tool, g.from, g.to, &self.marking.stroke, self.page_points(g.page)) else { return };
            let color = self.marking.color;
            made.color = Some(if tool == MarkTool::Text && color == YELLOW { BLACK } else { color });
            if tool == MarkTool::Stamp { made.name = self.words.marks.stamp.to_string(); }
            if matches!(tool, MarkTool::Note | MarkTool::Text) {
                // One at a time, so that a click beside the box does not start the next.
                self.marking.tool = MarkTool::Select;
                self.write_in(g.page, made, window, cx);
            } else { self.add_annotation(g.page, made, cx); }
        } else if tool.kind().is_some_and(on_text) {
            if self.selection.is_some_and(|s| s.unit != Unit::Letter || s.anchor != s.head) { self.mark_selection(tool, cx); }
        } else if under.is_some() && self.selection.is_none_or(|s| s.anchor == s.head) {
            self.marking.picked = under;
            self.selection = None;
        }
    }

    fn write_in(&mut self, page: usize, annotation: Annotation, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = self.words.marks.placeholder.clone();
        let input = cx.new(|cx| Input::new(placeholder, false, cx));
        input.update(cx, |input, cx| input.set_text(&one_line(&annotation.text), cx));
        let events = cx.subscribe_in(&input, window, |view, input, event, window, cx| match event {
            InputEvent::Changed | InputEvent::Moved { .. } => {}
            InputEvent::Submitted { back: false } => view.end_writing(true, window, cx),
            // With Shift it ends a line.
            InputEvent::Submitted { back: true } => input.update(cx, |input, cx| {
                let text = format!("{}↵", input.text());
                input.set_text(&text, cx);
            }),
            InputEvent::Cancelled => view.end_writing(false, window, cx),
        });
        window.focus(&input.focus_handle(cx), cx);
        self.marking.writing = Some(Writing { page, annotation, input, _events: events });
        cx.notify();
    }

    pub(crate) fn writing(&self) -> bool { self.marking.writing.is_some() }

    /// Closes the box for text, and keeps what was written when `keep` says so.
    pub(crate) fn end_writing(&mut self, keep: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(w) = self.marking.writing.take() else { return };
        window.focus(&self.focus, cx);
        cx.notify();
        let text = many_lines(w.input.read(cx).text());
        let mut a = w.annotation;
        if !keep || text == a.text || (a.id.is_none() && text.trim().is_empty()) { return; }
        a.text = text;
        if a.kind == AnnotationKind::FreeText { a.area = room_for(&a); }
        if a.id.is_some() { self.change_annotation(w.page, a, cx); } else { self.add_annotation(w.page, a, cx); }
    }

    /// Puts the tool away and lets go of the picked annotation. Returns whether there was either.
    pub(super) fn dismiss_mark(&mut self) -> bool {
        self.handwriting.forget();
        self.marking.picked.take().is_some() | (std::mem::take(&mut self.marking.tool) != MarkTool::Select)
    }

    pub(crate) fn drawing_tool(&self) -> bool { self.marking.tool.kind().is_some_and(|k| !on_text(k)) }

    /// What to draw over the pages: the frame of the picked annotation, and what a drag is making.
    pub(crate) fn sketches(&self) -> Vec<Sketch> {
        let mut out: Vec<Sketch> = self.measured_line().into_iter().chain(self.redaction_frames()).chain(self.line_frame()).chain(self.picture_frames()).collect();
        let frame = self.theme.selection.alpha(1.0);
        let grab = self.marking.grab;
        if let Some((page, a)) = self.picked_annotation() {
            let area = grab.map_or(a.area, |g| dragged_box(a, g.to.0 - g.from.0, g.to.1 - g.from.1, g.resize));
            out.push(Sketch::Box { page, area, round: false, color: frame, filled: false });
            if can_resize(a) { out.push(Sketch::Box { page, area: self.handle(area), round: false, color: frame, filled: true }); }
        }
        if let Some(w) = self.marking.writing.as_ref().filter(|w| w.annotation.id.is_none()) {
            out.push(Sketch::Box { page: w.page, area: w.annotation.area, round: false, color: frame, filled: false });
        }
        let Some(g) = grab.filter(|_| self.marking.tool != MarkTool::Select) else { return out };
        let color = gpui::rgb(self.marking.color).into();
        out.push(match self.marking.tool {
            MarkTool::Draw => Sketch::Path { page: g.page, points: self.marking.stroke.clone(), color },
            MarkTool::Line | MarkTool::Arrow => Sketch::Path { page: g.page, points: vec![g.from, g.to], color },
            tool => Sketch::Box { page: g.page, area: around(g.from, g.to), round: tool == MarkTool::Ellipse, color, filled: false },
        });
        out
    }

    /// The box for text, under its annotation.
    pub(super) fn writing_box(&self) -> Option<AnyElement> {
        let w = self.marking.writing.as_ref().filter(|w| w.page < self.page_count())?;
        let k = self.layout.backing;
        let s = self.layout.area_spot(w.page, w.annotation.area);
        let (vw, vh, width, height) = (self.layout.vw / k, self.layout.vh / k, 300.0, 28.0);
        let left = (s.x / k).min(vw - width).max(0.0);
        let below = (s.y + s.h) / k + 2.0;
        let top = if below + height <= vh { below } else { (s.y / k - height - 2.0).max(0.0) };
        let field = div().absolute().left(px(left as f32)).top(px(top as f32)).w(px(width as f32)).h(px(height as f32)).px_2().rounded_md().border_1();
        Some(field.border_color(self.theme.selection.alpha(1.0)).bg(self.theme.panel).occlude().child(w.input.clone()).into_any_element())
    }

    /// The bar with the tools.
    pub(super) fn mark_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        const IDS: [&str; 12] = ["select", "highlight", "underline", "strike", "note", "text", "draw", "box", "oval", "line", "arrow", "stamp"];
        let words = self.words.marks.clone();
        let picked = self.picked_annotation().map(|a| a.1.locked);
        let tools: Vec<_> = MarkTool::ALL
            .into_iter()
            .zip(IDS)
            .zip(words.tools)
            .map(|((tool, id), name)| {
                let down = self.theme.selection;
                div().rounded_md().when(self.marking.tool == tool, |d| d.bg(down)).child(self.button(id, name, cx, move |view, window, cx| view.set_mark_tool(tool, window, cx)))
            })
            .collect();
        let hand = self.button("handwriting", self.words.handwriting.title.clone(), cx, |view, window, cx| view.show_handwriting(window, cx));
        let colors: Vec<_> = COLORS
            .into_iter()
            .map(|color| {
                let edge = if self.marking.color == color { self.theme.text } else { self.theme.border };
                div().id(("color", color as usize)).size(px(18.0)).rounded_full().border_2().border_color(edge).bg(gpui::rgb(color)).cursor_pointer()
                    .on_click(cx.listener(move |view, _, _, cx| view.set_mark_color(color, cx)))
            })
            .collect();
        // Two rows, so that the pages stay where they are when buttons for the picked annotation come and go.
        let looks = div()
            .flex()
            .items_center()
            .gap_1()
            .h(px(26.0))
            .children(colors)
            .child(div().w_2())
            .when(self.marking.can.0, |d| d.child(self.button("undo", words.undo, cx, |view, _, cx| view.undo(cx))))
            .when(self.marking.can.1, |d| d.child(self.button("redo", words.redo, cx, |view, _, cx| view.redo(cx))))
            .when(picked == Some(false), |d| d.child(self.button("write", words.write, cx, |view, window, cx| view.write_in_picked(false, window, cx))))
            .when(picked.is_some(), |d| d.child(self.button("answer", words.answer, cx, |view, window, cx| view.write_in_picked(true, window, cx))))
            .when(picked == Some(false), |d| d.child(self.button("delete", words.delete, cx, |view, _, cx| { view.delete_picked(cx); })));
        let bar = div().flex().flex_col().flex_none().gap_1().p_1().bg(self.theme.panel).border_b_1().border_color(self.theme.border);
        bar.child(div().flex().flex_wrap().gap_1().children(tools).child(hand)).child(looks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_right() {
        assert_eq!(date(0), "1970-01-01T00:00:00Z");
        assert_eq!(date(951_826_200), "2000-02-29T12:10:00Z");
        assert_eq!(date(1_798_156_799), "2026-12-24T23:59:59Z");
    }

    #[test]
    fn what_a_click_puts_down_stays_on_the_page() {
        let page = (200.0, 200.0);
        let a = drawn(MarkTool::Stamp, (190.0, 195.0), (190.0, 195.0), &[], page).unwrap();
        assert_eq!((a.area.x1, a.area.y1), (200.0, 200.0));
        assert!(drawn(MarkTool::Rectangle, (5.0, 5.0), (6.0, 6.0), &[], page).is_none());
        let line = drawn(MarkTool::Line, (0.0, 0.0), (100.0, 100.0), &[], page).unwrap();
        assert!(is_on(&line, (50.0, 52.0), 3.0) && !is_on(&line, (80.0, 20.0), 3.0));
    }
}
