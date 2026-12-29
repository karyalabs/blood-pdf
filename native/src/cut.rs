//! Cuts a font program down to the glyphs that are used, as `font/subset.blood` does. Glyphs keep their numbers, so whatever refers to
//! them still holds; the others become empty.
use hayro_font::{Program, standard_name};
use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

pub struct Subset {
    pub bytes: Vec<u8>,
    /// For Type 1, the lengths of the part in the clear and of the encrypted one.
    pub parts: Option<(usize, usize)>,
}

impl Subset {
    /// The entries of the program's stream that say how long its parts are.
    pub fn lengths(&self) -> String {
        match self.parts {
            Some((clear, sealed)) => format!("/Length1 {clear}/Length2 {sealed}/Length3 0"),
            None => format!("/Length1 {}", self.bytes.len()),
        }
    }
}

type Used = BTreeSet<u32>;

const ENDCHAR: u8 = 14;
const EEXEC_KEY: u16 = 55665;
const CHARSTRING_KEY: u16 = 4330;

/// The font program `raw` with only the glyphs `keep` and those they are made of. `mapped` keeps what maps characters to glyphs. `None` when
/// that cannot be done, or the glyphs would not come out the same.
pub fn subset(raw: &[u8], keep: &[u32], mapped: bool) -> Option<Subset> {
    let before = Program::new(Arc::new(raw.to_vec()))?;
    let mut used: Used = keep.iter().copied().chain([0]).collect();
    let made = match raw.get(..4)? {
        [0, 1, 0, 0] | b"true" | b"OTTO" | b"ttcf" => subset_sfnt(raw, &mut used, mapped)?,
        [1, ..] => Subset { bytes: subset_cff(raw, &mut used, &before)?, parts: None },
        _ => return subset_type1(raw, &used, &before),
    };
    let after = Program::new(Arc::new(made.bytes.clone()))?;
    let same = |&g: &u32| before.outline(g) == after.outline(g) && before.advance(g) == after.advance(g);
    used.iter().all(same).then_some(made)
}

/// The big-endian number of `size` bytes at `at`.
fn read(d: &[u8], at: usize, size: usize) -> Option<usize> { Some(d.get(at..at.checked_add(size)?)?.iter().fold(0, |n, b| n << 8 | usize::from(*b))) }

struct Sfnt<'d> {
    file: &'d [u8],
    base: usize,
}

impl<'d> Sfnt<'d> {
    /// The table `tag`, empty when there is none.
    fn table(&self, tag: &str) -> Option<&'d [u8]> {
        let d = self.file;
        for i in 0..read(d, self.base + 4, 2)? {
            let rec = self.base + 12 + i * 16;
            if d.get(rec..rec + 4)? == tag.as_bytes() {
                let (at, len) = (read(d, rec + 8, 4)?, read(d, rec + 12, 4)?);
                // The last table of some files is cut off.
                return d.get(at..at.saturating_add(len).min(d.len()));
            }
        }
        Some(&[])
    }
}

fn subset_sfnt(d: &[u8], used: &mut Used, mapped: bool) -> Option<Subset> {
    let f = Sfnt { file: d, base: if d.starts_with(b"ttcf") { read(d, 12, 4)? } else { 0 } };
    let cff = f.table("CFF ")?;
    let made = if cff.is_empty() { subset_truetype(&f, used, mapped)? } else { subset_opentype(&f, cff, used, mapped)? };
    Some(Subset { bytes: made, parts: None })
}

fn sum(t: &[u8]) -> u32 {
    let word = |c: &[u8]| (0..4).fold(0, |v, k| v << 8 | u32::from(c.get(k).copied().unwrap_or(0)));
    t.chunks(4).fold(0, |s: u32, c| s.wrapping_add(word(c)))
}

