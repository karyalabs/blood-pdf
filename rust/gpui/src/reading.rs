//! The reading view: the document's text in one column that fits the window, without its pages.

use std::{collections::{BTreeMap, HashSet}, ops::Range, sync::Arc};

use blood_pdf::{find_with, Document, Error, Link, Rect, Role as Part, Structure, Style, Tile};
use gpui::{
    canvas, div, img, list, prelude::*, px, relative, AnyElement, Context, FontStyle, FontWeight, HighlightStyle, InteractiveText, ListAlignment, ListOffset,
    ListState, Pixels, RenderImage, Role, SharedString, StyledText, UnderlineStyle, Window,
};

use crate::{
    access::link_ranges,
    sentences::Sentence,
    view::{look::image_of, Paper, PdfView},
};

/// Text with the stretches of it that look or act differently.
#[derive(Debug, Clone, Default, PartialEq)]
struct Runs {
    text: String,
    styles: Vec<(Range<usize>, Style)>,
    /// The number of the page's link.
    links: Vec<(Range<usize>, usize)>,
    /// Where it is in the page's text.
    from: Range<usize>,
}

impl Runs {
    /// Where a sentence that is read aloud is in here.
    fn said(&self, s: Option<&Sentence>) -> Option<Range<usize>> {
        let s = s.filter(|s| self.from.contains(&s.range.start) && !s.range.is_empty())?;
        self.text.find(&s.text).map(|at| at..at + s.text.len())
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    /// With the role that sets how it looks.
    Text(Part, Runs),
    /// The rows of a table: of each cell the columns it takes, whether it is a header, and its text.
    Table(Vec<Vec<(usize, bool, Runs)>>),
    /// What to call a figure, and where it is on the page.
    Figure(String, Option<Rect>),
}

#[derive(Debug, Clone, PartialEq)]
struct Block {
    kind: Kind,
    /// How many lists it is in.
    indent: usize,
    /// The bullet or number before it.
    mark: String,
}

struct Page {
    blocks: Vec<Block>,
    /// Pictures of the figures, by the number of their block, with the width to show them at.
    pictures: BTreeMap<usize, (Arc<RenderImage>, f32)>,
    /// With the text that was found in its pictures.
    scanned: bool,
    epoch: u64,
}

pub(crate) struct Prose {
    list: ListState,
    pages: BTreeMap<usize, Page>,
    reading: HashSet<usize>,
    size: f32,
    /// The page of the link the keyboard just came to, until the link is in view.
    chase: Option<usize>,
}

impl Prose {
    fn new(pages: usize) -> Self {
        Self { list: ListState::new(pages, ListAlignment::Top, px(600.0)), pages: BTreeMap::new(), reading: HashSet::new(), size: TEXT, chase: None }
    }

    pub fn images(self) -> Vec<Arc<RenderImage>> { self.pages.into_values().flat_map(|p| p.pictures.into_values().map(|p| p.0)).collect() }
}

/// The size of plain text at first, and the widest a line gets, in points.
const TEXT: f32 = 17.0;
const COLUMN: f32 = 720.0;
/// Pages kept.
const KEPT: usize = 48;
/// Parts nested deeper than this are taken as plain text.
const DEEPEST: usize = 24;

struct Setter<'a> {
    parts: &'a Structure,
    links: &'a [(Range<usize>, usize)],
    out: Vec<Block>,
    /// The bullet of the list item that begins with the next text.
    mark: String,
}

