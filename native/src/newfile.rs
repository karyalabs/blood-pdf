//! New files made of pages of others: reorder, delete, turn, insert, extract, split and merge, with attachments, details, the
//! outline and passwords. As `render/assemble.blood` does.
use crate::attached::{Enclosed, enclosed};
use crate::copier::{Copier, MAX_NODES, NEW_ROOT, PAGE_TREE, Writer, number_pairs, page_id, root, stays_in_clean_page, stays_in_clean_root, string_at, is_locked, lock_of};
use crate::cut::subset;
use crate::file::{EditError, deflated, follow, name, number, put_hex, put_name, put_text, words};
use crate::look::annotations;
use crate::marks::pdf_date;
use crate::navigate::{Destination, Fit, OutlineItem, Target};
use crate::ops::Ops;
use crate::pictures::{Fineness, smaller_pictures};
use crate::redact_file::{Eraser, Mark, Removals};
use crate::rights;
use hayro_interpret::InterpreterSettings;
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::object::{Array, Dict, MaybeRef, ObjRef, Object};
use hayro_interpret::hayro_syntax::page::Rotation;
use hayro_interpret::kurbo::{Point, Rect};
use std::collections::{HashMap, HashSet};

/// A page to take, counted from 0, turned by `turns` more quarters clockwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pick {
    pub page: usize,
    pub turns: u8,
}

impl From<usize> for Pick {
    fn from(page: usize) -> Self { Self { page, turns: 0 } }
}

/// Something a document says about itself. Dates are like `2024-05-31T09:30:00+02:00`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detail { Title, Author, Subject, Keywords, Creator, Producer, Created, Modified }

const DETAILS: [&str; 8] = ["Title", "Author", "Subject", "Keywords", "Creator", "Producer", "CreationDate", "ModDate"];

enum Part { Page(usize, Pick), Blank(f64, f64) }

enum Lock { Same, Open, Fresh { user: String, owner: String, rights: u32 } }

/// A page of the new file: its number, and what shows of it.
struct NewPage {
    num: u32,
    area: Rect,
    turns: u8,
    name: PageName,
}

/// What a page is called: a style, what stands before the number, and the number. `None` when its document does not number its pages.
type PageName = Option<(Vec<u8>, String, i64)>;

/// An entry of the new outline: its dictionary without what links it to others.
struct Bookmark {
    depth: usize,
    open: bool,
    text: Vec<u8>,
}

/// What the documents give besides pages, for the catalog.
#[derive(Default)]
struct Gathered {
    root: Vec<u8>,
    names: Vec<u8>,
    info: Vec<u8>,
    metadata: Option<u32>,
    outline: Vec<Bookmark>,
    /// Attached files by name.
    files: Vec<(Vec<u8>, Vec<u8>)>,
    form: Option<NewForm>,
    layers: Option<NewLayers>,
}

/// The form of the new file. `text` and `resources` are entries that the first form has.
#[derive(Default)]
struct NewForm {
    text: Vec<u8>,
    fields: Vec<u8>,
    resources: Vec<u8>,
    fonts: Vec<u8>,
    font_names: HashSet<Vec<u8>>,
    names: HashSet<String>,
}

/// The layers of the new file: entries of the first document's, those of its default settings, all groups, and those switched off.
#[derive(Default)]
struct NewLayers {
    text: Vec<u8>,
    defaults: Vec<u8>,
    groups: Vec<u8>,
    off: Vec<u8>,
}

/// A new file in the making. Its pages are the ones added, in that order. The first document gives it everything besides pages:
/// details, layers and settings. Later ones add their outline entries, form fields and attachments to it.
///
/// Only what the pages need is copied, so what was deleted is gone from the file. The file is written from scratch, so signatures no
/// longer hold, and are left out. The documents themselves never change; save and open again what [`crate::Edits`] did to one first.
///
/// ```no_run
/// use blood_pdf_native::{NewFile, Pick};
/// use hayro_interpret::hayro_syntax::Pdf;
/// let doc = Pdf::new(std::fs::read("in.pdf").unwrap()).unwrap();
/// // The last page first and turned, then an empty page, then the others.
/// let last = doc.pages().len() - 1;
/// let bytes = NewFile::new().page(&doc, Pick { page: last, turns: 1 }).blank(595.0, 842.0).pages(&doc, 0..last).save().unwrap();
/// std::fs::write("out.pdf", bytes).unwrap();
/// ```
#[must_use]
pub struct NewFile<'a> {
    docs: Vec<&'a Pdf>,
    left_out: Vec<(usize, usize)>,
    parts: Vec<Part>,
    attached: Vec<(String, String, String, Vec<u8>)>,
    details: Vec<(Detail, String)>,
    outline: Option<Vec<OutlineItem>>,
    lock: Lock,
    smaller: bool,
    fine: Option<Fineness>,
    /// Objects for `additions`: their numbers, texts and data.
    objects: Vec<(u32, String, Vec<u8>)>,
    additions: Vec<Addition>,
    /// What to take out: the place of the document in `docs`, the page, the area and its new color.
    marks: Vec<(usize, Mark)>,
    /// What takes it out. Only `redact` names it, so programs that never do go without its code.
    eraser: Option<(Eraser<'a>, InterpreterSettings)>,
}

/// Content for a page of a document.
struct Addition {
    doc: usize,
    page: usize,
    under: bool,
    artifact: bool,
    body: Vec<u8>,
    resources: String,
}

impl Default for NewFile<'_> {
    fn default() -> Self { Self::new() }
}

impl<'a> NewFile<'a> {
    pub fn new() -> Self {
        Self {
            docs: vec![],
            left_out: vec![],
            parts: vec![],
            attached: vec![],
            details: vec![],
            outline: None,
            lock: Lock::Same,
            smaller: false,
            fine: None,
            objects: vec![],
            additions: vec![],
            marks: vec![],
            eraser: None,
        }
    }

    /// The place of `doc` among those that pages come from.
    pub(crate) fn doc(&mut self, doc: &'a Pdf) -> usize {
        let at = self.docs.iter().position(|d| std::ptr::eq(*d, doc));
        at.unwrap_or_else(|| {
            self.docs.push(doc);
            self.docs.len() - 1
        })
    }

