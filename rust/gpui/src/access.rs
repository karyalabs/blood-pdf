//! What a screen reader finds on the pages: their headings, paragraphs, lists, tables, figures, links and fields, each where it is
//! drawn. None of it is made before a screen reader or the like asks the window.

use std::ops::Range;

use blood_pdf::{Role as Part, Field, FieldKind, Link, PageText, Rect, Structure, Target};
use gpui::{accesskit, div, prelude::*, px, AccessibleAction, AnyElement, App, Context, Role, Toggled, Window};

use crate::{form::can_fill, view::PdfView};

/// What one node stands for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum What {
    Part(Part),
    Text,
    /// Link `i` of the page.
    Link(usize),
}

/// A node of a page. Those inside it follow it, one deeper.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Said {
    pub what: What,
    pub depth: usize,
    pub area: Rect,
    /// Read out for this node. Empty when the nodes in it have it all.
    pub text: String,
    pub lang: String,
    /// Which row and column a cell is in, counted from 1; how many a table has.
    pub at: (usize, usize),
}

/// Parts nested deeper than this are read as the text they hold.
const DEEPEST: usize = 24;

fn around(rects: &[Rect]) -> Option<Rect> {
    rects.iter().copied().reduce(|a, b| Rect { x0: a.x0.min(b.x0), y0: a.y0.min(b.y0), x1: a.x1.max(b.x1), y1: a.y1.max(b.y1) })
}

/// The text each link lies over, in the order of the text. A link over a picture has none.
pub(crate) fn link_ranges(text: &PageText, links: &[Link]) -> Vec<(Range<usize>, usize)> {
    let mut out: Vec<(Range<usize>, usize)> = Vec::new();
    for (i, link) in links.iter().enumerate().filter(|l| l.1.target != Target::Nothing) {
        let mut open: Option<Range<usize>> = None;
        let mut chars = text.chars().peekable();
        while let Some((at, r)) = chars.next() {
            let end = chars.peek().map_or(text.text.len(), |c| c.0);
            // Spaces and line ends between letters may have no box.
            if r.x1 <= r.x0 || r.y1 <= r.y0 { continue; }
            let (x, y) = ((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0);
            let inside = link.areas.iter().any(|a| x >= a.x0 && x <= a.x1 && y >= a.y0 && y <= a.y1);
            match &mut open {
                Some(range) if inside => range.end = end,
                None if inside => open = Some(at..end),
                Some(_) => out.extend(open.take().map(|r| (r, i))),
                None => {}
            }
        }
        out.extend(open.map(|r| (r, i)));
    }
    out.sort_by_key(|r| r.0.start);
    let mut last = 0;
    out.retain(|r| { let clear = r.0.start >= last; if clear { last = r.0.end; } clear });
    out
}

struct Teller<'a> {
    text: &'a PageText,
    parts: &'a Structure,
    links: Vec<(Range<usize>, usize)>,
    placed: Vec<bool>,
    out: Vec<Said>,
}

impl Teller<'_> {
    fn say(&mut self, what: What, depth: usize, area: Rect, text: String) {
        self.out.push(Said { what, depth, area, text, lang: String::new(), at: (0, 0) });
    }

    /// Text that is in no smaller part, split where links begin and end.
    fn text(&mut self, range: Range<usize>, depth: usize) {
        let mut at = range.start;
        let first = self.links.partition_point(|l| l.0.end <= range.start);
        for k in first..self.links.len() {
            let (link, i) = self.links[k].clone();
            if link.start >= range.end { break; }
            let link = link.start.max(range.start)..link.end.min(range.end);
            self.stretch(at..link.start, What::Text, depth);
            if self.stretch(link.clone(), What::Link(i), depth) { self.placed[i] = true; }
            at = link.end;
        }
        self.stretch(at..range.end, What::Text, depth);
    }

    fn stretch(&mut self, range: Range<usize>, what: What, depth: usize) -> bool {
        if range.is_empty() { return false; }
        let text = self.parts.copied(range.clone());
        let Some(area) = around(&self.text.rects(range)).filter(|_| !text.trim().is_empty()) else { return false };
        self.say(what, depth, area, text.trim().to_string());
        true
    }

    /// Says part `i` and what is in it. Returns the part after those.
    fn part(&mut self, i: usize, depth: usize, at: (usize, usize)) -> usize {
        let part = &self.parts.parts[i];
        let end = (i + 1..self.parts.parts.len()).find(|&j| self.parts.parts[j].depth <= part.depth).unwrap_or(self.parts.parts.len());
        // Page numbers and the like would only interrupt.
        if part.role == Part::Artifact { return end; }
        let area = part.area.or_else(|| around(&self.text.rects(part.range.clone())));
        // A drawn figure has a description and no place, so it goes where the reader has come to.
        let area = area.or_else(|| (!part.alt.is_empty()).then(|| self.out.last().map_or(Rect { x0: 0.0, y0: 0.0, x1: 1.0, y1: 1.0 }, |s| s.area)));
        let Some(area) = area else { return end };
        let me = self.out.len();
        self.say(What::Part(part.role), depth, area, String::new());
        self.out[me].lang = part.lang.clone();
        self.out[me].at = at;
        if !part.alt.is_empty() {
            self.out[me].text = part.alt.clone();
            return end;
        }
        if depth >= DEEPEST {
            self.text(part.range.clone(), depth + 1);
            return end;
        }
        let (mut next, mut from) = (i + 1, part.range.start);
        let (mut row, mut column, mut widest) = (0, 0, 0);
        while next < end {
            let inner = &self.parts.parts[next];
            if inner.range.start > from { self.text(from..inner.range.start.min(part.range.end), depth + 1); }
            from = from.max(inner.range.end);
            let place = match inner.role {
                Part::Row => { row += 1; (row, 0) }
                Part::Cell | Part::HeaderCell => { column += 1; let c = column; column += inner.columns.max(1) - 1; (at.0, c) }
                _ => (0, 0),
            };
            let before = self.out.len();
            next = self.part(next, depth + 1, place);
            if part.role == Part::Table { widest = widest.max(self.out[before..].iter().map(|s| s.at.1).max().unwrap_or(0)); }
        }
        if from < part.range.end { self.text(from..part.range.end, depth + 1); }
        if part.role == Part::Table { self.out[me].at = (row, widest); }
        // A heading is known by its name, not by what is in it.
        if matches!(part.role, Part::Heading(_)) { self.out[me].text = self.parts.copied(part.range.clone()).trim().to_string(); }
        if matches!(part.role, Part::Heading(_)) && self.out.len() == me + 2 && self.out[me + 1].what == What::Text { self.out.pop(); }
        end
    }
}

