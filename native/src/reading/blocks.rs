//! Paragraphs, headings, lists, tables and code, told from how the lines of a page are set. This is `render/blocks.blood` in Rust.
use super::order::{Cover, GUTTER, Line, Piece, add_images, cover_of, has_gutter, lines, pieces, regions, usual_em};
use super::{Flow, Node, is_blank};
use crate::said::{Letter, Said, WORD_GAP};
use crate::structure::{Break, Role};
use crate::text::Rect;

/// How a heading is told: its size against the text's, in the order of their levels.
const HEADING_SIZES: [f64; 3] = [1.75, 1.35, 1.12];

/// Puts the letters that `left` says yes to into the flow, in reading order.
pub fn put_untagged(f: &mut Flow, said: &Said, left: &[bool], images: bool) {
    let mut all = pieces(&said.letters, left);
    let marks = |flat: bool| -> usize { all.iter().filter(|p| flat || !p.flat).map(|p| p.marks).sum() };
    if marks(false) * 2 > marks(true) {
        // Text that runs down the page, or sideways, is in the order it was drawn.
        f.open(Node::new(Role::Paragraph));
        for p in &all {
            f.need(Break::Wrap);
            f.put_all(&said.letters[p.from..p.to], Break::Wrap);
        }
        f.close();
        return;
    }
    if images {
        add_images(said, &mut all);
    }
    let body = usual_em(&all);
    let (level, slanted): (Vec<Piece>, Vec<Piece>) = all.iter().partition(|p| p.flat);
    let mut found = vec![];
    regions(level, 0, &mut found);
    for r in found {
        let lines = lines(r);
        let looks = lines.iter().map(|l| LineLook::new(&said.letters, l)).collect();
        Region { letters: &said.letters, height: said.page.height(), lines, looks, body }.put(f);
    }
    for p in slanted {
        f.open(Node::new(Role::Paragraph));
        f.put_all(&said.letters[p.from..p.to], Break::Wrap);
        f.close();
    }
}

#[derive(Clone, Copy)]
struct LineLook {
    marks: usize,
    bold: bool,
    mono: bool,
    /// Letters of a bullet or number at its start, 0 when it has none.
    label: usize,
}

impl LineLook {
    fn new(letters: &[Letter], l: &Line) -> Self {
        let sum = |of: fn(&Piece) -> usize| -> usize { l.pieces.iter().map(of).sum() };
        let marks = sum(|p| p.marks);
        let most = |n: usize| marks > 0 && n * 10 >= marks * 9;
        LineLook { marks, bold: most(sum(|p| p.bold)), mono: most(sum(|p| p.mono)), label: label_length(letters, l) }
    }
}

/// The length of the bullet or number that starts a line, when there is text after it.
fn label_length(letters: &[Letter], l: &Line) -> usize {
    let p = &l.pieces[0];
    if p.image {
        return 0;
    }
    let s = &letters[p.from..p.to];
    let at = |i: usize| s.get(i).map(|l| l.c);
    let more = l.pieces.len() > 1;
    match s[0].c {
        '\u{2022}' | '\u{25e6}' | '\u{25aa}' | '\u{25cf}' | '\u{25cb}' | '\u{25a0}' | '\u{25b8}' | '\u{25ba}' | '\u{2023}' | '\u{2043}'
        | '\u{f0b7}' | '\u{f0a7}' | '\u{b7}'
            if s.len() > 1 || more =>
        {
            return 1;
        }
        '-' | '\u{2013}' | '\u{2014}' | '*' if at(1).map_or(more, is_blank) => return 1,
        _ => {}
    }
    // `1.`, `(2)`, `a)`, `iv.`
    let from = usize::from(s[0].c == '(');
    let digits = at(from).is_some_and(|c| c.is_ascii_digit());
    let fits = |(i, l): &(usize, &Letter)| {
        if digits { l.c.is_ascii_digit() } else { matches!(l.c, 'i' | 'v' | 'x') || (*i == 0 && l.c.is_ascii_lowercase()) }
    };
    let n = s[from..].iter().enumerate().take(4).take_while(fits).count();
    let end = from + n;
    if n == 0 || n > 3 || !(at(end) == Some(')') || (at(end) == Some('.') && from == 0)) {
        return 0;
    }
    if at(end + 1).map_or(more, is_blank) { end + 1 } else { 0 }
}

struct Region<'a> {
    letters: &'a [Letter],
    /// Of the page.
    height: f64,
    lines: Vec<Line>,
    looks: Vec<LineLook>,
    body: f64,
}

