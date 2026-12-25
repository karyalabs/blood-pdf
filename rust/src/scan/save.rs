//! Puts the text found in scans into a new file: letters that do not show, over the words in the picture, as other programs that read scans do it.

use std::collections::HashMap;

use super::{breadth, is_backward, wide, Overlay, Rect, ScannedLine};
use crate::{edit::Maker, Document, Error};

/// Which way letters go: to the right, or down or up on a page that lies on its side.
#[derive(Clone, Copy, PartialEq)]
enum Way { Right, Down, Up }

/// The letters used so far, each with the marks on it, by their codes in the font, which count from 1.
#[derive(Default)]
struct Letters {
    codes: HashMap<String, u16>,
    all: Vec<String>,
}

impl Letters {
    fn code(&mut self, letter: &str) -> Option<u16> {
        if let Some(&code) = self.codes.get(letter) { return Some(code); }
        let code = u16::try_from(self.all.len() + 1).ok()?;
        self.all.push(letter.into());
        self.codes.insert(letter.into(), code);
        Some(code)
    }
}

/// Whether `c` is part of the letter before it.
fn clings(c: char) -> bool {
    matches!(c as u32, 0x200c | 0x200d | 0x300..=0x36f | 0x591..=0x5c7 | 0x610..=0x61a | 0x64b..=0x65f | 0x670 | 0x6d6..=0x6ed | 0xfe00..=0xfe0f)
        || (matches!(c as u32, 0x900..=0x1cff) && !c.is_alphanumeric() && !matches!(c, '।' | '॥'))
}

fn letters_of(word: &str) -> Vec<&str> {
    let mut starts: Vec<usize> = word.char_indices().filter(|(i, c)| *i == 0 || !clings(*c)).map(|(i, _)| i).collect();
    starts.push(word.len());
    starts.windows(2).map(|w| &word[w[0]..w[1]]).collect()
}

/// How wide the font says a letter is, in thousandths of its size.
fn width_of(letter: &str) -> f32 { if letter == " " { 250.0 } else { (letter.chars().next().map_or(1.0, breadth) * 500.0).round().max(100.0) } }

