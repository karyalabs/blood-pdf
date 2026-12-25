//! Cutting pages into words, and finding which words of two files are the same.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

use crate::{PageText, Rect};

/// A word, or one sign of a script that writes without spaces.
#[derive(Debug, Clone)]
pub(super) struct Word {
    /// Equal words have equal numbers, in both files.
    pub key: u32,
    pub page: usize,
    /// How many words of its page come before it.
    pub nth: usize,
    pub range: Range<usize>,
    /// Around all of it.
    pub area: Rect,
    /// It goes on after a hyphen at a line's end, which `key` leaves out.
    pub broken: bool,
}

/// The words of a file: what is read on from page to page, and the lines at the top and the bottom that come back on page after page.
#[derive(Default)]
pub(super) struct Words {
    pub body: Vec<Word>,
    pub margins: HashMap<usize, Vec<Word>>,
    /// Words of each page.
    pub counts: Vec<usize>,
}

/// Numbers for words.
#[derive(Default)]
pub(super) struct Names(HashMap<String, u32>);

impl Names {
    fn of(&mut self, word: &str) -> u32 {
        // Ligatures and curly quotes come and go with the program that wrote the file.
        let mut plain = String::with_capacity(word.len());
        for c in word.chars() {
            match c {
                '\u{fb00}' => plain.push_str("ff"),
                '\u{fb01}' => plain.push_str("fi"),
                '\u{fb02}' => plain.push_str("fl"),
                '\u{fb03}' => plain.push_str("ffi"),
                '\u{fb04}' => plain.push_str("ffl"),
                '\u{ad}' => {}
                '\u{2010}' | '\u{2011}' => plain.push('-'),
                _ => plain.push(c),
            }
        }
        let next = self.0.len() as u32;
        *self.0.entry(plain).or_insert(next)
    }
}

/// Scripts that leave no space between words.
fn stands_alone(c: char) -> bool {
    matches!(c, '\u{2e80}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff01}'..='\u{ff60}' | '\u{20000}'..='\u{3ffff}')
}

/// Where the words of a page are, each with the line it begins on and whether a hyphen breaks it.
fn cut(text: &str) -> Vec<(Range<usize>, usize, bool)> {
    let mut out: Vec<(Range<usize>, usize, bool)> = Vec::new();
    let (mut line, mut start) = (0, None);
    let mut end_word = |from: &mut Option<usize>, to: usize, line: usize| {
        let Some(from) = from.take() else { return };
        // A lower-case word after a hyphen at the end of the line before belongs to that one.
        if let Some(last) = out.last_mut() {
            let before = &text[last.0.clone()];
            let mut letters = before.trim_end_matches(['-', '\u{ad}', '\u{2010}']).chars();
            let hyphen = before.ends_with(['-', '\u{ad}', '\u{2010}']) && letters.next_back().is_some_and(char::is_alphabetic);
            if hyphen && !last.2 && last.1 + 1 == line && text[last.0.end..from].contains('\n') && text[from..].starts_with(char::is_lowercase) {
                last.0.end = to;
                last.2 = true;
                return;
            }
        }
        out.push((from..to, line, false));
    };
    for (at, c) in text.char_indices() {
        if c.is_whitespace() || stands_alone(c) { end_word(&mut start, at, line); }
        if c == '\n' { line += 1; }
        if c.is_whitespace() { continue; }
        start.get_or_insert(at);
        if stands_alone(c) { end_word(&mut start, at + c.len_utf8(), line); }
    }
    end_word(&mut start, text.len(), line);
    out
}

/// A broken word without its hyphen and the line end.
fn whole(word: &str) -> String {
    let Some((first, rest)) = word.split_once(char::is_whitespace) else { return word.into() };
    format!("{}{}", first.trim_end_matches(['-', '\u{ad}', '\u{2010}']), rest.trim_start())
}

