//! Text that runs from right to left. A page draws its glyphs in any order it likes, most often from left to right. This puts Hebrew and
//! Arabic back in the order it is read, which copying and searching need. It is `render/bidi.blood` in Rust.

/// A character as the page draws it.
#[derive(Clone, Copy)]
pub struct Drawn {
    pub c: char,
    /// Which glyph it came from; a ligature's share theirs.
    pub glyph: u32,
    /// Its left and right edges.
    pub x0: f32,
    pub x1: f32,
}

impl Drawn {
    fn holds(&self, x: f32) -> bool { x >= self.x0 && x <= self.x1 }
}

fn is_number(c: char) -> bool { matches!(c, '0'..='9' | '\u{660}'..='\u{669}' | '\u{6f0}'..='\u{6f9}') }

/// Whether `c` belongs to a script that runs from right to left.
pub fn is_rtl(c: char) -> bool {
    match c {
        ..'\u{590}' => false,
        '\u{590}'..'\u{900}' => !is_number(c),
        '\u{fb1d}'..'\u{fe00}' | '\u{fe70}'..'\u{ff00}' | '\u{10800}'..'\u{11000}' | '\u{1e800}'..'\u{1f000}' => true,
        _ => false,
    }
}

fn is_ltr(c: char) -> bool {
    match c {
        'A'..='Z' | 'a'..='z' => true,
        '×' | '÷' => false,
        '\u{c0}'..'\u{2000}' | '\u{2e80}'..'\u{fb00}' => !is_rtl(c),
        _ => false,
    }
}

/// Vowel points and other marks that sit on a letter.
fn is_mark(c: char) -> bool {
    match c {
        '\u{5be}' | '\u{5c0}' | '\u{5c3}' | '\u{6dd}' | '\u{6de}' => false,
        '\u{591}'..='\u{5c7}' | '\u{610}'..='\u{61a}' | '\u{64b}'..='\u{65f}' | '\u{670}' | '\u{6d6}'..='\u{6ed}' => true,
        _ => false,
    }
}

/// The bracket that looks like `c` in a mirror.
fn mirrored(c: char) -> char {
    const PAIRS: [(char, char); 6] = [('(', ')'), ('[', ']'), ('{', '}'), ('<', '>'), ('«', '»'), ('‹', '›')];
    PAIRS.iter().find_map(|&(a, b)| if c == a { Some(b) } else { (c == b).then_some(a) }).unwrap_or(c)
}

/// The characters `all`, lines that end with '\n', in the order they are read: where each is in `all`, and what to show for it, which is
/// the mirror image for a bracket that is drawn in text from right to left. `None` when nothing runs from right to left.
pub fn reading_order(all: &[Drawn]) -> Option<Vec<(usize, char)>> {
    if !all.iter().any(|d| is_rtl(d.c)) {
        return None;
    }
    let mut out = Vec::with_capacity(all.len());
    for line in all.split_inclusive(|d| d.c == '\n') {
        let from = out.len();
        let text = line.len() - usize::from(line.last().is_some_and(|d| d.c == '\n'));
        out.extend(line_order(&line[..text]).into_iter().map(|(i, c)| (from + i, c)));
        out.extend((text < line.len()).then_some((from + text, '\n')));
    }
    Some(out)
}

/// Whether most letters of `line` are from right to left; `None` when it is in reading order already.
fn drawn_forward(line: &[Drawn]) -> Option<bool> {
    let (mut ahead, mut back, mut rtl, mut ltr) = (0, 0, 0, 0);
    let mut last: Option<&Drawn> = None;
    for d in line {
        if is_ltr(d.c) {
            (ltr, last) = (ltr + 1, None);
        } else if is_rtl(d.c) {
            rtl += 1;
            if is_mark(d.c) {
                continue;
            }
            if let Some(k) = last.filter(|k| k.glyph != d.glyph) {
                *(if d.x0 > k.x0 { &mut ahead } else { &mut back }) += 1;
            }
            last = Some(d);
        }
    }
    (ahead > back).then_some(rtl > ltr * 2)
}

