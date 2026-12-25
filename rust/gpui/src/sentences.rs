//! What to say of a page: its sentences in reading order, with the places of the page that each of them covers.

use std::ops::Range;

use blood_pdf::{Break, Rect, Role, Structure};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Sentence {
    pub text: String,
    /// Such as `en-US`, by the document or by the letters; empty when neither says.
    pub lang: String,
    /// Where it is in the page's text.
    pub range: Range<usize>,
    /// Around it on the page. A figure whose description is read has nothing but this, and an empty range.
    pub area: Option<Rect>,
}

pub(crate) fn sentences(s: &Structure) -> Vec<Sentence> {
    let mut out: Vec<Sentence> = Vec::new();
    // Which part each character belongs to, the deepest one, and whether that is to be read.
    let mut owner: Vec<Option<(usize, bool)>> = vec![None; s.text.chars().count()];
    let starts: Vec<usize> = s.text.char_indices().map(|c| c.0).collect();
    let index = |at: usize| starts.partition_point(|&v| v < at);
    let mut silent: Option<usize> = None;
    let mut figures = Vec::new();
    for (i, part) in s.parts.iter().enumerate() {
        if silent.is_some_and(|d| part.depth <= d) { silent = None; }
        // What is in one of these belongs to the page, or is told by its description.
        let told = matches!(part.role, Role::Figure | Role::Formula) && !part.alt.trim().is_empty();
        if silent.is_none() && told { figures.push((i, part)); }
        if silent.is_none() && (told || part.role == Role::Artifact) { silent = Some(part.depth); }
        for o in &mut owner[index(part.range.start)..index(part.range.end)] { *o = Some((i, silent.is_none())); }
    }
    // Stretches between the ends of paragraphs, cells and the like.
    let mut chunks: Vec<(usize, Range<usize>)> = Vec::new();
    let mut open: Option<(usize, Range<usize>)> = None;
    for (k, &at) in starts.iter().enumerate() {
        let end = starts.get(k + 1).copied().unwrap_or(s.text.len());
        let read = owner[k].is_none_or(|o| o.1);
        if !read || s.breaks.get(k).is_some_and(|&b| b >= Break::Cell) { chunks.extend(open.take()); continue; }
        match &mut open { Some(o) => o.1.end = end, None => open = Some((owner[k].map_or(0, |o| o.0), at..end)) }
    }
    chunks.extend(open);
    let lang_at = |part: usize| s.parts.get(part).map_or("", |p| p.lang.as_str());
    for (part, range) in chunks {
        let marks: Vec<usize> = starts[index(range.start)..index(range.end)].to_vec();
        let (text, places) = s.copied_with(range.clone(), &marks);
        for piece in split(&text) {
            let said = tidy(&text[piece.clone()]);
            if !said.chars().any(char::is_alphanumeric) { continue; }
            let from = places.partition_point(|&p| p < piece.start).min(marks.len() - 1);
            let to = places.partition_point(|&p| p < piece.end);
            let lang = language(&said, lang_at(part));
            out.push(Sentence { text: said, lang, range: marks[from]..marks.get(to).copied().unwrap_or(range.end), area: None });
        }
    }
    for (i, part) in figures {
        // After all that stands before it.
        let before = out.iter().position(|o| part_of(&owner, index(o.range.start)) > i).unwrap_or(out.len());
        out.insert(before, Sentence { text: tidy(&part.alt), lang: language(&part.alt, &part.lang), range: part.range.start..part.range.start, area: part.area });
    }
    out
}

fn part_of(owner: &[Option<(usize, bool)>], k: usize) -> usize { owner.get(k).copied().flatten().map_or(0, |o| o.0) }

/// The sentences in `text`.
fn split(text: &str) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for (at, piece) in text.split_sentence_bound_indices() {
        let end = at + piece.len();
        match out.last_mut() {
            Some(last) if goes_on(&text[last.clone()]) => last.end = end,
            _ => out.push(at..end),
        }
    }
    out.into_iter().flat_map(|r| short(text, r)).collect()
}