fn around(text: &PageText, range: &Range<usize>) -> Rect {
    let from = text.chars.partition_point(|c| (c.0 as usize) < range.start);
    let boxes = text.chars[from..].iter().take_while(|c| (c.0 as usize) < range.end).map(|c| c.1).filter(|r| r.x1 > r.x0 && r.y1 > r.y0);
    boxes.reduce(join).unwrap_or(Rect { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0 })
}

pub(super) fn join(a: Rect, b: Rect) -> Rect { Rect { x0: a.x0.min(b.x0), y0: a.y0.min(b.y0), x1: a.x1.max(b.x1), y1: a.y1.max(b.y1) } }

/// Digits all look the same here, so that "Page 3" and "Page 4" are the same line.
fn mould(line: &str) -> String { line.chars().filter(|c| !c.is_whitespace()).map(|c| if c.is_numeric() { '#' } else { c }).collect() }

/// Lines near the top or the bottom of a page, as many as can be in a margin.
const EDGE_LINES: usize = 3;
/// And how much of the page's height that is, at most.
const EDGE: f32 = 0.14;

/// What the margins of a file's pages say.
pub(super) struct Margins {
    /// On how many pages each line is.
    seen: HashMap<String, usize>,
    /// The different words there are at a place of such a line. Where there are several, they count pages.
    turns: HashMap<(String, usize), HashSet<String>>,
    /// The lines of each page that may be such, by their number, with their mould.
    lines: Vec<HashMap<usize, String>>,
}

impl Margins {
    pub fn read(texts: &[PageText], sizes: &[(f64, f64)]) -> Self {
        let mut out = Self { seen: HashMap::new(), turns: HashMap::new(), lines: Vec::new() };
        for (text, size) in texts.iter().zip(sizes) {
            let high = size.1 as f32;
            let mut lines: Vec<(usize, Rect, &str)> = Vec::new();
            let mut at = 0;
            for (i, line) in text.text.split('\n').enumerate() {
                let area = around(text, &(at..at + line.len()));
                if area.y1 > area.y0 { lines.push((i, area, line)); }
                at += line.len() + 1;
            }
            lines.sort_by(|a, b| a.1.y0.total_cmp(&b.1.y0));
            let count = lines.len();
            let edge = |i: usize, r: &Rect| (i < EDGE_LINES && r.y1 < high * EDGE) || (i + EDGE_LINES >= count && r.y0 > high * (1.0 - EDGE));
            let mut mine = HashMap::new();
            for (_, (i, _, line)) in lines.iter().enumerate().filter(|(at, l)| edge(*at, &l.1)) {
                let mould = mould(line);
                // Twice on one page is still one page.
                if !mine.values().any(|m| *m == mould) { *out.seen.entry(mould.clone()).or_default() += 1; }
                for (at, word) in line.split_whitespace().enumerate() { out.turns.entry((mould.clone(), at)).or_default().insert(word.into()); }
                mine.insert(*i, mould);
            }
            out.lines.push(mine);
        }
        out
    }

    fn repeats(&self, mould: &str) -> bool { self.seen.get(mould).is_some_and(|&n| n >= 3) }
}

/// The words of a file. A line counts as one of the margins when it is on enough pages of either file.
pub(super) fn read(texts: &[PageText], own: &Margins, other: &Margins, names: &mut Names) -> Words {
    let mut out = Words::default();
    for (page, text) in texts.iter().enumerate() {
        let mut in_line: HashMap<usize, usize> = HashMap::new();
        let words = cut(&text.text);
        out.counts.push(words.len());
        for (nth, (range, line, broken)) in words.into_iter().enumerate() {
            let area = around(text, &range);
            let word = &text.text[range.clone()];
            let place = in_line.entry(line).or_default();
            *place += 1;
            let mould = own.lines[page].get(&line).filter(|m| own.repeats(m) || other.repeats(m));
            let Some(mould) = mould else {
                let key = if broken { names.of(&whole(word)) } else { names.of(word) };
                out.body.push(Word { key, page, nth, range, area, broken });
                continue;
            };
            // A number that is another one on each page follows from where the page is.
            let place = (mould.clone(), *place - 1);
            let turns = word.contains(char::is_numeric) && [own, other].iter().any(|m| m.turns.get(&place).is_some_and(|t| t.len() > 1 && m.repeats(mould)));
            let key = if turns { names.of(&format!("\u{0}{}", self::mould(word))) } else { names.of(word) };
            out.margins.entry(page).or_default().push(Word { key, page, nth, range, area, broken });
        }
    }
    out
}

