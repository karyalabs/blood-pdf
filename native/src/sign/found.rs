//! The signatures in a file as [`super::check`] needs them: what each covers, and what was done to the document after it. Nothing here
//! knows about keys.
use super::cms::Proofs;
use crate::file::{line, name};
use crate::form::field_type;
use hayro_interpret::hayro_syntax::object::{Array, Dict, MaybeRef, ObjRef, Object, Stream, String as PdfString};
use hayro_interpret::hayro_syntax::{Pdf, PdfData};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ops::Range;
use std::sync::Arc;

/// What was added to a file after a signature, the gravest of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Later {
    Nothing,
    /// Data that helps check signatures later, and nothing that shows.
    Proofs,
    /// More signatures.
    Signatures,
    /// Form fields were filled in.
    Fields,
    /// Notes and other marks on pages.
    Notes,
    /// Anything else, such as what is on a page.
    Content,
    /// It could not be compared.
    Unknown,
}

/// A signature field.
pub struct Place<'a> {
    pub dict: Dict<'a>,
    pub name: String,
    pub at: Option<ObjRef>,
}

/// A signature field that is signed.
pub struct Found {
    pub name: String,
    /// How the signature is written: the `SubFilter`.
    pub format: String,
    /// The two parts of the file that are signed.
    pub parts: [Range<usize>; 2],
    /// Whether these are all of the file up to where the second ends, apart from the signature itself.
    pub covers: bool,
    pub contents: Vec<u8>,
    /// The signer's certificate, in the oldest format only.
    pub cert: Vec<u8>,
    /// What the file says about it. The signature covers this too, but it is only what the signer says.
    pub reason: String,
    pub location: String,
    /// As a PDF writes it, such as `D:20240531093000+02'00'`.
    pub time: String,
    /// Whether it certifies the document, and then what may still be done: 1 nothing, 2 filling in forms, 3 also notes. Otherwise 0.
    pub permits: u8,
    /// Whether it locks some fields of the form.
    pub locks: bool,
    pub later: Later,
}

const MAX_FIELDS: usize = 100_000;

type Value<'a> = MaybeRef<Object<'a>>;

pub fn root(pdf: &Pdf) -> Dict<'_> { pdf.xref().get::<Dict<'_>>(pdf.xref().root_id()).unwrap_or_default() }

fn copy<'a>(v: &Value<'a>) -> Value<'a> {
    match v {
        MaybeRef::Ref(r) => MaybeRef::Ref(*r),
        MaybeRef::NotRef(o) => MaybeRef::NotRef(o.clone()),
    }
}

fn solve<'a>(pdf: &'a Pdf, v: &Value<'a>) -> Option<Object<'a>> {
    match v {
        MaybeRef::Ref(r) => pdf.xref().get::<Object<'a>>((*r).into()),
        MaybeRef::NotRef(o) => Some(o.clone()),
    }
}

fn items<'a>(d: &Dict<'a>, key: &str) -> Vec<Value<'a>> { d.get::<Array<'a>>(key).map_or(vec![], |list| list.raw_iter().collect()) }

/// The signature fields under `AcroForm`, signed or not.
pub fn places(pdf: &Pdf) -> Vec<Place<'_>> {
    let (mut out, mut seen) = (vec![], HashSet::new());
    let Some(form) = root(pdf).get::<Dict<'_>>("AcroForm") else { return out };
    let mut left: Vec<_> = items(&form, "Fields").into_iter().rev().map(|v| (v, String::new(), false)).collect();
    let mut count = 0;
    while let Some((v, above, signs)) = left.pop() {
        let at = v.as_obj_ref();
        count += 1;
        if count > MAX_FIELDS || at.is_some_and(|r| !seen.insert((r.obj_number, r.gen_number))) {
            continue;
        }
        let Some(dict) = solve(pdf, &v).and_then(Object::into_dict) else { continue };
        let kind = name(&dict, "FT");
        let signs = if kind.is_empty() { signs } else { kind == b"Sig" };
        let part = line(&dict, "T");
        let name = if above.is_empty() || part.is_empty() { above + &part } else { format!("{above}.{part}") };
        let kids = dict.contains_key("Kids");
        left.extend(items(&dict, "Kids").into_iter().rev().map(|v| (v, name.clone(), signs)));
        if signs && (dict.contains_key("V") || !kids) {
            out.push(Place { dict, name, at });
        }
    }
    out
}

