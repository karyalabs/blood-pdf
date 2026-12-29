//! New files made of pages of others: reorder, delete, turn, insert, extract, split and merge, with attachments, details, the
//! outline, passwords and a smaller copy.

use std::sync::Arc;

use crate::navigate::{Reader, Writer};
use crate::{check, Edit, enter_thread, Document, Error, OutlineItem, Permissions, Rect, Source};

#[cfg(feature = "rust-engine")]
use blood_pdf_native::engine::calls as ffi;
#[cfg(not(feature = "rust-engine"))]
mod ffi {
    extern "C" {
        pub fn pdfr_edit_new(handle: *mut u64) -> i64;
        pub fn pdfr_edit_close(handle: u64) -> i64;
        pub fn pdfr_edit_unlock(handle: u64) -> i64;
        #[allow(clippy::too_many_arguments)]
        pub fn pdfr_edit_lock(
            handle: u64, user: *const u8, user_len: usize, owner: *const u8, owner_len: usize, rights: u32,
            random: *const u8, random_len: usize,
        ) -> i64;
        pub fn pdfr_edit_smaller(handle: u64, dots: f64, quality: u32) -> i64;
        pub fn pdfr_edit_detail(handle: u64, which: u32, text: *const u8, len: usize) -> i64;
        pub fn pdfr_edit_leave_out(handle: u64, index: u64) -> i64;
        pub fn pdfr_edit_take(handle: u64, doc: u64, p: *const u8, n: usize, picks: *const u32, picks_len: usize) -> i64;
        #[allow(clippy::too_many_arguments)]
        pub fn pdfr_edit_object(handle: u64, text: *const u8, len: usize, body: *const u8, body_len: usize, keep: *const u32, keep_len: usize) -> i64;
        #[allow(clippy::too_many_arguments)]
        pub fn pdfr_edit_put_on(handle: u64, index: u64, flags: u32, body: *const u8, body_len: usize, resources: *const u8, resources_len: usize) -> i64;
        pub fn pdfr_edit_blank(handle: u64, width: f64, height: f64) -> i64;
        #[allow(clippy::too_many_arguments)]
        pub fn pdfr_edit_attach(
            handle: u64, name: *const u8, name_len: usize, mime: *const u8, mime_len: usize,
            description: *const u8, description_len: usize, body: *const u8, body_len: usize,
        ) -> i64;
        pub fn pdfr_edit_order(handle: u64, order: *const u32, len: usize) -> i64;
        pub fn pdfr_edit_outline(handle: u64, record: *const u8, len: usize) -> i64;
        pub fn pdfr_edit_finish(handle: u64) -> i64;
        pub fn pdfr_edit_copy(handle: u64, out: *mut u8, out_len: usize) -> i64;
        pub fn pdfr_attachments(handle: u64, p: *const u8, n: usize) -> i64;
        pub fn pdfr_attachment(handle: u64, p: *const u8, n: usize, index: u64) -> i64;
        pub fn blood_last_trap_code() -> i32;
    }
}

/// A page to take, counted from 0, turned by `turns` more quarters clockwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pick {
    pub page: usize,
    pub turns: u8,
}

impl From<usize> for Pick {
    fn from(page: usize) -> Self { Self { page, turns: 0 } }
}

/// A file inside a document. What is empty, or 0, the document does not say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    /// As the document has it, so it may hold a path. Take care where you store it.
    pub name: String,
    pub description: String,
    /// Its media type, such as `text/csv`.
    pub mime: String,
    /// Dates like those of [`crate::Info`].
    pub created: String,
    pub modified: String,
    pub size: u64,
    /// The page it is pinned to; `None` for one of the whole document.
    pub page: Option<usize>,
}

/// Something a document says about itself. Dates are like `2024-05-31T09:30:00+02:00`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detail { Title, Author, Subject, Keywords, Creator, Producer, Created, Modified }

enum Part { Page(usize, Pick), Blank(f64, f64) }

enum Lock { Same, Open, Fresh { user: String, owner: String, rights: Permissions } }