/// Which of `a` are which of `b`, both rising.
pub(super) fn same(a: &[Word], b: &[Word]) -> Vec<(usize, usize)> {
    let keys = |w: &[Word]| w.iter().map(|w| w.key).collect::<Vec<_>>();
    let (a, b) = (keys(a), keys(b));
    let mut out = Vec::new();
    // Ranges still to do, the next one last.
    let mut todo = vec![(0..a.len(), 0..b.len())];
    while let Some((mut p, mut q)) = todo.pop() {
        while !p.is_empty() && !q.is_empty() && a[p.start] == b[q.start] {
            out.push((p.start, q.start));
            p.start += 1;
            q.start += 1;
        }
        while !p.is_empty() && !q.is_empty() && a[p.end - 1] == b[q.end - 1] {
            p.end -= 1;
            q.end -= 1;
            out.push((p.end, q.end));
        }
        if p.is_empty() || q.is_empty() { continue; }
        // The longer the run of words has to be, the surer it is the same place. Short runs are for what is left between those.
        let held = [6, 3, 1].iter().map(|&n| anchors(&a, &b, &p, &q, n)).find(|held| !held.is_empty());
        if p.len() * q.len() <= EXACT {
            exact(&a, &b, p, q, &mut out);
        } else if let Some(held) = held {
            let (mut i, mut j) = (p.start, q.start);
            for (x, y) in held {
                todo.push((i..x, j..y));
                out.push((x, y));
                (i, j) = (x + 1, y + 1);
            }
            todo.push((i..p.end, j..q.end));
        } else {
            // Text that repeats itself all over, such as long tables of the same few values.
            let (i, j) = shortest(&a, &b, &p, &q, &mut out);
            todo.push((i..p.end, j..q.end));
        }
    }
    out.sort_unstable();
    settle(&a, &b, out)
}

/// Up to this many pairs of words are all looked at.
const EXACT: usize = 1 << 20;

/// Runs of `n` words that are once in both, as many as are in the same order. Gives where they begin.
fn anchors(a: &[u32], b: &[u32], p: &Range<usize>, q: &Range<usize>, n: usize) -> Vec<(usize, usize)> {
    if p.len() < n || q.len() < n { return Vec::new(); }
    let once = |keys: &'_ [u32], range: &Range<usize>| {
        let mut seen: HashMap<Vec<u32>, Option<usize>> = HashMap::new();
        for at in range.start..=range.end - n { seen.entry(keys[at..at + n].to_vec()).and_modify(|s| *s = None).or_insert(Some(at)); }
        seen
    };
    let theirs = once(b, q);
    let mut pairs: Vec<(usize, usize)> = once(a, p).into_iter().filter_map(|(run, at)| Some((at?, (*theirs.get(&run)?)?))).collect();
    pairs.sort_unstable();
    // The longest rising row: the last pair of the best row of each length, and what each pair follows.
    let (mut ends, mut before): (Vec<usize>, Vec<Option<usize>>) = (Vec::new(), Vec::new());
    for (i, pair) in pairs.iter().enumerate() {
        let at = ends.partition_point(|&e| pairs[e].1 < pair.1);
        before.push(at.checked_sub(1).map(|at| ends[at]));
        if at == ends.len() { ends.push(i) } else { ends[at] = i }
    }
    let mut row = Vec::new();
    let mut at = ends.last().copied();
    while let Some(i) = at {
        row.push(pairs[i]);
        at = before[i];
    }
    row.reverse();
    row
}