    /// Adds a page of `doc`. The same one may be added more than once.
    pub fn page(mut self, doc: &'a Pdf, pick: impl Into<Pick>) -> Self {
        let at = self.doc(doc);
        self.parts.push(Part::Page(at, pick.into()));
        self
    }

    /// Adds pages of `doc`, counted from 0.
    pub fn pages<P: Into<Pick>>(self, doc: &'a Pdf, picks: impl IntoIterator<Item = P>) -> Self {
        picks.into_iter().fold(self, |e, p| e.page(doc, p))
    }

    /// Adds every page of `doc`.
    pub fn all(self, doc: &'a Pdf) -> Self { self.pages(doc, 0..doc.pages().len()) }

    /// Adds an empty page of this size in points.
    pub fn blank(mut self, width: f64, height: f64) -> Self {
        self.parts.push(Part::Blank(width, height));
        self
    }

    /// Attaches a file. `mime` and `description` may be empty. Of two files with one name the later gets a number.
    pub fn attach(mut self, name: &str, mime: &str, description: &str, body: impl Into<Vec<u8>>) -> Self {
        self.attached.push((name.into(), mime.into(), description.into(), body.into()));
        self
    }

    /// Leaves out attachment `index` of [`crate::attachments`].
    pub fn without_attachment(mut self, doc: &'a Pdf, index: usize) -> Self {
        let at = self.doc(doc);
        self.left_out.push((at, index));
        self
    }

    /// Changes a detail, or takes it away when `value` is empty.
    pub fn detail(mut self, which: Detail, value: &str) -> Self {
        self.details.retain(|d| d.0 != which);
        self.details.push((which, value.into()));
        self
    }

    /// Gives the new file this outline instead of the documents' own. Its pages are those of the new file.
    pub fn outline(mut self, items: Vec<OutlineItem>) -> Self {
        self.outline = Some(items);
        self
    }

    /// Writes the file without a password. Otherwise it keeps that of the first document.
    pub fn unlock(mut self) -> Self {
        self.lock = Lock::Open;
        self
    }

    /// Encrypts the file (AES, 256 bits). It opens with the `user` password and has `rights` then, bits as [`crate::permissions`] gives them; without any
    /// password when that is empty. With the `owner` password there are no limits; when that is empty, the user's does for both.
    pub fn lock(mut self, user: &str, owner: &str, rights: u32) -> Self {
        self.lock = Lock::Fresh { user: user.into(), owner: owner.into(), rights };
        self
    }

    /// Compresses everything again, cuts fonts down to the letters that show, and leaves out thumbnails. Loses nothing that shows.
    pub fn smaller(mut self) -> Self {
        self.smaller = true;
        self
    }

    /// Does what [`NewFile::smaller`] does, and brings color pictures finer than `dots` pixels per inch down to that, as JPEGs of `quality` 1 to
    /// 100, which loses detail.
    pub fn smaller_pictures(mut self, dots: f64, quality: u32) -> Self {
        self.fine = (dots > 0.0).then_some(Fineness { dots, quality });
        self.smaller()
    }

    /// Adds a TrueType or OpenType font as a stream for [`NewFile::put_on`], cut down to the glyphs `keep` where that works, and gives its number.
    /// `text` has the stream's entries.
    pub fn font(&mut self, text: &str, body: &[u8], keep: &[u32]) -> u32 {
        match subset(body, keep, false) {
            Some(cut) => self.object(&format!("{text}{}", cut.lengths()), cut.bytes),
            None => self.object(&format!("{text}/Length1 {}", body.len()), body),
        }
    }

    /// Adds an object for [`NewFile::put_on`] to name in its resources, and gives its number. With an empty `body` it is `text` itself, else a
    /// stream with the entries `text`.
    pub fn object(&mut self, text: &str, body: impl Into<Vec<u8>>) -> u32 {
        let num = NEW_ROOT + 1 + self.objects.len() as u32;
        self.objects.push((num, text.into(), body.into()));
        num
    }

    /// Puts content on `page` of `doc`, each time that page is taken: over what it has, or `under` it. With `artifact` it is not part of what the document
    /// says, like a page number. `body` counts in points from the top left corner of the page as shown, with y going down, so letters need a
    /// matrix that turns them over. `resources` has the entries of its resources.
    pub fn put_on(&mut self, doc: &'a Pdf, page: usize, under: bool, artifact: bool, body: impl Into<Vec<u8>>, resources: &str) {
        let doc = self.doc(doc);
        self.additions.push(Addition { doc, page, under, artifact, body: body.into(), resources: resources.into() });
    }

    /// Takes everything within `areas` out of `page` of `doc`: text, pixels, drawings, comments and fields, whether they show or not. The
    /// areas are in points from the top left corner of the page as shown, and are painted over with `color` (0xRRGGBB) if there is one.
    ///
    /// What could repeat it stays behind too: attachments, scripts of the whole document, tags, and titles with the same words. `settings`
    /// are those the page is drawn with. Saving fails with [`EditError::TooLarge`] when a page cannot be gone through.
    pub fn redact(mut self, doc: &'a Pdf, page: usize, areas: &[crate::Rect], color: Option<u32>, settings: &InterpreterSettings) -> Self {
        let doc = self.doc(doc);
        let mark = |a: &crate::Rect| (doc, Mark { page, area: Rect::new(a.x0.into(), a.y0.into(), a.x1.into(), a.y1.into()), color });
        self.marks.extend(areas.iter().map(mark));
        self.eraser = Some((Removals::find, settings.clone()));
        self
    }

    /// The bytes of the new file.
    pub fn save(&self) -> Result<Vec<u8>, EditError> {
        if self.parts.is_empty() || self.docs.is_empty() {
            return Err(EditError::NoSuchPage);
        }
        let lock = match &self.lock {
            Lock::Same => rights::same(self.docs[0])?,
            Lock::Open => None,
            Lock::Fresh { user, owner, rights } => Some(rights::fresh(user, owner, *rights)?),
        };
        // Attachments that are still encrypted stay so only with the same encryption, and with a key that goes for all objects.
        let holds = |d: &&'a Pdf| std::ptr::eq(*d, self.docs[0]) && matches!(self.lock, Lock::Same) && lock_of(d).is_some_and(|l| number(&l, "V") == Some(5.0));
        for (i, d) in self.docs.iter().enumerate().filter(|(_, d)| is_locked(d) && !holds(d)) {
            if (0..enclosed(d).len()).any(|f| !self.left_out.contains(&(i, f))) {
                return Err(EditError::Refused);
            }
        }
        let (seal, lock, id) = lock.map_or((None, None, None), |(seal, text, id)| (Some(seal), Some(text), id));
        let mut w = Writer::new(NEW_ROOT + 1 + self.objects.len() as u32, seal, if self.smaller { 9 } else { 6 });
        for (num, text, body) in &self.objects {
            if body.is_empty() {
                w.put(*num, text.clone().into_bytes());
            } else {
                let data = deflated(body, w.level);
                let same = w.put_stream(*num, format!("{text}/Filter/FlateDecode").as_bytes(), data);
                if same != *num {
                    w.put(*num, format!("{same} 0 R").into_bytes());
                }
            }
        }
        let mut all = Gathered::default();
        // Each document is taken from once, so its pages go in together and are put in order after.
        let mut order: Vec<Option<NewPage>> = self.parts.iter().map(|_| None).collect();
        for d in 0..self.docs.len() {
            self.take(d, &mut w, &mut all, &mut order)?;
        }
        for (part, at) in self.parts.iter().zip(&mut order) {
            if let Part::Blank(width, height) = *part {
                if !(1.0..=14400.0).contains(&width) || !(1.0..=14400.0).contains(&height) {
                    return Err(EditError::Refused);
                }
                let num = w.number();
                w.put(num, format!("<</Type/Page/Parent {PAGE_TREE} 0 R/Resources<<>>/MediaBox[0 0 {width} {height}]>>").into_bytes());
                *at = Some(NewPage { num, area: Rect::new(0.0, 0.0, width, height), turns: 0, name: None });
            }
        }
        let pages: Vec<NewPage> = order.into_iter().map(|p| p.ok_or(EditError::NoSuchPage)).collect::<Result<_, _>>()?;
        for (name, mime, description, body) in &self.attached {
            attach(&mut w, &mut all, name, mime, description, body);
        }
        if let Some(items) = &self.outline {
            all.outline = items.iter().map(|i| bookmark(i, &pages)).collect::<Result<_, _>>()?;
        }
        let mut tree = format!("<</Type/Pages/Count {}/Kids[", pages.len()).into_bytes();
        pages.iter().for_each(|p| tree.extend(format!("{} 0 R ", p.num).as_bytes()));
        tree.extend(b"]>>");
        w.put(PAGE_TREE, tree);
        let mut root = format!("<</Type/Catalog/Pages {PAGE_TREE} 0 R").into_bytes();
        root.append(&mut all.root);
        put_page_names(&mut root, &pages);
        put_outline(&mut w, &mut root, &all.outline);
        put_names(&mut root, all.names, all.files);
        if let Some(f) = all.form {
            root.extend([&b"/AcroForm<<"[..], &f.text, b"/Fields[", &f.fields, b"]/DR<<", &f.resources, b"/Font<<", &f.fonts, b">>>>>>"].concat());
        }
        if let Some(l) = all.layers {
            root.extend([&b"/OCProperties<<"[..], &l.text, b"/OCGs[", &l.groups, b"]/D<<", &l.defaults, b"/OFF[", &l.off, b"]>>>>"].concat());
        }
        if let Some(m) = all.metadata {
            root.extend(format!("/Metadata {m} 0 R").as_bytes());
        }
        root.extend(b">>");
        w.put(NEW_ROOT, root);
        for (which, value) in self.details.iter().filter(|d| !d.1.is_empty()) {
            all.info.extend(format!("/{}", DETAILS[*which as usize]).as_bytes());
            let date = matches!(which, Detail::Created | Detail::Modified);
            let value = if date { pdf_date(value).ok_or(EditError::Refused)? } else { value.clone() };
            put_text(&mut all.info, &value);
        }
        let mut trailer = format!("/Root {NEW_ROOT} 0 R").into_bytes();
        if !all.info.is_empty() {
            let num = w.number();
            w.put(num, [&b"<<"[..], &all.info, b">>"].concat());
            trailer.extend(format!("/Info {num} 0 R").as_bytes());
        }
        let out = w.finish(trailer, lock, id);
        // Offsets are written in four bytes.
        if u32::try_from(out.len()).is_err() { Err(EditError::Refused) } else { Ok(out) }
    }

    /// Copies the pages wanted of document `d`, and whatever they need.
    fn take(&self, d: usize, w: &mut Writer, all: &mut Gathered, order: &mut [Option<NewPage>]) -> Result<(), EditError> {
        let pdf = self.docs[d];
        let root = root(pdf).ok_or(EditError::Damaged)?;
        let wanted = |(i, part): (usize, &Part)| match part {
            Part::Page(from, pick) if *from == d => Some((i, *pick)),
            _ => None,
        };
        let picks: Vec<(usize, Pick)> = self.parts.iter().enumerate().filter_map(wanted).collect();
        if picks.iter().any(|p| p.1.page >= pdf.pages().len()) {
            return Err(EditError::NoSuchPage);
        }
        let marks: Vec<Mark> = self.marks.iter().filter(|m| m.0 == d).map(|m| m.1).collect();
        let clean = match &self.eraser {
            Some((find, settings)) if !marks.is_empty() => Some(find(pdf, settings, &marks, picks.iter().map(|p| p.1.page).collect())?),
            _ => None,
        };
        let mut c = Copier::new(pdf, d == 0, clean, self.smaller);
        let mut first: HashMap<usize, u32> = HashMap::new();
        let nums: Vec<u32> = picks.iter().map(|_| w.number()).collect();
        for ((_, pick), num) in picks.iter().zip(&nums) {
            // Links lead to the first copy of a page.
            if !first.contains_key(&pick.page) {
                first.insert(pick.page, *num);
                page_id(pdf, pick.page).into_iter().for_each(|id| c.is_now(id, *num));
            }
        }
        if first.len() != pdf.pages().len() {
            leave_pages(&mut c, &root, &first);
        }
        if let Some(clean) = c.clean.clone() {
            clean.begin(&mut c);
        }
        if self.smaller {
            let mut pages: Vec<usize> = first.keys().copied().collect();
            pages.sort_unstable();
            c.cut_fonts(&pages, w.level);
            if let Some(fine) = self.fine {
                c.fewer.streams.extend(smaller_pictures(pdf, &pages, fine));
            }
        }
        let mut files = enclosed(pdf);
        for (_, index) in self.left_out.iter().filter(|l| l.0 == d) {
            leave_file(&mut c, files.get_mut(*index).ok_or(EditError::Refused)?);
        }
        if c.clean.is_some() {
            files.iter_mut().for_each(|f| leave_file(&mut c, f));
        }
        let names = page_names(&c, &root);
        for ((at, pick), num) in picks.iter().zip(&nums) {
            let page = &pdf.pages()[pick.page];
            let b = page.intersected_crop_box();
            let turned = match page.rotation() {
                Rotation::None => 0,
                Rotation::Horizontal => 1,
                Rotation::Flipped => 2,
                Rotation::FlippedHorizontal => 3,
            };
            let turns = (turned + pick.turns) % 4;
            self.copy_page(d, w, &mut c, pick.page, *num, turns, first[&pick.page] != *num)?;
            order[*at] = Some(NewPage { num: *num, area: Rect::new(b.x0, b.y0, b.x1, b.y1), turns, name: names[pick.page].clone() });
        }
        take_outline(w, &mut c, all, &root, &first);
        take_form(w, &mut c, all, &root);
        take_layers(w, &mut c, all, &root);
        for f in files {
            if let Some(key) = f.key {
                let mut text = vec![];
                c.value(w, &mut text, &f.raw);
                enclose(all, key, text);
            }
        }
        if d == 0 {
            self.take_root(w, &mut c, all, &root, &first);
        }
        c.rest(w);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn copy_page(&self, d: usize, w: &mut Writer, c: &mut Copier<'a>, index: usize, num: u32, turns: u8, again: bool) -> Result<(), EditError> {
        let pdf = c.pdf;
        let raw = pdf.pages()[index].raw().clone();
        let mut drop: Vec<&[u8]> = vec![b"Type", b"Parent", b"MediaBox", b"CropBox", b"Rotate"];
        if self.smaller {
            drop.extend([&b"Thumb"[..], b"PieceInfo"]);
        }
        if again {
            drop.extend([&b"Annots"[..], b"StructParents", b"B"]);
        }
        let keys: Vec<_> = raw.keys().collect();
        if c.clean.is_some() {
            drop.extend(keys.iter().map(|k| &k[..]).filter(|k| !stays_in_clean_page(k)));
            drop.extend([&b"Contents"[..], b"Resources", b"Annots"]);
        }
        let added: Vec<&Addition> = self.additions.iter().filter(|a| a.doc == d && a.page == index).collect();
        if !added.is_empty() {
            if c.clean.is_some() {
                return Err(EditError::Refused);
            }
            drop.extend([&b"Contents"[..], b"Resources"]);
        }
        let mut out = format!("<</Type/Page/Parent {PAGE_TREE} 0 R").into_bytes();
        c.entries(w, &mut out, &raw, &drop);
        for key in ["MediaBox", "CropBox"] {
            let found = inherited(&raw, |d| d.get::<Array<'a>>(key));
            match found {
                Some(list) => {
                    out.extend(format!("/{key}").as_bytes());
                    c.value(w, &mut out, &MaybeRef::NotRef(Object::Array(list)));
                }
                None if key == "MediaBox" => out.extend(b"/MediaBox[0 0 612 792]"),
                None => {}
            }
        }
        if let Some(clean) = c.clean.clone() {
            out.extend(clean.page(w, c, index, num, again)?);
        } else if !added.is_empty() {
            put_added(w, c, &mut out, index, &added);
        } else if !raw.contains_key("Resources") {
            match inherited(&raw, |d| d.get_raw::<Object<'a>>("Resources")) {
                Some(v) => {
                    out.extend(b"/Resources");
                    c.value(w, &mut out, &v);
                }
                None => out.extend(b"/Resources<<>>"),
            }
        }
        if turns != 0 {
            out.extend(format!("/Rotate {}", u32::from(turns) * 90).as_bytes());
        }
        if again && c.clean.is_none() {
            // An annotation belongs to one page, so the copy of a page gets copies of them.
            out.extend(b"/Annots[");
            for (r, a) in annotations(pdf, &pdf.pages()[index]) {
                if r.is_some_and(|r| c.is_left(r)) {
                    continue;
                }
                let mut one = b"<<".to_vec();
                c.entries(w, &mut one, &a, &[b"P", b"Popup", b"StructParent", b"IRT"]);
                one.extend(format!("/P {num} 0 R>>").as_bytes());
                let to = w.number();
                w.put(to, one);
                out.extend(format!("{to} 0 R ").as_bytes());
            }
            out.push(b']');
        }
        out.extend(b">>");
        w.put(num, out);
        Ok(())
    }

    /// What else the first document's catalog and its details say.
    fn take_root(&self, w: &mut Writer, c: &mut Copier<'a>, all: &mut Gathered, root: &Dict<'a>, taken: &HashMap<usize, u32>) {
        let mut drop: Vec<&[u8]> =
            vec![b"Type", b"Pages", b"Outlines", b"AcroForm", b"Names", b"Perms", b"DSS", b"PageLabels", b"OCProperties", b"Metadata"];
        if self.smaller {
            drop.push(b"PieceInfo");
        }
        let keys: Vec<_> = root.keys().collect();
        if c.clean.is_some() {
            drop.extend(keys.iter().map(|k| &k[..]).filter(|k| !stays_in_clean_root(k)));
        }
        if let Some(open) = root.get::<Object<'a>>("OpenAction") {
            let place = match open {
                Object::Dict(d) => d.get::<Object<'a>>("D"),
                o => Some(o),
            };
            // The file would open on a page that is not there.
            if place.and_then(|o| c.place(o)).and_then(|p| c.page_of(&p)).is_some_and(|p| !taken.contains_key(&p)) {
                drop.push(b"OpenAction");
            }
        }
        c.entries(w, &mut all.root, root, &drop);
        // Changed details make it out of date.
        if let Some(r) = root.get_ref("Metadata").filter(|_| self.details.is_empty() && c.clean.is_none()) {
            all.metadata = Some(c.refer(w, r)).filter(|&n| n != 0);
        }
        if let Some(names) = root.get::<Dict<'a>>("Names").filter(|_| c.clean.is_none()) {
            c.entries(w, &mut all.names, &names, &[b"EmbeddedFiles"]);
        }
        let Some(info) = c.pdf.xref().trailer().and_then(|t| t.get::<Dict<'a>>("Info")) else { return };
        let mut changed: Vec<Vec<u8>> = self.details.iter().map(|d| DETAILS[d.0 as usize].as_bytes().to_vec()).collect();
        if let Some(clean) = c.clean.clone() {
            changed.extend(info.keys().map(|k| k.to_vec()).filter(|k| clean.tells(&words(&string_at(&info, &String::from_utf8_lossy(k))))));
        }
        c.entries(w, &mut all.info, &info, &changed.iter().map(|k| &k[..]).collect::<Vec<_>>());
    }
}

/// What `find` has of page `d`, or of the closest node of the page tree above it.
fn inherited<'a, T>(d: &Dict<'a>, find: impl Fn(&Dict<'a>) -> Option<T>) -> Option<T> {
    std::iter::successors(Some(d.clone()), |d| d.get::<Dict<'a>>("Parent")).take(64).find_map(|d| find(&d))
}

fn leave_file<'a>(c: &mut Copier<'a>, f: &mut Enclosed<'a>) {
    f.annotation.into_iter().chain(f.raw.as_obj_ref()).for_each(|r| c.leave(r));
    f.key = None;
}

/// Marks what goes with the pages that are not taken: their annotations, the fields that show only there, and their part of the
/// structure tree.
fn leave_pages<'a>(c: &mut Copier<'a>, root: &Dict<'a>, taken: &HashMap<usize, u32>) {
    let pdf = c.pdf;
    let refs = |i: usize| annotations(pdf, &pdf.pages()[i]).into_iter().filter_map(|a| a.0);
    let kept: HashSet<ObjRef> = taken.keys().flat_map(|&i| refs(i)).collect();
    for i in (0..pdf.pages().len()).filter(|i| !taken.contains_key(i)) {
        page_id(pdf, i).into_iter().for_each(|id| c.leave(id));
        refs(i).filter(|r| !kept.contains(r)).for_each(|r| c.leave(r));
    }
    if let Some(list) = root.get::<Dict<'a>>("AcroForm").and_then(|f| f.get::<Array<'a>>("Fields")) {
        let mut seen = HashSet::new();
        list.raw_iter().for_each(|f| _ = field_stays(c, &f, &mut seen, 0));
    }
    // Later documents leave all of theirs behind.
    if let Some(kids) = root.get::<Dict<'a>>("StructTreeRoot").filter(|_| c.main).and_then(|t| t.get_raw::<Object<'a>>("K")) {
        part_stays(c, &kids, true, &mut HashSet::new(), 0);
    }
}