impl Setter<'_> {
    fn runs(&self, range: Range<usize>) -> Runs {
        let inside = |r: &Range<usize>| r.start.max(range.start)..r.end.min(range.end);
        let styles: Vec<_> = self.parts.styles.iter().map(|s| (inside(&s.0), s.1)).filter(|s| !s.0.is_empty()).collect();
        let links: Vec<_> = self.links.iter().map(|l| (inside(&l.0), l.1)).filter(|l| !l.0.is_empty()).collect();
        let mut marks: Vec<usize> = styles.iter().map(|s| &s.0).chain(links.iter().map(|l| &l.0)).flat_map(|r| [r.start, r.end]).collect();
        marks.sort_unstable();
        marks.dedup();
        let (text, places) = self.parts.copied_with(range.clone(), &marks);
        let skipped = text.len() - text.trim_start().len();
        let text = text.trim().to_string();
        let to = |at: usize| places[marks.partition_point(|&m| m < at)].saturating_sub(skipped).min(text.len());
        let moved = |r: Range<usize>| to(r.start)..to(r.end);
        let styles = styles.into_iter().map(|s| (moved(s.0), s.1)).filter(|s| !s.0.is_empty()).collect();
        let links = links.into_iter().map(|l| (moved(l.0), l.1)).filter(|l| !l.0.is_empty()).collect();
        Runs { styles, links, text, from: range }
    }

    fn put(&mut self, role: Part, range: Range<usize>, indent: usize) {
        if range.is_empty() { return; }
        let runs = self.runs(range);
        if runs.text.is_empty() { return; }
        let mark = std::mem::take(&mut self.mark);
        self.out.push(Block { kind: Kind::Text(role, runs), indent, mark });
    }

    /// Sets part `i` with what is in it, and returns the part after those.
    fn part(&mut self, i: usize, indent: usize) -> usize {
        let parts = &self.parts.parts;
        let part = &parts[i];
        let end = (i + 1..parts.len()).find(|&j| parts[j].depth <= part.depth).unwrap_or(parts.len());
        match part.role {
            // It belongs to the page, not to the text.
            Part::Artifact => return end,
            Part::Label => {
                self.mark = self.parts.copied(part.range.clone()).trim().to_string();
                return end;
            }
            Part::Figure => {
                self.out.push(Block { kind: Kind::Figure(part.alt.clone(), part.area), indent, mark: String::new() });
                return end;
            }
            Part::Table => {
                let mut rows: Vec<Vec<(usize, bool, Runs)>> = Vec::new();
                for p in &parts[i + 1..end] {
                    match p.role {
                        Part::Row if p.depth <= part.depth + 2 => rows.push(Vec::new()),
                        Part::Cell | Part::HeaderCell if p.depth <= part.depth + 3 => {
                            let cell = (p.columns.clamp(1, 64), p.role == Part::HeaderCell, self.runs(p.range.clone()));
                            if let Some(row) = rows.last_mut() { row.push(cell) }
                        }
                        _ => {}
                    }
                }
                rows.retain(|r| !r.is_empty());
                if !rows.is_empty() {
                    self.out.push(Block { kind: Kind::Table(rows), indent, mark: String::new() });
                    return end;
                }
            }
            _ => {}
        }
        if part.depth > DEEPEST {
            self.put(Part::Paragraph, part.range.clone(), indent);
            return end;
        }
        let list = matches!(part.role, Part::List | Part::Contents);
        let role = if matches!(part.role, Part::List | Part::ListItem | Part::Contents | Part::ContentsItem | Part::Row) { Part::Paragraph } else { part.role };
        let (mut next, mut from) = (i + 1, part.range.start);
        while next < end {
            let inner = parts[next].range.clone();
            if inner.start > from { self.put(role, from..inner.start.min(part.range.end), indent); }
            from = from.max(inner.end);
            next = self.part(next, indent + usize::from(list));
        }
        if from < part.range.end { self.put(role, from..part.range.end, indent); }
        self.mark.clear();
        end
    }
}

/// The blocks of a page's text, in reading order.
fn set(parts: &Structure, links: &[(Range<usize>, usize)]) -> Vec<Block> {
    let mut s = Setter { parts, links, out: Vec::new(), mark: String::new() };
    let (mut next, mut from) = (0, 0);
    while next < parts.parts.len() {
        let range = parts.parts[next].range.clone();
        if range.start > from { s.put(Part::Paragraph, from..range.start, 0); }
        from = from.max(range.end);
        next = s.part(next, 0);
    }
    if from < parts.text.len() { s.put(Part::Paragraph, from..parts.text.len(), 0); }
    s.out
}

