//! The text of a page, for selection, search and copy.

use std::ops::Range;

/// A rectangle in points on the page as shown, from its top left corner. Multiply by the scale a page
/// is rendered at to get pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

/// A page's characters, in the order the page draws them. Spaces and line ends are put in where the
/// page only leaves room; those have an empty box.
///
/// Every position in this API is a byte offset into `text`.
#[derive(Debug, Clone, Default)]
pub struct PageText {
    pub text: String,
    /// Where each character starts, and its box.
    pub(crate) chars: Vec<(u32, Rect)>,
}

impl PageText {
    /// Each character's offset and box.
    pub fn chars(&self) -> impl Iterator<Item = (usize, Rect)> + '_ {
        self.chars.iter().map(|&(at, rect)| (at as usize, rect))
    }

    /// Where `needle` occurs. See [`find`].
    pub fn find(&self, needle: &str) -> Vec<Range<usize>> { find(&self.text, needle) }

    /// Boxes to highlight for `range`: one for each stretch of text on a line.
    pub fn rects(&self, range: Range<usize>) -> Vec<Rect> {
        let from = self.chars.partition_point(|c| (c.0 as usize) < range.start);
        let mut out: Vec<Rect> = Vec::new();
        for &(at, r) in &self.chars[from..] {
            if at as usize >= range.end { break; }
            if r.x1 <= r.x0 || r.y1 <= r.y0 { continue; }
            if let Some(last) = out.last_mut() {
                // The same line when most of the shorter one's height, or width for text that runs
                // down the page, is shared, and the two are next to each other.
                let shared_y = last.y1.min(r.y1) - last.y0.max(r.y0);
                let shared_x = last.x1.min(r.x1) - last.x0.max(r.x0);
                let height = (last.y1 - last.y0).min(r.y1 - r.y0);
                let width = (last.x1 - last.x0).min(r.x1 - r.x0);
                let near = height.max(width) * 1.5;
                if (shared_y > height * 0.5 && shared_x > -near) || (shared_x > width * 0.5 && shared_y > -near * 0.1) {
                    *last = Rect { x0: last.x0.min(r.x0), y0: last.y0.min(r.y0), x1: last.x1.max(r.x1), y1: last.y1.max(r.y1) };
                    continue;
                }
            }
            out.push(r);
        }
        out
    }

    /// The offset nearest the point, for turning a click or a drag into a range. It falls before or
    /// after the nearest character, depending on which half the point is in.
    pub fn offset_at(&self, x: f32, y: f32) -> Option<usize> {
        let away = |v: f32, lo: f32, hi: f32| (lo - v).max(v - hi).max(0.0);
        let boxed = |c: &&(u32, Rect)| c.1.x1 > c.1.x0;
        // Lines first: a point beside a line belongs to it, however close another line's text is.
        let far = |c: &(u32, Rect)| away(y, c.1.y0, c.1.y1) * 4.0 + away(x, c.1.x0, c.1.x1);
        let (at, r) = *self.chars.iter().filter(boxed).min_by(|a, b| far(a).total_cmp(&far(b)))?;
        let at = at as usize;
        if x <= (r.x0 + r.x1) / 2.0 { return Some(at); }
        Some(at + self.text[at..].chars().next()?.len_utf8())
    }
}

/// Where `needle` occurs in `text`, whatever the case and the accents. Any run of white space matches any other, so a phrase is found
/// across a line end. Ligatures match their letters, curly quotes straight ones, and soft hyphens are passed over.
pub fn find(text: &str, needle: &str) -> Vec<Range<usize>> { find_with(text, needle, FindOptions::default()) }

/// What a search is strict about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FindOptions {
    /// Capitals match only capitals.
    pub match_case: bool,
    /// Nothing that goes on with a letter or a digit on either side.
    pub whole_words: bool,
    /// Letters with an accent match only the same.
    pub accents: bool,
}