/// Whether field `raw` still shows somewhere, or never did.
fn field_stays<'a>(c: &mut Copier<'a>, raw: &MaybeRef<Object<'a>>, seen: &mut HashSet<ObjRef>, depth: usize) -> bool {
    let num = raw.as_obj_ref();
    if let Some(r) = num {
        if c.is_left(r) {
            return false;
        }
        if !seen.insert(r) {
            return true;
        }
    }
    let Some(d) = c.object(raw).and_then(Object::into_dict) else { return false };
    let kids: Vec<_> = d.get::<Array<'a>>("Kids").iter().flat_map(|k| k.raw_iter()).collect();
    if depth > 32 || kids.is_empty() {
        return true;
    }
    let any = kids.iter().fold(false, |any, k| field_stays(c, k, seen, depth + 1) || any);
    num.filter(|_| !any).into_iter().for_each(|r| c.leave(r));
    any
}

/// Whether `raw`, one or more parts of the structure tree, still stands for something. `here` tells whether the page of the part
/// above is taken.
fn part_stays<'a>(c: &mut Copier<'a>, raw: &MaybeRef<Object<'a>>, here: bool, seen: &mut HashSet<ObjRef>, depth: usize) -> bool {
    let num = raw.as_obj_ref();
    if let Some(r) = num {
        if c.is_left(r) {
            return false;
        }
        if !seen.insert(r) {
            return true;
        }
    }
    if depth > 60 {
        return true;
    }
    let d = match c.object(raw) {
        Some(Object::Number(_)) => return here,
        Some(Object::Array(a)) => return a.raw_iter().fold(false, |any, k| part_stays(c, &k, here, seen, depth + 1) || any),
        Some(Object::Dict(d)) => d,
        _ => return false,
    };
    let on = d.get_ref("Pg").map_or(here, |p| !c.is_left(p));
    let any = if d.contains_key("Obj") {
        d.get_ref("Obj").is_some_and(|o| !c.is_left(o))
    } else {
        d.get_raw::<Object<'a>>("K").map_or(on, |kids| part_stays(c, &kids, on, seen, depth + 1))
    };
    num.filter(|_| !any).into_iter().for_each(|r| c.leave(r));
    any
}