/// Whether what ends like this ends with a short form, not with a sentence: `Dr.`, `Fig.` or `J.`
fn goes_on(piece: &str) -> bool {
    const FORMS: [&str; 26] = [
        "dr", "mr", "mrs", "ms", "prof", "st", "fig", "figs", "no", "nos", "eq", "sec", "ch", "vol", "pp", "vs", "e.g", "i.e", "cf", "al", "approx", "inc", "ltd", "jr", "ca", "resp",
    ];
    // Dots that lead to a page number.
    if piece.trim_end().ends_with("....") { return true; }
    let Some(word) = piece.trim_end().strip_suffix('.') else { return false };
    let word = word.rsplit(|c: char| c.is_whitespace() || c == '(').next().unwrap_or("");
    let mut chars = word.chars();
    (chars.next().is_some_and(char::is_uppercase) && chars.next().is_none()) || FORMS.contains(&word.to_lowercase().as_str())
}

/// Cuts what is too long to follow, or to skip, at commas and the like.
fn short(text: &str, r: Range<usize>) -> Vec<Range<usize>> {
    const LONG: usize = 400;
    let mut out = Vec::new();
    let mut from = r.start;
    while r.end - from > LONG {
        let part = &text[from..r.end];
        let far = |c: &(usize, char)| c.0 > LONG / 2;
        let pause = part.char_indices().filter(far).find(|c| matches!(c.1, ',' | ';' | ':' | '،' | '、' | '，')).or_else(|| part.char_indices().filter(|c| c.0 > LONG).find(|c| c.1 == ' '));
        let Some((at, c)) = pause else { break };
        out.push(from..from + at + c.len_utf8());
        from += at + c.len_utf8();
    }
    if from < r.end { out.push(from..r.end); }
    out
}

/// One line, without long rows of dots and lines, which some voices spell out.
fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut run: Option<(char, usize)> = None;
    for c in text.chars() {
        let c = if c.is_whitespace() || c.is_control() { ' ' } else { c };
        let count = run.filter(|r| r.0 == c).map_or(1, |r| r.1 + 1);
        run = Some((c, count));
        let row = c != ' ' && !c.is_alphanumeric() && count > 3;
        if row && count == 4 { out.truncate(out.len() - 3 * c.len_utf8()); }
        let c = if row { ' ' } else { c };
        if c != ' ' || !out.ends_with(' ') { out.push(c); }
    }
    out.trim().to_string()
}

