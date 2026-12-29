//! Reading entries of a file's objects, and writing a changed file: the original byte for byte, then the objects that changed and a table
//! that points to them, as `render/save.blood` does. So nothing else in the file can suffer.
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::object::{Array, Dict, FromBytes, MaybeRef, Name, Number, ObjRef, Object, ObjectIdentifier, String as PdfString};
use hayro_interpret::kurbo::Rect;
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};

/// Why a change was not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditError {
    /// The field or annotation takes no such change, or is not there.
    Refused,
    /// The file is encrypted, and this cannot encrypt what it adds.
    Encrypted,
    /// The end of the file is damaged, so there is nothing sound to add to.
    Damaged,
}

/// How deep values may nest.
const DEPTH: usize = 64;
/// Numbers read at most from a list of points.
pub const MAX_POINTS: usize = 200_000;

pub fn number(d: &Dict<'_>, key: &str) -> Option<f64> { d.get::<Number>(key).map(|n| n.as_f64()) }

pub fn numbers_in(list: &Array<'_>, most: usize) -> Vec<f64> {
    list.iter::<Object<'_>>().take(most).map(|o| o.into_number().map_or(0.0, |n| n.as_f64())).collect()
}

pub fn numbers(d: &Dict<'_>, key: &str, most: usize) -> Option<Vec<f64>> { Some(numbers_in(&d.get::<Array<'_>>(key)?, most)) }

pub fn name(d: &Dict<'_>, key: &str) -> Vec<u8> { d.get::<Name<'_>>(key).map_or(vec![], |n| n.to_vec()) }

pub fn text(d: &Dict<'_>, key: &str) -> Option<String> { d.get::<PdfString<'_>>(key).map(|s| words(s.as_bytes())) }

