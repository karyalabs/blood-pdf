//! A text box of one line, for the search and the password.

use std::ops::Range;

use gpui::{
    actions, div, fill, point, prelude::*, px, relative, size, App, Bounds, ClipboardItem, ContentMask, Context, CursorStyle, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId, Hsla, InspectorElementId,
    KeyBinding, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, ShapedLine, Role, SharedString, Style, TextAlign, TextRun,
    UTF16Selection, UnderlineStyle, Window,
};
use unicode_segmentation::UnicodeSegmentation;

actions!(
    pdf_input,
    [
        Backspace, Delete, DeleteWord, Left, Right, WordLeft, WordRight, SelectLeft, SelectRight, SelectWordLeft, SelectWordRight, SelectHome,
        SelectEnd, SelectAll, Home, End, Paste, Cut, Copy, Submit, SubmitBack, Tab, TabBack, Cancel,
    ]
);

const CONTEXT: &str = "PdfInput";
/// Hosts keep keys such as a bare letter away from text boxes by the name `Input`, which GPUI component libraries give theirs.
const CONTEXTS: &str = "PdfInput Input";
const DOT: &str = "•";

pub(crate) fn key_bindings() -> Vec<KeyBinding> {
    let on = Some(CONTEXT);
    let mut keys = vec![
        KeyBinding::new("backspace", Backspace, on),
        KeyBinding::new("shift-backspace", Backspace, on),
        KeyBinding::new("delete", Delete, on),
        KeyBinding::new(word!("backspace"), DeleteWord, on),
        KeyBinding::new("left", Left, on),
        KeyBinding::new("right", Right, on),
        KeyBinding::new("shift-left", SelectLeft, on),
        KeyBinding::new("shift-right", SelectRight, on),
        KeyBinding::new(word!("left"), WordLeft, on),
        KeyBinding::new(word!("right"), WordRight, on),
        KeyBinding::new(word!("shift-left"), SelectWordLeft, on),
        KeyBinding::new(word!("shift-right"), SelectWordRight, on),
        KeyBinding::new("home", Home, on),
        KeyBinding::new("end", End, on),
        KeyBinding::new("shift-home", SelectHome, on),
        KeyBinding::new("shift-end", SelectEnd, on),
        KeyBinding::new(command!("a"), SelectAll, on),
        KeyBinding::new(command!("v"), Paste, on),
        KeyBinding::new(command!("c"), Copy, on),
        KeyBinding::new(command!("x"), Cut, on),
        KeyBinding::new("enter", Submit, on),
        KeyBinding::new("shift-enter", SubmitBack, on),
        KeyBinding::new("tab", Tab, on),
        KeyBinding::new("shift-tab", TabBack, on),
        KeyBinding::new("escape", Cancel, on),
    ];
    if cfg!(target_os = "macos") {
        keys.extend([
            KeyBinding::new("cmd-left", Home, on),
            KeyBinding::new("cmd-right", End, on),
            KeyBinding::new("cmd-shift-left", SelectHome, on),
            KeyBinding::new("cmd-shift-right", SelectEnd, on),
        ]);
    }
    keys
}

pub(crate) enum InputEvent {
    Changed,
    Submitted { back: bool },
    /// Tab was pressed.
    Moved { back: bool },
    Cancelled,
}

pub(crate) struct Input {
    focus: FocusHandle,
    text: String,
    placeholder: SharedString,
    /// Shows a dot for each character, and lets none of them be copied.
    secret: bool,
    selected: Range<usize>,
    /// The caret is at the start of the selection.
    reversed: bool,
    marked: Option<Range<usize>>,
    /// What was last drawn, and where its left edge was, for the pointer.
    line: Option<ShapedLine>,
    origin: Pixels,
    selecting: bool,
}

impl EventEmitter<InputEvent> for Input {}

impl Focusable for Input {
    fn focus_handle(&self, _: &App) -> FocusHandle { self.focus.clone() }
}

