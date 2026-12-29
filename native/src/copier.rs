//! Puts a new file together from parts of others, as `render/assemble.blood` and `render/newfile.blood` do: only what the pages taken still need is copied, so what
//! was deleted is gone from the file. [`Writer`] is the new file, [`Copier`] one document that is taken from.
use crate::file::{EditError, Table, deflated, follow, name, put_ids, put_literal, put_name, put_stream, put_table, put_value};
use crate::letters::{Fewer, id, tagged};
use crate::seal::Seal;
use crate::shrink::repacked;
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::crypto::{md5, sha256};
use hayro_interpret::hayro_syntax::object::{Array, Dict, MaybeRef, ObjRef, Object, ObjectIdentifier, Stream, String as PdfString};
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Objects of the page tree and the catalog; every other number is handed out as it is needed.
pub const PAGE_TREE: u32 = 1;
pub const NEW_ROOT: u32 = 2;
/// Objects in one packed stream. More compress better, and take longer to open one of.
const PER_PACK: usize = 100;
/// Streams within streams that are compared with those already copied.
const MAX_ALIKE: usize = 24;
/// How deep values may nest.
const DEPTH: usize = 64;
/// Nodes read at most from a tree.
pub const MAX_NODES: usize = 200_000;
/// Lists whose items may simply go.
const LISTS: [&[u8]; 6] = [b"Kids", b"Fields", b"Annots", b"CO", b"K", b"AF"];

/// The file so far: streams go straight in, and other objects are packed at the end.
pub struct Writer {
    out: Vec<u8>,
    table: Table,
    plain: Vec<(u32, Vec<u8>)>,
    next: u32,
    /// Streams written so far, by a hash of all they hold.
    streams: HashMap<[u8; 32], u32>,
    seal: Option<Seal>,
    /// How hard to compress, 1 to 9.
    pub level: u8,
}

impl Writer {
    /// `next` is the first number that is free.
    pub fn new(next: u32, seal: Option<Seal>, level: u8) -> Self {
        // The second line tells programs that the file is not text.
        let out = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n".to_vec();
        Self { out, table: Table::new(), plain: vec![], next, streams: HashMap::new(), seal, level }
    }

    /// A number for a new object.
    pub fn number(&mut self) -> u32 {
        self.next += 1;
        self.next - 1
    }

    /// Adds object `num`, which is no stream.
    pub fn put(&mut self, num: u32, text: Vec<u8>) { self.plain.push((num, text)); }

    /// Adds stream `num`, unless there is one just like it. Returns the number of the one that is there. The entries go without `Length`.
    pub fn put_stream(&mut self, num: u32, entries: &[u8], data: Vec<u8>) -> u32 {
        let hash = sha256::calculate(&[&sha256::calculate(&data)[..], entries].concat());
        if let Some(&same) = self.streams.get(&hash) {
            return same;
        }
        self.streams.insert(hash, num);
        self.table.insert(num, (1, self.out.len(), 0));
        self.out.extend(format!("{num} 0 obj\n").as_bytes());
        put_stream(&mut self.out, self.seal.as_mut(), ObjectIdentifier::new(num, 0), entries, data);
        self.out.extend(b"\nendobj\n");
        num
    }

    /// Adds a stream, compressed, and returns its number.
    pub fn stream(&mut self, entries: &[u8], data: &[u8]) -> u32 {
        let num = self.number();
        self.put_stream(num, &[entries, b"/Filter/FlateDecode"].concat(), deflated(data, self.level))
    }