/// A new file in the making. Its pages are the ones added, in that order. The first document gives it everything besides pages:
/// details, layers and settings. Later ones add their outline entries, form fields and attachments to it.
///
/// Only what the pages need is copied, so what was deleted is gone from the file. The file is written from scratch, so signatures no
/// longer hold, and are left out. The documents themselves never change.
///
/// ```no_run
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// use blood_pdf::{Document, NewFile, Pick};
/// let doc = Document::open(std::fs::read("in.pdf")?)?;
/// // The last page first and turned, then an empty page, then the others.
/// let last = doc.page_count() - 1;
/// let bytes = NewFile::new().page(&doc, Pick { page: last, turns: 1 }).blank(595.0, 842.0).pages(&doc, 0..last).save()?;
/// std::fs::write("out.pdf", bytes)?;
/// # Ok(()) }
/// ```
#[must_use]
pub struct NewFile {
    docs: Vec<Document>,
    left_out: Vec<(usize, usize)>,
    redacted: Vec<(usize, usize, Vec<Rect>, Option<u32>)>,
    parts: Vec<Part>,
    attached: Vec<(String, String, String, Vec<u8>)>,
    details: Vec<(Detail, String)>,
    outline: Option<Vec<OutlineItem>>,
    lock: Lock,
    smaller: Option<(f64, u32)>,
    /// What puts content on the pages of a document. Like `Edit`, so that only who asks for some carries the code.
    additions: Vec<(usize, Addition)>,
}

type Addition = Box<dyn Fn(&Maker) -> Result<(), Error> + Send + Sync>;

impl Default for NewFile {
    fn default() -> Self { Self::new() }
}

/// A new file inside the library.
struct Handle(u64);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle came from `pdfr_edit_new` and nothing uses it any more.
        unsafe { ffi::pdfr_edit_close(self.0) };
    }
}

/// Adds what content of the app's own needs to a new file, by its handle.
pub(crate) struct Maker(u64);

impl Maker {
    /// A stream with these entries. Like the others it answers the number of what it made.
    pub fn stream(&self, entries: &str, body: &[u8]) -> Result<i64, Error> { self.add(entries, body, &[]) }

    /// A font file, cut down to `glyphs`.
    pub fn font(&self, entries: &str, file: &[u8], glyphs: &[u32]) -> Result<i64, Error> { self.add(entries, file, glyphs) }

    /// An object that is no stream.
    pub fn text(&self, text: &str) -> Result<i64, Error> { self.add(text, &[], &[]) }

    /// An object with `number` as a reference between two texts.
    pub fn object(&self, before: &str, number: i64, after: &str) -> Result<i64, Error> { self.text(&format!("{before}{number} 0 R{after}")) }

    fn add(&self, text: &str, body: &[u8], keep: &[u32]) -> Result<i64, Error> {
        // SAFETY: the slices are valid for the call and read-only.
        done(unsafe { ffi::pdfr_edit_object(self.0, text.as_ptr(), text.len(), body.as_ptr(), body.len(), keep.as_ptr(), keep.len()) })
    }

    /// See `pdfr_edit_put_on`.
    pub fn put_on(&self, page: usize, flags: u32, body: &[u8], resources: &str) -> Result<(), Error> {
        // SAFETY: as above.
        done(unsafe { ffi::pdfr_edit_put_on(self.0, page as u64, flags, body.as_ptr(), body.len(), resources.as_ptr(), resources.len()) }).map(drop)
    }
}

/// Checks a code, and that a 0 is not what a trapped call left.
fn done(code: i64) -> Result<i64, Error> {
    // SAFETY: reads this thread's trap state.
    if code == 0 && unsafe { ffi::blood_last_trap_code() } != 0 { return Err(Error::Internal); }
    check(code)
}

impl NewFile {
    pub fn new() -> Self {
        Self { docs: vec![], left_out: vec![], redacted: vec![], parts: vec![], attached: vec![], details: vec![], outline: None, lock: Lock::Same, smaller: None, additions: vec![] }
    }

    fn doc(&mut self, doc: &Document) -> usize {
        let at = self.docs.iter().position(|d| Arc::ptr_eq(&d.0, &doc.0));
        at.unwrap_or_else(|| { self.docs.push(doc.clone()); self.docs.len() - 1 })
    }

