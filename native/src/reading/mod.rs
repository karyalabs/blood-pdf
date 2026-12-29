//! Puts a page's text in reading order: that of the document's structure when it is tagged, else one worked out from where things are.
//! This is `render/flow.blood` and `render/arrange.blood` in Rust.
mod blocks;
pub mod export;
mod order;
pub mod tags;

use crate::said::{LINE_STEP, Letter, Look, Said, WORD_GAP, spread};
use crate::structure::{Break, Role};
use crate::text::{PageText, Rect};
use std::collections::{HashMap, HashSet};
use tags::{Tag, TagPart, Tags};

/// A part of a page. Parts come in reading order, each followed by those in it, which are one or more deeper.
#[derive(Clone, Debug)]
pub struct Node {
    pub role: Role,
    pub depth: usize,
    /// The letters it holds, by number.
    pub from: usize,
    pub to: usize,
    /// Around its text or its image. Empty when it has neither.
    pub area: Rect,
    pub alt: String,
    pub lang: String,
    pub columns: u32,
    pub rows: u32,
}

const NOT_YET: usize = usize::MAX;
const NOWHERE: Rect = Rect { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0 };

impl Node {
    fn new(role: Role) -> Self {
        Node { role, depth: 0, from: NOT_YET, to: 0, area: NOWHERE, alt: String::new(), lang: String::new(), columns: 1, rows: 1 }
    }
}

/// Text put together in reading order: the letters with what separates them, and the parts they make up.
pub struct Flow {
    pub letters: Vec<Letter>,
    pub breaks: Vec<Break>,
    pub nodes: Vec<Node>,
    /// The nodes open now, by number.
    open: Vec<usize>,
    /// The break that comes before the next letter.
    want: Break,
}

fn joined(a: Rect, b: Rect) -> Rect {
    if a.x1 <= a.x0 {
        b
    } else if b.x1 <= b.x0 {
        a
    } else {
        Rect { x0: a.x0.min(b.x0), y0: a.y0.min(b.y0), x1: a.x1.max(b.x1), y1: a.y1.max(b.y1) }
    }
}

