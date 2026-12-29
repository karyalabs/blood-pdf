//! Pages as plain text, Markdown or HTML, from the parts that `arrange` finds. This is `render/export.blood` in Rust.
use super::{Flow, Node, is_blank, is_hyphen, is_letter, is_small};
use crate::navigate::{Link, Target};
use crate::said::{BOLD, ITALIC, MONO};
use crate::structure::{Break, Format, Role, wide};
use std::fmt::Write;
use std::ops::Range;

pub struct Writer {
    pub out: String,
    format: Format,
    /// What every line starts with, for lists and quotes in Markdown.
    indent: String,
    /// Where a paragraph that the page's end may have cut ends in `out`, before its closing.
    cut: Option<usize>,
    /// The text before `cut` ends with a hyphen that joins it to the next page. How long it is.
    hyphen: usize,
    /// Nothing has been written for the page now.
    fresh: bool,
}

/// A page to write: its text, and the address each letter leads to, counted from 1.
struct Page<'a> {
    f: &'a Flow,
    addresses: Vec<String>,
    link_of: Vec<u32>,
}

impl Page<'_> {
    fn node(&self, i: usize) -> &Node { &self.f.nodes[i] }
    fn c(&self, i: usize) -> char { self.f.letters[i].c }

    /// Past the last node in node `i`.
    fn end(&self, i: usize) -> usize {
        let depth = self.node(i).depth;
        self.f.nodes[i + 1..].iter().position(|n| n.depth <= depth).map_or(self.f.nodes.len(), |n| i + 1 + n)
    }

    /// Whether no space belongs in place of line end `i`: between Chinese or Japanese characters, and after a hyphen in a word.
    fn runs_on(&self, i: usize) -> bool {
        let (before, after) = (self.c(i - 1), self.c(i + 1));
        (wide(before) && wide(after)) || (before == '-' && i > 1 && is_letter(self.c(i - 2)) && is_letter(after))
    }

    /// Whether paragraph `i` may go on on the next page: it does not end like a sentence.
    fn seems_cut(&self, i: usize) -> bool {
        let n = self.node(i);
        let last = || self.c(n.to - 1);
        n.to > n.from + 20 && (is_letter(last()) || last() == ',' || is_hyphen(last()))
    }
}

/// Where a link leads, when it is safe to put in a file.
fn address(l: &Link, format: Format) -> String {
    match &l.target {
        Target::Uri(s) if ["https://", "http://", "mailto:", "tel:", "ftp://"].iter().any(|start| s.starts_with(start)) => s.clone(),
        Target::Page(to) if format == Format::Html => format!("#page-{}", to.page + 1),
        _ => String::new(),
    }
}

fn push_html(out: &mut String, c: char) {
    match c {
        '&' => out.push_str("&amp;"),
        '<' => out.push_str("&lt;"),
        '>' => out.push_str("&gt;"),
        '"' => out.push_str("&quot;"),
        _ => out.push(c),
    }
}

fn html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    s.chars().for_each(|c| push_html(&mut out, c));
    out
}

/// Adds a letter that Markdown may take for a mark.
fn push_marked(out: &mut String, c: char) {
    if matches!(c, '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '|') {
        out.push('\\');
    }
    out.push(c);
}

fn html_name(role: Role) -> &'static str {
    match role {
        Role::Heading(n) => ["h1", "h2", "h3", "h4", "h5", "h6"][usize::from(n.clamp(1, 6)) - 1],
        Role::List | Role::Contents => "ul",
        Role::ListItem | Role::ContentsItem => "li",
        Role::Label => "span",
        Role::Table => "table",
        Role::Row => "tr",
        Role::HeaderCell => "th",
        Role::Cell => "td",
        Role::Figure => "figure",
        Role::Formula => "div",
        Role::Quote => "blockquote",
        Role::Code => "pre",
        Role::Note => "aside",
        _ => "p",
    }
}

impl Writer {
    pub fn new(format: Format) -> Self { Writer { out: String::new(), format, indent: String::new(), cut: None, hyphen: 0, fresh: true } }