/// What each page is called.
fn page_names<'a>(c: &Copier<'a>, root: &Dict<'a>) -> Vec<PageName> {
    let count = c.pdf.pages().len();
    let Some(top) = root.get::<Dict<'a>>("PageLabels") else { return vec![None; count] };
    let mut ranges: Vec<_> = number_pairs(&top).into_iter().filter_map(|(first, v)| Some((first, c.object(&v)?.into_dict()?))).collect();
    ranges.sort_by_key(|r| r.0);
    let name_of = |i: usize| {
        let i = i as i64;
        let Some((first, d)) = ranges.iter().rfind(|r| r.0 <= i) else { return Some((b"D".to_vec(), String::new(), i + 1)) };
        let start = number(d, "St").map_or(1, |n| (n as i64).max(1));
        Some((name(d, "S"), words(&string_at(d, "P")), start.saturating_add(i - first)))
    };
    if ranges.is_empty() { vec![None; count] } else { (0..count).map(name_of).collect() }
}

/// The page labels, unless no document has any.
fn put_page_names(out: &mut Vec<u8>, pages: &[NewPage]) {
    if pages.iter().all(|p| p.name.is_none()) {
        return;
    }
    // Pages of documents without labels go by their place in the new file.
    let of = |k: usize| pages[k].name.clone().unwrap_or((b"D".to_vec(), String::new(), k as i64 + 1));
    out.extend(b"/PageLabels<</Nums[");
    for k in 0..pages.len() {
        let (style, prefix, number) = of(k);
        if k > 0 {
            let last = of(k - 1);
            if (&last.0, &last.1) == (&style, &prefix) && (style.is_empty() || last.2 + 1 == number) {
                continue;
            }
        }
        out.extend(format!("{k}<<").as_bytes());
        if !style.is_empty() {
            out.extend(b"/S");
            put_name(out, &style);
            out.extend(format!("/St {number}").as_bytes());
        }
        if !prefix.is_empty() {
            out.extend(b"/P");
            put_text(out, &prefix);
        }
        out.extend(b">>");
    }
    out.extend(b"]>>");
}