/// What there is to say about a page, in reading order.
pub(crate) fn tell(text: &PageText, parts: &Structure, links: &[Link]) -> Vec<Said> {
    let mut t = Teller { text, parts, links: link_ranges(text, links), placed: vec![false; links.len()], out: Vec::new() };
    let (mut next, mut from) = (0, 0);
    while next < parts.parts.len() {
        let range = parts.parts[next].range.clone();
        if range.start > from { t.text(from..range.start, 0); }
        from = from.max(range.end);
        next = t.part(next, 0, (0, 0));
    }
    if from < parts.text.len() { t.text(from..parts.text.len(), 0); }
    for (i, link) in links.iter().enumerate() {
        if t.placed[i] || link.target == Target::Nothing { continue; }
        if let Some(area) = around(&link.areas) { t.say(What::Link(i), 0, area, String::new()); }
    }
    t.out
}

fn role_of(what: What) -> Role {
    match what {
        What::Text => Role::Label,
        What::Link(_) => Role::Link,
        What::Part(part) => match part {
            Part::Heading(_) => Role::Heading,
            Part::Paragraph => Role::Paragraph,
            Part::List | Part::Contents => Role::List,
            Part::ListItem | Part::ContentsItem => Role::ListItem,
            Part::Label => Role::ListMarker,
            Part::Table => Role::Table,
            Part::Row => Role::Row,
            Part::HeaderCell => Role::ColumnHeader,
            Part::Cell => Role::Cell,
            Part::Caption => Role::Caption,
            Part::Figure => Role::Image,
            Part::Formula => Role::Math,
            Part::Quote => Role::Blockquote,
            Part::Code => Role::Code,
            Part::Note => Role::Note,
            Part::Artifact => Role::Group,
        },
    }
}

/// Does something when a screen reader asks for it.
fn asked(
    cx: &Context<PdfView>, act: impl Fn(&mut PdfView, &mut Window, &mut Context<PdfView>) + 'static,
) -> impl FnMut(Option<&accesskit::ActionData>, &mut Window, &mut App) + 'static {
    let view = cx.weak_entity();
    move |_, window, cx| { let _ = view.update(cx, |view, cx| act(view, window, cx)); }
}

impl PdfView {
    /// The pages in the view and the one on either side, so that reading aloud can go on past them.
    pub(crate) fn spoken_pages(&self) -> Range<usize> {
        let pages = self.layout.visible_pages();
        let end = pages.end.min(pages.start + 8);
        pages.start.saturating_sub(1)..(end + 1).min(self.page_count())
    }

    /// The nodes of the pages around the view, laid over them. They draw nothing and leave the pointer alone.
    pub(crate) fn spoken(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.spoken_pages().map(|page| self.spoken_page(page, cx)).collect()
    }

