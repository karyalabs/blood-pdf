//! Puts the letters of a line where they go: joined, reordered and marked as their script asks for, and from right to left where that is due.

use harfrust::{Direction, FontRef, ShapeOptions, ShaperData, UnicodeBuffer};

use crate::handwritten::Placed;

/// The glyphs of `text` in the first font of `file`, and how far they go, in thousandths of the size. `None` if the font lacks a letter.
pub(crate) fn shape(file: &[u8], text: &str) -> Option<(Vec<Placed>, f32)> {
    let font = FontRef::from_index(file, 0).ok()?;
    let data = ShaperData::new(&font);
    let shaper = data.shaper(&font).build();
    let k = 1000.0 / shaper.units_per_em().max(1) as f32;
    let (mut out, mut x) = (Vec::new(), 0.0);
    for run in in_order(runs(text)) {
        let mut letters = UnicodeBuffer::new();
        letters.push_str(&text[run.range]);
        letters.guess_segment_properties();
        letters.set_direction(if run.leftward { Direction::RightToLeft } else { Direction::LeftToRight });
        let shaped = shaper.shape(letters, ShapeOptions::new());
        for (g, p) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
            if g.glyph_id == 0 || g.glyph_id > 0xffff { return None; }
            out.push(Placed { glyph: g.glyph_id as usize, x: x + p.x_offset as f32 * k, y: p.y_offset as f32 * k });
            x += p.x_advance as f32 * k;
        }
    }
    Some((out, x))
}

/// Text of one script and direction.
#[derive(Debug, Clone, PartialEq)]
struct Run {
    range: std::ops::Range<usize>,
    /// `None` for blanks and signs, which any script may have.
    script: Option<u32>,
    leftward: bool,
}

/// The scripts by where they are in Unicode, roughly: what is cut in two too often still joins as it should.
fn script(c: char) -> Option<u32> {
    let v = c as u32;
    if c.is_numeric() { return Some(1); }
    if !c.is_alphabetic() { return None; }
    Some(match v {
        0..=0x36f | 0x1e00..=0x1eff => 2,
        0x370..=0x3ff | 0x1f00..=0x1fff => 3,
        0x400..=0x52f => 4,
        0x590..=0x5ff | 0xfb1d..=0xfb4f => HEBREW,
        0x600..=0x6ff | 0x750..=0x77f | 0x870..=0x8ff | 0xfb50..=0xfdff | 0xfe70..=0xfeff => ARABIC,
        0x700..=0x74f | 0x780..=0x86f => v >> 6,
        // Each script of India has 128 places.
        0x900..=0x109f => v >> 7,
        _ => v >> 8 | 1 << 16,
    })
}

const HEBREW: u32 = 0x590;
const ARABIC: u32 = 0x600;

/// Whether `c` belongs to the letter before it: joiners, marks over and under letters, and the signs of vowels, few of which count as letters.
fn clings(c: char) -> bool {
    matches!(c as u32, 0x200c | 0x200d | 0x300..=0x36f | 0x591..=0x5c7 | 0x610..=0x61a | 0x64b..=0x65f | 0x670 | 0x6d6..=0x6ed | 0xfe00..=0xfe0f)
        || (matches!(c as u32, 0x900..=0x1cff) && !c.is_alphanumeric() && !matches!(c, '।' | '॥'))
}

fn runs(text: &str) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    for (at, c) in text.char_indices() {
        let end = at + c.len_utf8();
        let script = script(c);
        let leftward = script.is_some_and(|s| s == HEBREW || s == ARABIC || (0x700..0x870).contains(&(c as u32)));
        let before = out.len().checked_sub(2).and_then(|i| out[i].script);
        match out.last_mut() {
            Some(last) if last.script == script || clings(c) => last.range.end = end,
            // Blanks between two words of a script are part of it.
            Some(Run { script: None, .. }) if script.is_some() && before == script => {
                out.pop();
                if let Some(last) = out.last_mut() { last.range.end = end; }
            }
            _ => out.push(Run { range: at..end, script, leftward }),
        }
    }
    out
}

/// From left to right, by the direction of the first word.
fn in_order(mut runs: Vec<Run>) -> Vec<Run> {
    let base = runs.iter().find(|r| r.script.is_some_and(|s| s != 1)).is_some_and(|r| r.leftward);
    for i in 0..runs.len() {
        if runs[i].script.is_some() { continue; }
        // Between two words of one direction it goes along with them.
        let around = (i.checked_sub(1).map(|i| runs[i].leftward), runs.get(i + 1).map(|r| r.leftward));
        runs[i].leftward = match around { (Some(a), Some(b)) if a == b => a, _ => base };
    }
    if base { runs.reverse(); }
    let mut from = 0;
    while from < runs.len() {
        let end = (from..runs.len()).find(|&i| runs[i].leftward == base).unwrap_or(runs.len());
        runs[from..end].reverse();
        from = end + 1;
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fonts;

    fn order(text: &str) -> Vec<&str> { in_order(runs(text)).into_iter().map(|r| &text[r.range]).collect() }

    #[test]
    fn runs_go_by_script_and_direction() {
        assert_eq!(order("आर्य कुमार"), ["आर्य कुमार"]);
        assert_eq!(order("Arya आर्य"), ["Arya", " ", "आर्य"]);
        assert_eq!(order("Dr. محمد علي Khan"), ["Dr", ". ", "محمد علي", " ", "Khan"]);
        assert_eq!(order("محمد Ann Lee 12"), ["Ann Lee", " ", "12", " ", "محمد"]);
        assert_eq!(order("a محمد שלום b"), ["a", " ", "שלום", " ", "محمد", " ", "b"]);
        assert_eq!(order(""), Vec::<&str>::new());
    }

    #[test]
    fn letters_join_and_change_places() {
        // On systems without these fonts there is nothing to look at.
        let deva = fonts::first_of("NotoSansDevanagari-Regular.ttf|Nirmala.ttf|Nirmala.ttc|Kohinoor.ttc");
        let glyphs = |font: &[u8], text: &str| shape(font, text).unwrap().0.iter().map(|p| p.glyph).collect::<Vec<_>>();
        if !deva.is_empty() {
            // The sign of a short i is written before its letter, and some letters melt into one.
            let (ka, ki) = (glyphs(&deva, "क"), glyphs(&deva, "कि"));
            assert!(ki.len() == 2 && ki[1] == ka[0], "{ki:?}");
            assert_eq!(glyphs(&deva, "क्ष").len(), 1);
            assert!(shape(&deva, "漢").is_none());
        }
        let arabic = fonts::first_of("NotoNaskhArabic-Regular.ttf|arial.ttf|GeezaPro.ttc");
        if !arabic.is_empty() {
            let (alone, twice) = (glyphs(&arabic, "ه"), glyphs(&arabic, "هه"));
            assert!(twice.len() == 2 && twice[0] != alone[0] && twice[1] != alone[0] && twice[0] != twice[1], "{alone:?} {twice:?}");
        }
    }
}