/// Draws a figure as the page has it, and says how wide to show it.
fn picture(doc: &Document, page: usize, area: Rect, density: f64, paper: Paper) -> Option<(Arc<RenderImage>, f32)> {
    let (w, h) = (f64::from(area.x1 - area.x0), f64::from(area.y1 - area.y0));
    if w < 4.0 || h < 4.0 { return None; }
    let wide = (w * 4.0 / 3.0).min(f64::from(COLUMN));
    let scale = (wide / w * density).min(4000.0 / w.max(h));
    let at = |v: f32| (f64::from(v.max(0.0)) * scale) as u32;
    let tile = Tile { x: at(area.x0), y: at(area.y0), width: (w * scale).ceil() as u32, height: (h * scale).ceil() as u32 };
    let image = doc.render_tile(page, scale, tile).and_then(|b| image_of(b, paper)).ok()?;
    Some((image, wide as f32))
}

impl PdfView {
    /// Whether the text shows in one column, without its pages.
    pub fn is_reading(&self) -> bool { self.prose.is_some() }

    /// Shows the document's text in one column that fits the view, in a size of its own, or the pages again. The reader stays on the page
    /// they are on. Zooming changes the size of the text.
    pub fn set_reading(&mut self, on: bool, cx: &mut Context<Self>) {
        if on == self.is_reading() || (on && self.presenting()) { return; }
        let old = self.prose.take();
        self.trash.extend(old.into_iter().flat_map(|p| p.images()));
        if on {
            self.prose = Some(Prose::new(self.page_count()));
            self.read_from(self.layout.current());
        }
        self.moved(cx);
    }

    /// Begins anew with a document of `pages`.
    pub(crate) fn restart_reading(&mut self, pages: usize) {
        let Some(old) = self.prose.take() else { return };
        let size = old.size;
        self.trash.extend(old.images());
        self.prose = Some(Prose { size, ..Prose::new(pages) });
    }

    /// Scrolls the text to the start of a page.
    pub(crate) fn read_from(&mut self, page: usize) {
        if let Some(p) = &self.prose { p.list.scroll_to(ListOffset { item_ix: page, offset_in_item: px(0.0) }); }
    }

    pub(crate) fn scroll_text(&mut self, dy: f64, cx: &mut Context<Self>) -> bool {
        let Some(p) = &self.prose else { return false };
        p.list.scroll_by(px((dy / self.layout.backing) as f32));
        self.text_scrolled(cx);
        true
    }

    /// The page at the top is the one the reader is on.
    fn text_scrolled(&mut self, cx: &mut Context<Self>) {
        let Some(p) = &self.prose else { return };
        self.layout.go_to(p.list.logical_scroll_top().item_ix.min(self.page_count().saturating_sub(1)));
        self.moved(cx);
    }

    /// Makes the text larger by a factor, or puts its size back. Returns whether there is text to do it to.
    pub(crate) fn resize_text(&mut self, by: Option<f32>, cx: &mut Context<Self>) -> bool {
        let Some(p) = &mut self.prose else { return false };
        p.size = by.map_or(TEXT, |by| (p.size * by).clamp(9.0, 60.0));
        p.list.remeasure();
        cx.notify();
        true
    }

    /// Brings the link the keyboard came to into view once it is laid out.
    pub(crate) fn chase(&mut self, page: usize) {
        let Some(p) = &mut self.prose else { return };
        p.chase = Some(page);
        let out = |far: Option<bool>| far.unwrap_or(true);
        if out(p.list.item_is_above_viewport(page)) || out(p.list.item_is_below_viewport(page)) { self.read_from(page); }
    }