/// Like [`find`], as strict as `options` says.
pub fn find_with(text: &str, needle: &str, options: FindOptions) -> Vec<Range<usize>> {
    let want: Vec<char> = fold(needle.trim(), options).iter().map(|c| c.0).collect();
    if want.is_empty() { return Vec::new(); }
    let hay = fold(text, options);
    // Only an end of the needle that is a letter itself can be in the middle of a word.
    let goes_on = |a: Option<char>, b: Option<char>| a.is_some_and(char::is_alphanumeric) && b.is_some_and(char::is_alphanumeric);
    let mut out = Vec::new();
    let mut i = 0;
    while i + want.len() <= hay.len() {
        let found = &hay[i..i + want.len()];
        let fits = found.iter().map(|c| c.0).eq(want.iter().copied());
        let end = i + want.len();
        let inside = |at: usize| at > 0 && goes_on(Some(hay[at - 1].0), hay.get(at).map(|c| c.0));
        if fits && !(options.whole_words && (inside(i) || inside(end))) {
            out.push(found[0].1..found[want.len() - 1].2);
            i += want.len();
        } else {
            i += 1;
        }
    }
    out
}

/// Letters with accents, each after the letter it is without them.
const ACCENTS: &str = "AÀÁÂÃÄÅĀĂĄǍ aàáâãäåāăąǎ CÇĆĈĊČ cçćĉċč DĎ dď EÈÉÊËĒĔĖĘĚẼ eèéêëēĕėęěẽ GĜĞĠĢ gĝğġģ HĤ hĥ IÌÍÎÏĨĪĬĮİǏ iìíîïĩīĭįǐ JĴ jĵ KĶ kķ \
    LĹĻĽ lĺļľ NÑŃŅŇ nñńņň OÒÓÔÕÖŌŎŐǑ oòóôõöōŏőǒ RŔŖŘ rŕŗř SŚŜŞŠȘ sśŝşšș TŢŤȚ tţťț UÙÚÛÜŨŪŬŮŰŲǓ uùúûüũūŭůűųǔ WŴ wŵ YÝŶŸ yýÿŷ ZŹŻŽ zźżž";

fn without_accent(c: char) -> char {
    // Most text has none, and the list starts at the letter after Latin-1's signs. Vietnamese has two on a letter, in rows of its own.
    match c {
        '\u{1ea0}'..='\u{1ef9}' => {
            let rows = [(0x1ea0, 'a'), (0x1eb8, 'e'), (0x1ec8, 'i'), (0x1ecc, 'o'), (0x1ee4, 'u'), (0x1ef2, 'y')];
            let base = rows.iter().rev().find(|r| r.0 <= c as u32).map_or(c, |r| r.1);
            if c as u32 % 2 == 0 { base.to_ascii_uppercase() } else { base }
        }
        '\u{c0}'..='\u{21b}' => ACCENTS.split(' ').find(|group| group.contains(c)).and_then(|group| group.chars().next()).unwrap_or(c),
        _ => c,
    }
}