/// The signatures of the document, in the order they were made.
pub fn signatures(pdf: &Pdf) -> Vec<Found> {
    let mut done = HashSet::new();
    let mut out: Vec<Found> = vec![];
    for p in places(pdf) {
        let Some(v) = p.dict.get::<Dict<'_>>("V") else { continue };
        // Two fields may share one signature.
        if p.dict.get_ref("V").is_none_or(|r| done.insert((r.obj_number, r.gen_number))) {
            out.push(Found::read(pdf, &v, p.name));
        }
    }
    out.sort_by_key(|s| s.parts[1].end);
    for s in out.iter_mut().filter(|s| s.covers) {
        s.later = later_than(pdf, s.parts[1].end);
    }
    out
}

impl Found {
    fn read(pdf: &Pdf, v: &Dict<'_>, name_: String) -> Self {
        let bytes = |s: PdfString<'_>| s.as_bytes().to_vec();
        let mut s = Self {
            name: name_,
            format: crate::file::plain(name(v, "SubFilter")),
            parts: [0..0, 0..0],
            covers: false,
            contents: v.get::<PdfString<'_>>("Contents").map_or(vec![], bytes),
            cert: v.get::<PdfString<'_>>("Cert").or_else(|| v.get::<Array<'_>>("Cert")?.iter::<PdfString<'_>>().next()).map_or(vec![], bytes),
            reason: line(v, "Reason"),
            location: line(v, "Location"),
            time: line(v, "M"),
            permits: 0,
            locks: false,
            later: Later::Unknown,
        };
        for one in v.get::<Array<'_>>("Reference").iter().flat_map(|all| all.iter::<Dict<'_>>()) {
            match &name(&one, "TransformMethod")[..] {
                b"FieldMDP" => s.locks = true,
                b"DocMDP" => {
                    let p = one.get::<Dict<'_>>("TransformParams").and_then(|p| crate::file::number(&p, "P"));
                    s.permits = p.filter(|p| [1.0, 2.0, 3.0].contains(p)).map_or(2, |p| p as u8);
                }
                _ => {}
            }
        }
        if let Some(parts) = signed_parts(v, pdf.data().as_ref().len()) {
            s.covers = s.is_covered(pdf, &parts);
            s.parts = parts;
        }
        s
    }

    /// Whether what is left out is the signature and nothing more, or something could be put there that nobody signed.
    fn is_covered(&mut self, pdf: &Pdf, [first, second]: &[Range<usize>; 2]) -> bool {
        let data: &[u8] = pdf.data().as_ref();
        if first.start != 0 || first.end == 0 || second.start < first.end + 2 || second.is_empty() {
            return false;
        }
        // Some leave the brackets in the signed part, which does no harm.
        let hole = if data[first.end - 1] == b'<' && data[second.start] == b'>' { first.end..second.start } else { first.end + 1..second.start - 1 };
        if data[hole.start - 1] != b'<' || data[hole.end] != b'>' {
            return false;
        }
        let Some(filled) = hex_only(&data[hole.clone()]) else { return false };
        if filled != self.contents {
            // In an encrypted file it is not encrypted, but was decrypted along with the rest.
            if pdf.xref().decryptor().is_none() || !data[..hole.start - 1].trim_ascii_end().ends_with(b"/Contents") {
                return false;
            }
            self.contents = filled;
        }
        true
    }
}

