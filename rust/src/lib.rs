//! Safe Rust API over the Blood PDF renderer. All `unsafe` lives in this file.

use std::sync::{Arc, Mutex};

mod ffi {
    extern "C" {
        pub fn pdfr_open(p: *const u8, n: usize, handle: *mut u64) -> i64;
        pub fn pdfr_close(handle: u64) -> i64;
        pub fn pdfr_page_size(handle: u64, p: *const u8, n: usize, index: u64, size: *mut f64, size_len: usize) -> i64;
        #[allow(clippy::too_many_arguments)]
        pub fn pdfr_render(
            handle: u64, p: *const u8, n: usize, index: u64, scale: f64,
            x: u32, y: u32, w: u32, h: u32, out: *mut u8, out_len: usize,
        ) -> i64;
        pub fn blood_thread_enter() -> i32;
        pub fn blood_last_trap_code() -> i32;
    }
}

/// Why a call failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The bytes are not a PDF this renderer can read.
    Unreadable,
    /// The page index is past the last page.
    NoSuchPage,
    /// The page needs a PDF feature the renderer does not have yet.
    Unsupported,
    /// The file or the requested size is past a safety limit.
    TooLarge,
    /// A bug in the renderer. The document stays usable.
    Internal,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Error::Unreadable => "not a readable PDF",
            Error::NoSuchPage => "no such page",
            Error::Unsupported => "unsupported PDF feature",
            Error::TooLarge => "past a safety limit",
            Error::Internal => "internal renderer error",
        })
    }
}

impl std::error::Error for Error {}

fn check(code: i64) -> Result<i64, Error> {
    match code {
        0.. => Ok(code),
        -2 => Err(Error::NoSuchPage),
        -4 => Err(Error::Unsupported),
        -5 => Err(Error::TooLarge),
        -1 => Err(Error::Unreadable),
        _ => Err(Error::Internal),
    }
}

/// Rendered pixels: premultiplied RGBA8, row-major, `width * 4` bytes per row.
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// A pixel rectangle of a page drawn at some scale. Parts past the page's edge come out white.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tile {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// A PDF document held in memory. Cheap to clone; safe to share across threads, which render
/// in parallel.
#[derive(Clone)]
pub struct Document(Arc<Inner>);

struct Inner {
    bytes: Arc<[u8]>,
    pages: usize,
    /// Open handles no thread is using. A thread that finds none opens another, so there are
    /// as many as threads that ever rendered at once.
    idle: Mutex<Vec<u64>>,
}

fn enter_thread() {
    // SAFETY: called once on each thread, before any other call into the library.
    thread_local!(static ENTERED: () = unsafe { ffi::blood_thread_enter(); });
    ENTERED.with(|_| {});
}

fn open_handle(bytes: &[u8]) -> Result<(u64, usize), Error> {
    enter_thread();
    let mut handle = 0u64;
    // SAFETY: the slice is valid for the call and not written by anyone; `handle` is ours.
    let pages = check(unsafe { ffi::pdfr_open(bytes.as_ptr(), bytes.len(), &mut handle) })?;
    // A trapped call returns 0 without storing a handle.
    if handle == 0 { return Err(Error::Internal); }
    Ok((handle, pages as usize))
}

impl Inner {
    /// Runs `call` with a handle of this thread's own.
    fn with_handle(&self, call: impl FnOnce(u64) -> i64) -> Result<i64, Error> {
        enter_thread();
        let idle = self.idle.lock().unwrap_or_else(|e| e.into_inner()).pop();
        let handle = match idle {
            Some(h) => h,
            None => open_handle(&self.bytes)?.0,
        };
        let code = call(handle);
        // SAFETY: reads this thread's trap state.
        if code == 0 && unsafe { ffi::blood_last_trap_code() } != 0 {
            // The trapped call never gave the document back, so the handle is spent.
            return Err(Error::Internal);
        }
        self.idle.lock().unwrap_or_else(|e| e.into_inner()).push(handle);
        check(code)
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        enter_thread();
        for h in self.idle.get_mut().unwrap_or_else(|e| e.into_inner()).drain(..) {
            // SAFETY: the handle came from `pdfr_open` and nothing uses it any more.
            unsafe { ffi::pdfr_close(h) };
        }
    }
}

impl Document {
    /// Parses `bytes` and finds its pages.
    pub fn open(bytes: impl Into<Arc<[u8]>>) -> Result<Self, Error> {
        let bytes = bytes.into();
        let (handle, pages) = open_handle(&bytes)?;
        Ok(Self(Arc::new(Inner { bytes, pages, idle: Mutex::new(vec![handle]) })))
    }

    pub fn page_count(&self) -> usize { self.0.pages }