/// Takes over the outline, without entries that lead to pages left out and have nothing else below them.
fn take_outline<'a>(w: &mut Writer, c: &mut Copier<'a>, all: &mut Gathered, root: &Dict<'a>, taken: &HashMap<usize, u32>) {
    let Some(first) = root.get::<Dict<'a>>("Outlines").and_then(|o| o.get::<Dict<'a>>("First")) else { return };
    let (mut items, mut seen, mut todo) = (vec![], HashSet::new(), vec![(first, 0)]);
    while let Some((d, depth)) = todo.pop() {
        if items.len() >= MAX_NODES || !seen.insert(d.data().as_ptr()) {
            continue;
        }
        todo.extend(d.get::<Dict<'a>>("Next").map(|n| (n, depth)));
        todo.extend(d.get::<Dict<'a>>("First").map(|n| (n, depth + 1)));
        items.push((d, depth));
    }
    // From the end, so that an entry knows whether anything below it stays.
    let (mut kept, mut below) = (vec![], 0);
    for (d, depth) in items.into_iter().rev() {
        let place = d.get::<Object<'a>>("Dest").or_else(|| {
            let action = d.get::<Dict<'a>>("A")?;
            if name(&action, "S") == b"GoTo" { action.get::<Object<'a>>("D") } else { None }
        });
        let gone = place.and_then(|o| c.place(o)).and_then(|p| c.page_of(&p)).is_some_and(|p| !taken.contains_key(&p));
        if gone && below <= depth {
            continue;
        }
        let mut drop: Vec<&[u8]> = vec![b"First", b"Last", b"Next", b"Prev", b"Parent", b"Count", b"SE"];
        if gone {
            drop.extend([&b"Dest"[..], b"A"]);
        }
        let mut text = vec![];
        if c.clean.as_ref().is_some_and(|clean| clean.tells(&crate::file::line(&d, "Title"))) {
            drop.push(b"Title");
            text.extend(b"/Title(...)");
        }
        c.entries(w, &mut text, &d, &drop);
        kept.push(Bookmark { depth, open: number(&d, "Count").unwrap_or(0.0) > 0.0, text });
        below = depth;
    }
    all.outline.extend(kept.into_iter().rev());
}