/// What `ByteRange` says, when it is in the file.
fn signed_parts(v: &Dict<'_>, size: usize) -> Option<[Range<usize>; 2]> {
    let all: Vec<Object<'_>> = v.get::<Array<'_>>("ByteRange")?.iter().take(5).collect();
    let whole = |o: Object<'_>| o.into_number().filter(|n| n.as_f64() == n.as_i64() as f64).and_then(|n| usize::try_from(n.as_i64()).ok());
    let all: Vec<usize> = all.into_iter().map(whole).collect::<Option<_>>()?;
    let [a, b, c, d] = all[..] else { return None };
    let part = |from: usize, len: usize| from.checked_add(len).filter(|&to| to <= size).map(|to| from..to);
    Some([part(a, b)?, part(c, d)?])
}

/// The bytes that hexadecimal digits stand for; `None` if there is anything but digits and white space.
fn hex_only(s: &[u8]) -> Option<Vec<u8>> {
    let digits = s.iter().filter(|c| !matches!(c, 0 | 9 | 10 | 12 | 13 | 32)).map(|&c| char::from(c).to_digit(16).map(|d| d as u8));
    let digits: Vec<u8> = digits.collect::<Option<_>>()?;
    Some(digits.chunks(2).map(|p| p[0] << 4 | p.get(1).unwrap_or(&0)).collect())
}

/// The certificates and answers that the file keeps for its signatures (`DSS`).
pub fn kept(pdf: &Pdf) -> (Vec<Vec<u8>>, Proofs) {
    let Some(all) = root(pdf).get::<Dict<'_>>("DSS") else { return Default::default() };
    let [certs, lists, answers] = ["Certs", "CRLs", "OCSPs"].map(|key| {
        let each = |v: Value<'_>| Some(solve(pdf, &v)?.into_stream()?.decoded().ok()?.into_owned());
        items(&all, key).into_iter().take(1000).filter_map(each).collect()
    });
    (certs, Proofs { lists, answers })
}

/// The start of a file.
struct Start(PdfData, usize);

impl AsRef<[u8]> for Start {
    fn as_ref(&self) -> &[u8] { &self.0.as_ref()[..self.1] }
}

/// What was added after `end`, where a signature's part of the file ends.
fn later_than(pdf: &Pdf, end: usize) -> Later {
    let data: &[u8] = pdf.data().as_ref();
    if data[end..].iter().all(|c| matches!(c, 0 | 9 | 10 | 12 | 13 | 32)) {
        return Later::Nothing;
    }
    let Ok(old) = pdf.reopen(Arc::new(Start(pdf.data().clone(), end))) else { return Later::Unknown };
    let worst = Compared { a: &old, b: pdf, added: &data[end..], left: vec![], seen: HashSet::new(), worst: Later::Proofs }.run();
    // Not every program puts a file with damaged tables together in the same way.
    if worst != Later::Content && (old.xref().is_repaired() || pdf.xref().is_repaired()) { Later::Unknown } else { worst }
}

const MAX_COMPARED: usize = 4_000_000;

/// Compares a document with what it became. Goes through all that can be reached, since a changed object takes the place of the old one
/// wherever that is used.
struct Compared<'a, 'b> {
    a: &'a Pdf,
    b: &'b Pdf,
    /// The bytes that only the second has.
    added: &'b [u8],
    /// What is still to be compared, and what a difference in it means.
    left: Vec<(Value<'a>, Value<'b>, Later)>,
    seen: HashSet<(ObjRef, ObjRef, Later)>,
    worst: Later,
}

fn keys(a: &Dict<'_>, b: &Dict<'_>) -> BTreeSet<Vec<u8>> { a.keys().chain(b.keys()).map(|k| k.to_vec()).collect() }

impl<'a, 'b> Compared<'a, 'b> {
    fn found(&mut self, how: Later) { self.worst = self.worst.max(how); }

