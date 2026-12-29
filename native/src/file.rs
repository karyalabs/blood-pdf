//! Reading entries of a file's objects, and writing a changed file: the original byte for byte, then the objects that changed and a table
//! that points to them, as `render/save.blood` does. So nothing else in the file can suffer.
use crate::seal::Seal;
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::crypto::md5;
use hayro_interpret::hayro_syntax::object::{Array, Dict, MaybeRef, Name, Number, ObjRef, Object, ObjectIdentifier, String as PdfString};
use hayro_interpret::kurbo::Rect;
use std::collections::BTreeMap;

/// Why a change was not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditError {
    /// Something in it is nested too deep or too large to go through.
    TooLarge,
    /// The field or annotation takes no such change, or is not there.
    Refused,
    /// The document has no page with that number.
    NoSuchPage,
    /// The file is too damaged to change.
    Damaged,
    /// The system gave no random numbers, which encryption needs.
    NoRandom,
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

/// Writes a string as it is, for what gets compressed.
pub fn put_literal(out: &mut Vec<u8>, s: &[u8]) {
    out.push(b'(');
    for &b in s {
        match b {
            b'\r' => out.extend(b"\\r"),
            b'(' | b')' | b'\\' => out.extend([b'\\', b]),
            _ => out.push(b),
        }
    }
    out.push(b')');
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

#[derive(Clone)]
enum Body<'a> {
    Dict { base: Option<Dict<'a>>, entries: Entries },
    /// Entries of the dictionary, and the data.
    Stream(Vec<u8>, Vec<u8>),
}

/// Objects to add to the end of a file. Everything is given in the clear, also for an encrypted file.
#[derive(Clone)]
pub struct Update<'a> {
    pdf: &'a Pdf,
    objects: BTreeMap<u32, (i32, Body<'a>)>,
    next: u32,
    trailer: Dict<'a>,
}

/// The highest number an object can have.
const LAST_NUMBER: u32 = 8_388_607;

impl<'a> Update<'a> {
    pub fn new(pdf: &'a Pdf) -> Self {
        let trailer = pdf.xref().trailer().unwrap_or_default();
        let next = number(&trailer, "Size").unwrap_or(1.0).clamp(1.0, f64::from(LAST_NUMBER)) as u32;
        Self { pdf, objects: BTreeMap::new(), next, trailer }
    }

    pub fn is_empty(&self) -> bool { self.objects.is_empty() }

    /// The document's title, as its properties have it.
    pub fn title(&self) -> String { self.trailer.get::<Dict<'_>>("Info").and_then(|d| text(&d, "Title")).unwrap_or_default() }

    /// The number for a new object: one that nothing has, whatever the file says its size is.
    pub fn new_number(&mut self) -> u32 {
        self.next = self.free(self.next) + 1;
        self.next - 1
    }

    fn free(&self, from: u32) -> u32 {
        (from..).find(|&n| self.pdf.xref().get::<Object<'_>>(ObjectIdentifier::new(n, 0)).is_none()).unwrap_or(from)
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

    /// The file with everything that was added. When its own tables are damaged, the new one lists all of its objects.
    pub fn file(&self) -> Result<Vec<u8>, EditError> {
        let mut seal = self.pdf.xref().decryptor().map(|d| Seal::new(d.clone()).ok_or(EditError::NoRandom)).transpose()?;
        let data: &[u8] = self.pdf.data().as_ref();
        let last = last_table(data).filter(|_| !self.pdf.xref().is_repaired());
        // Some programs count from the header when something is before it.
        let skip = if last.is_some() { 0 } else { data.iter().take(1024).collect::<Vec<_>>().windows(5).position(|w| w == [&b'%', &b'P', &b'D', &b'F', &b'-']).unwrap_or(0) };
        let mut out = data[skip..].to_vec();
        let mut table = Table::new();
        if last.is_none() {
            // Newer objects come after older ones.
            let mut places = self.pdf.xref().places();
            places.sort_by_key(|p| (p.2.is_none(), p.1));
            for (id, at, index) in places.into_iter().filter(|p| p.0.obj_number <= LAST_NUMBER) {
                let row = match index {
                    Some(index) => (2, at, index),
                    None => (1, at.saturating_sub(skip), id.gen_number.clamp(0, 65535) as u32),
                };
                table.insert(id.obj_number, row);
            }
            // An object that is cut off would go on into what is added.
            let rfind = |what: &[u8]| out.windows(what.len()).rposition(|w| w == what);
            if rfind(b" obj") > rfind(b"endobj") {
                out.extend(b"\nendstream\nendobj");
            }
        }
        let old = out.len();
        out.push(b'\n');
        for (num, (generation, body)) in &self.objects {
            table.insert(*num, (1, out.len(), *generation as u32));
            let id = ObjectIdentifier::new(*num, *generation);
            out.extend(format!("{num} {generation} obj\n").as_bytes());
            match body {
                Body::Dict { base, entries } => match &mut seal {
                    None => put_dict(&mut out, base.as_ref(), entries, 0),
                    Some(seal) => {
                        let mut clear = vec![];
                        put_dict(&mut clear, base.as_ref(), entries, 0);
                        seal.text(&mut out, id, &clear);
                    }
                },
                Body::Stream(head, data) => put_stream(&mut out, seal.as_mut(), id, head, data.clone()),
            }
            out.extend(b"\nendobj\n");
        }
        let start = out.len();
        let root = self.pdf.xref().root_id();
        let mut more = format!("/Root {} {} R", root.obj_number, root.gen_number).into_bytes();
        if let Some((before, _)) = last {
            more.extend(format!("/Prev {before}").as_bytes());
        }
        if let Some(info) = self.trailer.get_ref("Info") {
            more.extend(format!("/Info {} {} R", info.obj_number, info.gen_number).as_bytes());
        }
        if let (Some(lock), true) = (self.trailer.get_raw::<Object<'_>>("Encrypt"), seal.is_some()) {
            more.extend(b"/Encrypt ");
            put_value(&mut more, &lock, 0);
        }
        if let Some(first) = file_id(&self.trailer) {
            put_ids(&mut more, &first, &out[old..]);
        }
        let last_number = table.last_key_value().map_or(0, |t| *t.0);
        if last.is_none_or(|l| l.1) {
            let own = self.free(self.next.max(last_number + 1));
            table.insert(own, (1, start, 0));
            put_table(&mut out, own, &table, &more);
        } else {
            out.extend(b"xref\n");
            table.iter().for_each(|(num, (_, at, generation))| out.extend(format!("{num} 1\n{at:010} {generation:05} n \n").as_bytes()));
            out.extend(format!("trailer\n<</Size {}", self.next.max(last_number + 1)).as_bytes());
            out.extend(more);
            out.extend(b">>\n");
        }
        out.extend(format!("startxref\n{start}\n%%EOF\n").as_bytes());
        Ok(out)
    }
}

/// Where objects are, by their number: 1 with an offset and a generation, or 2 with an object stream and the place in there.
pub type Table = BTreeMap<u32, (u8, usize, u32)>;

/// Writes a stream's dictionary and data, encrypted if there is something to do that with.
pub fn put_stream(out: &mut Vec<u8>, seal: Option<&mut Seal>, id: ObjectIdentifier, head: &[u8], data: Vec<u8>) {
    out.extend(b"<<");
    let data = match seal {
        None => {
            out.extend(head);
            data
        }
        Some(seal) => {
            seal.text(out, id, head);
            if seal.leaves(head) && !crate::seal::has(head, b"/Filter") {
                // Not every program knows by itself that this one is in the clear.
                out.extend(b"/Filter/Crypt");
            }
            seal.stream(id, head, data)
        }
    };
    out.extend(format!("/Length {}>>\nstream\n", data.len()).as_bytes());
    out.extend(data);
    out.extend(b"\nendstream");
}

/// Writes the table as stream `own`, with `more` entries in its dictionary.
pub fn put_table(out: &mut Vec<u8>, own: u32, table: &Table, more: &[u8]) {
    let mut rows = Vec::with_capacity(table.len() * 10);
    let mut above = [0u8; 9];
    // Runs of numbers that follow each other.
    let mut index: Vec<(u32, u32)> = vec![];
    for (&num, &(kind, at, rest)) in table {
        match index.last_mut() {
            Some((from, count)) if *from + *count == num => *count += 1,
            _ => index.push((num, 1)),
        }
        let (a, b) = ((at as u32).to_be_bytes(), rest.to_be_bytes());
        let row = [kind, a[0], a[1], a[2], a[3], b[0], b[1], b[2], b[3]];
        // Lines that look alike compress better as the difference from the one above.
        rows.push(2);
        rows.extend(row.iter().zip(above).map(|(v, a)| v.wrapping_sub(a)));
        above = row;
    }
    let data = deflated(&rows, 6);
    out.extend(format!("{own} 0 obj\n<</Type/XRef/Size {}/W[1 4 4]/Filter/FlateDecode/DecodeParms<</Predictor 12/Columns 9>>/Index[", own + 1).as_bytes());
    index.iter().for_each(|(from, count)| out.extend(format!("{from} {count} ").as_bytes()));
    out.push(b']');
    out.extend(more);
    out.extend(format!("/Length {}>>\nstream\n", data.len()).as_bytes());
    out.extend(data);
    out.extend(b"\nendstream\nendobj\n");
}

pub fn deflated(data: &[u8], level: u8) -> Vec<u8> { miniz_oxide::deflate::compress_to_vec_zlib(data, level) }

/// The part of a file's identifier that stays when it changes.
pub fn file_id(trailer: &Dict<'_>) -> Option<Vec<u8>> {
    trailer.get::<Array<'_>>("ID")?.iter::<PdfString<'_>>().next().map(|s| s.as_bytes().to_vec())
}

/// Writes a file's identifier: the part that stays, and one made of what is `new`.
pub fn put_ids(out: &mut Vec<u8>, first: &[u8], new: &[u8]) {
    out.extend(b"/ID[<");
    put_hex(out, first);
    out.extend(b"><");
    put_hex(out, &md5::calculate(new));
    out.extend(b">]");
}

/// Where the last table is, and whether it is a stream.
fn last_table(data: &[u8]) -> Option<(usize, bool)> {
    let at = data.windows(9).rposition(|w| w == b"startxref")? + 9;
    let digits: String = data[at..].iter().skip_while(|c| c.is_ascii_whitespace()).take_while(|c| c.is_ascii_digit()).map(|&c| char::from(c)).collect();
    let before = digits.parse::<usize>().ok()?;
    let rest = data.get(before..)?;
    Some((before, !rest[rest.iter().position(|c| !c.is_ascii_whitespace())?..].starts_with(b"xref")))
}

/// The document's properties, unless the end of the file is damaged.
pub fn info_dict(pdf: &Pdf) -> Option<Dict<'_>> { follow(pdf, pdf.xref().trailer()?.get_ref("Info")?) }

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