    fn read_prose(&mut self, page: usize, density: f64, cx: &mut Context<Self>) {
        let (epoch, scanned) = (self.epoch, self.is_scanned(page));
        let Some(p) = &mut self.prose else { return };
        if p.reading.contains(&page) || p.pages.get(&page).is_some_and(|p| p.epoch == epoch && p.scanned == scanned) { return; }
        p.reading.insert(page);
        let paper = self.paper();
        let read = move |doc: &Document| {
            let parts = doc.structure(page)?;
            let links: Vec<Link> = doc.links(page).unwrap_or_default();
            let blocks = set(&parts, &link_ranges(&doc.text(page)?, &links));
            let pictures = blocks.iter().enumerate().filter_map(|(i, b)| match b.kind {
                Kind::Figure(_, Some(area)) => Some((i, picture(doc, page, area, density, paper)?)),
                _ => None,
            });
            let pictures = pictures.collect();
            Ok((blocks, pictures))
        };
        self.answer(cx, read, move |view, read: Option<Result<_, Error>>, cx| {
            let epoch = view.epoch;
            let Some(p) = &mut view.prose else { return };
            p.reading.remove(&page);
            let (blocks, pictures) = read.and_then(|r| r.ok()).unwrap_or_default();
            let mut old: Vec<Page> = p.pages.insert(page, Page { blocks, pictures, scanned, epoch }).into_iter().collect();
            if p.pages.len() > KEPT {
                let far = p.pages.keys().copied().max_by_key(|i| i.abs_diff(page));
                old.extend(far.and_then(|i| p.pages.remove(&i)));
            }
            p.list.remeasure_items(page..page + 1);
            view.trash.extend(old.into_iter().flat_map(|p| p.pictures.into_values().map(|p| p.0)));
            cx.notify();
        });
    }

