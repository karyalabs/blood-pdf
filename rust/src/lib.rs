//! Safe Rust API over the Blood PDF renderer. All `unsafe` lives in this file.

use std::sync::Arc;

mod ffi {
    extern "C" {
        pub fn pdfr_page_count(p: *const u8, n: usize) -> i64;
        pub fn pdfr_page_pixels(p: *const u8, n: usize, index: u64, scale: f64) -> i64;
        pub fn pdfr_render(p: *const u8, n: usize, index: u64, scale: f64, out: *mut u8, out_len: usize) -> i64;
        pub fn blood_thread_enter() -> i32;
    }
}

/// Why a call failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The bytes are not a PDF this renderer can read.
    Unreadable,
    /// The page index is past the last page.
    NoSuchPage,
}

/// A rendered page: premultiplied RGBA8, row-major, `width * 4` bytes per row.
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// A PDF document held in memory. Cheap to clone; safe to share across threads.
#[derive(Clone)]
pub struct Document {
    bytes: Arc<[u8]>,
    pages: usize,
}

fn enter_thread() {
    thread_local!(static ENTERED: () = unsafe { ffi::blood_thread_enter(); });
    ENTERED.with(|_| {});
}

impl Document {
    /// Parses `bytes` and counts its pages.
    pub fn open(bytes: impl Into<Arc<[u8]>>) -> Result<Self, Error> {
        enter_thread();
        let bytes = bytes.into();
        // SAFETY: the slice is valid for the call and not written by anyone.
        let n = unsafe { ffi::pdfr_page_count(bytes.as_ptr(), bytes.len()) };
        if n < 0 { return Err(Error::Unreadable); }
        Ok(Self { bytes, pages: n as usize })
    }

    pub fn page_count(&self) -> usize { self.pages }

    /// Pixel size of `page` at `scale` pixels per point.
    pub fn page_pixels(&self, page: usize, scale: f64) -> Result<(u32, u32), Error> {
        if page >= self.pages { return Err(Error::NoSuchPage); }
        enter_thread();
        // SAFETY: as in `open`.
        let wh = unsafe { ffi::pdfr_page_pixels(self.bytes.as_ptr(), self.bytes.len(), page as u64, scale) };
        if wh < 0 { return Err(Error::Unreadable); }
        Ok(((wh >> 32) as u32, (wh & 0xffff_ffff) as u32))
    }

    /// Renders `page` on a white background.
    pub fn render(&self, page: usize, scale: f64) -> Result<Bitmap, Error> {
        let (width, height) = self.page_pixels(page, scale)?;
        let mut rgba = vec![0u8; width as usize * height as usize * 4];
        // SAFETY: `rgba` is exclusively borrowed and exactly sized; the input slice is read-only.
        let r = unsafe {
            ffi::pdfr_render(self.bytes.as_ptr(), self.bytes.len(), page as u64, scale, rgba.as_mut_ptr(), rgba.len())
        };
        if r < 0 { return Err(Error::Unreadable); }
        Ok(Bitmap { width, height, rgba })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn garbage_is_unreadable() {
        assert_eq!(Document::open(&b"not a pdf"[..]).err(), Some(Error::Unreadable));
    }
}