    fn run(mut self) -> Later {
        let (x, y) = (root(self.a), root(self.b));
        for key in keys(&x, &y) {
            match &key[..] {
                // The first is for checking signatures; the others say things about the file that do not show.
                b"DSS" | b"Extensions" | b"Version" | b"Metadata" => {}
                b"Perms" => self.pair(&x, &y, &key, Later::Signatures),
                b"AcroForm" => self.forms(&x, &y),
                _ => self.pair(&x, &y, &key, Later::Content),
            }
        }
        let mut steps = 0;
        while self.worst < Later::Content
            && let Some((x, y, how)) = self.left.pop()
        {
            steps += 1;
            if steps > MAX_COMPARED {
                return Later::Unknown;
            }
            self.compare(&x, &y, how);
        }
        self.worst
    }

    /// Notes that entry `key` of both is to be compared, and what a difference there means.
    fn pair(&mut self, x: &Dict<'a>, y: &Dict<'b>, key: &[u8], how: Later) {
        match (x.get_raw::<Object<'a>>(key), y.get_raw::<Object<'b>>(key)) {
            (Some(p), Some(q)) => self.left.push((p, q, how)),
            (None, None) => {}
            _ => self.found(how),
        }
    }

    /// The form of the whole document. New signature fields may join it.
    fn forms(&mut self, x: &Dict<'a>, y: &Dict<'b>) {
        let Some(y) = y.get::<Dict<'b>>("AcroForm") else { return self.found(Later::Content) };
        let x = x.get::<Dict<'a>>("AcroForm");
        if let Some(x) = &x {
            for key in keys(x, &y) {
                let how = match &key[..] {
                    b"Fields" => continue,
                    b"SigFlags" => Later::Signatures,
                    // What programs that fill in forms change besides the fields.
                    b"DR" | b"DA" | b"NeedAppearances" | b"XFA" => Later::Fields,
                    _ => Later::Content,
                };
                self.pair(x, &y, &key, how);
            }
        }
        self.items(x.map_or(vec![], |x| items(&x, "Fields")), items(&y, "Fields"), true);
    }

    /// Matches the fields or annotations `old` with `new` by their object numbers. What is gone counts as a change to the content, and so
    /// does what is new, except signature fields and, where `fields` is false, notes.
    fn items(&mut self, old: Vec<Value<'a>>, new: Vec<Value<'b>>, fields: bool) {
        let number = |v: &Option<ObjRef>| v.map(|r| r.obj_number);
        let by_number: BTreeMap<u32, &Value<'b>> = new.iter().filter_map(|q| Some((number(&q.as_obj_ref())?, q))).collect();
        let mut kept = BTreeSet::new();
        for (i, p) in old.iter().enumerate() {
            let Some(n) = number(&p.as_obj_ref()) else {
                // One that is not an object of its own stays in its place.
                match new.get(i).filter(|q| q.as_obj_ref().is_none()) {
                    Some(q) => self.left.push((copy(p), copy(q), Later::Content)),
                    None => self.found(Later::Content),
                }
                continue;
            };
            kept.insert(n);
            if let Some(q) = by_number.get(&n) {
                self.left.push((copy(p), copy(q), Later::Content));
                continue;
            }
            let widget = fields || solve(self.a, p).and_then(Object::into_dict).is_none_or(|d| name(&d, "Subtype") == b"Widget");
            self.found(if widget { Later::Content } else { Later::Notes });
        }
        for (i, q) in new.iter().enumerate() {
            let Some(n) = number(&q.as_obj_ref()) else {
                if i >= old.len() {
                    self.found(Later::Content);
                }
                continue;
            };
            if kept.contains(&n) {
                continue;
            }
            self.found(match solve(self.b, q).and_then(Object::into_dict) {
                Some(d) if !fields && name(&d, "Subtype") != b"Widget" => Later::Notes,
                Some(d) if field_type(&d) == b"Sig" => Later::Signatures,
                _ => Later::Content,
            });
        }
    }