/// Text on one line.
pub fn line(d: &Dict<'_>, key: &str) -> String { one_line(&text(d, key).unwrap_or_default()) }

pub fn one_line(s: &str) -> String { s.replace(|c| c < ' ', " ").trim().to_owned() }

/// The box between two opposite corners, unless it is empty.
pub fn sound_box(d: &Dict<'_>, key: &str) -> Option<Rect> {
    let v = numbers(d, key, 4)?;
    let [x0, y0, x1, y1] = v[..] else { return None };
    let r = Rect::new(x0, y0, x1, y1).abs();
    (r.is_finite() && r.width() > 0.0 && r.height() > 0.0).then_some(r)
}

/// What a text string says, in any of its three encodings.
pub fn words(b: &[u8]) -> String {
    let wide = |unit: fn([u8; 2]) -> u16| {
        let mut coded = false;
        let units = b[2..].chunks_exact(2).map(|p| unit([p[0], p[1]])).filter(|&c| {
            // Between two of these is the name of a language.
            coded ^= c == 0x1b;
            !(coded || c == 0x1b || c == 0)
        });
        char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect()
    };
    if b.starts_with(&[0xfe, 0xff]) {
        return wide(u16::from_be_bytes);
    }
    if b.starts_with(&[0xff, 0xfe]) {
        return wide(u16::from_le_bytes);
    }
    if let Some(s) = b.strip_prefix(&[0xef, 0xbb, 0xbf]).and_then(|s| std::str::from_utf8(s).ok()) {
        return s.replace('\0', "");
    }
    b.iter().filter(|&&c| c != 0).map(|&c| doc_char(c)).collect()
}

/// PDFDocEncoding, which is Latin-1 but for these.
const LOW: [char; 8] = ['˘', 'ˇ', 'ˆ', '˙', '˝', '˛', '˚', '˜'];
const HIGH: [char; 33] = [
    '•', '†', '‡', '…', '—', '–', 'ƒ', '⁄', '‹', '›', '−', '‰', '„', '“', '”', '‘', '’', '‚', '™', 'ﬁ', 'ﬂ', 'Ł', 'Œ', 'Š', 'Ÿ', 'Ž', 'ı', 'ł', 'œ', 'š',
    'ž', '\u{9f}', '€',
];

fn doc_char(c: u8) -> char {
    match c {
        0x18..=0x1f => LOW[usize::from(c - 0x18)],
        0x80..=0xa0 => HIGH[usize::from(c - 0x80)],
        _ => char::from(c),
    }
}

/// Bytes meant as ASCII or UTF-8, such as a name; as Latin-1 when they are neither.
pub fn plain(b: Vec<u8>) -> String { String::from_utf8(b).unwrap_or_else(|e| e.as_bytes().iter().map(|&c| char::from(c)).collect()) }

/// Text with one character for each line end.
pub fn even_lines(s: &str) -> String { s.replace("\r\n", "\n").replace(['\r', '\u{2028}', '\u{2029}'], "\n") }

pub fn put_hex(out: &mut Vec<u8>, bytes: &[u8]) {
    for b in bytes {
        out.extend(format!("{b:02x}").as_bytes());
    }
}

/// Writes text: a byte for each character where that says it, else UTF-16.
pub fn put_text(out: &mut Vec<u8>, s: &str) {
    let plain = s.chars().all(|c| matches!(c, '\n' | ' '..='~' | '\u{a1}'..='\u{ff}')) && s.chars().next().is_none_or(|c| c < '\u{ef}');
    let s = s.replace('\n', "\r");
    out.push(b'<');
    if plain {
        s.chars().for_each(|c| put_hex(out, &[c as u8]));
    } else {
        put_hex(out, &[0xfe, 0xff]);
        s.encode_utf16().for_each(|u| put_hex(out, &u.to_be_bytes()));
    }
    out.push(b'>');
}

pub fn put_name(out: &mut Vec<u8>, name: &[u8]) {
    out.push(b'/');
    for &b in name {
        if b <= 32 || b > 126 || b"#()<>[]{}/%".contains(&b) {
            out.push(b'#');
            put_hex(out, &[b]);
        } else {
            out.push(b);
        }
    }
}

pub fn put_value(out: &mut Vec<u8>, v: &MaybeRef<Object<'_>>, depth: usize) {
    match v {
        MaybeRef::Ref(r) => out.extend(format!("{} {} R", r.obj_number, r.gen_number).as_bytes()),
        MaybeRef::NotRef(o) => put_object(out, o, depth),
    }
}

fn put_object(out: &mut Vec<u8>, o: &Object<'_>, depth: usize) {
    match o {
        Object::Boolean(b) => out.extend(b.to_string().as_bytes()),
        Object::Number(n) => out.extend(n.as_f64().to_string().as_bytes()),
        Object::String(s) => {
            out.push(b'<');
            put_hex(out, s.as_bytes());
            out.push(b'>');
        }
        Object::Name(n) => put_name(out, n),
        Object::Dict(d) if depth < DEPTH => put_dict(out, Some(d), &[], depth + 1),
        Object::Array(a) if depth < DEPTH => {
            out.push(b'[');
            for v in a.raw_iter() {
                put_value(out, &v, depth + 1);
                out.push(b' ');
            }
            out.push(b']');
        }
        _ => out.extend(b"null"),
    }
}

/// Entries to put in a dictionary; `None` takes one out.
pub type Entries = Vec<(&'static str, Option<Vec<u8>>)>;

/// Puts an entry in `entries` in place of an older one.
pub fn set(entries: &mut Entries, key: &'static str, value: Option<Vec<u8>>) {
    entries.retain(|e| e.0 != key);
    entries.push((key, value));
}

/// Writes `base` with `entries` in place of its own.
pub fn put_dict(out: &mut Vec<u8>, base: Option<&Dict<'_>>, entries: &[(&'static str, Option<Vec<u8>>)], depth: usize) {
    out.extend(b"<<");
    for (key, v) in base.iter().flat_map(|d| d.entries()) {
        if entries.iter().any(|e| e.0.as_bytes() == &key[..]) {
            continue;
        }
        put_name(out, &key);
        out.push(b' ');
        put_value(out, &v, depth);
    }
    for (key, v) in entries {
        if let Some(v) = v {
            put_name(out, key.as_bytes());
            out.push(b' ');
            out.extend(v);
        }
    }
    out.extend(b">>");
}