impl Input {
    pub fn new(placeholder: impl Into<SharedString>, secret: bool, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            text: String::new(),
            placeholder: placeholder.into(),
            secret,
            selected: 0..0,
            reversed: false,
            marked: None,
            line: None,
            origin: px(0.0),
            selecting: false,
        }
    }

    pub fn set_placeholder(&mut self, placeholder: SharedString, cx: &mut Context<Self>) {
        self.placeholder = placeholder;
        cx.notify();
    }

    pub fn text(&self) -> &str { &self.text }

    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.text = one_line(text);
        self.marked = None;
        self.select_everything(cx);
    }

    pub fn select_everything(&mut self, cx: &mut Context<Self>) {
        self.selected = 0..self.text.len();
        self.reversed = false;
        cx.notify();
    }

    fn caret(&self) -> usize { if self.reversed { self.selected.start } else { self.selected.end } }

    fn move_to(&mut self, at: usize, cx: &mut Context<Self>) {
        self.selected = at..at;
        self.reversed = false;
        cx.notify();
    }

    fn select_to(&mut self, at: usize, cx: &mut Context<Self>) {
        let anchor = if self.reversed { self.selected.end } else { self.selected.start };
        self.reversed = at < anchor;
        self.selected = anchor.min(at)..anchor.max(at);
        cx.notify();
    }

    fn before(&self, at: usize) -> usize { self.text[..at].grapheme_indices(true).next_back().map_or(0, |g| g.0) }

    fn after(&self, at: usize) -> usize { self.text[at..].graphemes(true).next().map_or(at, |g| at + g.len()) }

    // Where words end would give a password away.
    fn word_before(&self, at: usize) -> usize {
        if self.secret { return 0; }
        self.text[..at].unicode_word_indices().next_back().map_or(0, |w| w.0)
    }

    fn word_after(&self, at: usize) -> usize {
        if self.secret { return self.text.len(); }
        self.text[at..].unicode_word_indices().next().map_or(self.text.len(), |w| at + w.0 + w.1.len())
    }

    fn put(&mut self, range: Range<usize>, new: &str, cx: &mut Context<Self>) {
        self.text.replace_range(range.clone(), new);
        self.marked = None;
        self.move_to(range.start + new.len(), cx);
        cx.emit(InputEvent::Changed);
    }

    fn delete(&mut self, to: usize, cx: &mut Context<Self>) {
        let range = if self.selected.is_empty() { to.min(self.caret())..to.max(self.caret()) } else { self.selected.clone() };
        if !range.is_empty() { self.put(range, "", cx); }
    }

    fn copy(&mut self, cx: &mut Context<Self>) -> bool {
        if self.selected.is_empty() || self.secret { return false; }
        cx.write_to_clipboard(ClipboardItem::new_string(self.text[self.selected.clone()].to_string()));
        true
    }

    /// What is on screen, and offsets into it for offsets into the text.
    fn shown(&self) -> String { if self.secret { DOT.repeat(self.text.chars().count()) } else { self.text.clone() } }

    fn to_shown(&self, at: usize) -> usize { if self.secret { self.text[..at].chars().count() * DOT.len() } else { at } }

    fn from_shown(&self, at: usize) -> usize {
        if !self.secret { return at; }
        self.text.char_indices().nth(at / DOT.len()).map_or(self.text.len(), |c| c.0)
    }

    fn index_at(&self, position: Point<Pixels>) -> usize {
        let Some(line) = self.line.as_ref().filter(|_| !self.text.is_empty()) else { return 0 };
        self.from_shown(line.closest_index_for_x(position.x - self.origin)).min(self.text.len())
    }

    fn from_utf16(&self, at: usize) -> usize {
        let mut seen = 0;
        self.text.char_indices().find(|(_, c)| { let here = seen >= at; seen += c.len_utf16(); here }).map_or(self.text.len(), |c| c.0)
    }

    fn to_utf16(&self, at: usize) -> usize { self.text[..at].encode_utf16().count() }

    fn range_from_utf16(&self, r: &Range<usize>) -> Range<usize> {
        let start = self.from_utf16(r.start);
        start..self.from_utf16(r.end).max(start)
    }

    fn range_to_utf16(&self, r: &Range<usize>) -> Range<usize> { self.to_utf16(r.start)..self.to_utf16(r.end) }

    fn press(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        cx.stop_propagation();
        self.selecting = e.click_count == 1;
        let at = self.index_at(e.position);
        match e.click_count {
            1 if e.modifiers.shift => self.select_to(at, cx),
            1 => self.move_to(at, cx),
            2 if !self.secret => {
                let word = self.text.split_word_bound_indices().find(|w| at < w.0 + w.1.len()).map(|w| w.0..w.0 + w.1.len());
                self.selected = word.unwrap_or(at..at);
                self.reversed = false;
                cx.notify();
            }
            _ => self.select_everything(cx),
        }
    }
}

