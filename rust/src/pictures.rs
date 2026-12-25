//! The pictures on a page: moving, resizing, replacing and deleting them.

use super::{ffi, navigate::Reader, Document, Edit, Error, Rect};

/// A picture that a page shows, from [`Document::pictures`]. A stamp or another annotation is not one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PagePicture {
    pub page: usize,
    number: usize,
    /// What it fills on the page as shown. Parts that a cut around it hides do not count.
    pub area: Rect,
    /// It is part of a drawing that other places may use too, and cannot change.
    pub shared: bool,
}

/// What [`Document::replace_picture`] shows instead.
#[derive(Debug, Clone, PartialEq)]
pub enum NewPicture {
    /// Red, green, blue and how much it covers (0 to 255, the colors not multiplied by it) for each pixel, row by row from the top. Up to 16 million pixels.
    Pixels { width: u32, height: u32, rgba: Vec<u8> },
    /// A JPEG file, which goes into the document as it is. A turn that its EXIF data asks for is not made.
    Jpeg(Vec<u8>),
}

impl Document {
    /// The pictures on `page` in drawing order, so the last one at a place is on top.
    pub fn pictures(&self, page: usize) -> Result<Vec<PagePicture>, Error> {
        // SAFETY: as in `links`.
        let record = self.record(|h, p, n| unsafe { ffi::pdfr_pictures(h, p, n, page as u64) })?;
        let mut number = 0;
        let one = |r: &mut Reader| {
            number += 1;
            Some(PagePicture { page, number: number - 1, area: Rect { x0: r.f32()?, y0: r.f32()?, x1: r.f32()?, y1: r.f32()? }, shared: r.u8()? != 0 })
        };
        Reader(&record).list(one).ok_or(Error::Internal)
    }

    /// Has a picture fill `to`, in every clone of this document. The cut around it goes along, and it keeps its place among what lies over and
    /// under it, unless something would cut it where it goes. [`Document::undo_annotation`] takes it back, and [`Document::save`] writes it. The
    /// file must permit changes; see [`Document::permissions`]. [`Error::Unsupported`] says that it cannot change, or fills another area by now.
    pub fn place_picture(&self, picture: &PagePicture, to: Rect) -> Result<(), Error> { self.change_picture(picture, Some(to), None) }

    /// Like [`Document::place_picture`], with another picture in its place, upright on the page as shown and stretched to `to`.
    pub fn replace_picture(&self, picture: &PagePicture, to: Rect, new: NewPicture) -> Result<(), Error> { self.change_picture(picture, Some(to), Some(new)) }

    /// Takes a picture off its page. A saved copy still has it inside, since that starts with the original: to take one out for good, use [`NewFile::redact`](crate::NewFile::redact).
    pub fn delete_picture(&self, picture: &PagePicture) -> Result<(), Error> { self.change_picture(picture, None, None) }

    fn change_picture(&self, picture: &PagePicture, to: Option<Rect>, new: Option<NewPicture>) -> Result<(), Error> {
        let (page, number) = (picture.page as u64, picture.number as u64);
        let areas: Vec<f64> = [Some(picture.area), to].into_iter().flatten().flat_map(|r| [r.x0, r.y0, r.x1, r.y1]).map(f64::from).collect();
        let (w, h, bytes) = match new {
            None => (0, 0, Vec::new()),
            Some(NewPicture::Jpeg(file)) if !file.is_empty() => (0, 0, file),
            Some(NewPicture::Pixels { width, height, rgba }) if width > 0 && height > 0 && !rgba.is_empty() => (width, height, rgba),
            Some(_) => return Err(Error::Unsupported),
        };
        // SAFETY: the document's bytes, the numbers and the picture are valid for the call and read-only.
        let edit = Edit::made(move |h_, p, n| unsafe {
            ffi::pdfr_change_picture(h_, p, n, page, number, areas.as_ptr(), areas.len(), u64::from(w), u64::from(h), bytes.as_ptr(), bytes.len())
        });
        self.0.edit(edit)?;
        self.0.repainted.store(true, std::sync::atomic::Ordering::Relaxed);
        self.forget_scan(picture.page);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_moves_is_replaced_and_goes_in_every_clone() {
        // A gray picture of one pixel.
        let doc = Document::open(crate::tests::one_page("q 20 0 0 10 10 80 cm BI /W 1 /H 1 /BPC 8 /CS /G ID \x7f EI Q")).unwrap();
        let clone = doc.clone();
        let found = doc.pictures(0).unwrap();
        let [one] = found[..] else { panic!("{found:?}") };
        assert!(!one.shared && (one.area.x1 - one.area.x0 - 20.0).abs() < 0.01);
        let to = Rect { x0: 1.0, y0: 2.0, x1: 41.0, y1: 22.0 };
        doc.place_picture(&one, to).unwrap();
        assert_eq!(doc.place_picture(&one, to), Err(Error::Unsupported));
        let moved = clone.pictures(0).unwrap()[0];
        assert_eq!(moved.area, to);
        let red = NewPicture::Pixels { width: 1, height: 1, rgba: vec![255, 0, 0, 255] };
        clone.replace_picture(&moved, to, red).unwrap();
        let saved = Document::open(doc.save().unwrap()).unwrap();
        assert_eq!(saved.pictures(0).unwrap()[0].area, to);
        assert_eq!(&saved.render(0, 1.0).unwrap().rgba[(10 * saved.page_size(0).unwrap().0.ceil() as usize + 10) * 4..][..4], [255, 0, 0, 255]);
        doc.delete_picture(&doc.pictures(0).unwrap()[0]).unwrap();
        assert_eq!((clone.pictures(0).unwrap(), doc.undo_annotation(), clone.pictures(0).unwrap().len()), (vec![], Ok(Some(0)), 1));
        assert_eq!(doc.replace_picture(&moved, to, NewPicture::Jpeg(b"no".to_vec())), Err(Error::Unsupported));
    }
}