    /// The whole file. `trailer` is for its last dictionary, and `lock` the encryption dictionary, with the first half of the identifier.
    pub fn finish(mut self, mut trailer: Vec<u8>, lock: Option<Vec<u8>>, id: Option<Vec<u8>>) -> Vec<u8> {
        let mut packed = vec![];
        for pack in std::mem::take(&mut self.plain).chunks(PER_PACK) {
            let (mut head, mut body) = (vec![], vec![]);
            let num = self.number();
            for (i, (one, text)) in pack.iter().enumerate() {
                head.extend(format!("{one} {} ", body.len()).as_bytes());
                body.extend(text);
                body.push(b'\n');
                packed.push((*one, (2, num as usize, i as u32)));
            }
            let first = head.len();
            head.extend(body);
            let entries = format!("/Type/ObjStm/N {}/First {first}/Filter/FlateDecode", pack.len());
            let data = deflated(&head, self.level);
            // It must not count as like another.
            self.streams.clear();
            self.put_stream(num, entries.as_bytes(), data);
        }
        self.table.extend(packed);
        if let Some(lock) = lock {
            let num = self.number();
            self.table.insert(num, (1, self.out.len(), 0));
            self.out.extend([format!("{num} 0 obj\n").as_bytes(), &lock, b"\nendobj\n"].concat());
            trailer.extend(format!("/Encrypt {num} 0 R").as_bytes());
        }
        let id = id.unwrap_or_else(|| md5::calculate(&self.out).to_vec());
        put_ids(&mut trailer, &id, &self.out);
        let (own, start) = (self.number(), self.out.len());
        self.table.insert(own, (1, start, 0));
        put_table(&mut self.out, own, &self.table, &trailer);
        self.out.extend(format!("startxref\n{start}\n%%EOF\n").as_bytes());
        self.out
    }
}