/// An sfnt file of these tables, which come in the order of their names.
fn sfnt_of(version: &[u8; 4], tables: &[(&str, Vec<u8>)]) -> Option<Vec<u8>> {
    let n = tables.len();
    let log = n.checked_ilog2()?;
    let range = 16usize << log;
    let mut out = version.to_vec();
    for v in [n, range, log as usize, n * 16 - range] {
        out.extend((v as u16).to_be_bytes());
    }
    let mut at = 12 + n * 16;
    let mut head = None;
    for (tag, t) in tables {
        out.extend(tag.as_bytes());
        for v in [sum(t), u32::try_from(at).ok()?, t.len() as u32] {
            out.extend(v.to_be_bytes());
        }
        if *tag == "head" {
            head = Some(at + 8);
        }
        at += t.len().next_multiple_of(4);
    }
    for (_, t) in tables {
        out.extend(t);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    if let Some(h) = head {
        let all = 0xb1b0_afba_u32.wrapping_sub(sum(&out));
        out.get_mut(h..h + 4)?.copy_from_slice(&all.to_be_bytes());
    }
    Some(out)
}

/// `hmtx` with nothing for the glyphs that are gone.
fn trimmed_metrics(f: &Sfnt<'_>, used: &Used) -> Option<Vec<u8>> {
    let (glyphs, advances) = (read(f.table("maxp")?, 4, 2)?, read(f.table("hhea")?, 34, 2)?);
    let mut out = f.table("hmtx")?.to_vec();
    for g in (0..glyphs).filter(|g| !used.contains(&(*g as u32))) {
        let (at, size) = if g < advances { (g * 4, 4) } else { (advances * 4 + (g - advances) * 2, 2) };
        // The last advance also holds for all glyphs after it.
        if g + 1 != advances {
            out.get_mut(at..at + size).into_iter().for_each(|m| m.fill(0));
        }
    }
    Some(out)
}

fn subset_truetype(f: &Sfnt<'_>, used: &mut Used, mapped: bool) -> Option<Vec<u8>> {
    let count = read(f.table("maxp")?, 4, 2)?;
    let (loca, glyf, wide) = (f.table("loca")?, f.table("glyf")?, read(f.table("head")?, 50, 2)? != 0);
    let end = |g: usize| if wide { read(loca, g * 4, 4) } else { Some(read(loca, g * 2, 2)? * 2) };
    // Places that are out of order or past the end stand for nothing, here as elsewhere.
    let glyph = |g: usize| end(g).zip(end(g + 1)).and_then(|(a, b)| glyf.get(a..b.min(glyf.len()))).unwrap_or(&[]);
    used.retain(|&g| (g as usize) < count);
    let mut todo: Vec<u32> = used.iter().copied().collect();
    while let Some(g) = todo.pop() {
        todo.extend(parts_of(glyph(g as usize))?.into_iter().filter(|p| (*p as usize) < count && used.insert(*p)));
    }
    // Some programs take all that follows for a glyph that ends before it starts.
    let odd = |g: usize| end(g).zip(end(g + 1)).is_none_or(|(a, b)| a > b && a < glyf.len());
    if used.iter().any(|&g| odd(g as usize)) {
        return None;
    }
    let (mut body, mut ends) = (vec![], vec![0]);
    for g in 0..count {
        if used.contains(&(g as u32)) {
            body.extend(glyph(g));
            body.resize(body.len().next_multiple_of(4), 0);
        }
        ends.push(body.len());
    }
    let wide = body.len() > 0x1_fffe;
    let places = ends.iter().flat_map(|&e| if wide { (e as u32).to_be_bytes().to_vec() } else { ((e / 2) as u16).to_be_bytes().to_vec() }).collect();
    let (mut body, mut places) = (Some(body), Some(places));
    let mut tables = vec![];
    for tag in ["cmap", "cvt ", "fpgm", "glyf", "head", "hhea", "hmtx", "loca", "maxp", "post", "prep"] {
        let mut t = match tag {
            "glyf" => body.take()?,
            "loca" => places.take()?,
            "cmap" | "post" if !mapped => continue,
            "hmtx" => trimmed_metrics(f, used)?,
            _ => f.table(tag)?.to_vec(),
        };
        if t.is_empty() && !matches!(tag, "glyf" | "loca") {
            if matches!(tag, "head" | "hhea" | "hmtx" | "maxp") {
                return None;
            }
            continue;
        }
        if tag == "head" {
            t.get_mut(8..12)?.fill(0);
            t.get_mut(50..52)?.copy_from_slice(&[0, wide.into()]);
        }
        tables.push((tag, t));
    }
    sfnt_of(&[0, 1, 0, 0], &tables)
}

/// The glyphs that glyph `d` is put together from.
fn parts_of(d: &[u8]) -> Option<Vec<u32>> {
    let mut out = vec![];
    if d.first().is_none_or(|b| b & 0x80 == 0) {
        return Some(out);
    }
    let mut at = 10;
    loop {
        let flags = read(d, at, 2)?;
        out.push(read(d, at + 2, 2)? as u32);
        at += if flags & 1 != 0 { 8 } else { 6 };
        at += if flags & 8 != 0 { 2 } else if flags & 0x40 != 0 { 4 } else if flags & 0x80 != 0 { 8 } else { 0 };
        if flags & 0x20 == 0 {
            return Some(out);
        }
    }
}

fn subset_opentype(f: &Sfnt<'_>, cff: &[u8], used: &mut Used, mapped: bool) -> Option<Vec<u8>> {
    let program = Program::new(Arc::new(cff.to_vec()))?;
    let mut tables = vec![("CFF ", subset_cff(cff, used, &program)?)];
    // A bare font would do for drawing, but the PDF says which kind of file this is.
    for tag in ["OS/2", "cmap", "head", "hhea", "hmtx", "maxp", "name", "post"] {
        let mut t = f.table(tag)?.to_vec();
        if t.is_empty() || (tag == "cmap" && !mapped) {
            continue;
        }
        if tag == "hmtx" {
            t = trimmed_metrics(f, used).unwrap_or(t);
        }
        if tag == "head" {
            t.get_mut(8..12)?.fill(0);
        }
        tables.push((tag, t));
    }
    sfnt_of(b"OTTO", &tables)
}

/// An INDEX of a CFF font: where its items are, and where it ends.
struct Index {
    count: usize,
    size: usize,
    offsets: usize,
    data: usize,
}

impl Index {
    fn read(d: &[u8], at: usize) -> Option<Self> {
        let count = read(d, at, 2)?;
        let size = if count == 0 { 0 } else { read(d, at + 2, 1)? };
        let offsets = at + 3;
        // Offsets count from the byte before the data.
        Some(Self { count, size, offsets, data: if count == 0 { at + 1 } else { offsets + (count + 1) * size - 1 } })
    }

    fn item(&self, d: &[u8], i: usize) -> Option<(usize, usize)> {
        let edge = |i: usize| Some(self.data + read(d, self.offsets + i * self.size, self.size)?);
        let (from, to) = (edge(i)?, edge(i + 1)?);
        (from > self.data && from <= to && to <= d.len()).then_some((from, to))
    }

    fn end(&self, d: &[u8]) -> Option<usize> { if self.count == 0 { Some(self.data + 1) } else { Some(self.item(d, self.count - 1)?.1) } }
}

/// Where the glyphs of a CFF font are.
fn charstrings(d: &[u8]) -> Option<Index> {
    let names = Index::read(d, read(d, 2, 1)?)?;
    let tops = Index::read(d, names.end(d)?)?;
    let (mut at, to) = tops.item(d, 0)?;
    let mut last = 0;
    while at < to {
        let b = d[at];
        at += 1;
        match b {
            17 => return Index::read(d, usize::try_from(last).ok()?),
            12 => at += 1,
            28 => {
                last = i64::from(read(d, at, 2)? as u16 as i16);
                at += 2;
            }
            29 => {
                last = i64::from(read(d, at, 4)? as u32 as i32);
                at += 4;
            }
            30 => {
                while read(d, at, 1)? & 15 != 15 {
                    at += 1;
                }
                at += 1;
            }
            32..=246 => last = i64::from(b) - 139,
            247..=250 => {
                last = (i64::from(b) - 247) * 256 + read(d, at, 1)? as i64 + 108;
                at += 1;
            }
            251..=254 => {
                last = -(i64::from(b) - 251) * 256 - read(d, at, 1)? as i64 - 108;
                at += 1;
            }
            _ => {}
        }
    }
    None
}

/// Glyphs of a CFF font that are gone become the shortest there is, `endchar`, over the whole room they had. Offsets are all over
/// such a font, and stay right this way; what is left compresses to next to nothing.
fn subset_cff(d: &[u8], used: &mut Used, program: &Program) -> Option<Vec<u8>> {
    let all = charstrings(d)?;
    used.retain(|&g| (g as usize) < all.count);
    for g in used.clone() {
        let (from, to) = all.item(d, g as usize)?;
        used.extend(accented(&d[from..to], false).into_iter().flatten().filter_map(|c| program.named(standard_name(c)?)));
    }
    let mut out = d.to_vec();
    for g in (0..all.count).filter(|g| !used.contains(&(*g as u32))) {
        let (from, to) = all.item(d, g)?;
        out[from..to].fill(ENDCHAR);
    }
    Some(out)
}

/// The codes of the letter and the accent that a glyph is put together from, when it says so in the plain way that all known fonts have. Any
/// other way shows when the glyphs are compared.
fn accented(d: &[u8], type1: bool) -> Option<[u8; 2]> {
    let (mut at, mut last) = (0, vec![]);
    while at < d.len() {
        let b = d[at];
        at += 1;
        let number = match b {
            32..=246 => i64::from(b) - 139,
            247..=250 => (i64::from(b) - 247) * 256 + read(d, at, 1)? as i64 + 108,
            251..=254 => -(i64::from(b) - 251) * 256 - read(d, at, 1)? as i64 - 108,
            28 if !type1 => i64::from(read(d, at, 2)? as u16 as i16),
            255 => i64::from(read(d, at, 4)? as u32 as i32),
            _ => {
                let seac = if type1 { b == 12 && d.get(at) == Some(&6) } else { b == ENDCHAR && last.len() >= 4 };
                if seac {
                    let [.., base, accent] = last[..] else { return None };
                    return Some([u8::try_from(base).ok()?, u8::try_from(accent).ok()?]);
                }
                at += usize::from(b == 12);
                last.clear();
                continue;
            }
        };
        at += match b {
            247..=254 => 1,
            28 => 2,
            255 => 4,
            _ => 0,
        };
        last.push(number);
    }
    None
}

/// Undoes Type 1's encryption, or does it.
fn cipher(d: &[u8], mut key: u16, seal: bool) -> Vec<u8> {
    let one = |&b: &u8| {
        let c = b ^ (key >> 8) as u8;
        key = u16::from(if seal { c } else { b }).wrapping_add(key).wrapping_mul(52845).wrapping_add(22719);
        c
    };
    d.iter().map(one).collect()
}

/// Takes the headers of the segments out of a PFB file.
fn without_segments(mut d: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    while let [0x80, 1 | 2, a, b, c, e, rest @ ..] = d {
        let len = u32::from_le_bytes([*a, *b, *c, *e]) as usize;
        let (part, rest) = rest.split_at(len.min(rest.len()));
        out.extend(part);
        d = rest;
    }
    if out.is_empty() { d.to_vec() } else { out }
}

/// The words of a PostScript program.
struct Words<'d> {
    text: &'d [u8],
    at: usize,
}