    pub fn page(&mut self, index: usize, f: &Flow, links: &[Link]) {
        self.fresh = true;
        // Marks where a page begins, for links to it. In a paragraph that goes on it comes later, so that the paragraph stays whole.
        if self.format == Format::Html && self.cut.is_none() {
            let _ = writeln!(self.out, "<a id=\"page-{}\"></a>", index + 1);
        }
        let mut link_of = vec![0; if links.is_empty() { 0 } else { f.letters.len() }];
        for (n, a) in links.iter().enumerate().flat_map(|(n, l)| l.areas.iter().map(move |a| (n, a))) {
            for (l, on) in f.letters.iter().zip(&mut link_of) {
                let (x, y) = ((l.at.x0 + l.at.x1) / 2.0, (l.at.y0 + l.at.y1) / 2.0);
                if x >= a.x0 && x <= a.x1 && y >= a.y0 && y <= a.y1 {
                    *on = n as u32 + 1;
                }
            }
        }
        let p = Page { f, addresses: links.iter().map(|l| address(l, self.format)).collect(), link_of };
        let mut i = 0;
        while i < f.nodes.len() {
            self.node(&p, i);
            i = p.end(i);
        }
    }

    /// The whole file.
    pub fn finish(self, title: &str, lang: &str) -> String {
        if self.format != Format::Html {
            return self.out;
        }
        let lang = if lang.is_empty() { String::new() } else { format!(" lang=\"{}\"", html(lang)) };
        let head = format!("<!doctype html>\n<html{lang}>\n<head>\n<meta charset=\"utf-8\">\n<title>{}</title>\n</head>\n<body>\n", html(title));
        head + &self.out + "</body>\n</html>\n"
    }

    /// Starts a line of Markdown or plain text, after an empty one when `apart`.
    fn start_line(&mut self, apart: bool) {
        if !self.out.is_empty() {
            self.end_line();
            if apart && !self.out.ends_with("\n\n") {
                self.out.push_str(self.indent.trim_end());
                self.out.push('\n');
            }
        }
        self.out.push_str(&self.indent);
    }

    fn end_line(&mut self) {
        if !self.out.is_empty() && !self.out.ends_with('\n') {
            self.out.push('\n');
        }
    }

    fn node(&mut self, p: &Page<'_>, i: usize) {
        let n = p.node(i);
        let of_table = matches!(n.role, Role::Cell | Role::HeaderCell | Role::Row);
        if n.role == Role::Artifact || (n.from >= n.to && n.alt.is_empty() && !of_table) {
            return;
        }
        // A paragraph that began on the page before.
        if let Some(at) = self.cut.take() {
            if self.fresh && n.role == Role::Paragraph && n.from < n.to && is_small(p.c(n.from)) {
                self.out.truncate(at - self.hyphen);
                if self.hyphen == 0 {
                    self.out.push(' ');
                }
                self.fresh = false;
                self.inside(p, i);
                self.end(p, i);
                return;
            }
        }
        self.fresh = false;
        match self.format {
            Format::Html => self.open_html(n),
            Format::Markdown => {
                if self.open_markdown(p, i) {
                    return;
                }
            }
            Format::Plain if n.role == Role::Table => return self.cells(p, i),
            Format::Plain if n.role == Role::Label => {}
            Format::Plain => self.start_line(!matches!(n.role, Role::ListItem | Role::ContentsItem | Role::Row)),
        }
        self.inside(p, i);
        self.end(p, i);
    }

    fn end(&mut self, p: &Page<'_>, i: usize) {
        let n = p.node(i);
        let at = self.out.len();
        if self.format == Format::Html {
            let _ = write!(self.out, "</{}>{}", html_name(n.role), if n.role == Role::Label { ' ' } else { '\n' });
        } else if n.role == Role::Label {
            self.out.push(' ');
        } else if n.role == Role::Code && self.format == Format::Markdown {
            self.start_line(false);
            self.out.push_str("```\n");
        } else {
            self.end_line();
        }
        if n.role == Role::Paragraph && n.depth == 0 && p.end(i) == p.f.nodes.len() && p.seems_cut(i) {
            let last = p.c(n.to - 1);
            // Soft hyphens are never written.
            self.hyphen = if is_hyphen(last) && self.out[..at].ends_with(last) { last.len_utf8() } else { 0 };
            self.cut = Some(at);
        }
    }