    /// The column of text, while the reader wants that.
    pub(crate) fn reading_list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.prose.as_ref()?;
        self.document()?;
        self.layout.backing = f64::from(window.scale_factor());
        for image in std::mem::take(&mut self.trash) { let _ = window.drop_image(image); }
        self.pump(cx);
        if let Some(page) = self.found_page() { self.go_to_page(page, cx); }
        // After a change to the document, what was asked before never comes.
        let epoch = self.epoch;
        let p = self.prose.as_mut()?;
        if p.reading.len() > 0 && p.pages.values().any(|p| p.epoch != epoch) { p.reading.clear(); }
        let view = cx.weak_entity();
        p.list.set_scroll_handler(move |_, _, cx| {
            // The list is still scrolling, so its place is asked for afterwards.
            let view = view.clone();
            cx.defer(move |cx| { let _ = view.update(cx, |view, cx| view.text_scrolled(cx)); });
        });
        let (paper, ink) = self.sheet();
        let p = self.prose.as_ref()?;
        let text = list(p.list.clone(), cx.processor(|view: &mut Self, page, window, cx| view.reading_page(page, window, cx)));
        let at_link = self.stops.at.is_some().then(|| div().id("link").role(Role::Link).aria_label(self.stop_hint().unwrap_or_default()).track_focus(&self.stops.focus));
        Some(div().size_full().bg(paper).text_color(ink).text_size(px(p.size)).line_height(relative(1.5)).child(text.size_full()).children(at_link).into_any_element())
    }

    fn reading_page(&mut self, page: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.read_prose(page, f64::from(window.scale_factor()), cx);
        let (_, ink) = self.sheet();
        let Some(p) = &self.prose else { return div().into_any_element() };
        let sheet = div().id(("text", page)).role(Role::Group).aria_label(self.words().page(&self.page_name(page))).w_full().flex().flex_col().items_center().px_4();
        let Some(read) = p.pages.get(&page) else { return sheet.h(px(600.0)).into_any_element() };
        let blocks = read.blocks.iter().enumerate().map(|(i, b)| self.block(page, i, b, read.pictures.get(&i), cx));
        sheet
            .pt_4()
            // Where one page ends, for who looks for a page number.
            .when(page > 0, |d| {
                d.child(div().w_full().max_w(px(COLUMN)).border_t_1().border_color(ink.opacity(0.15)).text_xs().text_color(ink.opacity(0.5)).child(self.page_name(page)))
            })
            .children(blocks)
            .into_any_element()
    }

    fn block(&self, page: usize, i: usize, b: &Block, picture: Option<&(Arc<RenderImage>, f32)>, cx: &mut Context<Self>) -> AnyElement {
        let (_, ink) = self.sheet();
        let size = self.prose.as_ref().map_or(TEXT, |p| p.size);
        let said = self.said_on(page);
        // The sentence that is read aloud, to be brought into view.
        let follow = |runs: &Runs| self.prose.as_ref().is_some_and(|p| p.chase == Some(page)) && runs.said(said).is_some();
        let line = div().id(i).w_full().max_w(px(COLUMN)).py(px(size * 0.35)).pl(px(size * 1.5 * b.indent.min(8) as f32));
        match &b.kind {
            Kind::Figure(alt, _) => {
                let name = if alt.is_empty() { self.words().figure.clone() } else { SharedString::from(alt.clone()) };
                let line = line.role(Role::Image).aria_label(name.clone());
                match picture {
                    Some((image, width)) => line.child(img(image.clone()).w(px(*width)).max_w_full()),
                    None => line.when(!alt.is_empty(), |d| d.italic().text_color(ink.opacity(0.7)).child(name)),
                }
                .into_any_element()
            }
            Kind::Table(rows) => {
                let followed = rows.iter().flatten().any(|c| follow(&c.2));
                let columns = rows.iter().map(|r| r.iter().map(|c| c.0).sum::<usize>()).max().unwrap_or(1);
                // Columns share the width by the length of what is in them.
                let mut weights = vec![4.0f32; columns];
                for row in rows {
                    let mut at = 0;
                    for (span, _, runs) in row {
                        if *span == 1 { weights[at] = weights[at].max((runs.text.chars().count() as f32).min(48.0)); }
                        at += span;
                    }
                }
                let all: f32 = weights.iter().sum();
                let edge = ink.opacity(0.2);
                let catch = followed.then(|| self.catch(cx));
                let rows = rows.iter().enumerate().map(|(r, row)| {
                    let mut at = 0;
                    let cells: Vec<_> = row.iter().map(|(span, head, runs)| {
                        let (from, share) = (at, weights[at..at + span].iter().sum::<f32>() / all);
                        at += span;
                        div()
                            .id(from)
                            .role(if *head { Role::ColumnHeader } else { Role::Cell })
                            .aria_row_index(r + 1)
                            .aria_column_index(from + 1)
                            .w(relative(share))
                            .flex_none()
                            .px_2()
                            .py_1()
                            .border_r_1()
                            .border_color(edge)
                            .when(*head, |d| d.font_weight(FontWeight::BOLD).bg(ink.opacity(0.05)))
                            .child(self.runs(page, runs, cx))
                    }).collect();
                    div().id(r).role(Role::Row).aria_row_index(r + 1).flex().w_full().border_b_1().border_color(edge).children(cells)
                });
                let count = rows.len();
                line.relative()
                    .children(catch)
                    .role(Role::Table)
                    .aria_row_count(count)
                    .aria_column_count(columns)
                    .child(div().w_full().text_size(px(size * 0.85)).border_t_1().border_l_1().border_color(edge).children(rows))
                    .into_any_element()
            }
            Kind::Text(role, runs) => {
                let line = match role {
                    Part::Heading(level) => {
                        let grown = [1.7, 1.4, 1.2, 1.1, 1.0, 1.0][usize::from(level.clamp(&1, &6) - 1)];
                        line.role(Role::Heading).aria_level((*level).into()).aria_label(runs.text.clone())
                            .pt(px(size)).text_size(px(size * grown)).line_height(relative(1.25)).font_weight(FontWeight::BOLD)
                    }
                    Part::Code => line.role(Role::Code).text_size(px(size * 0.85)).font_family(MONO).bg(ink.opacity(0.05)).px_2(),
                    Part::Quote => line.role(Role::Blockquote).border_l_2().border_color(ink.opacity(0.3)).pl_4(),
                    Part::Caption => line.role(Role::Caption).text_size(px(size * 0.85)).text_color(ink.opacity(0.75)),
                    Part::Note => line.role(Role::Note).text_size(px(size * 0.85)),
                    _ if !b.mark.is_empty() => line.role(Role::ListItem),
                    _ => line.role(Role::Paragraph),
                };
                let here = self.stops.at.as_ref().is_some_and(|s| s.page == page && runs.links.iter().any(|l| l.1 == s.link));
                let chased = here && self.prose.as_ref().is_some_and(|p| p.chase == Some(page));
                line.relative()
                    .when(chased || follow(runs), |d| d.child(self.catch(cx)))
                    .child(
                        div()
                            .flex()
                            .w_full()
                            .when(!b.mark.is_empty(), |d| d.child(div().flex_none().min_w(px(size * 1.5)).pr_1().child(b.mark.clone())))
                            .child(div().flex_1().min_w_0().child(self.runs(page, runs, cx))),
                    )
                    .into_any_element()
            }
        }
    }

    /// Lies under the text with the link that is looked for, and scrolls to it.
    fn catch(&self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.weak_entity();
        canvas(
            move |bounds, _, cx| {
                cx.defer(move |cx| {
                    let _ = view.update(cx, |view, cx| {
                        let Some(p) = &mut view.prose else { return };
                        p.chase = None;
                        let window = p.list.viewport_bounds();
                        let room: Pixels = px(24.0);
                        if bounds.top() >= window.top() + room && bounds.bottom() <= window.bottom() - room { return; }
                        p.list.scroll_by(bounds.top() - window.top() - window.size.height * 0.3);
                        view.text_scrolled(cx);
                    });
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
        .into_any_element()
    }

    fn runs(&self, page: usize, runs: &Runs, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme();
        let hits = self.searched().map_or(Vec::new(), |(query, options)| find_with(&runs.text, query, options));
        let said = runs.said(self.said_on(page));
        let mut cuts: Vec<usize> = runs.styles.iter().map(|s| &s.0).chain(runs.links.iter().map(|l| &l.0)).chain(&hits).chain(&said).flat_map(|r| [r.start, r.end]).collect();
        cuts.sort_unstable();
        cuts.dedup();
        let at_link = self.stops.at.as_ref().filter(|s| s.page == page).map(|s| s.link);
        let looks = cuts.windows(2).map(|w| {
            let on = |r: &Range<usize>| r.start <= w[0] && r.end >= w[1];
            let style = runs.styles.iter().find(|s| on(&s.0)).map(|s| s.1).unwrap_or_default();
            let link = runs.links.iter().find(|l| on(&l.0)).map(|l| l.1);
            let look = HighlightStyle {
                color: link.map(|_| theme.selection.alpha(1.0)),
                font_weight: style.bold.then_some(FontWeight::BOLD),
                font_style: style.italic.then_some(FontStyle::Italic),
                underline: link.map(|_| UnderlineStyle { thickness: px(1.0), ..Default::default() }),
                background_color: if hits.iter().any(on) { Some(theme.hit) } else if said.as_ref().is_some_and(on) { Some(theme.selection) } else { link.filter(|l| Some(*l) == at_link).map(|_| theme.selection) },
                ..Default::default()
            };
            (w[0]..w[1], look)
        });
        let text = StyledText::new(runs.text.clone()).with_highlights(looks.collect::<Vec<_>>());
        let (areas, links): (Vec<_>, Vec<_>) = runs.links.iter().cloned().unzip();
        let view = cx.weak_entity();
        InteractiveText::new("words", text)
            .on_click(areas, move |i, window, cx| {
                let _ = view.update(cx, |view, cx| view.follow_link(page, links[i], window, cx));
            })
            .into_any_element()
    }
}

const MONO: &str = if cfg!(target_os = "macos") { "Menlo" } else if cfg!(windows) { "Consolas" } else { "DejaVu Sans Mono" };