impl<'d> Words<'d> {
    /// The next word and where it starts.
    fn next(&mut self) -> Option<(usize, &'d [u8])> {
        let blank = |b: &u8| b.is_ascii_whitespace() || *b == 0;
        let single = |b: &u8| b"[]{}()<>%".contains(b);
        loop {
            self.at += self.text.get(self.at..)?.iter().position(|b| !blank(b))?;
            if self.text[self.at] != b'%' {
                break;
            }
            self.at += self.text[self.at..].iter().position(|b| matches!(b, b'\n' | b'\r'))?;
        }
        let from = self.at;
        let more = self.text[from + 1..].iter().position(|b| blank(b) || single(b) || *b == b'/');
        self.at = if single(&self.text[from]) { from + 1 } else { more.map_or(self.text.len(), |n| from + 1 + n) };
        Some((from, &self.text[from..self.at]))
    }

    fn number(&mut self) -> Option<usize> { count(self.next()?.1) }

    /// The bytes behind a length and the word that reads them.
    fn binary(&mut self) -> Option<&'d [u8]> {
        let len = self.number()?;
        self.next()?;
        let from = self.at + 1;
        self.at = from.checked_add(len)?;
        self.text.get(from..self.at)
    }
}

fn count(word: &[u8]) -> Option<usize> { std::str::from_utf8(word).ok()?.parse().ok() }

