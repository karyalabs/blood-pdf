//! Reading order of a page that does not say: pieces of lines are gathered into columns by the white space between them. `blocks` then
//! makes paragraphs, headings, lists and tables of the lines of each column. This is `render/order.blood` in Rust.
use super::is_blank;
use crate::said::{BOLD, Letter, MONO, Said};

/// A piece of a line without a wide gap in it, or an image.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub from: usize,
    pub to: usize,
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub em: f64,
    pub base: f64,
    pub flat: bool,
    pub image: bool,
    pub rtl: bool,
    /// How many letters and other marks it has, and how many of them are bold and fixed-width.
    pub marks: usize,
    pub bold: usize,
    pub mono: usize,
}

/// Pieces on one baseline, in reading order.
#[derive(Debug)]
pub struct Line {
    pub pieces: Vec<Piece>,
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
    pub base: f64,
    pub em: f64,
}

/// A gap this wide, in ems, ends a piece.
const PIECE_GAP: f64 = 1.0;
/// The least width of the space between columns, in ems.
pub const GUTTER: f64 = 0.7;
const MAX_SPLITS: usize = 12;

/// Stretches across the page, in order, that neither touch nor overlap.
pub type Cover = Vec<(f64, f64)>;

fn is_rtl(c: char) -> bool {
    let number = matches!(c, '\u{660}'..='\u{669}' | '\u{66b}' | '\u{66c}' | '\u{6f0}'..='\u{6f9}');
    !number && matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}' | '\u{10800}'..='\u{10fff}' | '\u{1e800}'..='\u{1efff}')
}

/// The pieces of the letters that `left` says yes to.
pub fn pieces(letters: &[Letter], left: &[bool]) -> Vec<Piece> {
    let mut out: Vec<Piece> = vec![];
    // Whether the last piece may go on.
    let mut going = false;
    for (i, (l, &left)) in letters.iter().zip(left).enumerate() {
        if !left || l.c == '\n' {
            going = false;
            continue;
        }
        if is_blank(l.c) {
            continue;
        }
        let (x0, y0, x1, y1) = (l.at.x0.into(), l.at.y0.into(), l.at.x1.into(), l.at.y1.into());
        let (em, base, flat) = (l.look.em.into(), l.look.base.into(), l.look.flat);
        let (bold, mono) = ((l.look.style & BOLD != 0).into(), (l.look.style & MONO != 0).into());
        if let Some(p) = out.last_mut().filter(|_| going) {
            let gap = if x0 >= p.x0 { x0 - p.x1 } else { p.x0 - x1 };
            if flat == p.flat && (!flat || gap <= p.em.max(em) * PIECE_GAP) {
                p.to = i + 1;
                (p.x0, p.y0, p.x1, p.y1) = (p.x0.min(x0), p.y0.min(y0), p.x1.max(x1), p.y1.max(y1));
                if em > p.em * 1.05 {
                    (p.em, p.base) = (em, base);
                }
                p.marks += 1;
                p.bold += bold;
                p.mono += mono;
                p.rtl |= is_rtl(l.c);
                continue;
            }
        }
        going = true;
        out.push(Piece { from: i, to: i + 1, x0, y0, x1, y1, em, base, flat, image: false, rtl: is_rtl(l.c), marks: 1, bold, mono });
    }
    out
}