fn one_line(text: &str) -> String { text.trim_end_matches(['\r', '\n']).replace("\r\n", " ").replace(['\r', '\n'], " ") }

impl EntityInputHandler for Input {
    fn text_for_range(&mut self, range: Range<usize>, actual: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<Self>) -> Option<String> {
        let range = self.range_from_utf16(&range);
        *actual = Some(self.range_to_utf16(&range));
        Some(self.text[range].to_string())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: self.range_to_utf16(&self.selected), reversed: self.reversed })
    }

    fn set_selected_text_range(&mut self, range: Range<usize>, _: &mut Window, cx: &mut Context<Self>) {
        self.selected = self.range_from_utf16(&range);
        self.reversed = false;
        cx.notify();
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> { Some(self.to_utf16(self.text.len())) }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|r| self.range_to_utf16(r))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, new: &str, _: &mut Window, cx: &mut Context<Self>) {
        let range = range.map(|r| self.range_from_utf16(&r)).or(self.marked.clone()).unwrap_or(self.selected.clone());
        self.put(range, &one_line(new), cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self, range: Option<Range<usize>>, new: &str, selected: Option<Range<usize>>, window: &mut Window, cx: &mut Context<Self>,
    ) {
        let start = range.as_ref().map(|r| self.range_from_utf16(r)).or(self.marked.clone()).unwrap_or(self.selected.clone()).start;
        self.replace_text_in_range(range, new, window, cx);
        let end = self.selected.end;
        self.marked = (end > start).then_some(start..end);
        if let Some(r) = selected {
            let from = self.to_utf16(start);
            let r = self.range_from_utf16(&(from + r.start..from + r.end));
            self.selected = r.start.min(end)..r.end.min(end);
        }
    }

    fn bounds_for_range(&mut self, range: Range<usize>, bounds: Bounds<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        let line = self.line.as_ref()?;
        let range = self.range_from_utf16(&range);
        let x = |at| self.origin + line.x_for_index(self.to_shown(at));
        Some(Bounds::from_corners(point(x(range.start), bounds.top()), point(x(range.end), bounds.bottom())))
    }

    fn character_index_for_point(&mut self, at: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.to_utf16(self.index_at(at)))
    }
}

impl Render for Input {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("input")
            .role(if self.secret { Role::PasswordInput } else { Role::TextInput })
            .aria_label(self.placeholder.clone())
            .when(!self.secret, |d| d.aria_value(self.text.clone()))
            .flex()
            .items_center()
            .size_full()
            .key_context(CONTEXTS)
            .track_focus(&self.focus)
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(|t, _: &Backspace, _, cx| t.delete(t.before(t.caret()), cx)))
            .on_action(cx.listener(|t, _: &Delete, _, cx| t.delete(t.after(t.caret()), cx)))
            .on_action(cx.listener(|t, _: &DeleteWord, _, cx| t.delete(t.word_before(t.caret()), cx)))
            .on_action(cx.listener(|t, _: &Left, _, cx| t.move_to(if t.selected.is_empty() { t.before(t.caret()) } else { t.selected.start }, cx)))
            .on_action(cx.listener(|t, _: &Right, _, cx| t.move_to(if t.selected.is_empty() { t.after(t.caret()) } else { t.selected.end }, cx)))
            .on_action(cx.listener(|t, _: &WordLeft, _, cx| t.move_to(t.word_before(t.caret()), cx)))
            .on_action(cx.listener(|t, _: &WordRight, _, cx| t.move_to(t.word_after(t.caret()), cx)))
            .on_action(cx.listener(|t, _: &SelectLeft, _, cx| t.select_to(t.before(t.caret()), cx)))
            .on_action(cx.listener(|t, _: &SelectRight, _, cx| t.select_to(t.after(t.caret()), cx)))
            .on_action(cx.listener(|t, _: &SelectWordLeft, _, cx| t.select_to(t.word_before(t.caret()), cx)))
            .on_action(cx.listener(|t, _: &SelectWordRight, _, cx| t.select_to(t.word_after(t.caret()), cx)))
            .on_action(cx.listener(|t, _: &SelectHome, _, cx| t.select_to(0, cx)))
            .on_action(cx.listener(|t, _: &SelectEnd, _, cx| t.select_to(t.text.len(), cx)))
            .on_action(cx.listener(|t, _: &SelectAll, _, cx| t.select_everything(cx)))
            .on_action(cx.listener(|t, _: &Home, _, cx| t.move_to(0, cx)))
            .on_action(cx.listener(|t, _: &End, _, cx| t.move_to(t.text.len(), cx)))
            .on_action(cx.listener(|t, _: &Copy, _, cx| { t.copy(cx); }))
            .on_action(cx.listener(|t, _: &Cut, _, cx| if t.copy(cx) { t.delete(t.caret(), cx) }))
            .on_action(cx.listener(|t, _: &Paste, _, cx| {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) { t.put(t.selected.clone(), &one_line(&text), cx); }
            }))
            .on_action(cx.listener(|_, _: &Submit, _, cx| cx.emit(InputEvent::Submitted { back: false })))
            .on_action(cx.listener(|_, _: &SubmitBack, _, cx| cx.emit(InputEvent::Submitted { back: true })))
            .on_action(cx.listener(|_, _: &Tab, _, cx| cx.emit(InputEvent::Moved { back: false })))
            .on_action(cx.listener(|_, _: &TabBack, _, cx| cx.emit(InputEvent::Moved { back: true })))
            .on_action(cx.listener(|_, _: &Cancel, _, cx| cx.emit(InputEvent::Cancelled)))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_up(MouseButton::Left, cx.listener(|t, _, _, _| t.selecting = false))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|t, _, _, _| t.selecting = false))
            .on_mouse_move(cx.listener(|t, e: &MouseMoveEvent, _, cx| if t.selecting { t.select_to(t.index_at(e.position), cx) }))
            .child(Line { input: cx.entity() })
    }
}