/// The longest row of common words, by looking at all pairs.
fn exact(a: &[u32], b: &[u32], p: Range<usize>, q: Range<usize>, out: &mut Vec<(usize, usize)>) {
    let wide = q.len() + 1;
    let mut best = vec![0u32; (p.len() + 1) * wide];
    for i in (0..p.len()).rev() {
        for j in (0..q.len()).rev() {
            best[i * wide + j] = if a[p.start + i] == b[q.start + j] {
                best[(i + 1) * wide + j + 1] + 1
            } else {
                best[(i + 1) * wide + j].max(best[i * wide + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < p.len() && j < q.len() {
        if a[p.start + i] == b[q.start + j] {
            out.push((p.start + i, q.start + j));
            i += 1;
            j += 1;
        } else if best[(i + 1) * wide + j] >= best[i * wide + j + 1] { i += 1 } else { j += 1 }
    }
}

/// Differences that are looked for at once.
const MOST: usize = 4000;

/// Goes on through both ranges with the fewest differences, by Myers' algorithm, up to `MOST` of them. Says how far that got.
fn shortest(a: &[u32], b: &[u32], p: &Range<usize>, q: &Range<usize>, out: &mut Vec<(usize, usize)>) -> (usize, usize) {
    let (n, m) = (p.len().min(1 << 30) as i32, q.len().min(1 << 30) as i32);
    let mid = MOST as i32 + 1;
    // How far down `a` the best way gets on each diagonal, `a` minus `b`, and what that was before each step.
    let mut far = vec![0i32; 2 * mid as usize + 1];
    let mut steps: Vec<Vec<i32>> = Vec::new();
    let mut end = (0, 0);
    let from = |far: &[i32], d: i32, k: i32| {
        let at = |k: i32| far[(mid + k) as usize];
        if k == -d || (k != d && at(k - 1) < at(k + 1)) { (at(k + 1), k + 1) } else { (at(k - 1) + 1, k - 1) }
    };
    'all: for d in 0..=MOST as i32 {
        steps.push(far[(mid - d - 1).max(0) as usize..=(mid + d + 1) as usize].to_vec());
        let was = far.clone();
        end = (0, 0);
        for k in (-d..=d).step_by(2) {
            let mut x = if d == 0 { 0 } else { from(&was, d, k).0 };
            while x < n && x - k < m && x >= k && a[p.start + x as usize] == b[q.start + (x - k) as usize] { x += 1; }
            far[(mid + k) as usize] = x;
            let y = x - k;
            if x <= n && y <= m && x + y >= end.0 + end.1 { end = (x, y); }
            if x >= n && y >= m { break 'all; }
        }
    }
    // Back along that way.
    let (mut x, mut y) = end;
    let mut path = Vec::new();
    for d in (0..steps.len() as i32).rev() {
        let k = x - y;
        let at = |k: i32| steps[d as usize][(k + d + 1) as usize];
        let before = if d == 0 { (0, 0) } else if k == -d || (k != d && at(k - 1) < at(k + 1)) { (at(k + 1), at(k + 1) - k - 1) } else { (at(k - 1), at(k - 1) - k + 1) };
        // The start of the run of same words that this step ends with.
        let run = if d == 0 { 0 } else if k == -d || (k != d && at(k - 1) < at(k + 1)) { before.0 } else { before.0 + 1 };
        while x > run { x -= 1; y -= 1; path.push((p.start + x as usize, q.start + y as usize)); }
        (x, y) = before;
    }
    out.extend(path);
    (p.start + end.0 as usize, q.start + end.1 as usize)
}

/// Drops the few words that two rewritten passages share by chance, which would cut one change into many.
fn settle(a: &[u32], b: &[u32], pairs: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    // Runs that go on in both, and how much changed between them.
    let mut runs: Vec<Vec<(usize, usize)>> = Vec::new();
    for pair in pairs {
        match runs.last_mut() {
            Some(run) if run.last().is_some_and(|l| (l.0 + 1, l.1 + 1) == pair) => run.push(pair),
            _ => runs.push(vec![pair]),
        }
    }
    loop {
        let gap = |i: usize| {
            let from = if i == 0 { (0, 0) } else { runs[i - 1].last().map_or((0, 0), |l| (l.0 + 1, l.1 + 1)) };
            let to = runs.get(i).map_or((a.len(), b.len()), |r| r[0]);
            (to.0 - from.0).max(to.1 - from.1)
        };
        let weak = |i: &usize| runs[*i].len() * 2 <= gap(*i).min(gap(*i + 1));
        let drop: HashSet<usize> = (0..runs.len()).filter(weak).collect();
        if drop.is_empty() { return runs.concat(); }
        // Not two neighbors at once: each is what keeps the other's change small.
        let mut i = 0;
        let mut last = false;
        runs.retain(|_| {
            last = drop.contains(&i) && !last;
            i += 1;
            !last
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str, names: &mut Names) -> Vec<Word> {
        let none = Rect { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0 };
        let word = |(nth, (range, _, broken)): (usize, (Range<usize>, usize, bool))| {
            let word = &text[range.clone()];
            Word { key: names.of(&if broken { whole(word) } else { word.into() }), page: 0, nth, range, area: none, broken }
        };
        cut(text).into_iter().enumerate().map(word).collect()
    }

    /// Both texts with what is only in one of them in brackets.
    fn diff(a: &str, b: &str) -> (String, String) {
        let mut names = Names::default();
        let (p, q) = (words(a, &mut names), words(b, &mut names));
        let same = same(&p, &q);
        let show = |text: &str, words: &[Word], kept: HashSet<usize>| {
            let one = |(i, w): (usize, &Word)| if kept.contains(&i) { text[w.range.clone()].to_string() } else { format!("[{}]", &text[w.range.clone()]) };
            words.iter().enumerate().map(one).collect::<Vec<_>>().join(" ")
        };
        (show(a, &p, same.iter().map(|s| s.0).collect()), show(b, &q, same.iter().map(|s| s.1).collect()))
    }

    #[test]
    fn finds_words_that_changed() {
        assert_eq!(diff("the cat sat on the mat", "the cat lay on the mat"), ("the cat [sat] on the mat".into(), "the cat [lay] on the mat".into()));
        assert_eq!(diff("one two three", "one two and three"), ("one two three".into(), "one two [and] three".into()));
        assert_eq!(diff("", "new"), ("".into(), "[new]".into()));
        assert_eq!(diff("日本語です", "日本人です"), ("日 本 [語] で す".into(), "日 本 [人] で す".into()));
    }

    #[test]
    fn line_ends_do_not_matter() {
        assert_eq!(diff("an exam-\nple of ﬁre", "an example\nof fire").1, "an example of fire");
        // A capital starts a word of its own.
        assert_eq!(cut("Rhine-\nMain").len(), 2);
        assert_eq!(cut("3-\nfold").len(), 2);
    }

    #[test]
    fn chance_words_do_not_cut_a_rewritten_passage() {
        let (a, _) = diff("start alpha beta gamma of delta epsilon zeta end now", "start red green blue of white black grey end now");
        assert_eq!(a, "start [alpha] [beta] [gamma] [of] [delta] [epsilon] [zeta] end now");
    }

    #[test]
    fn long_texts_with_a_passage_put_in() {
        let mut names = Names::default();
        let long: Vec<String> = (0..60_000u64).map(|i| format!("w{}", (i * i + 7 * i) % 911)).collect();
        let mut other = long.clone();
        other.splice(20_000..20_000, (0..3_000).map(|i| format!("n{i}")));
        other.remove(50_000);
        let (p, q) = (words(&long.join(" "), &mut names), words(&other.join(" "), &mut names));
        let pairs = same(&p, &q);
        assert!(pairs.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1));
        assert_eq!(pairs.len(), 59_999);
    }
}