pub fn is_blank(c: char) -> bool { matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{a0}' | '\u{2000}'..='\u{200a}' | '\u{3000}') }
pub fn is_hyphen(c: char) -> bool { matches!(c, '-' | '\u{ad}' | '\u{2010}') }
pub fn is_letter(c: char) -> bool { c.is_alphanumeric() && !c.is_ascii_digit() }
pub fn is_small(c: char) -> bool { is_letter(c) && (c >= '\u{250}' || c.to_lowercase().eq([c])) }

impl Flow {
    fn new(room: usize) -> Self {
        Flow { letters: Vec::with_capacity(room), breaks: Vec::with_capacity(room), nodes: vec![], open: vec![], want: Break::None }
    }

    fn need(&mut self, kind: Break) { self.want = self.want.max(kind); }

    /// The break between paragraphs where the flow is now: within a cell or a list item they stay together.
    fn inner_break(&self) -> Break {
        let inner = |&i: &usize| match self.nodes[i].role {
            Role::Cell | Role::HeaderCell => Some(Break::Wrap),
            Role::ListItem | Role::ContentsItem => Some(Break::Line),
            _ => None,
        };
        self.open.iter().rev().find_map(inner).unwrap_or(Break::Block)
    }

    fn open(&mut self, mut n: Node) {
        let kind = match n.role {
            Role::Label | Role::Cell | Role::HeaderCell => Break::None,
            Role::Row | Role::ListItem | Role::ContentsItem => Break::Line,
            _ => self.inner_break(),
        };
        self.need(kind);
        n.depth = self.open.len();
        self.open.push(self.nodes.len());
        self.nodes.push(n);
    }

    fn close(&mut self) {
        let Some(i) = self.open.pop() else { return };
        let end = self.letters.len();
        let n = &mut self.nodes[i];
        n.from = n.from.min(end);
        n.to = end;
        for l in self.letters[n.from..].iter().filter(|l| l.at.x1 > l.at.x0 && l.at.y1 > l.at.y0) {
            n.area = joined(n.area, l.at);
        }
        let (area, role) = (n.area, n.role);
        // Around images in it, too.
        if let Some(&up) = self.open.last() {
            self.nodes[up].area = joined(self.nodes[up].area, area);
        }
        let kind = match role {
            Role::Label => Break::Space,
            Role::Row | Role::ListItem | Role::ContentsItem => Break::Line,
            Role::Cell | Role::HeaderCell => Break::Cell,
            _ => self.inner_break(),
        };
        self.need(kind);
    }

    /// Adds one letter, after the break that is due.
    fn put(&mut self, l: Letter) {
        let mut kind = std::mem::replace(&mut self.want, Break::None);
        if let Some(&last) = self.letters.last().filter(|_| kind != Break::None) {
            let n = self.letters.len();
            if kind == Break::Wrap && n > 1 && is_hyphen(last.c) && is_letter(self.letters[n - 2].c) && is_small(l.c) {
                kind = Break::Join;
            }
            if !(kind == Break::Space && is_blank(last.c)) {
                let c = match kind {
                    Break::Space => ' ',
                    Break::Cell => '\t',
                    _ => '\n',
                };
                let (x, y) = (last.at.x1, last.at.y1);
                self.letters.push(Letter { c, at: Rect { x0: x, y0: y, x1: x, y1: y }, look: last.look });
                self.breaks.push(kind);
            }
        }
        // The innermost ones that have nothing yet begin here.
        for &i in self.open.iter().rev() {
            if self.nodes[i].from != NOT_YET {
                break;
            }
            self.nodes[i].from = self.letters.len();
        }
        self.letters.push(l);
        self.breaks.push(Break::None);
    }

    /// Adds `letters` without line ends and with no more than one space in a row.
    fn put_all(&mut self, letters: &[Letter], wrap: Break) {
        for l in letters {
            if l.c == '\n' {
                self.need(wrap);
            } else if is_blank(l.c) && (self.letters.is_empty() || self.want != Break::None) {
                self.need(Break::Space);
            } else {
                self.put(*l);
            }
        }
    }

    /// Adds a run of marked content that may go on where the last one ended.
    fn put_run(&mut self, run: &[Letter], wrap: Break) {
        let Some(i) = run.iter().position(|l| !is_blank(l.c)) else {
            if !run.is_empty() {
                self.need(Break::Space);
            }
            return;
        };
        if let Some(a) = self.letters.last().filter(|_| self.want == Break::None) {
            // Marked content need not say what separates it from what came before.
            let b = &run[i];
            let em = f64::from(a.look.em.max(b.look.em));
            let off = f64::from((b.look.base - a.look.base).abs());
            let gap = f64::from(b.at.x0 - a.at.x1);
            if off > em * LINE_STEP || gap < em * -1.5 {
                self.need(wrap);
            } else if gap > em * WORD_GAP || i > 0 {
                self.need(Break::Space);
            }
        }
        self.put_all(&run[i..], wrap);
    }

    /// Where each letter starts in the text, and the text.
    pub fn text(&self) -> PageText {
        let mut out = PageText { text: String::with_capacity(self.letters.len() + 16), chars: Vec::with_capacity(self.letters.len()) };
        for l in &self.letters {
            out.chars.push((out.text.len() as u32, l.at));
            out.text.push(l.c);
        }
        out
    }
}

/// Arranges what page `index` says, `said` in the order it was drawn.
pub fn arrange(said: &Said, tags: &Tags, index: usize) -> Flow {
    let mut f = Flow::new(said.letters.len() + said.letters.len() / 8);
    let mut left = vec![true; said.letters.len()];
    let parts = tags.on_page(index);
    if !parts.is_empty() {
        put_tagged(&mut f, said, tags, parts, &mut left);
    }
    if f.nodes.is_empty() || said.letters.iter().zip(&left).any(|(l, &left)| left && !is_blank(l.c)) {
        let images = f.nodes.is_empty();
        blocks::put_untagged(&mut f, said, &left, images);
    }
    while !f.open.is_empty() {
        f.close();
    }
    f
}

/// Adds the page's tagged content and takes its letters out of `left`. Leaves everything alone when the tags leave out much of the page.
fn put_tagged(f: &mut Flow, said: &Said, tags: &Tags, parts: &[TagPart], left: &mut [bool]) {
    let says = |l: &&Letter| !is_blank(l.c);
    // The runs of letters of each marked piece of content.
    let mut by_mark: HashMap<_, Vec<std::ops::Range<usize>>> = HashMap::new();
    let (mut at, mut all) = (0, 0);
    for run in said.letters.chunk_by(|a, b| a.look.mark == b.look.mark) {
        let m = &said.marks[run[0].look.mark as usize];
        if !m.artifact {
            all += run.iter().filter(says).count();
        }
        if let Some(id) = m.id {
            by_mark.entry(id).or_default().push(at..at + run.len());
        }
        at += run.len();
    }
    let runs: Vec<_> = parts.iter().map(|p| p.mcid.and_then(|n| by_mark.remove(&(p.stream, n))).unwrap_or_default()).collect();
    let found: usize = runs.iter().flatten().map(|r| said.letters[r.clone()].iter().filter(says).count()).sum();
    if found * 10 < all * 7 {
        return;
    }
    let mut open: Vec<u32> = vec![];
    let mut told = HashSet::new();
    let shut = |f: &mut Flow, open: &mut Vec<u32>, keep: usize| {
        while open.len() > keep {
            if open.pop().is_some_and(|n| tags.all[n as usize].role.is_some()) {
                f.close();
            }
        }
    };
    for (part, runs) in parts.iter().zip(&runs) {
        let mut path: Vec<u32> = std::iter::successors(Some(part.tag), |&n| tags.all[n as usize].parent).collect();
        path.reverse();
        let same = open.iter().zip(&path).take_while(|(a, b)| a == b).count();
        shut(f, &mut open, same);
        for &n in &path[same..] {
            open.push(n);
            if let Some(node) = tag_node(tags, &tags.all[n as usize]) {
                f.open(node);
            }
        }
        for r in runs {
            left[r.clone()].fill(false);
        }
        if let Some((n, actual)) = path.iter().find_map(|&n| Some((n, tags.all[n as usize].actual.as_ref()?))) {
            if told.insert(n) {
                // The text an element gives in place of its own, over the room its content takes.
                let drawn = || runs.iter().flat_map(|r| &said.letters[r.clone()]).filter(|l| l.at.x1 > l.at.x0);
                let look = drawn().next().map_or(Look { flat: true, ..Look::default() }, |l| l.look);
                let area = drawn().fold(NOWHERE, |a, l| joined(a, l.at));
                spread(actual, area, |c, at| f.put(Letter { c, at, look }));
            }
            continue;
        }
        let code = path.iter().any(|&n| tags.all[n as usize].role == Some(Role::Code));
        for r in runs {
            f.put_run(&said.letters[r.clone()], if code { Break::Line } else { Break::Wrap });
        }
    }
    shut(f, &mut open, 0);
    // Figures without text get the place of their image.
    let mut images = said.images.iter().filter(|m| !said.marks[m.1 as usize].artifact);
    for n in f.nodes.iter_mut().filter(|n| n.role == Role::Figure && n.area.x1 <= n.area.x0) {
        let Some((at, _)) = images.next() else { break };
        n.area = Rect { x0: at.x0 as f32, y0: at.y0 as f32, x1: at.x1 as f32, y1: at.y1 as f32 };
    }
}

fn tag_node(tags: &Tags, tag: &Tag) -> Option<Node> {
    let lang = if tag.lang.is_empty() { &tags.lang } else { &tag.lang };
    Some(Node { alt: tag.alt.clone(), lang: lang.clone(), columns: tag.columns, rows: tag.rows, ..Node::new(tag.role?) })
}
