//! What a page says about itself besides its content.

use std::time::Duration;

use crate::{ffi, navigate::Reader, Document, Error};

/// A font as the file names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontInfo {
    pub name: String,
    /// Such as "TrueType", "Type 1" or "CID TrueType".
    pub kind: String,
    /// Without it, the reader sees another font that is near.
    pub embedded: bool,
    /// Only the letters that the document needs are in the file.
    pub subset: bool,
}

impl Document {
    /// The fonts of `page`, each once and in the order of their names. Those that only annotations use are left out.
    pub fn fonts(&self, page: usize) -> Result<Vec<FontInfo>, Error> {
        // SAFETY: the document's bytes are valid for the call and read-only.
        let record = self.record(|h, p, n| unsafe { ffi::pdfr_fonts(h, p, n, page as u64) })?;
        let read = |r: &mut Reader| {
            let (name, kind, flags) = (r.string()?, r.string()?, r.u8()?);
            Some(FontInfo { name, kind, embedded: flags & 1 != 0, subset: flags & 2 != 0 })
        };
        Reader(&record).list(read).ok_or(Error::Internal)
    }

    /// How long `page` shows in a presentation before the next one comes, if the file says.
    pub fn page_time(&self, page: usize) -> Result<Option<Duration>, Error> {
        let (p, n) = (self.0.bytes.as_ptr(), self.0.bytes.len());
        let mut time = 0;
        self.0.with_handle(|h| {
            // SAFETY: the bytes are those the handle was opened with.
            let answer = unsafe { ffi::pdfr_page_time(h, p, n, page as u64) };
            time = answer;
            answer.min(0)
        })?;
        Ok(u64::try_from(time - 1).ok().map(Duration::from_millis))
    }
}