/// The language of `text`, which the document says is in `told`. Letters tell when that cannot be.
fn language(text: &str, told: &str) -> String {
    // The script of most letters, the languages it can be, and which it likely is.
    const SCRIPTS: [(&[(u32, u32)], &[&str]); 19] = [
        (&[(0x370, 0x3ff)], &["el"]), (&[(0x400, 0x52f)], &["ru", "uk", "bg", "sr", "be", "mk", "kk", "mn", "ky", "tg"]), (&[(0x530, 0x58f)], &["hy"]), (&[(0x590, 0x5ff)], &["he", "yi", "iw"]),
        (&[(0x600, 0x6ff), (0x750, 0x77f), (0xfb50, 0xfdff), (0xfe70, 0xfeff)], &["ar", "fa", "ur", "ps", "sd", "ug", "ku"]), (&[(0x900, 0x97f)], &["hi", "mr", "ne", "sa", "kok"]), (&[(0x980, 0x9ff)], &["bn", "as"]),
        (&[(0xa00, 0xa7f)], &["pa"]), (&[(0xa80, 0xaff)], &["gu"]), (&[(0xb00, 0xb7f)], &["or"]), (&[(0xb80, 0xbff)], &["ta"]), (&[(0xc00, 0xc7f)], &["te"]), (&[(0xc80, 0xcff)], &["kn"]), (&[(0xd00, 0xd7f)], &["ml"]),
        (&[(0xe00, 0xe7f)], &["th"]), (&[(0x10a0, 0x10ff)], &["ka"]), (&[(0xac00, 0xd7af), (0x1100, 0x11ff)], &["ko"]),
        // Any of these among Chinese characters makes it Japanese.
        (&[(0x3040, 0x30ff)], &["ja"]), (&[(0x3400, 0x9fff), (0x20000, 0x3ffff)], &["zh", "ja", "ko", "yue", "cmn"]),
    ];
    let mut counts = [0usize; SCRIPTS.len()];
    let mut all = 0;
    for c in text.chars().filter(|c| c.is_alphabetic()) {
        all += 1;
        if let Some(i) = SCRIPTS.iter().position(|s| s.0.iter().any(|r| (r.0..=r.1).contains(&(c as u32)))) { counts[i] += 1; }
    }
    if counts[17] > 0 && (counts[17] + counts[18]) * 2 > all { counts[17] = all; }
    let main = (0..SCRIPTS.len()).max_by_key(|&i| counts[i]).filter(|&i| counts[i] * 2 > all);
    let fits = |of: &[&str]| of.iter().any(|l| crate::voices::same_language(l, told));
    match main {
        Some(i) if !fits(SCRIPTS[i].1) => SCRIPTS[i].1[0].into(),
        // Latin letters are not Hindi, whatever the document says of itself.
        None if all > 0 && SCRIPTS.iter().any(|s| s.1[0] != "ru" && fits(s.1)) => String::new(),
        _ => told.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use blood_pdf::Part;

    fn part(role: Role, depth: usize, range: Range<usize>) -> Part { Part { role, depth, range, columns: 1, rows: 1, area: None, alt: String::new(), lang: String::new() } }

    /// `|` ends a paragraph, `/` a line in one, `~` a line in the middle of a word after its hyphen.
    fn page(text: &str, parts: Vec<Part>) -> Structure {
        let breaks = text.chars().map(|c| match c { '|' => Break::Block, '/' => Break::Wrap, '~' => Break::Join, _ => Break::None }).collect();
        Structure { text: text.into(), breaks, parts, styles: Vec::new() }
    }

    fn said(s: &Structure) -> Vec<String> { sentences(s).into_iter().map(|s| s.text).collect() }

    #[test]
    fn a_page_is_said_sentence_by_sentence() {
        let s = page("A title|It works. Dr. J. Smith (see Fig. 2) says/so in a won-~derful way! Yes|......|End", vec![]);
        assert_eq!(said(&s), ["A title", "It works.", "Dr. J. Smith (see Fig. 2) says so in a wonderful way!", "Yes", "End"]);
        let all = sentences(&s);
        assert_eq!(&s.text[all[1].range.clone()], "It works. ");
        assert_eq!(&s.text[all[2].range.clone()], "Dr. J. Smith (see Fig. 2) says/so in a won-~derful way! ");
        assert_eq!(said(&page("", vec![])), Vec::<String>::new());
        assert_eq!(said(&page("Chapter one ........ 12", vec![])), ["Chapter one 12"]);
    }

    #[test]
    fn decoration_is_left_out_and_figures_are_told() {
        let mut figure = part(Role::Figure, 0, 14..19);
        (figure.alt, figure.area) = ("A cat".into(), Some(Rect { x0: 1.0, y0: 2.0, x1: 3.0, y1: 4.0 }));
        let mut last = part(Role::Paragraph, 0, 20..25);
        last.lang = "de-DE".into();
        let s = page("Page 7|Before|label|After", vec![part(Role::Artifact, 0, 0..6), part(Role::Paragraph, 0, 7..13), figure, last]);
        let all = sentences(&s);
        assert_eq!(all.iter().map(|s| (s.text.as_str(), s.lang.as_str(), s.area.is_some())).collect::<Vec<_>>(), [("Before", "", false), ("A cat", "", true), ("After", "de-DE", false)]);
    }

    #[test]
    fn letters_tell_the_language() {
        for (text, told, lang) in [
            ("Hello", "", ""), ("Hello", "en-US", "en-US"), ("नमस्ते दुनिया", "en-US", "hi"), ("नमस्ते", "mr-IN", "mr-IN"), ("Hello", "hi", ""), ("مرحبا", "", "ar"), ("你好世界", "", "zh"), ("漢字とかな", "", "ja"), ("Привет", "uk", "uk"),
            ("Two words of Ω", "en", "en"), ("12", "de", "de"),
        ] { assert_eq!(language(text, told), lang, "{text}"); }
    }

    #[test]
    fn long_sentences_are_cut_at_pauses() {
        let text = format!("{}, and {}", "word ".repeat(70), "more ".repeat(100));
        let parts = split(&text);
        assert!(parts.len() == 3 && parts.iter().all(|r| r.len() <= 410), "{parts:?}");
        assert_eq!((parts[0].start, parts[2].end, parts[0].end), (0, text.len(), parts[1].start));
        assert_eq!(split(&"x".repeat(2000)).len(), 1);
    }
}
