//! The parts of a page: headings, paragraphs, lists, tables and figures, in reading order.

use std::ops::Range;

use crate::navigate::Reader;
use crate::Rect;

/// What a part of a page is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// From 1 to 6.
    Heading(u8),
    Paragraph,
    List,
    ListItem,
    /// The bullet or number of a list item.
    Label,
    Table,
    Row,
    HeaderCell,
    Cell,
    Caption,
    Figure,
    Formula,
    Quote,
    Code,
    Note,
    /// A table of contents, and an entry of one.
    Contents,
    ContentsItem,
    /// A running header, a page number or other decoration.
    Artifact,
}

/// Parts come in reading order, each followed by those in it, which are one deeper.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub role: Role,
    pub depth: usize,
    /// Where its text is in [`Structure::text`].
    pub range: Range<usize>,
    /// How many columns and rows of a table a cell takes.
    pub columns: usize,
    pub rows: usize,
    /// Around its text or image. `None` when it has neither.
    pub area: Option<Rect>,
    /// What a figure or formula shows, in words.
    pub alt: String,
    /// Such as `en-US`; empty when the document does not say.
    pub lang: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    /// Every letter is as wide as the next, as in code.
    pub fixed: bool,
}

/// How a character splits the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Break {
    /// Not at all: it is a character of the text itself.
    None,
    /// A space the page only leaves room for.
    Space,
    /// The end of a line in the middle of a paragraph.
    Wrap,
    /// The same, after a hyphen that is only there because the line ends.
    Join,
    /// The end of a table cell.
    Cell,
    /// The end of a table row, a list item or a line of code.
    Line,
    /// The end of a paragraph, a heading or the like.
    Block,
}

const BREAKS: [Break; 7] = [Break::None, Break::Space, Break::Wrap, Break::Join, Break::Cell, Break::Line, Break::Block];

/// What [`crate::Document::export`] writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Paragraphs with an empty line between them, table cells with tabs.
    Plain = 0,
    Markdown = 1,
    Html = 2,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Structure {
    /// The page's text, as [`crate::Document::text`] has it.
    pub text: String,
    /// One for each character.
    pub breaks: Vec<Break>,
    pub parts: Vec<Part>,
    /// Stretches of text that are not plain.
    pub styles: Vec<(Range<usize>, Style)>,
}

impl Structure {
    /// The text in `range` as it should be copied or read out: the lines of a paragraph run on, words that a line end splits are
    /// whole again, table cells have tabs between them and paragraphs an empty line.
    pub fn copied(&self, range: Range<usize>) -> String { self.copied_with(range, &[]).0 }

    /// Like [`Structure::copied`], and tells where in it the places `marks` of the text came to lie. `marks` have to be in order.
    pub fn copied_with(&self, range: Range<usize>, marks: &[usize]) -> (String, Vec<usize>) {
        let mut out = String::with_capacity(range.len());
        let mut found = Vec::with_capacity(marks.len());
        let mut chars = self.text.char_indices().zip(&self.breaks).peekable();
        let (mut before, mut last) = (' ', ' ');
        while let Some(((at, c), &kind)) = chars.next() {
            if at >= range.end { break; }
            while marks.get(found.len()).is_some_and(|&m| m <= at) { found.push(out.len()); }
            let next = chars.peek().map(|&((_, c), &kind)| (c, kind));
            if at >= range.start {
                match kind {
                    // A hyphen in front of a joint goes, and so do soft ones.
                    Break::None if c == '\u{ad}' || next.is_some_and(|n| n.1 == Break::Join && at + c.len_utf8() < range.end) => {}
                    Break::None => out.push(c),
                    Break::Join => {}
                    Break::Wrap if next.is_some_and(|n| wide(last) && wide(n.0) || last == '-' && before.is_alphabetic() && n.0.is_alphabetic()) => {}
                    Break::Space | Break::Wrap => out.push(' '),
                    Break::Cell => out.push('\t'),
                    Break::Line => out.push('\n'),
                    Break::Block => out.push_str("\n\n"),
                }
            }
            (before, last) = (last, c);
        }
        found.resize(marks.len(), out.len());
        (out, found)
    }
}

/// Chinese and Japanese, which have no spaces between words.
pub(crate) fn wide(c: char) -> bool { matches!(c, '\u{2e80}'..='\u{a4cf}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ff60}' | '\u{20000}'..='\u{3ffff}') }

/// Reads what `structure_record` in `render/records.blood` writes.
pub(crate) fn read(record: &[u8]) -> Option<Structure> {
    let mut r = Reader(record);
    let text = r.string()?;
    let breaks = r.list(|r| BREAKS.get(r.u8()? as usize).copied())?;
    let parts = r.list(|r| {
        let (role, level) = (r.u8()?, r.u8()?);
        let role = match role {
            1 => Role::Heading(level),
            3 => Role::List,
            4 => Role::ListItem,
            5 => Role::Label,
            6 => Role::Table,
            7 => Role::Row,
            8 => Role::HeaderCell,
            9 => Role::Cell,
            10 => Role::Caption,
            11 => Role::Figure,
            12 => Role::Formula,
            13 => Role::Quote,
            14 => Role::Code,
            15 => Role::Note,
            16 => Role::Contents,
            17 => Role::ContentsItem,
            18 => Role::Artifact,
            _ => Role::Paragraph,
        };
        let depth = r.u32()? as usize;
        let range = r.u32()? as usize..r.u32()? as usize;
        let (columns, rows) = (r.u32()? as usize, r.u32()? as usize);
        let area = Some(r.rect()?).filter(|a| a.x1 > a.x0);
        Some(Part { role, depth, range, columns, rows, area, alt: r.string()?, lang: r.string()? })
    })?;
    let styles = r.list(|r| {
        let range = r.u32()? as usize..r.u32()? as usize;
        let bits = r.u8()?;
        Some((range, Style { bold: bits & 1 != 0, italic: bits & 2 != 0, fixed: bits & 4 != 0 }))
    })?;
    Some(Structure { text, breaks, parts, styles })
}