/// Adds the images that are pictures in the text rather than backgrounds, rules or scans of the whole page.
pub fn add_images(said: &Said, pieces: &mut Vec<Piece>) {
    let words = pieces.len();
    let (w, h) = (said.page.width(), said.page.height());
    for (at, mark) in said.images.iter().take(500) {
        let (x0, y0, x1, y1) = (at.x0.max(0.0), at.y0.max(0.0), at.x1.min(w), at.y1.min(h));
        let size = (x1 - x0) * (y1 - y0);
        let apart = x1 - x0 < 20.0 || y1 - y0 < 20.0 || size < w * h * 0.005 || (size > w * h * 0.7 && words > 0);
        if apart || said.marks[*mark as usize].artifact {
            continue;
        }
        let under = pieces[..words].iter().any(|p| {
            let (x, y) = ((p.x0 + p.x1) / 2.0, (p.y0 + p.y1) / 2.0);
            x > x0 && x < x1 && y > y0 && y < y1
        });
        if !under {
            let image = Piece { from: 0, to: 0, x0, y0, x1, y1, em: 10.0, base: y1, flat: true, image: true, rtl: false, marks: 0, bold: 0, mono: 0 };
            pieces.push(image);
        }
    }
}

/// How far down a piece reaches, without the room above and below its letters.
fn reach(p: &Piece) -> (f64, f64) { if p.image { (p.y0, p.y1) } else { (p.base - p.em * 0.7, p.base + p.em * 0.1) } }

/// Groups pieces into bands with white space between them that crosses the page, from top to bottom.
fn bands(mut all: Vec<Piece>) -> Vec<Vec<Piece>> {
    all.sort_by(|a, b| reach(a).0.total_cmp(&reach(b).0));
    let mut out: Vec<Vec<Piece>> = vec![];
    let mut end = f64::NEG_INFINITY;
    for p in all {
        let (top, bottom) = reach(&p);
        match out.last_mut().filter(|_| top <= end) {
            Some(last) => {
                last.push(p);
                end = end.max(bottom);
            }
            None => {
                out.push(vec![p]);
                end = bottom;
            }
        }
    }
    out
}

pub fn cover_with(cover: &mut Cover, mut lo: f64, mut hi: f64) {
    let from = cover.partition_point(|c| c.1 < lo);
    let to = from + cover[from..].partition_point(|c| c.0 <= hi);
    if from < to {
        (lo, hi) = (lo.min(cover[from].0), hi.max(cover[to - 1].1));
    }
    cover.splice(from..to, [(lo, hi)]);
}

pub fn cover_of<'a>(cover: Cover, all: impl IntoIterator<Item = &'a Piece>) -> Cover {
    all.into_iter().fold(cover, |mut out, p| {
        cover_with(&mut out, p.x0, p.x1);
        out
    })
}

pub fn has_gutter(cover: &Cover, least: f64) -> bool { cover.windows(2).any(|w| w[1].0 - w[0].1 >= least) }

/// The size of most letters.
pub fn usual_em(all: &[Piece]) -> f64 {
    let mut sizes: Vec<(f64, usize)> = vec![];
    for p in all.iter().filter(|p| !p.image) {
        match sizes.iter().position(|s| (s.0 - p.em).abs() < 0.3) {
            Some(i) => sizes[i].1 += p.marks,
            None if sizes.len() < 200 => sizes.push((p.em, p.marks)),
            None => {}
        }
    }
    sizes.into_iter().fold((10.0, 0), |best, s| if s.1 > best.1 { s } else { best }).0
}

/// Whether the pieces look like a column of running text: several lines, most of them long.
fn is_prose(all: Vec<Piece>, x0: f64, x1: f64) -> bool {
    let (mut count, mut full, mut marks) = (0, 0, 0);
    for l in lines(all) {
        let m: usize = l.pieces.iter().map(|p| p.marks).sum();
        if m > 0 {
            count += 1;
            marks += m;
            full += usize::from(l.x1 - l.x0 >= (x1 - x0) * 0.6);
        }
    }
    count >= 3 && full * 2 >= count && marks >= count * 14
}

/// Where running text in columns can be told apart: the middle of the gutter.
fn column_split(all: &[Piece], cover: &Cover, least: f64) -> Option<f64> {
    let (mut best, mut wide) = (None, least);
    for w in cover.windows(2) {
        let gap = w[1].0 - w[0].1;
        if gap < wide {
            continue;
        }
        let x = (w[1].0 + w[0].1) / 2.0;
        let (left, right) = all.iter().partition(|p| p.x1 < x);
        if is_prose(left, cover[0].0, w[0].1) && is_prose(right, w[1].0, cover[cover.len() - 1].1) {
            (best, wide) = (Some(x), gap);
        }
    }
    best
}