enum Body<'a> {
    Dict { base: Option<Dict<'a>>, entries: Entries },
    /// Entries of the dictionary, and the data.
    Stream(Vec<u8>, Vec<u8>),
}

/// Objects to add to the end of a file.
pub struct Update<'a> {
    pdf: &'a Pdf,
    objects: BTreeMap<u32, (i32, Body<'a>)>,
    next: u32,
    /// Where the original's last table is, whether it is a stream, and its trailer.
    before: usize,
    streams: bool,
    trailer: Dict<'a>,
}

impl<'a> Update<'a> {
    pub fn new(pdf: &'a Pdf) -> Result<Self, EditError> {
        let data: &[u8] = pdf.data().as_ref();
        let (before, streams, trailer) = last_table(data).ok_or(EditError::Damaged)?;
        if trailer.contains_key("Encrypt") {
            return Err(EditError::Encrypted);
        }
        let next = number(&trailer, "Size").unwrap_or(1.0).clamp(1.0, 8_388_607.0) as u32;
        Ok(Self { pdf, objects: BTreeMap::new(), next, before, streams, trailer })
    }

    pub fn is_empty(&self) -> bool { self.objects.is_empty() }

    /// The document's title, as its properties have it.
    pub fn title(&self) -> String { self.trailer.get::<Dict<'_>>("Info").and_then(|d| text(&d, "Title")).unwrap_or_default() }

    /// The number for a new object: one that nothing has, whatever the file says its size is.
    pub fn new_number(&mut self) -> u32 {
        while self.pdf.xref().get::<Object<'_>>(ObjectIdentifier::new(self.next, 0)).is_some() {
            self.next += 1;
        }
        self.next += 1;
        self.next - 1
    }

    /// The changes to object `num`, which is `base` in the file.
    pub fn entries(&mut self, num: u32, generation: i32, base: Option<Dict<'a>>) -> &mut Entries {
        let (_, body) = self.objects.entry(num).or_insert_with(|| (generation, Body::Dict { base: None, entries: vec![] }));
        if let Body::Stream(..) = body {
            *body = Body::Dict { base: None, entries: vec![] };
        }
        let Body::Dict { base: had, entries } = body else { unreachable!() };
        if base.is_some() {
            *had = base;
        }
        entries
    }

    pub fn add_stream(&mut self, head: Vec<u8>, data: Vec<u8>) -> u32 {
        let n = self.new_number();
        self.objects.insert(n, (0, Body::Stream(head, data)));
        n
    }

    pub fn generation(&self, num: u32) -> i32 { self.objects.get(&num).map_or(0, |o| o.0) }

    pub fn forget(&mut self, num: u32) { self.objects.remove(&num); }