    /// Has `make` put content on pages of `doc`.
    pub(crate) fn add(&mut self, doc: &Document, make: impl Fn(&Maker) -> Result<(), Error> + Send + Sync + 'static) {
        let at = self.doc(doc);
        self.additions.push((at, Box::new(make)));
    }

    /// Adds a page of `doc`. The same one may be added more than once.
    pub fn page(mut self, doc: &Document, pick: impl Into<Pick>) -> Self {
        let at = self.doc(doc);
        self.parts.push(Part::Page(at, pick.into()));
        self
    }

    /// Adds pages of `doc`, counted from 0.
    pub fn pages<P: Into<Pick>>(self, doc: &Document, picks: impl IntoIterator<Item = P>) -> Self {
        picks.into_iter().fold(self, |e, p| e.page(doc, p))
    }

    /// Adds every page of `doc`.
    pub fn all(self, doc: &Document) -> Self { self.pages(doc, 0..doc.page_count()) }

    /// Adds an empty page of this size in points.
    pub fn blank(mut self, width: f64, height: f64) -> Self {
        self.parts.push(Part::Blank(width, height));
        self
    }

    /// Attaches a file. `mime` and `description` may be empty.
    pub fn attach(mut self, name: &str, mime: &str, description: &str, body: impl Into<Vec<u8>>) -> Self {
        self.attached.push((name.into(), mime.into(), description.into(), body.into()));
        self
    }

    /// Leaves out attachment `index` of [`Document::attachments`].
    pub fn without_attachment(mut self, doc: &Document, index: usize) -> Self {
        let at = self.doc(doc);
        self.left_out.push((at, index));
        self
    }

    /// Takes everything in `areas` of `page` out for good: letters, pixels and pieces of drawings, whether they show or not, and annotations
    /// that reach into them. Paints `color`, 0xRRGGBB, there, if given. `areas` are in points from the top left corner of the page as shown.
    ///
    /// Such a file also goes without what may repeat the content: attachments and scripts of the whole document, tags for screen
    /// readers, details in XML, thumbnails, and outline titles and details that have a removed word in them. Pages of the document that
    /// are not added are not in the file. What was removed is no longer there to find, but the space it took still tells its length.
    pub fn redact(mut self, doc: &Document, page: usize, areas: impl IntoIterator<Item = Rect>, color: Option<u32>) -> Self {
        let at = self.doc(doc);
        self.redacted.push((at, page, areas.into_iter().collect(), color));
        self
    }

    /// Brings the text that was found in scans of `doc`, as [`Document::read_scan`] and [`Document::set_scanned_text`] keep it, so that every program can search,
    /// select and copy it. It lies over the pictures and does not show. It cannot go together with [`NewFile::redact`]; make one file from the other.
    pub fn scanned_text(mut self, doc: &Document) -> Self {
        let from = doc.clone();
        self.add(doc, move |new| from.0.scans.get().map_or(Ok(()), |scans| crate::scan::put_in(new, &from, &**scans)));
        self
    }