/// Appends the regions of `all` to `out`, each to be read from top to bottom.
pub fn regions(all: Vec<Piece>, depth: usize, out: &mut Vec<Vec<Piece>>) {
    let least = usual_em(&all) * GUTTER;
    let mut plain: Vec<Vec<Piece>> = vec![];
    let flush = |plain: &mut Vec<Vec<Piece>>, out: &mut Vec<Vec<Piece>>| {
        if !plain.is_empty() {
            out.push(plain.drain(..).flatten().collect());
        }
    };
    let mut bands = bands(all).into_iter().peekable();
    while let Some(first) = bands.next() {
        let mut cover = cover_of(vec![], &first);
        if depth >= MAX_SPLITS || !has_gutter(&cover, least) {
            plain.push(first);
            continue;
        }
        let mut group = vec![first];
        while let Some(next) = bands.peek() {
            let more = cover_of(cover.clone(), next);
            if !has_gutter(&more, least) {
                break;
            }
            cover = more;
            group.extend(bands.next());
        }
        let Some(x) = column_split(&group.concat(), &cover, least) else {
            plain.append(&mut group);
            continue;
        };
        // One column may begin above the other.
        let (start, end) = (cover[0].0 - least, cover[cover.len() - 1].1 + least);
        let fits = |p: &Piece| !p.image && (p.x0 >= x || p.x1 <= x) && p.x0 >= start && p.x1 <= end;
        while plain.last().is_some_and(|last| last.iter().all(fits)) {
            group.extend(plain.pop());
        }
        flush(&mut plain, out);
        let rtl = group.iter().flatten().filter(|p| p.rtl).count() * 2 > group.iter().map(Vec::len).sum();
        let (mut left, mut right) = group.into_iter().flatten().partition(|p| (p.x0 + p.x1) / 2.0 < x);
        if rtl {
            std::mem::swap(&mut left, &mut right);
        }
        regions(left, depth + 1, out);
        regions(right, depth + 1, out);
    }
    flush(&mut plain, out);
}

/// Puts pieces on lines, from top to bottom. Raised and lowered ones join the line they belong to.
pub fn lines(mut all: Vec<Piece>) -> Vec<Line> {
    all.sort_by(|a, b| a.base.total_cmp(&b.base));
    let mut out: Vec<Line> = vec![];
    for p in all {
        let joins = |l: &&mut Line| {
            let em = l.em.max(p.em);
            let off = p.base - l.base;
            // Lines set very close stay apart when one would cover the other.
            let covers = |q: &Piece| p.x0 < q.x1 - em * 0.2 && p.x1 > q.x0 + em * 0.2;
            !p.image && !l.pieces[0].image && off < em * 0.45 && !(off > em * 0.25 && l.pieces.iter().any(covers))
        };
        let Some(l) = out.last_mut().filter(joins) else {
            out.push(Line { pieces: vec![p], x0: p.x0, x1: p.x1, y0: p.y0, y1: p.y1, base: p.base, em: p.em });
            continue;
        };
        l.pieces.push(p);
        (l.x0, l.x1, l.y0, l.y1) = (l.x0.min(p.x0), l.x1.max(p.x1), l.y0.min(p.y0), l.y1.max(p.y1));
        if p.em > l.em * 1.05 {
            (l.em, l.base) = (p.em, p.base);
        }
    }
    for l in &mut out {
        if l.pieces.iter().filter(|p| p.rtl).count() * 2 > l.pieces.len() {
            l.pieces.sort_by(|a, b| b.x0.total_cmp(&a.x0));
        } else {
            l.pieces.sort_by(|a, b| a.x0.total_cmp(&b.x0));
        }
    }
    out
}