fn put_outline(w: &mut Writer, out: &mut Vec<u8>, all: &[Bookmark]) {
    if all.is_empty() {
        return;
    }
    #[derive(Clone, Default)]
    struct Links {
        parent: Option<usize>,
        before: Option<usize>,
        after: Option<usize>,
        head: Option<usize>,
        tail: Option<usize>,
        /// How many of the items below it show.
        shown: usize,
    }
    let top = w.number();
    let nums: Vec<u32> = all.iter().map(|_| w.number()).collect();
    let mut links = vec![Links::default(); all.len()];
    let mut last_top = None;
    // The items that the next one may be below.
    let mut above: Vec<usize> = vec![];
    for (i, b) in all.iter().enumerate() {
        // An item can only be one deeper than the one before it.
        above.truncate(b.depth);
        let parent = above.last().copied();
        let last = match parent {
            Some(p) => {
                links[p].head.get_or_insert(i);
                links[p].tail.replace(i)
            }
            None => last_top.replace(i),
        };
        (links[i].parent, links[i].before) = (parent, last);
        last.into_iter().for_each(|l| links[l].after = Some(i));
        above.push(i);
    }
    let mut visible = 0;
    for i in (0..all.len()).rev() {
        let here = 1 + if all[i].open { links[i].shown } else { 0 };
        match links[i].parent {
            Some(p) => links[p].shown += here,
            None => visible += here,
        }
    }
    for (i, b) in all.iter().enumerate() {
        let l = &links[i];
        let mut t = [b"<<", &b.text[..]].concat();
        t.extend(format!("/Parent {} 0 R", l.parent.map_or(top, |p| nums[p])).as_bytes());
        for (key, to) in [("Prev", l.before), ("Next", l.after), ("First", l.head), ("Last", l.tail)] {
            to.into_iter().for_each(|to| t.extend(format!("/{key} {} 0 R", nums[to]).as_bytes()));
        }
        if l.head.is_some() {
            t.extend(format!("/Count {}{}", if b.open { "" } else { "-" }, l.shown).as_bytes());
        }
        t.extend(b">>");
        w.put(nums[i], t);
    }
    let last = last_top.map_or(top, |l| nums[l]);
    w.put(top, format!("<</Type/Outlines/First {} 0 R/Last {last} 0 R/Count {visible}>>", nums[0]).into_bytes());
    out.extend(format!("/Outlines {top} 0 R").as_bytes());
}