    /// Changes a detail, or takes it away when `value` is empty.
    pub fn detail(mut self, which: Detail, value: &str) -> Self {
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

    /// Encrypts the file (AES, 256 bits). It opens with the `user` password and has `rights` then; without any when that is empty. With
    /// the `owner` password there are no limits; when that is empty, the user's does for both.
    pub fn lock(mut self, user: &str, owner: &str, rights: Permissions) -> Self {
        self.lock = Lock::Fresh { user: user.into(), owner: owner.into(), rights };
        self
    }

    /// Compresses everything again and leaves out thumbnails. Loses nothing that shows.
    pub fn smaller(mut self) -> Self {
        self.smaller = Some((0.0, 75));
        self
    }

    /// Like [`NewFile::smaller`], and brings color images finer than `dots` pixels per inch down to it, as JPEGs of `quality` 1 to 100.
    pub fn smaller_images(mut self, dots: f64, quality: u32) -> Self {
        self.smaller = Some((dots, quality));
        self
    }

    /// The areas to clear in document `d`: for each page all of them, as four numbers each, and a color.
    fn redactions(&self, d: usize) -> Vec<(usize, Vec<f64>, i64)> {
        let mut out: Vec<(usize, Vec<f64>, i64)> = vec![];
        for (_, page, areas, color) in self.redacted.iter().filter(|r| r.0 == d) {
            let areas = areas.iter().flat_map(|r| [r.x0, r.y0, r.x1, r.y1].map(f64::from));
            let color = color.map_or(-1, |c| i64::from(c & 0xff_ffff));
            match out.iter_mut().find(|o| o.0 == *page) {
                Some(o) => { o.1.extend(areas); o.2 = color; }
                None => out.push((*page, areas.collect(), color)),
            }
        }
        out
    }

    /// The bytes of the new file.
    pub fn save(&self) -> Result<Vec<u8>, Error> {
        enter_thread();
        let mut h = 0u64;
        // SAFETY: `h` is ours.
        done(unsafe { ffi::pdfr_edit_new(&mut h) })?;
        if h == 0 { return Err(Error::Internal); }
        let edit = Handle(h);
        let h = edit.0;
        // SAFETY, for every call below: slices are valid for the call and only `out` is written, which is exclusively borrowed.
        match &self.lock {
            Lock::Same => {}
            Lock::Open => { done(unsafe { ffi::pdfr_edit_unlock(h) })?; }
            Lock::Fresh { user, owner, rights } => {
                let random = random_bytes()?;
                done(unsafe { ffi::pdfr_edit_lock(h, user.as_ptr(), user.len(), owner.as_ptr(), owner.len(), rights.bits(), random.as_ptr(), random.len()) })?;
            }
        }
        if let Some((dots, quality)) = self.smaller { done(unsafe { ffi::pdfr_edit_smaller(h, dots, quality) })?; }
        for (which, value) in &self.details { done(unsafe { ffi::pdfr_edit_detail(h, *which as u32, value.as_ptr(), value.len()) })?; }
        // Each document is taken from once, so its pages go in together and are put in order after.
        let mut order = vec![0u32; self.parts.len()];
        // The engine in Rust copies the pages only at the end.
        let mut kept = Vec::with_capacity(self.docs.len());
        for (d, doc) in self.docs.iter().enumerate() {
            let mut picks = Vec::new();
            let mut places = Vec::new();
            for (i, part) in self.parts.iter().enumerate() {
                let Part::Page(from, pick) = part else { continue };
                if *from != d { continue; }
                picks.extend([u32::try_from(pick.page).map_err(|_| Error::NoSuchPage)?, u32::from(pick.turns)]);
                places.push(i);
            }
            for (_, index) in self.left_out.iter().filter(|(from, _)| *from == d) { done(unsafe { ffi::pdfr_edit_leave_out(h, *index as u64) })?; }
            for (_, add) in self.additions.iter().filter(|(from, _)| *from == d) { add(&Maker(h))?; }
            kept.push(doc.saved()?);
            let doc = &kept[d];
            let bytes = &doc.0.bytes;
            let redacted = self.redactions(d);
            let first = doc.0.with_handle(|from| {
                // This handle may have been used for another file.
                let redact = |page: usize, areas: &[f64], color: i64| unsafe {
                    crate::ffi::pdfr_redact(from, bytes.as_ptr(), bytes.len(), page as u64, areas.as_ptr(), areas.len(), color)
                };
                for (page, areas, color) in &redacted {
                    let code = redact(*page, areas, *color);
                    // SAFETY: reads this thread's trap state.
                    if code != 0 || unsafe { ffi::blood_last_trap_code() } != 0 { return code; }
                }
                let code = unsafe { ffi::pdfr_edit_take(h, from, bytes.as_ptr(), bytes.len(), picks.as_ptr(), picks.len()) };
                if unsafe { ffi::blood_last_trap_code() } == 0 { for (page, ..) in &redacted { redact(*page, &[], -1); } }
                code
            })?;
            for (k, i) in places.into_iter().enumerate() { order[i] = first as u32 + k as u32; }
        }
        for (i, part) in self.parts.iter().enumerate() {
            if let Part::Blank(w, height) = part { order[i] = done(unsafe { ffi::pdfr_edit_blank(h, *w, *height) })? as u32; }
        }
        for (name, mime, description, body) in &self.attached {
            done(unsafe {
                ffi::pdfr_edit_attach(
                    h, name.as_ptr(), name.len(), mime.as_ptr(), mime.len(), description.as_ptr(), description.len(), body.as_ptr(), body.len(),
                )
            })?;
        }
        done(unsafe { ffi::pdfr_edit_order(h, order.as_ptr(), order.len()) })?;
        if let Some(items) = &self.outline {
            let mut w = Writer(Vec::new());
            w.outline(items);
            done(unsafe { ffi::pdfr_edit_outline(h, w.0.as_ptr(), w.0.len()) })?;
        }
        let mut out = vec![0u8; done(unsafe { ffi::pdfr_edit_finish(h) })? as usize];
        done(unsafe { ffi::pdfr_edit_copy(h, out.as_mut_ptr(), out.len()) })?;
        Ok(out)
    }
}

impl Document {
    /// Opens `bytes` that were written from this document, with the password it was opened with, and shows them the same way: turned, and
    /// with the same layers.
    pub fn reopen(&self, bytes: impl Into<Source>) -> Result<Document, Error> {
        let new = Document::open_with_password(bytes, std::str::from_utf8(&self.0.password).map_err(|_| Error::Internal)?)?;
        let edits = self.0.edits.lock().unwrap_or_else(|e| e.into_inner()).clone();
        for edit in edits.iter() { if let Edit::Look(look) = edit { new.0.look(*look); } }
        Ok(new)
    }