/// What goes when content was taken out of a document for good, and no copy of it may stay.
pub trait Clean<'a> {
    /// Leaves out what must not be copied at all. Called once, before anything else.
    fn begin(&self, c: &mut Copier<'a>);
    /// Whether entry `key` of `owner` stays. Asked for each one that is copied.
    fn keeps(&self, owner: &Dict<'a>, key: &[u8]) -> bool;
    /// The resources of `owner`, a form, a pattern or a Type 3 font, cut down to what it uses. `None` to copy them as they are.
    fn resources(&self, w: &mut Writer, c: &mut Copier<'a>, owner: &Dict<'a>, stream: Option<&Stream<'a>>) -> Option<Vec<u8>>;
    /// The entries of page `index` that take the place of `Contents`, `Resources` and `Annots`. `again` for another copy of a page that
    /// is in the file already, whose annotations need numbers of their own; `num` is the page's.
    fn page(&self, w: &mut Writer, c: &mut Copier<'a>, index: usize, num: u32, again: bool) -> Result<Vec<u8>, EditError>;
    /// Whether `text`, a title or a detail, says something that was taken out.
    fn tells(&self, text: &str) -> bool;
}

/// The entries of a page and of the catalog that stay when content was taken out.
const CLEAN_PAGE: [&[u8]; 10] = [b"TrimBox", b"BleedBox", b"ArtBox", b"MediaBox", b"CropBox", b"Resources", b"Group", b"Dur", b"Trans", b"UserUnit"];
const CLEAN_ROOT: [&[u8]; 8] = [b"Lang", b"PageLayout", b"PageMode", b"ViewerPreferences", b"OpenAction", b"Version", b"Extensions", b"OutputIntents"];

pub fn stays_in_clean_page(key: &[u8]) -> bool { CLEAN_PAGE.contains(&key) }

pub fn stays_in_clean_root(key: &[u8]) -> bool { CLEAN_ROOT.contains(&key) }

/// One document while it is being copied.
pub struct Copier<'a> {
    pub pdf: &'a Pdf,
    /// The first document, which gives the new file everything besides its pages.
    pub main: bool,
    pub clean: Option<Rc<dyn Clean<'a> + 'a>>,
    /// Compress streams again that are compressed already.
    pub smaller: bool,
    /// Fonts and pictures that get smaller.
    pub fewer: Fewer,
    /// The new number of each object, and 0 for those that are left out.
    map: HashMap<ObjectIdentifier, u32>,
    /// Objects that something refers to and that are still to be copied.
    queue: Vec<(ObjectIdentifier, u32)>,
    /// New names for fields whose own are taken.
    pub renamed: HashMap<ObjectIdentifier, String>,
    depth: usize,
    pages: HashMap<ObjectIdentifier, usize>,
    places: OnceCell<HashMap<Vec<u8>, Object<'a>>>,
}

impl<'a> Copier<'a> {
    pub fn new(pdf: &'a Pdf, main: bool, clean: Option<Rc<dyn Clean<'a> + 'a>>, smaller: bool) -> Self {
        let pages = (0..pdf.pages().len()).filter_map(|i| Some((page_id(pdf, i)?, i))).collect();
        let (map, renamed) = (HashMap::new(), HashMap::new());
        Self { pdf, main, clean, smaller, fewer: Fewer::default(), map, queue: vec![], renamed, depth: 0, pages, places: OnceCell::new() }
    }

    /// Never copies object `r`: what refers to it says `null` instead, and lists go without it.
    pub fn leave(&mut self, r: impl Into<ObjectIdentifier>) { self.map.insert(r.into(), 0); }

    /// Has object `r` be `num` in the new file, written by someone else.
    pub fn is_now(&mut self, r: ObjectIdentifier, num: u32) { self.map.insert(r, num); }

    /// The new number of an object that was met already, 0 when it is left out.
    pub fn known(&self, r: impl Into<ObjectIdentifier>) -> Option<u32> { self.map.get(&r.into()).copied() }

    pub fn is_left(&self, r: impl Into<ObjectIdentifier>) -> bool { self.known(r) == Some(0) }

    /// The number of object `r` in the new file, or 0 when it is left out or cannot be read.
    pub fn refer(&mut self, w: &mut Writer, r: ObjRef) -> u32 {
        let id = r.into();
        if let Some(&to) = self.map.get(&id) {
            return to;
        }
        let gone = |o: &Object<'a>| match o {
            Object::Null(_) => true,
            // Signatures no longer hold. Nodes of the page tree are written anew.
            Object::Dict(d) => d.contains_key("ByteRange") || name(d, "Type") == b"Pages",
            _ => false,
        };
        let Some(object) = self.pdf.xref().get::<Object<'a>>(id).filter(|o| !gone(o)) else {
            self.map.insert(id, 0);
            return 0;
        };
        let to = w.number();
        self.map.insert(id, to);
        match object {
            Object::Stream(s) if self.depth < MAX_ALIKE => {
                self.depth += 1;
                let done = self.stream(w, &s, to);
                self.depth -= 1;
                self.map.insert(id, done);
                done
            }
            _ => {
                self.queue.push((id, to));
                to
            }
        }
    }

    /// Writes a value for the new file.
    pub fn value(&mut self, w: &mut Writer, out: &mut Vec<u8>, v: &MaybeRef<Object<'a>>) { self.value_at(w, out, v, 0); }

    fn value_at(&mut self, w: &mut Writer, out: &mut Vec<u8>, v: &MaybeRef<Object<'a>>, depth: usize) {
        let o = match v {
            MaybeRef::Ref(r) => {
                match self.refer(w, *r) {
                    0 => out.extend(b" null"),
                    to => out.extend(format!(" {to} 0 R").as_bytes()),
                }
                return;
            }
            MaybeRef::NotRef(o) => o,
        };
        match o {
            Object::Boolean(b) => out.extend(format!(" {b}").as_bytes()),
            Object::Number(n) => out.extend(format!(" {}", n.as_f64()).as_bytes()),
            Object::String(s) => put_literal(out, s.as_bytes()),
            Object::Name(n) => put_name(out, n),
            Object::Array(a) if depth < DEPTH => {
                out.push(b'[');
                a.raw_iter().for_each(|v| self.value_at(w, out, &v, depth + 1));
                out.push(b']');
            }
            Object::Dict(d) if depth < DEPTH => {
                out.extend(b"<<");
                self.entries_at(w, out, d, None, &[], depth + 1);
                out.extend(b">>");
            }
            _ => out.extend(b" null"),
        }
    }

    /// Writes a list without the items that are left out.
    pub fn list(&mut self, w: &mut Writer, out: &mut Vec<u8>, list: &Array<'a>) {
        out.push(b'[');
        for v in list.raw_iter() {
            if !matches!(v, MaybeRef::Ref(r) if self.refer(w, r) == 0) {
                self.value_at(w, out, &v, 1);
            }
        }
        out.push(b']');
    }

    /// Writes the entries of `d` besides those in `drop`.
    pub fn entries(&mut self, w: &mut Writer, out: &mut Vec<u8>, d: &Dict<'a>, drop: &[&[u8]]) { self.entries_at(w, out, d, None, drop, 0); }

    fn entries_at(&mut self, w: &mut Writer, out: &mut Vec<u8>, d: &Dict<'a>, stream: Option<&Stream<'a>>, drop: &[&[u8]], depth: usize) {
        // Later documents and cleaned ones bring no names for places, so what leads to one by name has to say where it is.
        let by_name = !self.main || self.clean.is_some();
        let leads = by_name && name(d, "S") == b"GoTo";
        let tag = self.fewer.tags.get(&id(d)).cloned();
        for (key, v) in d.entries() {
            let key = &key[..];
            if let Some(tag) = &tag {
                // These list the letters, and may be left out.
                if key == b"CharSet" || key == b"CIDSet" {
                    continue;
                }
                if key == b"BaseFont" || key == b"FontName" {
                    put_name(out, key);
                    put_name(out, &tagged(&name(d, &String::from_utf8_lossy(key)), tag));
                    continue;
                }
            }
            if drop.contains(&key) {
                continue;
            }
            // These lead into the structure tree, which only the first document brings.
            if !self.main && (key == b"StructParents" || key == b"StructParent") {
                continue;
            }
            if by_name && (key == b"Dest" || (key == b"D" && leads)) {
                if let Some(place) = self.object(&v).and_then(|o| self.place(o)) {
                    put_name(out, key);
                    self.value_at(w, out, &MaybeRef::NotRef(Object::Array(place)), depth);
                    continue;
                }
            }
            if let Some(clean) = self.clean.clone() {
                if !clean.keeps(d, key) {
                    continue;
                }
                if key == b"Resources" {
                    if let Some(text) = clean.resources(w, self, d, stream) {
                        out.extend(b"/Resources");
                        out.extend(text);
                        continue;
                    }
                }
            }
            put_name(out, key);
            match LISTS.contains(&key).then(|| d.get::<Array<'a>>(key)).flatten() {
                Some(list) => self.list(w, out, &list),
                None => self.value_at(w, out, &v, depth),
            }
        }
    }

    /// Copies a stream as object `num`. Returns the number of one just like it when there is one already.
    fn stream(&mut self, w: &mut Writer, s: &Stream<'a>, num: u32) -> u32 {
        let mut out = vec![];
        if s.is_locked() {
            self.entries_at(w, &mut out, s.dict(), Some(s), &[b"Length"], 0);
            return w.put_stream(num, &out, s.sealed_data().to_vec());
        }
        if let Some(made) = self.fewer.streams.remove(&s.obj_id()).or_else(|| repacked(s, self.smaller, w.level)) {
            self.entries_at(w, &mut out, s.dict(), Some(s), made.drop, 0);
            out.extend(made.entries);
            return w.put_stream(num, &out, made.data);
        }
        self.entries_at(w, &mut out, s.dict(), Some(s), &[b"Length"], 0);
        w.put_stream(num, &out, s.raw_data().into_owned())
    }

    /// Copies what the pages and other objects refer to, and what that refers to in turn.
    pub fn rest(&mut self, w: &mut Writer) {
        while let Some((from, to)) = self.queue.pop() {
            let mut out = vec![];
            match self.pdf.xref().get::<Object<'a>>(from) {
                None => continue,
                Some(Object::Stream(s)) => {
                    // Others may already refer to `to`, so one just like it leaves nothing there.
                    if self.stream(w, &s, to) == to {
                        continue;
                    }
                    out.extend(b"null");
                }
                Some(Object::Dict(d)) if self.renamed.contains_key(&from) => {
                    out.extend(b"<<");
                    self.entries(w, &mut out, &d, &[b"T"]);
                    out.extend(b"/T");
                    crate::file::put_text(&mut out, &self.renamed[&from]);
                    out.extend(b">>");
                }
                Some(o) => self.value(w, &mut out, &MaybeRef::NotRef(o)),
            }
            w.put(to, out);
        }
    }

    /// What `v` is, or what it refers to.
    pub fn object(&self, v: &MaybeRef<Object<'a>>) -> Option<Object<'a>> { Self::follow(self.pdf, v) }

    pub fn follow(pdf: &'a Pdf, v: &MaybeRef<Object<'a>>) -> Option<Object<'a>> {
        match v {
            MaybeRef::Ref(r) => pdf.xref().get::<Object<'a>>((*r).into()),
            MaybeRef::NotRef(o) => Some(o.clone()),
        }
    }

    /// Follows names and dictionaries to the array that describes a place.
    pub fn place(&self, mut o: Object<'a>) -> Option<Array<'a>> {
        for _ in 0..4 {
            o = match o {
                Object::Array(a) => return Some(a),
                Object::Dict(d) => d.get::<Object<'a>>("D")?,
                Object::String(s) => self.places().get(s.as_bytes())?.clone(),
                Object::Name(n) => self.places().get(&n[..])?.clone(),
                _ => return None,
            };
        }
        None
    }

    fn places(&self) -> &HashMap<Vec<u8>, Object<'a>> {
        self.places.get_or_init(|| {
            let mut out = HashMap::new();
            let Some(root) = root(self.pdf) else { return out };
            for (key, v) in root.get::<Dict<'a>>("Dests").iter().flat_map(|d| d.entries()) {
                self.object(&v).map(|o| out.insert(key.to_vec(), o));
            }
            if let Some(top) = root.get::<Dict<'a>>("Names").and_then(|n| n.get::<Dict<'a>>("Dests")) {
                for (key, v) in name_pairs(&top) {
                    self.object(&v).map(|o| out.insert(key, o));
                }
            }
            out
        })
    }

    /// The page that a place is on.
    pub fn page_of(&self, place: &Array<'a>) -> Option<usize> {
        match place.raw_iter().next()? {
            MaybeRef::Ref(r) => self.pages.get(&r.into()).copied(),
            // Meant for other files, but some use it for their own pages.
            MaybeRef::NotRef(Object::Number(n)) => usize::try_from(n.as_i64()).ok().filter(|&i| i < self.pdf.pages().len()),
            MaybeRef::NotRef(_) => None,
        }
    }
}

