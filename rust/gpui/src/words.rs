//! What a click or a drag takes of a page's text. Positions are byte offsets, as in [`PageText`].

use std::ops::Range;

use blood_pdf::{PageText, Rect};

/// How much a click takes: one selects from letter to letter, two whole words, three whole lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Letter,
    Word,
    Line,
}

/// The drawn character nearest to a point, its box, and how far off it is in points.
pub fn nearest(t: &PageText, x: f32, y: f32) -> Option<(usize, Rect, f32)> {
    let away = |v: f32, lo: f32, hi: f32| (lo - v).max(v - hi).max(0.0);
    let mut best = None;
    let mut least = f32::INFINITY;
    for (at, r) in t.chars() {
        if r.x1 <= r.x0 || r.y1 <= r.y0 { continue; }
        let (dx, dy) = (away(x, r.x0, r.x1), away(y, r.y0, r.y1));
        // Lines first: a point beside a line belongs to it, however close another line's text is.
        let far = dy * 4.0 + dx;
        if far < least {
            least = far;
            best = Some((at, r, dx.max(dy)));
        }
    }
    best
}

#[derive(PartialEq, Clone, Copy)]
enum Kind { LineEnd, Space, Word, Other }

fn kind(c: char) -> Kind {
    match c {
        '\n' => Kind::LineEnd,
        _ if c.is_whitespace() || c == '\u{200b}' => Kind::Space,
        '_' | '\u{300}'..='\u{36f}' => Kind::Word,
        _ if c.is_alphanumeric() => Kind::Word,
        _ => Kind::Other,
    }
}

/// The word or line that the character at `at` is in.
fn around(text: &str, at: usize, unit: Unit) -> Range<usize> {
    let Some(c) = text[at..].chars().next() else { return at..at };
    let after = at + c.len_utf8();
    match unit {
        Unit::Letter => at..after,
        Unit::Word => {
            let k = kind(c);
            if !matches!(k, Kind::Space | Kind::Word) { return at..after; }
            let from = text[..at].char_indices().rev().take_while(|p| kind(p.1) == k).last().map_or(at, |p| p.0);
            let to = text[after..].char_indices().find(|p| kind(p.1) != k).map_or(text.len(), |p| after + p.0);
            from..to
        }
        Unit::Line => {
            let from = text[..at].rfind('\n').map_or(0, |i| i + 1);
            from..text[at..].find('\n').map_or(text.len(), |i| at + i + 1)
        }
    }
}

/// What a press at a point takes: an empty range between two characters, or the word or line there.
pub fn pick(t: &PageText, x: f32, y: f32, unit: Unit) -> Range<usize> {
    let Some((at, r, _)) = nearest(t, x, y) else { return 0..0 };
    if unit != Unit::Letter { return around(&t.text, at, unit); }
    // Text that runs down the page has boxes with next to no width.
    let past = if r.x1 - r.x0 >= (r.y1 - r.y0) * 0.1 { x > (r.x0 + r.x1) / 2.0 } else { y > (r.y0 + r.y1) / 2.0 };
    let at = if past { around(&t.text, at, Unit::Letter).end } else { at };
    at..at
}

/// Whether an address found in a file may be handed to the system: the web and mail, nothing else.
pub fn may_open(address: &str) -> bool {
    if address.len() > 8192 || address.bytes().any(|b| b <= b' ' || b == 127) { return false; }
    let low = address.to_ascii_lowercase();
    ["http://", "https://", "mailto:"].iter().any(|s| low.starts_with(s) && low.len() > s.len())
}

/// The page a reader means by what they typed: the page with that label, or else that number, held to the pages
/// there are. `labels` is empty when the document does not label its pages.
pub fn page_named(typed: &str, labels: &[String], pages: usize) -> Option<usize> {
    let want = typed.trim();
    if want.is_empty() || pages == 0 { return None; }
    let labelled = labels.iter().position(|l| l == want).or_else(|| labels.iter().position(|l| l.to_lowercase() == want.to_lowercase()));
    labelled.or_else(|| want.parse::<usize>().ok().filter(|&n| n > 0).map(|n| n.min(pages) - 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicks_take_words_and_lines() {
        let text = "Größe: two  words\nnext";
        assert_eq!(&text[around(text, 1, Unit::Word)], "Größe");
        assert_eq!(&text[around(text, 7, Unit::Word)], ":");
        assert_eq!(&text[around(text, 13, Unit::Word)], "  ");
        assert_eq!(&text[around(text, 14, Unit::Word)], "words");
        assert_eq!(&text[around(text, 14, Unit::Line)], "Größe: two  words\n");
        assert_eq!(&text[around(text, 21, Unit::Line)], "next");
        assert_eq!(around(text, text.len(), Unit::Word), text.len()..text.len());
        assert_eq!(pick(&PageText::default(), 1.0, 1.0, Unit::Word), 0..0);
    }

    #[test]
    fn only_web_and_mail_addresses_open() {
        assert!(may_open("https://a.b/c") && may_open("HTTP://a") && may_open("mailto:a@b"));
        assert!(!may_open("file:///etc/passwd") && !may_open("https://") && !may_open("https://a b") && !may_open("javascript:x"));
    }

    #[test]
    fn pages_go_by_label_then_by_number() {
        let labels: Vec<String> = ["i", "ii", "1", "2"].map(String::from).into();
        assert_eq!(page_named("2", &labels, 4), Some(3));
        assert_eq!(page_named(" II ", &labels, 4), Some(1));
        assert_eq!(page_named("4", &labels, 4), Some(3));
        assert_eq!(page_named("99", &[], 4), Some(3));
        assert_eq!((page_named("0", &[], 4), page_named("x", &[], 4), page_named("", &[], 4)), (None, None, None));
    }
}