    fn open_html(&mut self, n: &Node) {
        let _ = write!(self.out, "<{}", html_name(n.role));
        for (what, much) in [("colspan", n.columns), ("rowspan", n.rows)] {
            if much > 1 && matches!(n.role, Role::Cell | Role::HeaderCell) {
                let _ = write!(self.out, " {what}=\"{much}\"");
            }
        }
        if matches!(n.role, Role::Figure | Role::Formula) && !n.alt.is_empty() {
            let _ = write!(self.out, " role=\"img\" aria-label=\"{}\"", html(&n.alt));
        }
        self.out.push('>');
        if matches!(n.role, Role::List | Role::Contents | Role::Table | Role::Row) {
            self.out.push('\n');
        }
        if n.role == Role::Figure && !n.alt.is_empty() && n.from >= n.to {
            let _ = write!(self.out, "<figcaption>{}</figcaption>", html(&n.alt));
        }
    }

    /// Writes what comes before the node's content. True when it wrote the whole node.
    fn open_markdown(&mut self, p: &Page<'_>, i: usize) -> bool {
        let n = p.node(i);
        match n.role {
            Role::Heading(level) => {
                self.start_line(true);
                (0..level.clamp(1, 6)).for_each(|_| self.out.push('#'));
                self.out.push(' ');
            }
            Role::ListItem | Role::ContentsItem => {
                self.item(p, i);
                return true;
            }
            Role::Label => {}
            Role::Table => {
                self.cells(p, i);
                return true;
            }
            Role::Quote => {
                let before = self.indent.len();
                self.start_line(true);
                self.indent.push_str("> ");
                self.out.push_str("> ");
                self.inside(p, i);
                self.indent.truncate(before);
                self.out.push('\n');
                return true;
            }
            Role::Code => {
                self.start_line(true);
                self.out.push_str("```");
                self.start_line(false);
            }
            Role::Figure | Role::Formula if !n.alt.is_empty() => {
                self.start_line(true);
                self.out.push_str("![");
                n.alt.chars().for_each(|c| push_marked(&mut self.out, c));
                self.out.push_str("]()\n");
                return true;
            }
            Role::List | Role::Contents => self.start_line(i == 0 || n.depth == 0),
            _ => self.start_line(true),
        }
        false
    }

    /// A list item, its bullet or number as Markdown has it.
    fn item(&mut self, p: &Page<'_>, i: usize) {
        let n = p.node(i);
        let end = p.end(i);
        let (mut bullet, mut at, mut k) = (String::from("- "), n.from, i + 1);
        if k < end && p.node(k).role == Role::Label {
            let label = p.node(k);
            let said = p.f.letters[label.from..label.to].iter().map(|l| l.c).skip_while(|c| *c == '(');
            let digits: String = said.take_while(char::is_ascii_digit).take(9).collect();
            if let Ok(number) = digits.parse::<u32>() {
                bullet = format!("{number}. ");
            }
            at = label.to;
            k += 1;
        }
        self.start_line(false);
        self.out.push_str(&bullet);
        let before = self.indent.len();
        self.indent.extend(std::iter::repeat_n(' ', bullet.len()));
        let mut own = true;
        while k < end {
            let inner = p.node(k);
            // What is right in the item goes on its line, and so does its first paragraph.
            self.inline(p, at..inner.from, false);
            if own && inner.role == Role::Paragraph { self.inside(p, k) } else { self.node(p, k) }
            own = false;
            at = at.max(inner.to);
            k = p.end(k);
        }
        self.inline(p, at..n.to, false);
        self.indent.truncate(before);
        self.end_line();
    }

    /// The text of node `i` with the nodes in it.
    fn inside(&mut self, p: &Page<'_>, i: usize) {
        let n = p.node(i);
        let plain = matches!(n.role, Role::Heading(_) | Role::Code | Role::HeaderCell);
        let (mut at, mut k) = (n.from, i + 1);
        while k < p.end(i) {
            self.inline(p, at..p.node(k).from, plain);
            self.node(p, k);
            at = at.max(p.node(k).to);
            k = p.end(k);
        }
        self.inline(p, at..n.to, plain);
    }