pub fn root<'a>(pdf: &'a Pdf) -> Option<Dict<'a>> { pdf.xref().get::<Dict<'a>>(pdf.xref().root_id()) }

/// The object that page `index` is, unless it is written inside another.
pub fn page_id(pdf: &Pdf, index: usize) -> Option<ObjectIdentifier> {
    let raw = pdf.pages()[index].raw();
    raw.obj_id().filter(|id| follow(pdf, ObjRef::new(id.obj_number, id.gen_number)).is_some_and(|d| d.data().as_ptr() == raw.data().as_ptr()))
}

/// The leaves below `top` in a tree of names or numbers.
fn leaves<'a>(top: &Dict<'a>, key: &str) -> Vec<Array<'a>> {
    let (mut out, mut nodes, mut seen) = (vec![], vec![top.clone()], HashSet::new());
    while let Some(node) = nodes.pop() {
        if !seen.insert(node.data().as_ptr()) || seen.len() > MAX_NODES {
            continue;
        }
        out.extend(node.get::<Array<'a>>(key));
        let kids: Vec<_> = node.get::<Array<'a>>("Kids").iter().flat_map(|k| k.iter::<Object<'a>>()).filter_map(Object::into_dict).collect();
        nodes.extend(kids.into_iter().rev());
    }
    out
}