    /// The file with everything that was added.
    pub fn file(&self) -> Vec<u8> {
        let mut out = self.pdf.data().as_ref().to_vec();
        let mut table = vec![];
        out.push(b'\n');
        for (num, (generation, body)) in &self.objects {
            table.push((*num, *generation, out.len()));
            out.extend(format!("{num} {generation} obj\n").as_bytes());
            match body {
                Body::Dict { base, entries } => put_dict(&mut out, base.as_ref(), entries, 0),
                Body::Stream(head, data) => {
                    out.extend(b"<<");
                    out.extend(head);
                    out.extend(format!("/Length {}>>\nstream\n", data.len()).as_bytes());
                    out.extend(data);
                    out.extend(b"\nendstream");
                }
            }
            out.extend(b"\nendobj\n");
        }
        let start = out.len();
        let root = self.pdf.xref().root_id();
        let mut more = format!("/Root {} {} R/Prev {}", root.obj_number, root.gen_number, self.before).into_bytes();
        if let Some(info) = self.trailer.get_ref("Info") {
            more.extend(format!("/Info {} {} R", info.obj_number, info.gen_number).as_bytes());
        }
        if let Some(first) = self.trailer.get::<Array<'_>>("ID").and_then(|ids| ids.iter::<PdfString<'_>>().next()) {
            more.extend(b"/ID[<");
            put_hex(&mut more, first.as_bytes());
            more.extend(b"><");
            for half in 0..2u8 {
                let mut h = DefaultHasher::new();
                (half, &out[self.pdf.data().as_ref().len()..]).hash(&mut h);
                put_hex(&mut more, &h.finish().to_be_bytes());
            }
            more.extend(b">]");
        }
        if self.streams {
            let own = self.next;
            table.push((own, 0, start));
            table.sort_unstable();
            out.extend(format!("{own} 0 obj\n<</Type/XRef/Size {}/W[1 4 2]/Length {}/Index[", own + 1, table.len() * 7).as_bytes());
            table.iter().for_each(|t| out.extend(format!("{} 1 ", t.0).as_bytes()));
            out.push(b']');
            out.extend(more);
            out.extend(b">>\nstream\n");
            for (_, generation, at) in table {
                out.push(1);
                out.extend((at as u32).to_be_bytes());
                out.extend((generation as u16).to_be_bytes());
            }
            out.extend(b"\nendstream\nendobj\n");
        } else {
            out.extend(b"xref\n");
            table.iter().for_each(|(num, generation, at)| out.extend(format!("{num} 1\n{at:010} {generation:05} n \n").as_bytes()));
            out.extend(format!("trailer\n<</Size {}", self.next).as_bytes());
            out.extend(more);
            out.extend(b">>\n");
        }
        out.extend(format!("startxref\n{start}\n%%EOF\n").as_bytes());
        out
    }
}

fn find(data: &[u8], what: &[u8]) -> Option<usize> { data.windows(what.len()).position(|w| w == what) }

/// Where the last table is, whether it is a stream, and the trailer with it.
fn last_table(data: &[u8]) -> Option<(usize, bool, Dict<'_>)> {
    let from = data.len().saturating_sub(4096);
    let at = from + data[from..].windows(9).rposition(|w| w == b"startxref")? + 9;
    let digits: String = data[at..].iter().skip_while(|c| c.is_ascii_whitespace()).take_while(|c| c.is_ascii_digit()).map(|&c| char::from(c)).collect();
    let before = digits.parse::<usize>().ok()?;
    let rest = data.get(before..)?;
    let rest = &rest[rest.iter().position(|c| !c.is_ascii_whitespace())?..];
    let streams = !rest.starts_with(b"xref");
    let dict_at = if streams { find(&rest[..rest.len().min(40)], b"obj")? + 3 } else { find(rest, b"trailer")? + 7 };
    let skip = rest[dict_at..].iter().position(|c| !c.is_ascii_whitespace())?;
    let trailer = Dict::from_bytes(&rest[dict_at + skip..])?;
    trailer.contains_key("Root").then_some((before, streams, trailer))
}

/// The document's properties, unless the end of the file is damaged.
pub fn info_dict(pdf: &Pdf) -> Option<Dict<'_>> { follow(pdf, last_table(pdf.data().as_ref())?.2.get_ref("Info")?) }

/// The dictionary `r` refers to.
pub fn follow<'a>(pdf: &'a Pdf, r: ObjRef) -> Option<Dict<'a>> { pdf.xref().get::<Dict<'a>>(r.into()) }

/// The items of a list that are dictionaries, with their numbers when they are objects of their own.
pub fn dicts_in<'a>(pdf: &'a Pdf, list: &Array<'a>) -> Vec<(Option<ObjRef>, Dict<'a>)> {
    let each = |v| match v {
        MaybeRef::Ref(r) => Some((Some(r), follow(pdf, r)?)),
        MaybeRef::NotRef(o) => Some((None, Object::into_dict(o)?)),
    };
    list.raw_iter().filter_map(each).collect()
}