    /// A table for Markdown and plain text. Every row has as many cells as the longest.
    fn cells(&mut self, p: &Page<'_>, i: usize) {
        let is_cell = |n: &Node| matches!(n.role, Role::Cell | Role::HeaderCell);
        let end = p.end(i);
        let (mut widest, mut count) = (0, 0);
        for n in &p.f.nodes[i + 1..end] {
            if n.role == Role::Row {
                count = 0;
            } else if is_cell(n) {
                count += n.columns;
                widest = widest.max(count);
            }
        }
        if widest == 0 {
            return;
        }
        let marked = self.format == Format::Markdown;
        self.start_line(true);
        let (mut first, mut k) = (true, i + 1);
        while k < end {
            let n = p.node(k);
            // Captions and the like come before or after the rows.
            if n.role != Role::Row {
                if n.role == Role::Caption {
                    self.inline(p, n.from..n.to, true);
                    self.start_line(true);
                }
                k += 1;
                continue;
            }
            let stop = p.end(k);
            if !first {
                self.start_line(false);
            }
            if marked {
                self.out.push('|');
            }
            let (mut count, mut c) = (0, k + 1);
            while c < stop {
                let cell = p.node(c);
                if !is_cell(cell) {
                    c += 1;
                    continue;
                }
                if marked {
                    self.out.push(' ');
                }
                self.inline(p, cell.from..cell.to, cell.role == Role::HeaderCell);
                for _ in 0..cell.columns {
                    count += 1;
                    self.out.push_str(if marked { " |" } else if count < widest { "\t" } else { "" });
                }
                c = p.end(c);
            }
            if marked {
                (count..widest).for_each(|_| self.out.push_str("  |"));
                if first {
                    self.start_line(false);
                    self.out.push('|');
                    (0..widest).for_each(|_| self.out.push_str(" --- |"));
                }
            }
            first = false;
            k = stop;
        }
        self.out.push('\n');
    }

    /// Opens or closes the marks of a style and a link.
    fn marks(&mut self, p: &Page<'_>, (style, link): (u8, u32), open: bool) {
        let to = if link > 0 { &p.addresses[link as usize - 1][..] } else { "" };
        if self.format == Format::Html {
            let mut names = [(BOLD, "b"), (ITALIC, "i"), (MONO, "code")];
            if open {
                if !to.is_empty() {
                    let _ = write!(self.out, "<a href=\"{}\">", html(to));
                }
            } else {
                names.reverse();
            }
            for (_, name) in names.iter().filter(|(bit, _)| style & bit != 0) {
                let _ = write!(self.out, "<{}{name}>", if open { "" } else { "/" });
            }
            if !open && !to.is_empty() {
                self.out.push_str("</a>");
            }
            return;
        }
        if open && !to.is_empty() {
            self.out.push('[');
        }
        // Code takes no other marks.
        if style & MONO != 0 {
            self.out.push('`');
        } else {
            if style & BOLD != 0 {
                self.out.push_str("**");
            }
            if style & ITALIC != 0 {
                self.out.push('*');
            }
        }
        if !open && !to.is_empty() {
            let _ = write!(self.out, "]({})", to.replace(' ', "%20").replace(')', "%29"));
        }
    }

    /// The letters in `range` on one line, with their styles and links unless `plain`, which drops the styles.
    fn inline(&mut self, p: &Page<'_>, range: Range<usize>, plain: bool) {
        let mut now = (0, 0);
        // A space waits, so that marks close before it.
        let (mut space, mut begun) = (false, false);
        for i in range.clone() {
            let (c, kind) = (p.c(i), p.f.breaks[i]);
            if kind == Break::Line && self.format != Format::Plain {
                if self.format == Format::Html { self.out.push('\n') } else { self.start_line(false) }
                continue;
            }
            let inside = i > range.start && i + 1 < range.end;
            if kind == Break::Join
                || c == '\u{ad}'
                || (i + 1 < range.end && p.f.breaks[i + 1] == Break::Join)
                || (kind == Break::Wrap && inside && p.runs_on(i))
            {
                continue;
            }
            if kind != Break::None || is_blank(c) {
                space = true;
                continue;
            }
            let bare = self.format == Format::Plain;
            let style = if plain || bare { 0 } else { p.f.letters[i].look.style };
            let next = (style, if bare { 0 } else { p.link_of.get(i).copied().unwrap_or(0) });
            let changes = next != now;
            if changes {
                self.marks(p, now, false);
            }
            if std::mem::take(&mut space) && begun {
                self.out.push(' ');
            }
            if changes {
                self.marks(p, next, true);
                now = next;
            }
            begun = true;
            match self.format {
                Format::Html => push_html(&mut self.out, c),
                Format::Markdown if style & MONO == 0 && (!plain || c == '|') => push_marked(&mut self.out, c),
                _ => self.out.push(c),
            }
        }
        self.marks(p, now, false);
        // Text goes on after what is in it.
        if space && begun && p.f.letters.get(range.end).is_some_and(|l| !is_blank(l.c)) {
            self.out.push(' ');
        }
    }
}