/// Folded characters, as `options` asks, each with the range of `s` it came from.
fn fold(s: &str, options: FindOptions) -> Vec<(char, usize, usize)> {
    let mut out: Vec<(char, usize, usize)> = Vec::with_capacity(s.len());
    for (at, c) in s.char_indices() {
        let end = at + c.len_utf8();
        let mut c = c;
        if !options.accents && c >= '\u{c0}' {
            // An accent may also follow its letter as a character of its own.
            if let ('\u{300}'..='\u{36f}', Some(last)) = (c, out.last_mut()) {
                last.2 = end;
                continue;
            }
            c = without_accent(c);
        }
        let letters = match c {
            '\u{fb00}' => "ff",
            '\u{fb01}' => "fi",
            '\u{fb02}' => "fl",
            '\u{fb03}' => "ffi",
            '\u{fb04}' => "ffl",
            '\u{2018}' | '\u{2019}' => "'",
            '\u{201c}' | '\u{201d}' => "\"",
            '\u{ad}' => continue,
            _ if c.is_whitespace() => {
                match out.last_mut() {
                    Some(last) if last.0 == ' ' => last.2 = end,
                    _ => out.push((' ', at, end)),
                }
                continue;
            }
            _ if options.match_case => {
                out.push((c, at, end));
                continue;
            }
            _ => {
                out.extend(c.to_lowercase().map(|l| (l, at, end)));
                continue;
            }
        };
        out.extend(letters.chars().map(|l| (l, at, end)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two lines of 10-point squares: `Ab c` over `ab`.
    fn sample() -> PageText {
        let text = "Ab c\nab".to_string();
        let sq = |x: f32, y: f32| Rect { x0: x, y0: y, x1: x + 10.0, y1: y + 10.0 };
        let gap = |x: f32, y: f32| Rect { x0: x, y0: y, x1: x, y1: y };
        let chars = vec![(0, sq(0.0, 0.0)), (1, sq(10.0, 0.0)), (2, gap(20.0, 10.0)), (3, sq(25.0, 0.0)), (4, gap(35.0, 10.0)), (5, sq(0.0, 12.0)), (6, sq(10.0, 12.0))];
        PageText { text, chars }
    }

    #[test]
    fn search_ignores_case_and_line_ends() {
        let t = sample();
        assert_eq!(t.find("AB"), vec![0..2, 5..7]);
        assert_eq!(t.find("c a"), vec![3..6]);
        assert_eq!(t.find("  "), vec![]);
        assert_eq!(t.find("abc"), vec![]);
        assert_eq!(find("The \u{fb01}rst \u{201c}co\u{ad}py\u{201d}", "FIRST \"copy\""), vec![4..23]);
    }

    #[test]
    fn accents_count_only_when_asked() {
        let text = "Café cafe Cafe\u{301} \u{1ec4} Straße naïve";
        let some = |needle, accents| find_with(text, needle, FindOptions { accents, ..FindOptions::default() }).into_iter().map(|r| &text[r]).collect::<Vec<_>>();
        assert_eq!(some("cafe", false), ["Café", "cafe", "Cafe\u{301}"]);
        assert_eq!(some("CAFÉ", false).len(), 3);
        assert_eq!(some("cafe", true), ["cafe", "Cafe"]);
        assert_eq!(some("café", true), ["Café"]);
        assert_eq!(some("e s", false), ["\u{1ec4} S"]);
        assert_eq!(some("naive", false), ["naïve"]);
        // This one is a letter of its own.
        assert_eq!(some("strase", false).len(), 0);
    }

    #[test]
    fn search_can_be_strict() {
        let strict = |match_case, whole_words| find_with("Cat concat cat's cats CAT", "cat", FindOptions { match_case, whole_words, accents: false });
        assert_eq!(strict(false, false).len(), 5);
        assert_eq!(strict(true, false), vec![7..10, 11..14, 17..20]);
        assert_eq!(strict(false, true), vec![0..3, 11..14, 22..25]);
        assert_eq!(find_with("a+b x+", "+", FindOptions { match_case: true, whole_words: true, accents: true }).len(), 2);
    }

    #[test]
    fn highlights_are_one_box_a_line() {
        let got = sample().rects(0..7);
        assert_eq!(got, vec![Rect { x0: 0.0, y0: 0.0, x1: 35.0, y1: 10.0 }, Rect { x0: 0.0, y0: 12.0, x1: 20.0, y1: 22.0 }]);
        assert_eq!(sample().rects(2..3), vec![]);
    }

    #[test]
    fn points_find_the_nearest_edge() {
        let t = sample();
        assert_eq!(t.offset_at(2.0, 5.0), Some(0));
        assert_eq!(t.offset_at(18.0, 5.0), Some(2));
        assert_eq!(t.offset_at(500.0, 15.0), Some(7));
        assert_eq!(PageText::default().offset_at(1.0, 1.0), None);
    }
}