fn subset_type1(raw: &[u8], used: &Used, before: &Program) -> Option<Subset> {
    let plain = without_segments(raw);
    let clear = plain.windows(5).position(|w| w == b"eexec")?;
    let sealed = plain[clear + 5..].trim_ascii_start();
    let hex = sealed.get(..4)?.iter().all(u8::is_ascii_hexdigit);
    let text = if hex {
        let digits: Vec<u8> = sealed.iter().filter_map(|b| char::from(*b).to_digit(16)).map(|v| v as u8).collect();
        cipher(&digits.chunks_exact(2).map(|p| p[0] << 4 | p[1]).collect::<Vec<_>>(), EEXEC_KEY, false)
    } else {
        // Only one line end belongs to `eexec`, and what looks like more of them may be the first bytes.
        let after = &plain[clear + 5..];
        let skip = if after.starts_with(b"\r\n") { 2 } else { 1 };
        cipher(after.get(skip..)?, EEXEC_KEY, false)
    };
    let text = text.get(4..)?;
    let mut names: HashSet<Vec<u8>> = used.iter().filter_map(|&g| before.name(g)).map(String::into_bytes).collect();
    names.insert(b".notdef".to_vec());

    // What the encryption hides its start with. The first byte must not look like a digit once encrypted.
    let mut body = vec![0; 4];
    let (mut w, mut begin, mut iv, mut done) = (Words { text, at: 0 }, 0, 4, false);
    let end = loop {
        let Some((_, word)) = w.next() else { break text.len() };
        match word {
            b"closefile" => break w.at,
            b"/lenIV" => iv = w.number()?,
            // An entry of `Subrs`; what it holds must not be taken for words.
            b"dup" => {
                let from = w.at;
                let entry = w.number().and_then(|_| w.number()).is_some() && w.next().is_some_and(|t| !t.1.starts_with(b"/") && count(t.1).is_none());
                w.at = from;
                if entry {
                    w.next()?;
                    w.binary()?;
                }
            }
            b"/CharStrings" if done => return None,
            b"/CharStrings" => {
                done = true;
                let (number, n) = w.next()?;
                count(n)?;
                body.extend(&text[begin..number]);
                let from = w.at;
                // Each glyph goes from its name to the next one's.
                let mut all: Vec<(&[u8], usize, &[u8])> = vec![];
                begin = loop {
                    let (at, word) = w.next()?;
                    if word == b"end" {
                        break at;
                    }
                    if let Some(name) = word.strip_prefix(b"/") {
                        all.push((name, at, w.binary()?));
                    }
                };
                let accents = |d: &[u8]| accented(cipher(d, CHARSTRING_KEY, false).get(iv..)?, true);
                let parts = all.iter().filter(|g| names.contains(g.0)).filter_map(|g| accents(g.2)).flatten();
                let parts: Vec<_> = parts.filter_map(standard_name).map(|n| n.as_bytes().to_vec()).collect();
                names.extend(parts);
                body.extend(all.iter().filter(|g| names.contains(g.0)).count().to_string().as_bytes());
                body.extend(&text[from..all.first()?.1]);
                for (i, g) in all.iter().enumerate().filter(|(_, g)| names.contains(g.0)) {
                    body.extend(&text[g.1..all.get(i + 1).map_or(begin, |n| n.1)]);
                }
            }
            _ => {}
        }
    };
    if !done {
        return None;
    }
    body.extend(&text[begin..end]);
    body.push(b'\n');
    let mut bytes = [&plain[..clear], b"eexec\n"].concat();
    let head = bytes.len();
    bytes.extend(cipher(&body, EEXEC_KEY, true));
    let after = Program::new(Arc::new(bytes.clone()))?;
    // Their numbers shift, so they are compared by name.
    let same = |&g: &u32| before.name(g).is_none_or(|n| after.named(&n).is_some_and(|k| before.outline(g) == after.outline(k)));
    used.iter().all(same).then(|| Subset { parts: Some((head, bytes.len() - head)), bytes })
}