/// Which way the words of a line go, when it has more than one.
fn way_of(line: &ScannedLine) -> Option<(f32, f32)> {
    let middle = |r: Rect| ((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0);
    let (first, last) = (line.words.first()?, line.words.last()?);
    let (a, b) = (middle(first.area), middle(last.area));
    (line.words.len() > 1).then_some((b.0 - a.0, b.1 - a.1))
}

/// Writes a word that fills `r`. The blank that follows goes with it, since PDFium passes over single letters that are shown on their own.
fn put(out: &mut String, letters: &mut Letters, text: &[&str], spaced: bool, r: Rect, way: Way) {
    let (w, h) = (r.x1 - r.x0, r.y1 - r.y0);
    let (long, size) = if way == Way::Right { (w, h) } else { (h, w) };
    let whole: f32 = text.iter().map(|l| width_of(l)).sum::<f32>() / 1000.0 * size;
    if !(long > 0.0 && size > 0.0 && whole > 0.0 && long.is_finite() && size.is_finite()) { return; }
    let matrix = match way {
        Way::Right => format!("1 0 0 -1 {:.2} {:.2}", r.x0, r.y1 - size / 5.0),
        Way::Down => format!("0 1 1 0 {:.2} {:.2}", r.x0 + size / 5.0, r.y0),
        Way::Up => format!("0 -1 -1 0 {:.2} {:.2}", r.x1 - size / 5.0, r.y1),
    };
    let codes: String = text.iter().chain(spaced.then_some(&" ")).filter_map(|l| letters.code(l)).map(|c| format!("{c:04x}")).collect();
    *out += &format!("/F {size:.2} Tf {:.2} Tz {matrix} Tm <{codes}> Tj\n", long / whole * 100.0);
}

/// The content for `lines`, whose places are those on the page as the file shows it.
fn content(lines: &[ScannedLine], letters: &mut Letters) -> String {
    let (mut across, mut along) = (0.0, 0.0);
    for (x, y) in lines.iter().filter_map(way_of) { across += x.abs(); along += y; }
    let side = if along > 0.0 { Way::Down } else { Way::Up };
    let on_side = along.abs() > across;
    let mut out = String::from("BT 3 Tr\n");
    for line in lines {
        let way = match way_of(line) {
            Some((x, y)) if y.abs() > x.abs() * 2.0 => if y > 0.0 { Way::Down } else { Way::Up },
            Some(_) => Way::Right,
            None => {
                let (word, r) = line.words.first().map_or((0, Rect { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0 }), |w| (w.text.chars().count(), w.area));
                let long = |a: f32, b: f32| word > 2 && a > b * 1.5;
                if long(r.y1 - r.y0, r.x1 - r.x0) || (on_side && !long(r.x1 - r.x0, r.y1 - r.y0)) { side } else { Way::Right }
            }
        };
        let mut words: Vec<_> = if way == Way::Right { line.leveled() } else { line.words.iter().map(|w| (w.text.as_str(), w.area)).collect() };
        // Files have such lines as they look, from the left.
        let leftward = words.iter().filter(|w| is_backward(w.0)).count() * 2 > words.len();
        if leftward { words.reverse(); }
        for (i, (text, r)) in words.iter().enumerate() {
            let mut parts = letters_of(text);
            if is_backward(text) { parts.reverse(); }
            let joined = |after: &str| text.chars().next_back().is_some_and(wide) && after.chars().next().is_some_and(wide);
            let spaced = words.get(i + 1).is_some_and(|(after, _)| !joined(after));
            put(&mut out, letters, &parts, spaced, *r, way);
        }
    }
    out + "ET"
}

/// A TrueType font whose only glyph is a line there and back, which covers nothing. PDFium takes letters to be as high as their glyph is, and
/// passes over text on its side that has no height.
fn blank_font() -> Vec<u8> {
    let words = |list: &[u16]| list.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<u8>>();
    let mut head = words(&[1, 0, 1, 0, 0, 0, 0x5f0f, 0x3cf5, 0, 1000]);
    head.extend([0; 16]);
    head.extend(words(&[0, (-200i16) as u16, 500, 800, 0, 8, 2, 0, 0]));
    let low = (-200i16) as u16;
    // One outline with its box, its last point, no instructions, three points on it, and the steps between those.
    let mut glyph = words(&[1, 0, low, 500, 800, 2, 0, 0x0101]);
    glyph.push(1);
    glyph.extend(words(&[0, 500, (-500i16) as u16, low, 1000, (-1000i16) as u16]));
    glyph.push(0);
    let half = (glyph.len() / 2) as u16;
    let tables: [(&[u8; 4], Vec<u8>); 6] = [
        (b"glyf", glyph),
        (b"head", head),
        (b"hhea", words(&[1, 0, 800, low, 0, 500, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1])),
        (b"hmtx", words(&[500, 0])),
        (b"loca", words(&[0, half])),
        (b"maxp", words(&[1, 0, 1, 3, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0])),
    ];
    let mut out = words(&[1, 0, 6, 64, 2, 32]);
    let mut body = Vec::new();
    for (name, table) in &tables {
        let sum = table.chunks(4).fold(0u32, |s, c| s.wrapping_add(c.iter().enumerate().map(|(i, b)| u32::from(*b) << (24 - 8 * i)).sum()));
        out.extend(*name);
        for v in [sum, (12 + 6 * 16 + body.len()) as u32, table.len() as u32] { out.extend(v.to_be_bytes()); }
        body.extend(table);
        body.resize(body.len().next_multiple_of(4), 0);
    }
    out.extend(body);
    out
}

/// Writes the font of `letters` and answers its number.
fn font(new: &Maker, letters: &Letters) -> Result<i64, Error> {
    let mut map = String::from("/CIDInit/ProcSet findresource begin 12 dict begin begincmap/CMapName/Adobe-Identity-UCS def/CMapType 2 def\n1 begincodespacerange<0000><ffff>endcodespacerange\n");
    for (i, some) in letters.all.chunks(100).enumerate() {
        map += &format!("{} beginbfchar\n", some.len());
        for (k, letter) in some.iter().enumerate() {
            let text: String = letter.encode_utf16().map(|u| format!("{u:04x}")).collect();
            map += &format!("<{:04x}><{text}>\n", i * 100 + k + 1);
        }
        map += "endbfchar\n";
    }
    map += "endcmap end end";
    let map = new.stream("", map.as_bytes())?;
    let blank = blank_font();
    let file = new.stream(&format!("/Length1 {}", blank.len()), &blank)?;
    // Every code stands for the blank glyph.
    let glyphs = new.stream("", &vec![0; (letters.all.len() + 1) * 2])?;
    let about = new.object("<</Type/FontDescriptor/FontName/Unseen/Flags 4/FontBBox[0 -200 1000 800]/ItalicAngle 0/Ascent 800/Descent -200/CapHeight 700/StemV 80\
        /FontFile2 ", file, ">>")?;
    let widths: String = letters.all.iter().map(|l| format!("{} ", width_of(l))).collect();
    let letters = new.object(&format!("<</Type/Font/Subtype/CIDFontType2/BaseFont/Unseen/CIDSystemInfo<</Registry(Adobe)/Ordering(Identity)/Supplement 0>>/DW 500/W[1[{widths}]]\
        /CIDToGIDMap {glyphs} 0 R/FontDescriptor "), about, ">>")?;
    new.object(&format!("<</Type/Font/Subtype/Type0/BaseFont/Unseen/Encoding/Identity-H/ToUnicode {map} 0 R/DescendantFonts["), letters, "]>>")
}

/// Has the pages of `doc` that are taken next bring the text that was found in them.
pub(crate) fn put_in(new: &Maker, doc: &Document, scans: &dyn Overlay) -> Result<(), Error> {
    let mut letters = Letters::default();
    let pages: Vec<(usize, String)> = (0..doc.page_count()).filter_map(|p| Some((p, content(&scans.lines(p).filter(|l| !l.is_empty())?, &mut letters)))).collect();
    if letters.all.is_empty() { return Ok(()); }
    let font = font(new, &letters)?;
    for (page, body) in pages { new.put_on(page, 0, body.as_bytes(), &format!("/Font<</F {font} 0 R>>"))?; }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{tests::{line, scan}, ScannedWord};
    use super::*;
    use crate::NewFile;

    fn kept(doc: &Document) -> Document { Document::open(NewFile::new().all(doc).scanned_text(doc).save().unwrap()).unwrap() }

    #[test]
    fn the_text_is_in_the_file_where_it_was_found() {
        let doc = scan("");
        let lines = vec![
            line(true, 10.0, &[("Read", 10.0, 30.0), ("me", 35.0, 45.0), ("now", 50.0, 70.0)]), line(true, 40.0, &[("\u{4f60}\u{1f600}", 10.0, 30.0), ("\u{597d}", 30.0, 40.0)]),
            // Written from the right.
            line(true, 60.0, &[("\u{5e9}\u{5dc}\u{5d5}\u{5dd}", 60.0, 80.0), ("\u{5dc}\u{5db}", 40.0, 55.0)]), line(true, 80.0, &[("\u{939}\u{93f}\u{928}\u{94d}\u{926}\u{940}", 10.0, 40.0)]),
        ];
        // It was turned while it was read, and turned back since.
        doc.set_scanned_text(0, Some(lines)).unwrap();
        doc.turn_view(1);
        let before = doc.render(0, 1.0).unwrap();
        let out = kept(&doc);
        assert_eq!(out.text(0).unwrap().text.split_whitespace().collect::<Vec<_>>(), doc.text(0).unwrap().text.split_whitespace().collect::<Vec<_>>());
        assert!(!out.has_scanned_text(0));
        out.turn_view(1);
        assert_eq!(out.render(0, 1.0).unwrap().rgba, before.rgba);
        for word in ["me", "now", "\u{597d}"] {
            let place = |d: &Document| { let t = d.text(0).unwrap(); let at = t.find(word)[0].clone(); t.rects(at)[0] };
            let (a, b) = (place(&out), place(&doc));
            assert!([(a.x0, b.x0), (a.x1, b.x1), (a.y0, b.y0), (a.y1, b.y1)].iter().all(|(a, b)| (a - b).abs() < 2.5), "{word}: {a:?} {b:?}");
        }
        // A page without any stays as it is.
        assert!(kept(&scan("")).text(0).unwrap().text.is_empty());
    }

    #[test]
    fn a_page_on_its_side_has_its_letters_on_their_side() {
        let doc = scan("");
        let word = |text: &str, y0, y1| ScannedWord { text: text.into(), area: Rect { x0: 20.0, y0, x1: 30.0, y1 } };
        doc.set_scanned_text(0, Some(vec![ScannedLine { begins: true, words: vec![word("upward", 50.0, 90.0), word("line", 20.0, 45.0)] }])).unwrap();
        let text = kept(&doc).text(0).unwrap();
        assert_eq!(text.text.trim(), "upward line");
        let r = text.rects(text.find("line")[0].clone())[0];
        assert!((r.y0 - 20.0).abs() < 1.0 && (r.y1 - 45.0).abs() < 1.0 && (r.x0 - 20.0).abs() < 2.5 && (r.x1 - 30.0).abs() < 2.5, "{r:?}");
    }
}