/// The pairs in the leaves of name tree `top`.
pub fn name_pairs<'a>(top: &Dict<'a>) -> Vec<(Vec<u8>, MaybeRef<Object<'a>>)> { pairs(top, "Names", |o| Some(Object::into_string(o)?.as_bytes().to_vec())) }

/// The pairs in the leaves of number tree `top`.
pub fn number_pairs<'a>(top: &Dict<'a>) -> Vec<(i64, MaybeRef<Object<'a>>)> { pairs(top, "Nums", |o| Some(Object::into_number(o)?.as_i64())) }

fn pairs<'a, K>(top: &Dict<'a>, list: &str, key: impl Fn(Object<'a>) -> Option<K>) -> Vec<(K, MaybeRef<Object<'a>>)> {
    let mut out = vec![];
    for leaf in leaves(top, list) {
        // The keys may be references too.
        let keys: Vec<_> = leaf.iter::<Object<'a>>().collect();
        let raw: Vec<_> = leaf.raw_iter().collect();
        if keys.len() == raw.len() {
            out.extend(keys.into_iter().step_by(2).zip(raw.into_iter().skip(1).step_by(2)).filter_map(|(k, v)| Some((key(k)?, v))));
        } else {
            let mut raw = raw.into_iter();
            while let (Some(k), Some(v)) = (raw.next(), raw.next()) {
                if let MaybeRef::NotRef(k) = k {
                    out.extend(key(k).map(|k| (k, v)));
                }
            }
        }
    }
    out
}

/// Whether the attachments, and nothing else, need a password that was not given.
pub fn is_locked(pdf: &Pdf) -> bool { pdf.xref().decryptor().is_some_and(|d| d.is_locked()) }

/// The dictionary that says how a file is encrypted, with its strings as they are.
pub fn lock_of<'a>(pdf: &'a Pdf) -> Option<Dict<'a>> {
    use hayro_interpret::hayro_syntax::object::FromBytes;
    pdf.xref().decryptor()?;
    Dict::from_bytes(pdf.xref().trailer()?.get::<Dict<'a>>("Encrypt")?.data())
}