struct Line {
    input: Entity<Input>,
}

struct Shaped {
    line: ShapedLine,
    origin: Pixels,
    caret: Bounds<Pixels>,
    selection: Option<Bounds<Pixels>>,
    color: Hsla,
}

impl Element for Line {
    type RequestLayoutState = ();
    type PrepaintState = Shaped;

    fn id(&self) -> Option<ElementId> { None }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> { None }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App,
    ) -> Shaped {
        let input = self.input.read(cx);
        let style = window.text_style();
        let empty = input.text.is_empty();
        let shown: SharedString = if empty { input.placeholder.clone() } else { input.shown().into() };
        let run = |len: usize, marked: bool| TextRun {
            len,
            font: style.font(),
            color: if empty { style.color.opacity(0.5) } else { style.color },
            background_color: None,
            underline: marked.then(|| UnderlineStyle { color: None, thickness: px(1.0), wavy: false }),
            strikethrough: None,
        };
        let runs: Vec<TextRun> = match input.marked.as_ref().filter(|_| !empty) {
            Some(m) => {
                let (a, b) = (input.to_shown(m.start), input.to_shown(m.end));
                [(a, false), (b - a, true), (shown.len() - b, false)].into_iter().filter(|r| r.0 > 0).map(|(len, marked)| run(len, marked)).collect()
            }
            None => vec![run(shown.len(), false)],
        };
        let line = window.text_system().shape_line(shown, style.font_size.to_pixels(window.rem_size()), &runs, None);
        let x = |at: usize| if empty { px(0.0) } else { line.x_for_index(input.to_shown(at)) };
        let caret = x(input.caret());
        // Text too long for the box moves left as far as the caret needs.
        let origin = bounds.left() - (caret + px(2.0) - bounds.size.width).max(px(0.0));
        let selection = (!input.selected.is_empty())
            .then(|| Bounds::from_corners(point(origin + x(input.selected.start), bounds.top()), point(origin + x(input.selected.end), bounds.bottom())));
        Shaped {
            caret: Bounds::new(point(origin + caret, bounds.top()), size(px(1.5), bounds.size.height)),
            line,
            origin,
            selection,
            color: style.color,
        }
    }

    fn paint(
        &mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _: &mut (), shaped: &mut Shaped,
        window: &mut Window, cx: &mut App,
    ) {
        let focus = self.input.read(cx).focus.clone();
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.input.clone()), cx);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if let Some(selection) = shaped.selection { window.paint_quad(fill(selection, shaped.color.opacity(0.25))); }
            let _ = shaped.line.paint(point(shaped.origin, bounds.top()), window.line_height(), TextAlign::Left, None, window, cx);
            if focus.is_focused(window) && shaped.selection.is_none() { window.paint_quad(fill(shaped.caret, shaped.color)); }
        });
        let (line, origin) = (shaped.line.clone(), shaped.origin);
        self.input.update(cx, |input, _| {
            input.line = Some(line);
            input.origin = origin;
        });
    }
}