/// The trees of names, with the attached files in one leaf.
fn put_names(out: &mut Vec<u8>, names: Vec<u8>, mut files: Vec<(Vec<u8>, Vec<u8>)>) {
    if names.is_empty() && files.is_empty() {
        return;
    }
    out.extend(b"/Names<<");
    out.extend(names);
    if !files.is_empty() {
        files.sort();
        out.extend(b"/EmbeddedFiles<</Names[");
        for (name, text) in files {
            out.push(b'<');
            put_hex(out, &name);
            out.push(b'>');
            out.extend(text);
        }
        out.extend(b"]>>");
    }
    out.extend(b">>");
}

fn attach(w: &mut Writer, all: &mut Gathered, name: &str, mime: &str, description: &str, body: &[u8]) {
    let mut e = b"/Type/EmbeddedFile".to_vec();
    if !mime.is_empty() {
        e.extend(b"/Subtype");
        put_name(&mut e, mime.as_bytes());
    }
    e.extend(format!("/Params<</Size {}>>", body.len()).as_bytes());
    let num = w.stream(&e, body);
    let mut t = b"<</Type/Filespec/F".to_vec();
    put_text(&mut t, name);
    t.extend(b"/UF");
    put_text(&mut t, name);
    if !description.is_empty() {
        t.extend(b"/Desc");
        put_text(&mut t, description);
    }
    t.extend(format!("/EF<</F {num} 0 R/UF {num} 0 R>>>>").as_bytes());
    let spec = w.number();
    w.put(spec, t);
    let mut key = vec![];
    if name.is_ascii() {
        key.extend(name.as_bytes());
    } else {
        key.extend([0xfe, 0xff]);
        name.encode_utf16().for_each(|u| key.extend(u.to_be_bytes()));
    }
    enclose(all, key, format!("{spec} 0 R").into_bytes());
}

fn enclose(all: &mut Gathered, name: Vec<u8>, text: Vec<u8>) {
    let mut key = name.clone();
    for count in 2.. {
        if all.files.iter().all(|f| f.0 != key) {
            break;
        }
        // In UTF-16 each character of the number takes two bytes.
        let wide = name.starts_with(&[0xfe, 0xff]);
        key = name.clone();
        format!(" ({count})").bytes().for_each(|b| if wide { key.extend([0, b]) } else { key.push(b) });
    }
    all.files.push((key, text));
}

fn take_form<'a>(w: &mut Writer, c: &mut Copier<'a>, all: &mut Gathered, root: &Dict<'a>) {
    let Some(form) = root.get::<Dict<'a>>("AcroForm") else { return };
    let Some(list) = form.get::<Array<'a>>("Fields") else { return };
    let mut refs: Vec<u8> = vec![];
    let taken = all.form.as_ref().map(|f| f.names.clone()).unwrap_or_default();
    let mut names = HashSet::new();
    for r in list.raw_iter().filter_map(|f| f.as_obj_ref()) {
        let Some(field) = follow(c.pdf, r).filter(|_| !c.is_left(r)) else { continue };
        // Two fields of one name would be one field.
        let name = words(&string_at(&field, "T"));
        let mut own = name.clone();
        for count in 2.. {
            if !taken.contains(&own) && (own == name || !names.contains(&own)) {
                break;
            }
            own = format!("{name} {count}");
        }
        if own != name {
            c.renamed.insert(r.into(), own.clone());
        }
        names.insert(own);
        let to = c.refer(w, r);
        if to != 0 {
            refs.extend(format!("{to} 0 R ").as_bytes());
        }
    }
    if refs.is_empty() {
        return;
    }
    let shared = form.get::<Dict<'a>>("DR");
    let f = all.form.get_or_insert_with(|| {
        let mut f = NewForm::default();
        // The copy of the form in XML does not know of the changes.
        c.entries(w, &mut f.text, &form, &[b"Fields", b"DR", b"SigFlags", b"XFA"]);
        if let Some(dr) = &shared {
            let drop: &[&[u8]] = if c.clean.is_some() { &[b"Font", b"XObject"] } else { &[b"Font"] };
            c.entries(w, &mut f.resources, dr, drop);
        }
        f
    });
    f.names.extend(names);
    f.fields.extend(refs);
    let Some(fonts) = shared.and_then(|dr| dr.get::<Dict<'a>>("Font")) else { return };
    for (key, v) in fonts.entries() {
        if f.font_names.insert(key.to_vec()) {
            put_name(&mut f.fonts, &key);
            c.value(w, &mut f.fonts, &v);
        }
    }
}

fn take_layers<'a>(w: &mut Writer, c: &mut Copier<'a>, all: &mut Gathered, root: &Dict<'a>) {
    let Some(layers) = root.get::<Dict<'a>>("OCProperties") else { return };
    let Some(groups) = layers.get::<Array<'a>>("OCGs") else { return };
    let config = layers.get::<Dict<'a>>("D").unwrap_or_default();
    let l = all.layers.get_or_insert_default();
    if c.main {
        c.entries(w, &mut l.text, &layers, &[b"OCGs", b"D"]);
        c.entries(w, &mut l.defaults, &config, &[b"OFF", b"BaseState"]);
    }
    let refs = |key| config.get::<Array<'a>>(key).iter().flat_map(|a| a.raw_iter()).filter_map(|r| r.as_obj_ref()).collect::<HashSet<_>>();
    let (on, off, base_off) = (refs("ON"), refs("OFF"), name(&config, "BaseState") == b"OFF");
    for r in groups.raw_iter().filter_map(|r| r.as_obj_ref()) {
        let to = c.refer(w, r);
        if to == 0 {
            continue;
        }
        let text = format!("{to} 0 R ");
        l.groups.extend(text.as_bytes());
        if off.contains(&r) || (base_off && !on.contains(&r)) {
            l.off.extend(text.as_bytes());
        }
    }
}

