//! The scales a drawing is made to, as its file states them.

use crate::{navigate::Reader, Document, Error, Rect};

/// What lengths and areas mean in a part of a page.
#[derive(Debug, Clone, PartialEq)]
pub struct Scale {
    pub area: Rect,
    /// How the file puts it, such as "1 in = 10 ft".
    pub name: String,
    /// Units of length in a point.
    pub length: f32,
    pub length_unit: String,
    /// Units of area in a square point.
    pub surface: f32,
    pub surface_unit: String,
}

impl Reader<'_> {
    fn scales(&mut self) -> Option<Vec<Scale>> {
        self.list(|r| {
            Some(Scale {
                area: r.rect()?,
                name: r.string()?,
                length: r.f32()?,
                length_unit: r.string()?,
                surface: r.f32()?,
                surface_unit: r.string()?,
            })
        })
    }
}

impl Document {
    /// The scales of `page`. Where two overlap, the later one counts. Maps, and drawings whose two directions have different scales, are
    /// left out.
    pub fn scales(&self, page: usize) -> Result<Vec<Scale>, Error> {
        // SAFETY: the document's bytes are valid for the call and read-only.
        let record = self.record(|h, p, n| unsafe { crate::ffi::pdfr_scales(h, p, n, page as u64) })?;
        Reader(&record).scales().ok_or(Error::Internal)
    }
}
