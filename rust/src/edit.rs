//! New files made of pages of others: reorder, delete, turn, insert, extract, split and merge, with attachments, details, the
//! outline, passwords and a smaller copy.

use std::sync::Arc;

use crate::navigate::{Reader, Writer};
use crate::{check, enter_thread, Document, Error, OutlineItem};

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

/// What those may do who open a file with the user's password. Programs are free to ignore it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rights {
    pub print: bool,
    pub change: bool,
    pub copy: bool,
    pub comment: bool,
    pub fill_in: bool,
    /// Reorder, turn, add and delete pages.
    pub assemble: bool,
}

impl Rights {
    pub const ALL: Self = Self { print: true, change: true, copy: true, comment: true, fill_in: true, assemble: true };
    pub const NONE: Self = Self { print: false, change: false, copy: false, comment: false, fill_in: false, assemble: false };

    fn bits(self) -> u32 {
        let given = [(self.print, 4 | 2048), (self.change, 8), (self.copy, 16), (self.comment, 32), (self.fill_in, 256), (self.assemble, 1024)];
        given.iter().filter(|(on, _)| *on).map(|(_, bits)| bits).sum()
    }
}

enum Part { Page(usize, Pick), Blank(f64, f64) }

enum Lock { Same, Open, Fresh { user: String, owner: String, rights: Rights } }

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
    parts: Vec<Part>,
    attached: Vec<(String, String, String, Vec<u8>)>,
    details: Vec<(Detail, String)>,
    outline: Option<Vec<OutlineItem>>,
    lock: Lock,
    smaller: Option<(f64, u32)>,
}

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

/// Checks a code, and that a 0 is not what a trapped call left.
fn done(code: i64) -> Result<i64, Error> {
    // SAFETY: reads this thread's trap state.
    if code == 0 && unsafe { ffi::blood_last_trap_code() } != 0 { return Err(Error::Internal); }
    check(code)
}

impl NewFile {
    pub fn new() -> Self {
        Self { docs: vec![], left_out: vec![], parts: vec![], attached: vec![], details: vec![], outline: None, lock: Lock::Same, smaller: None }
    }

    fn doc(&mut self, doc: &Document) -> usize {
        let at = self.docs.iter().position(|d| Arc::ptr_eq(&d.0, &doc.0));
        at.unwrap_or_else(|| { self.docs.push(doc.clone()); self.docs.len() - 1 })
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
    pub fn lock(mut self, user: &str, owner: &str, rights: Rights) -> Self {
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
            let doc = &doc.saved()?;
            let bytes = &doc.0.bytes;
            let first = doc.0.with_handle(|from| unsafe { ffi::pdfr_edit_take(h, from, bytes.as_ptr(), bytes.len(), picks.as_ptr(), picks.len()) })?;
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
    /// This document, or when something was changed in it, what it is once saved.
    fn saved(&self) -> Result<Document, Error> {
        if self.0.edits.lock().unwrap_or_else(|e| e.into_inner()).is_empty() { return Ok(self.clone()); }
        let password = std::str::from_utf8(&self.0.password).map_err(|_| Error::Internal)?;
        Document::open_with_password(self.save()?, password)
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
            .lock("user", "owner", Rights::NONE).smaller().save().unwrap();
        assert_eq!(Document::open(bytes.clone()).err(), Some(Error::Locked));
        let out = Document::open_with_password(bytes, "owner").unwrap();
        assert_eq!(out.outline(), Ok(vec![item]));
        assert_eq!(out.info().unwrap().title, "New");
        let files = out.attachments().unwrap();
        assert_eq!((files.len(), files[0].name.as_str(), files[0].size, files[0].page), (1, "a.txt", 5, None));
        assert_eq!(out.attachment(0).unwrap(), b"words");
        let open = NewFile::new().all(&out).without_attachment(&out, 0).unlock().save().unwrap();
        assert!(Document::open(open).unwrap().attachments().unwrap().is_empty());
    }
}