/// Puts one line in reading order.
fn line_order(line: &[Drawn]) -> Vec<(usize, char)> {
    let Some(mostly) = drawn_forward(line) else { return line.iter().map(|d| d.c).enumerate().collect() };
    // Glyphs change places as wholes; a ligature's letters are in reading order already. Each is where it starts and whether it is turned.
    let mut glyphs: Vec<(usize, bool)> = (0..line.len()).filter(|&i| i == 0 || line[i].glyph != line[i - 1].glyph).map(|i| (i, mostly)).collect();
    let n = glyphs.len();
    let turn = |glyphs: &mut [(usize, bool)], turned: bool| {
        glyphs.reverse();
        glyphs.iter_mut().for_each(|g| g.1 = turned);
    };
    if mostly {
        glyphs.reverse();
    }
    // In a line of one direction, stretches of the other still run their own way: here words in Latin letters with the numbers next to
    // them, or words from right to left.
    let starts = |c| if mostly { is_ltr(c) } else { is_rtl(c) };
    let stops = |c| if mostly { is_rtl(c) } else { is_ltr(c) };
    let goes_on = |c| starts(c) || (mostly && is_number(c));
    let mut k = 0;
    while k < n {
        if !starts(line[glyphs[k].0].c) {
            k += 1;
            continue;
        }
        let run = glyphs[k..].iter().take_while(|g| !stops(line[g.0].c));
        let len = run.enumerate().filter(|(_, g)| goes_on(line[g.0].c)).last().map_or(1, |(i, _)| i + 1);
        turn(&mut glyphs[k..k + len], !mostly);
        k += len;
    }
    // Numbers run from left to right in either.
    let mut k = 0;
    while k < n {
        let number = |g: Option<&(usize, bool)>| g.is_some_and(|g| g.1 && is_number(line[g.0].c));
        if !number(glyphs.get(k)) {
            k += 1;
            continue;
        }
        let mut end = k + 1;
        while glyphs.get(end).is_some_and(|g| g.1) {
            let joins = matches!(line[glyphs[end].0].c, '+'..='/' | ':' | '\u{66b}' | '\u{66c}');
            if !(number(glyphs.get(end)) || (joins && number(glyphs.get(end + 1)))) {
                break;
            }
            end += 1;
        }
        turn(&mut glyphs[k..end], false);
        k = end;
    }
    let mut out = Vec::with_capacity(line.len());
    for (from, turned) in glyphs {
        let whole = line[from..].iter().take_while(|d| d.glyph == line[from].glyph);
        out.extend(whole.enumerate().map(|(i, d)| (from + i, if turned { mirrored(d.c) } else { d.c })));
    }
    // A mark that was drawn after its letter now stands before it.
    let mut k = 0;
    while k + 1 < out.len() {
        let (mark, next) = (&line[out[k].0], &line[out[k + 1].0]);
        if is_mark(mark.c) && is_rtl(next.c) && !is_mark(next.c) {
            let mid = (mark.x0 + mark.x1) / 2.0;
            if next.holds(mid) && !(k > 0 && line[out[k - 1].0].holds(mid)) {
                out.swap(k, k + 1);
                k += 1;
            }
        }
        k += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is read from letters drawn from left to right, each 5 wide, or from the right end back.
    fn read(drawn: &str, back: bool) -> String {
        let n = drawn.chars().count();
        let at = |i: usize| (if back { n - 1 - i } else { i }) as f32 * 5.0;
        let all: Vec<_> = drawn.chars().enumerate().map(|(i, c)| Drawn { c, glyph: i as u32, x0: at(i), x1: at(i) + 5.0 }).collect();
        reading_order(&all).map_or(drawn.to_owned(), |o| o.iter().map(|x| x.1).collect())
    }

    #[test]
    fn it_comes_out_in_reading_order_however_it_is_drawn() {
        assert_eq!([read("גבא", false), read("אבג", true)], ["אבג"; 2]);
        assert_eq!(read("one\nבא\n\nדג", false), "one\nאב\n\nגד");
    }

    #[test]
    fn numbers_and_latin_words_keep_their_direction() {
        assert_eq!(read("(ג)1.2 בא", false), "אב 1.2(ג)");
        assert_eq!(read("Ab בא Cd", false), "Ab אב Cd");
        assert_eq!(read("Hi Bo סנמלכיטחזוהדגבא", false), "אבגדהוזחטיכלמנס Hi Bo");
        assert_eq!(read("plain (text)", false), "plain (text)");
    }

    #[test]
    fn a_mark_follows_its_letter() {
        let at = |c, glyph, x0| Drawn { c, glyph, x0, x1: x0 + 5.0 };
        // Bet with a point over it, then alef to its right.
        let read = reading_order(&[at('ב', 1, 10.0), at('\u{5bc}', 2, 10.0), at('א', 3, 15.0)]).unwrap();
        assert_eq!(read, [(2, 'א'), (0, 'ב'), (1, '\u{5bc}')]);
    }
}