    /// This document, or when something was changed in it, what it is once saved.
    fn saved(&self) -> Result<Document, Error> {
        if self.0.edits.lock().unwrap_or_else(|e| e.into_inner()).is_empty() { return Ok(self.clone()); }
        self.reopen(self.save()?)
    }

    /// The files the document carries: first those of the whole document, then those pinned to pages.
    pub fn attachments(&self) -> Result<Vec<Attachment>, Error> {
        // SAFETY: the document's bytes are valid for the call and read-only.
        let record = self.record(|h, p, n| unsafe { ffi::pdfr_attachments(h, p, n) })?;
        let read = |r: &mut Reader| {
            Some(Attachment {
                name: r.string()?, description: r.string()?, mime: r.string()?, created: r.string()?, modified: r.string()?,
                size: u64::from(r.u32()?) | u64::from(r.u32()?) << 32, page: r.page()?,
            })
        };
        Reader(&record).list(read).ok_or(Error::Internal)
    }

    /// The bytes of attachment `index`.
    pub fn attachment(&self, index: usize) -> Result<Vec<u8>, Error> {
        // SAFETY: as in `attachments`.
        self.record(|h, p, n| unsafe { ffi::pdfr_attachment(h, p, n, index as u64) })
    }
}

/// Random numbers from the system, for a new password.
fn random_bytes() -> Result<[u8; 68], Error> {
    let mut out = [0u8; 68];
    #[cfg(unix)]
    {
        use std::io::Read;
        std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut out)).map_err(|_| Error::Unsupported)?;
        Ok(out)
    }
    #[cfg(windows)]
    {
        #[link(name = "bcryptprimitives", kind = "raw-dylib")]
        extern "system" {
            fn ProcessPrng(out: *mut u8, len: usize) -> i32;
        }
        // SAFETY: `out` is exclusively borrowed and as long as said.
        if unsafe { ProcessPrng(out.as_mut_ptr(), out.len()) } == 0 { return Err(Error::Unsupported); }
        Ok(out)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = &mut out;
        Err(Error::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Destination, Fit, Target};

    /// Pages 100 points wide and 100, 101 and so on high.
    fn steps(count: usize) -> Document {
        let mut objects = vec!["<</Type/Catalog/Pages 2 0 R>>".to_string(), String::new()];
        for i in 0..count { objects.push(format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 {}]>>", 100 + i)); }
        let kids: String = (0..count).map(|i| format!("{} 0 R ", i + 3)).collect();
        objects[1] = format!("<</Type/Pages/Kids[{kids}]/Count {count}>>");
        Document::open(crate::tests::file_of(&objects)).unwrap()
    }

    fn sizes(doc: &Document) -> Vec<(f64, f64)> { (0..doc.page_count()).map(|i| doc.page_size(i).unwrap()).collect() }

    #[test]
    fn pages_of_documents_are_put_in_order() {
        let (a, b) = (steps(3), steps(2));
        let file = NewFile::new().page(&a, Pick { page: 2, turns: 1 }).all(&b).blank(50.0, 60.0).pages(&a, [0, 2]);
        let out = Document::open(file.save().unwrap()).unwrap();
        assert_eq!(sizes(&out), [(102.0, 100.0), (100.0, 100.0), (100.0, 101.0), (50.0, 60.0), (100.0, 100.0), (100.0, 102.0)]);
        assert_eq!(NewFile::new().page(&a, 3).save(), Err(Error::NoSuchPage));
        assert!(NewFile::new().save().is_err());
        assert_eq!(a.page_count(), 3);
    }

    #[test]
    fn a_new_file_gets_attachments_details_an_outline_and_a_password() {
        let doc = steps(2);
        let to = Destination { page: 1, fit: Fit::Keep, x: None, y: Some(20.0) };
        let item = OutlineItem { title: "Żółw".into(), depth: 0, open: false, bold: true, italic: false, color: 255, target: Target::Page(to) };
        let bytes = NewFile::new().all(&doc).attach("a.txt", "text/plain", "", *b"words").detail(Detail::Title, "New").outline(vec![item.clone()])
            .lock("user", "owner", Permissions::NONE).smaller().save().unwrap();
        assert_eq!(Document::open(bytes.clone()).err(), Some(Error::Locked));
        assert_eq!(Document::open_with_password(bytes.clone(), "user").unwrap().permissions(), Ok(Permissions::NONE));
        let out = Document::open_with_password(bytes, "owner").unwrap();
        assert_eq!(out.outline(), Ok(vec![item]));
        assert_eq!(out.info().unwrap().title, "New");
        let files = out.attachments().unwrap();
        assert_eq!((files.len(), files[0].name.as_str(), files[0].size, files[0].page), (1, "a.txt", 5, None));
        assert_eq!(out.attachment(0).unwrap(), b"words");
        let open = NewFile::new().all(&out).without_attachment(&out, 0).unlock().save().unwrap();
        assert!(Document::open(open).unwrap().attachments().unwrap().is_empty());
    }

    #[test]
    fn a_damaged_file_keeps_its_password() {
        let locked = NewFile::new().all(&steps(2)).lock("user", "owner", Permissions::NONE).save().unwrap();
        let at = locked.windows(9).rposition(|w| w == b"startxref").unwrap();
        let doc = Document::open_with_password(locked[..at].to_vec(), "user").unwrap();
        doc.add_annotation(1, &crate::Annotation::new(crate::AnnotationKind::Rectangle, Rect { x0: 1.0, y0: 1.0, x1: 9.0, y1: 9.0 })).unwrap();
        for bytes in [doc.save().unwrap(), NewFile::new().all(&doc).save().unwrap()] {
            assert_eq!(Document::open(bytes.clone()).err(), Some(Error::Locked));
            let again = Document::open_with_password(bytes, "user").unwrap();
            assert_eq!(again.permissions(), Ok(Permissions::NONE));
            assert_eq!((again.page_count(), again.annotations(1).unwrap().len()), (2, 1));
        }
    }

    #[test]
    fn redacted_text_is_gone() {
        let content = "BT /F 10 Tf 5 60 Td (SECRET) Tj 0 30 Td (public) Tj ET";
        let doc = Document::open(crate::tests::file_of(&[
            "<</Type/Catalog/Pages 2 0 R>>".to_string(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".into(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]/Contents 4 0 R/Resources<</Font<</F<</Type/Font/Subtype/Type1/BaseFont/Courier>>>>>>>>".into(),
            format!("<</Length {}>>\nstream\n{content}\nendstream", content.len()),
        ])).unwrap();
        let area = Rect { x0: 0.0, y0: 30.0, x1: 100.0, y1: 45.0 };
        let text = |file: NewFile| Document::open(file.save().unwrap()).unwrap().text(0).unwrap().text;
        assert_eq!(text(NewFile::new().all(&doc).redact(&doc, 0, [area], Some(0))).trim(), "public");
        // The document itself, and other files made of it, still have it.
        assert!(text(NewFile::new().all(&doc)).contains("SECRET"));
        assert_eq!(NewFile::new().all(&doc).redact(&doc, 3, [area], None).save().unwrap_err(), Error::NoSuchPage);
    }
}