    fn spoken_page(&self, page: usize, cx: &mut Context<Self>) -> AnyElement {
        let k = self.layout.backing;
        let at = |v: f64| px((v / k) as f32);
        let spot = self.layout.page_spot(page);
        let sheet = div()
            .id(("page", page))
            .role(Role::Group)
            .aria_label(self.words().page(&self.page_name(page)))
            .aria_position_in_set(page + 1)
            .aria_size_of_set(self.page_count())
            .on_a11y_action(AccessibleAction::ScrollIntoView, asked(cx, move |v, _, cx| v.go_to_page(page, cx)))
            .absolute()
            .left(at(spot.x))
            .top(at(spot.y))
            .w(at(spot.w))
            .h(at(spot.h));
        let Some(data) = self.pages.get(&page) else { return sheet.into_any_element() };
        let said = data.said.as_deref().unwrap_or_default();
        let (mut next, mut nodes) = (0, Vec::new());
        while next < said.len() { nodes.push(self.node(page, said, &mut next, (0.0, 0.0), cx)); }
        let fields = data.fields.iter().enumerate().filter(|f| can_fill(f.1)).map(|(i, f)| self.field_node(page, i, f, cx));
        sheet.children(nodes).children(fields).into_any_element()
    }

    /// Node `next` with those in it. `from` is the corner of the one around it, in points of the page.
    fn node(&self, page: usize, said: &[Said], next: &mut usize, from: (f32, f32), cx: &mut Context<Self>) -> AnyElement {
        let (i, s) = (*next, &said[*next]);
        *next += 1;
        let mut inside = Vec::new();
        while said.get(*next).is_some_and(|n| n.depth > s.depth) { inside.push(self.node(page, said, next, (s.area.x0, s.area.y0), cx)); }
        let area = s.area;
        let k = self.layout.scale() / self.layout.backing;
        let at = |v: f32| px((f64::from(v) * k) as f32);
        let mut node = div()
            .id(i)
            .role(role_of(s.what))
            .absolute()
            .left(at(area.x0 - from.0))
            .top(at(area.y0 - from.1))
            .w(at(area.x1 - area.x0))
            .h(at(area.y1 - area.y0))
            .on_a11y_action(AccessibleAction::ScrollIntoView, asked(cx, move |v, _, cx| {
                v.layout.reveal(page, area);
                v.moved(cx);
            }));
        match s.what {
            What::Text => node = node.aria_value(s.text.clone()),
            What::Link(link) => {
                let leads = self.leads_to(page, link).unwrap_or_default();
                node = if s.text.is_empty() { node.aria_label(leads) } else { node.aria_label(s.text.clone()).aria_description(leads) };
                node = node.on_a11y_action(AccessibleAction::Click, asked(cx, move |v, window, cx| v.follow_link(page, link, window, cx)));
            }
            What::Part(part) => {
                match part {
                    Part::Heading(level) => node = node.aria_level(level.into()),
                    Part::Table => node = node.aria_row_count(s.at.0).aria_column_count(s.at.1),
                    Part::Row => node = node.aria_row_index(s.at.0),
                    Part::Cell | Part::HeaderCell => node = node.aria_row_index(s.at.0).aria_column_index(s.at.1),
                    Part::Figure if s.text.is_empty() => node = node.aria_label(self.words().figure.clone()),
                    _ => {}
                }
                if !s.text.is_empty() { node = node.aria_label(s.text.clone()); }
            }
        }
        if !s.lang.is_empty() {
            let lang = s.lang.clone();
            node = node.a11y_synthetic_children(move |b| b.parent_node().set_language(lang));
        }
        node.children(inside).into_any_element()
    }

    fn field_node(&self, page: usize, i: usize, field: &Field, cx: &mut Context<Self>) -> AnyElement {
        let k = self.layout.scale() / self.layout.backing;
        let at = |v: f32| px((f64::from(v) * k) as f32);
        let a = field.area;
        let role = match field.kind {
            FieldKind::Check => Role::CheckBox,
            FieldKind::Radio => Role::RadioButton,
            FieldKind::List => Role::ListBox,
            FieldKind::Combo => Role::ComboBox,
            FieldKind::Button => Role::Button,
            _ if field.password => Role::PasswordInput,
            _ if field.multiline => Role::MultilineTextInput,
            _ => Role::TextInput,
        };
        let node = div()
            .id(("field", i))
            .role(role)
            .aria_label(if field.label.is_empty() { field.name.clone() } else { field.label.clone() })
            .when(field.required, |d| d.aria_description(self.words().required.clone()))
            .on_a11y_action(AccessibleAction::Click, asked(cx, move |v, window, cx| {
                let Some(field) = v.pages.get(&page).and_then(|p| p.fields.get(i)).cloned() else { return };
                v.layout.reveal(page, field.area);
                v.enter_field(page, field, true, window, cx);
            }))
            .absolute()
            .left(at(a.x0))
            .top(at(a.y0))
            .w(at(a.x1 - a.x0))
            .h(at(a.y1 - a.y0));
        match field.kind {
            FieldKind::Check | FieldKind::Radio => node.aria_toggled(if field.on { Toggled::True } else { Toggled::False }),
            _ if field.password => node,
            _ => node.aria_value(field.value.clone()),
        }
        .into_any_element()
    }
}