#[cfg(all(test, feature = "data"))]
mod tests {
    use super::*;
    use hayro_interpret::font::StandardFont;

    #[test]
    fn letters_that_are_used_stay_as_they_are() {
        for font in [StandardFont::Helvetica, StandardFont::ZapfDingBats, StandardFont::TimesItalic] {
            let raw = font.get_font_data().0;
            let raw = (*raw).as_ref();
            let whole = Program::new(Arc::new(raw.to_vec())).unwrap();
            let cut = subset(raw, &[5, 9], true).unwrap();
            let less = Program::new(Arc::new(cut.bytes.clone())).unwrap();
            assert_eq!(less.outline(5), whole.outline(5));
            assert!(!whole.outline(20).elements().is_empty() && less.outline(20).elements().is_empty());
            assert!(deflated(&cut.bytes) * 2 < deflated(raw));
        }
        assert!(subset(b"no font at all", &[1], true).is_none());
    }

    fn deflated(d: &[u8]) -> usize { crate::file::deflated(d, 6).len() }

    #[test]
    fn a_type1_font_keeps_the_letters_named() {
        // `.notdef`, `a` and `b`, which draw a line up, across and both ways.
        let glyph = |body: &[u8]| cipher(&[&[0; 4], &[139, 239, 13][..], body, &[9, 14]].concat(), CHARSTRING_KEY, true);
        let mut private = b"\0\0\0\0dup /Private 8 dict dup begin /RD {string currentfile exch readstring pop} def /ND {def} def /lenIV 4 def /Subrs 0 array ND 2 index /CharStrings 3 dict dup begin\n".to_vec();
        for (name, body) in [(".notdef", &[][..]), ("a", &[139, 139, 21, 239, 7, 239, 6]), ("b", &[139, 139, 21, 239, 6, 239, 7])] {
            let code = glyph(body);
            private.extend(format!("/{name} {} RD ", code.len()).as_bytes());
            private.extend(code);
            private.extend(b" ND\n");
        }
        private.extend(b"end end readonly put noaccess put dup /FontName get exch definefont pop mark currentfile closefile\n");
        let mut font = b"%!PS-AdobeFont-1.0: T\n11 dict begin /FontName /T def /FontType 1 def /PaintType 0 def /FontMatrix [0.001 0 0 0.001 0 0] readonly def /Encoding StandardEncoding def /FontBBox {0 0 100 100} readonly def currentdict end\ncurrentfile eexec\n".to_vec();
        font.extend(cipher(&private, EEXEC_KEY, true));
        let whole = Program::new(Arc::new(font.clone())).unwrap();
        let a = whole.named("a").unwrap();
        let cut = subset(&font, &[a], true).unwrap();
        let less = Program::new(Arc::new(cut.bytes)).unwrap();
        assert!(less.named("b").is_none());
        assert_eq!(less.outline(less.named("a").unwrap()), whole.outline(a));
        assert!(!whole.outline(a).elements().is_empty());
    }
}