impl Region<'_> {
    /// The level of the heading that line `i` is, or 0.
    fn heading(&self, i: usize) -> u8 {
        let (l, k) = (&self.lines[i], self.looks[i]);
        if k.marks < 3 {
            return 0;
        }
        match HEADING_SIZES.iter().position(|s| l.em >= self.body * s) {
            Some(n) => n as u8 + 1,
            None if k.bold && l.em >= self.body * 0.95 => 4,
            None => 0,
        }
    }

    /// Whether the last letter of line `i` ends a sentence.
    fn ends_sentence(&self, i: usize) -> bool {
        let p = &self.lines[i].pieces[self.lines[i].pieces.len() - 1];
        p.to == 0 || matches!(self.letters[p.to - 1].c, '.' | ':' | '?' | '!' | ';' | '\u{3002}' | '\u{201d}')
    }

    /// The number at the top or bottom of a page.
    fn is_page_number(&self, i: usize) -> bool {
        let (l, marks) = (&self.lines[i], self.looks[i].marks);
        let of_number = |l: &Letter| l.c.is_ascii_digit() || matches!(l.c, 'i' | 'v' | 'x' | '-' | '\u{2013}') || is_blank(l.c);
        let outside = l.y0 < self.height * 0.08 || l.y1 > self.height * 0.92;
        (1..=5).contains(&marks) && l.pieces.len() == 1 && outside && self.letters[l.pieces[0].from..l.pieces[0].to].iter().all(of_number)
    }

    /// Adds a line's pieces, with spaces where the page leaves room.
    fn put_pieces(&self, f: &mut Flow, pieces: &[Piece]) {
        for (i, p) in pieces.iter().enumerate() {
            if let Some(q) = i.checked_sub(1).map(|i| &pieces[i]) {
                let gap = if p.x0 >= q.x0 { p.x0 - q.x1 } else { q.x0 - p.x1 };
                let em = p.em.max(q.em);
                // One that lies across the other, such as a stamp, is no part of its word.
                if gap > em * WORD_GAP || gap < em * -0.3 || self.letters.get(q.to).is_some_and(|l| is_blank(l.c) && l.c != '\n') {
                    f.need(Break::Space);
                }
            }
            f.put_all(&self.letters[p.from..p.to], Break::Wrap);
        }
    }

    fn put(&self, f: &mut Flow) {
        let lines = &self.lines;
        let x0 = lines.iter().fold(f64::INFINITY, |a, l| a.min(l.x0));
        let x1 = lines.iter().fold(f64::NEG_INFINITY, |a, l| a.max(l.x1));
        let mut in_list = false;
        let mut i = 0;
        while i < lines.len() {
            let (l, k) = (&lines[i], self.looks[i]);
            let rows = self.table_length(i);
            let apart = l.pieces[0].image || rows > 0 || self.is_page_number(i);
            let level = self.heading(i);
            let item = k.label > 0 && level == 0 && !apart;
            if in_list && !item {
                f.close();
                in_list = false;
            }
            if l.pieces[0].image {
                f.open(Node { area: Rect { x0: l.x0 as f32, y0: l.y0 as f32, x1: l.x1 as f32, y1: l.y1 as f32 }, ..Node::new(Role::Figure) });
                f.close();
                i += 1;
                continue;
            }
            if self.is_page_number(i) {
                f.open(Node::new(Role::Artifact));
                self.put_pieces(f, &l.pieces);
                f.close();
                i += 1;
                continue;
            }
            if rows > 0 {
                self.put_table(f, i, i + rows);
                i += rows;
                continue;
            }
            if item && !in_list {
                f.open(Node::new(Role::List));
                in_list = true;
            }
            f.open(Node::new(if item {
                Role::ListItem
            } else if level > 0 {
                Role::Heading(level)
            } else if k.mono {
                Role::Code
            } else {
                Role::Paragraph
            }));
            self.put_first(f, l, if item { k.label } else { 0 });
            let mut step = 0.0;
            let mut j = i + 1;
            while j < lines.len() {
                let (m, q, before) = (&lines[j], self.looks[j], &lines[j - 1]);
                if m.pieces[0].image || self.is_page_number(j) {
                    break;
                }
                let down = m.base - before.base;
                let em = l.em.max(m.em);
                if down > em * if k.mono { 2.6 } else { 2.1 } || (step > 0.0 && down > step * 1.25 + 0.5) {
                    break;
                }
                let other = self.heading(j);
                if ((m.em - before.em).abs() > em * 0.1 && q.marks > 3)
                    || q.mono != k.mono
                    || (level > 0 && other != level)
                    || (level == 0 && !item && other > 0)
                    || (q.label > 0 && level == 0)
                {
                    break;
                }
                if !k.mono && level == 0 {
                    if self.table_length(j) > 0 {
                        break;
                    }
                    let short = before.x1 < x1 - (x1 - x0) * 0.12;
                    let indent = m.x0 - before.x0;
                    let ended = self.ends_sentence(j - 1);
                    // A first line set in, after a line that ends early or a sentence.
                    let set_in = !item && indent > em * 0.8 && indent < em * 5.0 && (short || ended) && j > i + 1;
                    let after_short = ended && (item || indent.abs() < em * 0.3) && before.x1 < x1 - (x1 - x0) * 0.25;
                    // Under a list item only what is set in belongs to it.
                    if set_in || after_short || (item && m.x0 < l.x0 + em * 0.3) {
                        break;
                    }
                }
                if step == 0.0 {
                    step = down;
                }
                f.need(if k.mono { Break::Line } else { Break::Wrap });
                self.put_pieces(f, &m.pieces);
                j += 1;
            }
            f.close();
            i = j;
        }
        if in_list {
            f.close();
        }
    }

    /// Adds the first line of a block, its first `label` letters as a label of their own.
    fn put_first(&self, f: &mut Flow, l: &Line, label: usize) {
        let mut pieces = l.pieces.clone();
        if label > 0 {
            let from = pieces[0].from;
            f.open(Node::new(Role::Label));
            f.put_all(&self.letters[from..from + label], Break::Wrap);
            f.close();
            pieces[0].from += label;
        }
        self.put_pieces(f, &pieces);
    }

    /// How many lines from `at` on make up a table: pieces of several lines stand under each other with white space between.
    fn table_length(&self, at: usize) -> usize {
        let lines = &self.lines;
        if lines[at].pieces.len() < 2 {
            return 0;
        }
        let least = lines[at].em * GUTTER;
        let mut cover: Cover = vec![];
        let (mut end, mut split, mut single, mut marks, mut cells) = (at, 0, 0, 0, 0);
        for (j, l) in lines.iter().enumerate().skip(at) {
            if l.pieces[0].image || (j > at && l.base - lines[j - 1].base > lines[at].em * 4.0) {
                break;
            }
            let more = cover_of(cover.clone(), &l.pieces);
            if !has_gutter(&more, least) {
                break;
            }
            if l.pieces.len() < 2 {
                single += 1;
                if single > 2 {
                    break;
                }
            } else {
                (single, end) = (0, j + 1);
                split += 1;
            }
            cover = more;
            cells += l.pieces.len();
            marks += l.pieces.iter().map(|p| p.marks).sum::<usize>();
        }
        let rows = end - at;
        let edges = self.column_edges(at, end, least);
        let columns = edges.len() + 1;
        let mut filled = 0;
        for l in &lines[at..end] {
            let mut last = usize::MAX;
            for p in &l.pieces {
                let c = column(&edges, p);
                filled += usize::from(c != last);
                last = c;
            }
        }
        // A drawing has pieces under each other too, but leaves most places empty.
        let sparse = filled * 2 < rows * columns || split * 2 < rows || marks > cells * 45;
        if columns < 2 || split < 2 || (split < 3 && columns < 3) || sparse { 0 } else { rows }
    }

    /// The middles of the gutters that the lines `from..to` share.
    fn column_edges(&self, from: usize, to: usize, least: f64) -> Vec<f64> {
        let cover = cover_of(vec![], self.lines[from..to].iter().flat_map(|l| &l.pieces));
        cover.windows(2).filter(|w| w[1].0 - w[0].1 >= least).map(|w| (w[1].0 + w[0].1) / 2.0).collect()
    }

    fn put_table(&self, f: &mut Flow, from: usize, to: usize) {
        let edges = self.column_edges(from, to, self.lines[from].em * GUTTER);
        // The pieces of each cell, row by row. A line that leaves the first column empty continues the row above it.
        let mut rows: Vec<Vec<Vec<Piece>>> = vec![];
        for i in from..to {
            let l = &self.lines[i];
            let first = l.pieces.iter().any(|p| column(&edges, p) == 0);
            if i == from || first || l.base - self.lines[i - 1].base >= l.em * 1.5 {
                rows.push(vec![vec![]; edges.len() + 1]);
            }
            let row = rows.last_mut().unwrap();
            l.pieces.iter().for_each(|p| row[column(&edges, p)].push(*p));
        }
        f.open(Node::new(Role::Table));
        for (r, row) in rows.iter().enumerate() {
            f.open(Node::new(Role::Row));
            for cell in row {
                f.open(Node::new(if r == 0 && self.looks[from].bold { Role::HeaderCell } else { Role::Cell }));
                for (k, p) in cell.iter().enumerate() {
                    if k > 0 {
                        f.need(if p.base > cell[k - 1].base + p.em * 0.5 { Break::Wrap } else { Break::Space });
                    }
                    f.put_all(&self.letters[p.from..p.to], Break::Wrap);
                }
                f.close();
            }
            f.close();
        }
        f.close();
    }
}

fn column(edges: &[f64], p: &Piece) -> usize { edges.partition_point(|e| p.x0 > *e) }