    fn compare(&mut self, p: &Value<'a>, q: &Value<'b>, how: Later) {
        if let (Some(x), Some(y)) = (p.as_obj_ref(), q.as_obj_ref())
            && !self.seen.insert((x, y, how))
        {
            return;
        }
        let same = match (solve(self.a, p), solve(self.b, q)) {
            // One that cannot be read is like none at all, unless it is among what was added: another program may make something of it.
            (None | Some(Object::Null(_)), None) => {
                if q.as_obj_ref().is_some_and(|r| self.adds(r.obj_number)) {
                    self.found(Later::Unknown);
                }
                true
            }
            (None | Some(Object::Null(_)), Some(Object::Null(_))) => true,
            (Some(Object::Boolean(x)), Some(Object::Boolean(y))) => x == y,
            (Some(Object::Number(x)), Some(Object::Number(y))) => x.as_f64() == y.as_f64(),
            (Some(Object::Name(x)), Some(Object::Name(y))) => x[..] == y[..],
            (Some(Object::String(x)), Some(Object::String(y))) => x.as_bytes() == y.as_bytes(),
            (Some(Object::Array(x)), Some(Object::Array(y))) => {
                let (x, y): (Vec<_>, Vec<_>) = (x.raw_iter().collect(), y.raw_iter().collect());
                let same = x.len() == y.len();
                if same {
                    self.left.extend(x.into_iter().zip(y).map(|(x, y)| (x, y, how)));
                }
                same
            }
            (Some(Object::Dict(x)), Some(Object::Dict(y))) => {
                self.dicts(&x, &y, how);
                true
            }
            (Some(Object::Stream(x)), Some(Object::Stream(y))) => {
                let same = x.raw_data() == y.raw_data();
                if same {
                    self.stream_dicts(&x, &y, how);
                }
                same
            }
            _ => false,
        };
        if !same {
            self.found(how);
        }
    }

    fn stream_dicts(&mut self, x: &Stream<'a>, y: &Stream<'b>, how: Later) {
        for key in keys(x.dict(), y.dict()).iter().filter(|k| k[..] != b"Length"[..]) {
            self.pair(x.dict(), y.dict(), key, how);
        }
    }

    /// Whether an object with this number is among what was added, as far as that can be seen from outside of compressed ones.
    fn adds(&self, num: u32) -> bool {
        let digits = num.to_string();
        let starts = |i: usize| {
            let rest = &self.added[i + digits.len()..];
            let mut words = rest[..rest.len().min(32)].split(u8::is_ascii_whitespace).filter(|w| !w.is_empty());
            rest.first().is_some_and(u8::is_ascii_whitespace) && words.next().is_some_and(|w| w.iter().all(u8::is_ascii_digit)) && words.next().is_some_and(|w| w.starts_with(b"obj"))
        };
        let apart = |i: usize| i == 0 || !self.added[i - 1].is_ascii_digit();
        (0..self.added.len()).any(|i| self.added[i..].starts_with(digits.as_bytes()) && apart(i) && starts(i))
    }

    fn dicts(&mut self, x: &Dict<'a>, y: &Dict<'b>, how: Later) {
        let (kind, sub) = (name(x, "Type"), name(x, "Subtype"));
        let is_page = kind == b"Page" && name(y, "Type") == b"Page";
        let is_field = sub == b"Widget" || sub.is_empty() && x.contains_key("T") && (x.contains_key("FT") || x.contains_key("Kids"));
        let is_note = kind == b"Annot" || !sub.is_empty() && x.contains_key("Rect");
        let filled = if !is_field || field_type(x) != b"Sig" {
            Later::Fields
        } else if x.contains_key("V") {
            // Another value in a field that was signed before is no new signature.
            Later::Content
        } else {
            Later::Signatures
        };
        for key in keys(x, y) {
            let how = match &key[..] {
                b"Annots" if is_page => {
                    self.items(items(x, "Annots"), items(y, "Annots"), false);
                    continue;
                }
                b"V" | b"AP" | b"AS" | b"I" | b"RV" | b"M" if is_field && !is_page => filled,
                _ if is_page || is_field => Later::Content,
                _ if is_note => Later::Notes,
                _ => how,
            };
            self.pair(x, y, &key, how);
        }
    }
}