/// Writes the encryption dictionary. What it refers to goes into it, as the new file has nothing with those numbers.
pub fn lock_text(pdf: &Pdf, lock: &Dict<'_>) -> Vec<u8> {
    fn put<'a>(pdf: &'a Pdf, out: &mut Vec<u8>, d: &Dict<'a>, depth: usize) {
        out.extend(b"<<");
        for (key, v) in d.entries().filter(|_| depth < 8) {
            // Attachments are written like all else, unless they are copied as they are.
            if depth == 0 && &*key == b"EFF" && !is_locked(pdf) {
                continue;
            }
            put_name(out, &key);
            out.push(b' ');
            match Copier::follow(pdf, &v) {
                Some(Object::Dict(d)) => put(pdf, out, &d, depth + 1),
                Some(o) if v.as_obj_ref().is_some() => put_value(out, &MaybeRef::NotRef(o), 0),
                _ => put_value(out, &v, 0),
            }
        }
        out.extend(b">>");
    }
    let mut out = vec![];
    put(pdf, &mut out, lock, 0);
    out
}

/// Text in the string at `key`.
pub fn string_at(d: &Dict<'_>, key: &str) -> Vec<u8> { d.get::<PdfString<'_>>(key).map_or(vec![], |s| s.as_bytes().to_vec()) }