    /// Width and height of `page` in points, as shown (cropped and rotated).
    pub fn page_size(&self, page: usize) -> Result<(f64, f64), Error> {
        let mut size = [0f64; 2];
        let bytes = &self.0.bytes;
        // SAFETY: both buffers are valid for the call, and `size` is exclusively borrowed.
        self.0.with_handle(|h| unsafe {
            ffi::pdfr_page_size(h, bytes.as_ptr(), bytes.len(), page as u64, size.as_mut_ptr(), size.len())
        })?;
        Ok((size[0], size[1]))
    }

    /// Pixel size of `page` at `scale` pixels per point.
    pub fn page_pixels(&self, page: usize, scale: f64) -> Result<(u32, u32), Error> {
        let (w, h) = self.page_size(page)?;
        // Rounded up, less float noise, like `pdfrender.pixels_for`.
        let px = |points: f64| (points * scale + 0.999_999).floor().max(1.0);
        let (w, h) = (px(w), px(h));
        if !(w < u32::MAX as f64 && h < u32::MAX as f64) { return Err(Error::TooLarge); }
        Ok((w as u32, h as u32))
    }

    /// Renders all of `page` on a white background.
    pub fn render(&self, page: usize, scale: f64) -> Result<Bitmap, Error> {
        let (width, height) = self.page_pixels(page, scale)?;
        self.render_tile(page, scale, Tile { x: 0, y: 0, width, height })
    }

    /// Renders one tile of `page`, as cut from the whole page drawn at `scale`.
    pub fn render_tile(&self, page: usize, scale: f64, tile: Tile) -> Result<Bitmap, Error> {
        let Tile { x, y, width, height } = tile;
        // The renderer refuses canvases past 256 MiB; refuse here before allocating one.
        let len = u64::from(width) * u64::from(height) * 4;
        if len == 0 || len > 256 * 1024 * 1024 { return Err(Error::TooLarge); }
        let mut rgba = vec![0u8; len as usize];
        let bytes = &self.0.bytes;
        // SAFETY: `rgba` is exclusively borrowed and exactly sized; the input slice is read-only.
        self.0.with_handle(|h| unsafe {
            ffi::pdfr_render(
                h, bytes.as_ptr(), bytes.len(), page as u64, scale, x, y, width, height, rgba.as_mut_ptr(), rgba.len(),
            )
        })?;
        Ok(Bitmap { width, height, rgba })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-page PDF with two shapes, one of them clipped.
    fn sample() -> Vec<u8> {
        let content = "q 10 10 m 90 20 l 40 95 l h W n 0.2 0.5 0.9 rg 0 0 100 100 re f Q 3 w 5 5 m 95 60 l S";
        let objects = [
            "<</Type/Catalog/Pages 2 0 R>>".to_string(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_string(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]/Contents 4 0 R>>".to_string(),
            format!("<</Length {}>>\nstream\n{content}\nendstream", content.len()),
        ];
        let mut out = String::from("%PDF-1.4\n");
        let mut offsets = Vec::new();
        for (i, o) in objects.iter().enumerate() {
            offsets.push(out.len());
            out += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
        }
        let xref = out.len();
        out += "xref\n0 5\n0000000000 65535 f \n";
        for o in offsets { out += &format!("{o:010} 00000 n \n"); }
        out += &format!("trailer\n<</Size 5/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF\n");
        out.into_bytes()
    }

    #[test]
    fn garbage_is_unreadable() {
        assert_eq!(Document::open(&b"not a pdf"[..]).err(), Some(Error::Unreadable));
    }

    #[test]
    fn missing_pages_and_huge_tiles_are_refused() {
        let doc = Document::open(sample()).unwrap();
        assert_eq!(doc.page_count(), 1);
        assert_eq!(doc.page_size(0), Ok((100.0, 100.0)));
        assert_eq!(doc.page_size(1), Err(Error::NoSuchPage));
        assert_eq!(doc.render(0, 1e6).err(), Some(Error::TooLarge));
        assert!(doc.render(0, 1.0).is_ok());
    }

    #[test]
    fn threads_render_tiles_that_match_the_page() {
        let doc = Document::open(sample()).unwrap();
        let whole = doc.render(0, 2.0).unwrap();
        assert!(whole.rgba.chunks(4).any(|p| p != [255; 4]));
        std::thread::scope(|s| {
            for n in 0..8u32 {
                let (doc, whole) = (doc.clone(), &whole);
                s.spawn(move || {
                    let tile = Tile { x: n % 4 * 50, y: n / 4 * 100, width: 50, height: 100 };
                    for _ in 0..20 {
                        let part = doc.render_tile(0, 2.0, tile).unwrap();
                        for (row, got) in part.rgba.chunks(200).enumerate() {
                            let at = ((tile.y as usize + row) * 200 + tile.x as usize) * 4;
                            assert!(got.iter().zip(&whole.rgba[at..at + 200]).all(|(a, b)| a.abs_diff(*b) <= 2));
                        }
                    }
                });
            }
        });
    }
}