/// An entry of an outline for a file with these pages.
fn bookmark(item: &OutlineItem, pages: &[NewPage]) -> Result<Bookmark, EditError> {
    let mut o = Ops::default();
    o.say("/Title");
    put_text(&mut o.0, &item.title);
    let flags = u8::from(item.italic) + 2 * u8::from(item.bold);
    if flags != 0 {
        o.say(&format!("/F {flags}"));
    }
    if item.color != 0 {
        o.say("/C");
        o.list(&[16, 8, 0].map(|at| f64::from((item.color >> at) & 255) / 255.0));
    }
    match &item.target {
        Target::Nothing => {}
        Target::Page(to) => {
            let page = pages.get(to.page).ok_or(EditError::NoSuchPage)?;
            o.say(&format!("/Dest[{} 0 R{}]", page.num, place(page, to)));
        }
        Target::Uri(s) => {
            o.say("/A<</S/URI/URI<");
            put_hex(&mut o.0, s.as_bytes());
            o.say(">>>");
        }
        Target::File { path, page } => {
            o.say("/A<</S/GoToR/F");
            put_text(&mut o.0, path);
            o.say(&format!("/D[{}/Fit]>>", page.unwrap_or(0)));
        }
    }
    Ok(Bookmark { depth: item.depth, open: item.open, text: o.0 })
}

/// Says how to show a page.
fn place(page: &NewPage, to: &Destination) -> String {
    // The point of the page itself that shows at `x`, `y`.
    let behind = |x: f32, y: f32| {
        let (b, x, y) = (page.area, f64::from(x), f64::from(y));
        match page.turns {
            1 => Point::new(b.x0 + y, b.y0 + x),
            2 => Point::new(b.x1 - x, b.y0 + y),
            3 => Point::new(b.x1 - y, b.y1 - x),
            _ => Point::new(b.x0 + x, b.y1 - y),
        }
    };
    let p = behind(to.x.unwrap_or(0.0), to.y.unwrap_or(0.0));
    // On a page turned sideways, left and top trade places.
    let (has_x, has_y) = if page.turns % 2 == 0 { (to.x.is_some(), to.y.is_some()) } else { (to.y.is_some(), to.x.is_some()) };
    let or_null = |has: bool, v: f64| if has { v.to_string() } else { "null".to_owned() };
    match to.fit {
        Fit::Width if has_y => format!("/FitH {}", p.y),
        Fit::Height if has_x => format!("/FitV {}", p.x),
        Fit::Page | Fit::Width | Fit::Height => "/Fit".to_owned(),
        Fit::Area(r) => {
            let r = Rect::from_points(behind(r.x0, r.y0), behind(r.x1, r.y1));
            format!("/FitR {} {} {} {}", r.x0, r.y0, r.x1, r.y1)
        }
        Fit::Keep => format!("/XYZ {} {} null", or_null(has_x, p.x), or_null(has_y, p.y)),
        Fit::Zoom(z) => format!("/XYZ {} {} {z}", or_null(has_x, p.x), or_null(has_y, p.y)),
    }
}

/// How many states content `s` leaves open.
fn left_open(s: &[u8]) -> usize {
    use hayro_interpret::hayro_syntax::content::UntypedIter;
    let mut depth = 0usize;
    let mut ops = UntypedIter::new(s);
    while let Some(op) = ops.next() {
        match &op.operator[..] {
            b"q" => depth += 1,
            b"Q" => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    depth
}

/// The entries `Contents` and `Resources` of a page with `all` on it.
fn put_added<'a>(w: &mut Writer, c: &mut Copier<'a>, out: &mut Vec<u8>, index: usize, all: &[&Addition]) {
    use hayro_interpret::TransformExt;
    let page = &c.pdf.pages()[index];
    let raw = page.raw().clone();
    let own = inherited(&raw, |d| d.get::<Dict<'a>>("Resources")).unwrap_or_default();
    let had = own.get::<Dict<'a>>("XObject").unwrap_or_default();
    let (width, height) = page.render_dimensions();
    let onto = page.initial_transform(true).to_kurbo().inverse();
    let (mut names, mut before, mut after) = (String::new(), String::new(), String::new());
    let mut free = (1..).filter(|k| !had.contains_key(format!("Added{k}")));
    for a in all {
        let k = free.next().expect("numbers do not end");
        let mut head = Ops::default();
        head.say("/Type/XObject/Subtype/Form/BBox");
        head.list(&[0.0, 0.0, f64::from(width), f64::from(height)]);
        head.say("/Matrix");
        head.list(&onto.as_coeffs());
        head.say(&format!("/Resources<<{}>>", a.resources));
        let form = w.stream(&head.0, &a.body);
        names += &format!("/Added{k} {form} 0 R");
        let show = if a.artifact { format!("/Artifact<</Type/Pagination>>BDC q /Added{k} Do Q EMC\n") } else { format!("q /Added{k} Do Q\n") };
        if a.under { before += &show } else { after += &show }
    }
    let open = page.page_stream().map_or(0, left_open);
    let first = w.stream(b"", format!("{before}q\n").as_bytes());
    let last = w.stream(b"", format!("\n{}\n{after}", "Q ".repeat(open + 1)).as_bytes());
    out.extend(format!("/Contents[{first} 0 R").as_bytes());
    if let Some(list) = raw.get::<Array<'a>>("Contents") {
        list.raw_iter().for_each(|v| c.value(w, out, &v));
    } else if let Some(v) = raw.get_raw::<Object<'a>>("Contents") {
        c.value(w, out, &v);
    }
    out.extend(format!(" {last} 0 R]/Resources<<").as_bytes());
    c.entries(w, out, &own, &[b"XObject"]);
    out.extend(b"/XObject<<");
    c.entries(w, out, &had, &[]);
    out.extend(names.as_bytes());
    out.extend(b">>>>");
}
