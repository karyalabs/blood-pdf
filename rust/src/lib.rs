//! Safe Rust API over the Blood PDF renderer.

mod annotate;
mod compare;
mod edit;
mod facts;
mod fonts;
mod form;
mod handwritten;
mod lines;
mod look;
mod measure;
mod navigate;
mod page_line;
mod pictures;
mod print;
mod scan;
#[cfg(feature = "shaping")]
mod shaping;
#[cfg(feature = "signatures")]
mod sign;
mod source;
mod structure;
mod text;
mod xfdf;

pub use annotate::{Annotation, AnnotationId, AnnotationKind, LineEnd};
pub use compare::{compare, Change, ChangeKind, CompareOptions, Comparison, Place, Version};
pub use edit::{Attachment, Detail, NewFile, Pick};
pub use facts::FontInfo;
pub use form::{Field, FieldId, FieldKind, FieldValue, Request, Submit, SubmitFormat};
pub use handwritten::{Handwritten, HANDWRITTEN};
pub use lines::{LineBar, LineChange, LineLook, TextLine};
pub use look::{Layer, Opening, PageLayout, SidePanel};
pub use measure::Scale;
pub use navigate::{Destination, Fit, Info, Link, OutlineItem, Target};
pub use page_line::{LinePlace, PageLine};
pub use pictures::{NewPicture, PagePicture};
pub use print::Permissions;
#[cfg(feature = "signatures")]
pub use sign::{Check, Outcome, Permits, SignError, SignOptions, Signature, Trust, Verdict};
#[cfg(feature = "scans")]
pub use scan::SystemReader;
pub use scan::{ScanError, ScanReader, ScannedLine, ScannedWord};
pub use source::Source;
pub use structure::{Break, Format, Part, Role, Structure, Style};
pub use text::{find, find_with, FindOptions, PageText, Rect};
pub use xfdf::{AddedComments, WrittenComments};

use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

#[cfg(feature = "rust-engine")]
use blood_pdf_native::engine::calls as ffi;
#[cfg(not(feature = "rust-engine"))]
mod ffi {
    extern "C" {
        pub fn pdfr_open(p: *const u8, n: usize, password: *const u8, password_len: usize, handle: *mut u64) -> i64;
        pub fn pdfr_close(handle: u64) -> i64;
        pub fn pdfr_page_size(handle: u64, p: *const u8, n: usize, index: u64, size: *mut f64, size_len: usize) -> i64;
        #[allow(clippy::too_many_arguments)]
        pub fn pdfr_render(
            handle: u64, p: *const u8, n: usize, index: u64, scale: f64,
            x: u32, y: u32, w: u32, h: u32, out: *mut u8, out_len: usize,
        ) -> i64;
        pub fn pdfr_font_wanted(handle: u64, p: *const u8, n: usize) -> i64;
        pub fn pdfr_font_files(slot: u64, out: *mut u8, out_len: usize) -> i64;
        pub fn pdfr_add_font(handle: u64, p: *const u8, n: usize, slot: u64, font: *const u8, font_len: usize) -> i64;
        pub fn pdfr_text(handle: u64, p: *const u8, n: usize, index: u64, size: *mut u64, size_len: usize) -> i64;
        #[allow(clippy::too_many_arguments)]
        pub fn pdfr_text_copy(
            handle: u64, p: *const u8, n: usize, text: *mut u8, text_len: usize,
            offsets: *mut u32, offsets_len: usize, boxes: *mut f32, boxes_len: usize,
        ) -> i64;
        pub fn pdfr_links(handle: u64, p: *const u8, n: usize, index: u64) -> i64;
        pub fn pdfr_structure(handle: u64, p: *const u8, n: usize, index: u64) -> i64;
        pub fn pdfr_export(handle: u64, p: *const u8, n: usize, from: u64, to: u64, format: u32) -> i64;
        pub fn pdfr_outline(handle: u64, p: *const u8, n: usize) -> i64;
        pub fn pdfr_page_labels(handle: u64, p: *const u8, n: usize) -> i64;
        pub fn pdfr_info(handle: u64, p: *const u8, n: usize) -> i64;
        pub fn pdfr_fields(handle: u64, p: *const u8, n: usize, index: u64) -> i64;
        pub fn pdfr_set_text(handle: u64, p: *const u8, n: usize, id: u64, text: *const u8, text_len: usize) -> i64;
        pub fn pdfr_set_on(handle: u64, p: *const u8, n: usize, id: u64, on: u32) -> i64;
        pub fn pdfr_set_picked(handle: u64, p: *const u8, n: usize, id: u64, rows: *const u32, rows_len: usize) -> i64;
        pub fn pdfr_start(handle: u64, p: *const u8, n: usize, now: f64) -> i64;
        pub fn pdfr_press(handle: u64, p: *const u8, n: usize, id: u64) -> i64;
        pub fn pdfr_reset(handle: u64, p: *const u8, n: usize) -> i64;
        pub fn pdfr_requests(handle: u64, p: *const u8, n: usize) -> i64;
        pub fn pdfr_submission(handle: u64, p: *const u8, n: usize, format: u32, names: *const u8, names_len: usize, empty: u32) -> i64;
        pub fn pdfr_save(handle: u64, p: *const u8, n: usize) -> i64;
        pub fn pdfr_copy(handle: u64, p: *const u8, n: usize, out: *mut u8, out_len: usize) -> i64;
        pub fn pdfr_permissions(handle: u64, p: *const u8, n: usize) -> i64;
        pub fn pdfr_print_copy(handle: u64, p: *const u8, n: usize) -> i64;
        pub fn pdfr_layers(handle: u64, p: *const u8, n: usize) -> i64;
        pub fn pdfr_show_layer(handle: u64, p: *const u8, n: usize, i: u64, shown: u32) -> i64;
        pub fn pdfr_redact(handle: u64, p: *const u8, n: usize, page: u64, areas: *const f64, areas_len: usize, color: i64) -> i64;
        pub fn pdfr_turn_view(handle: u64, p: *const u8, n: usize, quarters: i32) -> i64;
        pub fn pdfr_scales(handle: u64, p: *const u8, n: usize, index: u64) -> i64;
        pub fn pdfr_fonts(handle: u64, p: *const u8, n: usize, index: u64) -> i64;
        pub fn pdfr_page_time(handle: u64, p: *const u8, n: usize, index: u64) -> i64;
        pub fn pdfr_opening(handle: u64, p: *const u8, n: usize) -> i64;
        pub fn pdfr_recolor(pixels: *mut u8, len: usize, paper: u32, ink: u32) -> i64;
        pub fn pdfr_annotations(handle: u64, p: *const u8, n: usize, index: u64) -> i64;
        pub fn pdfr_add_annotation(handle: u64, p: *const u8, n: usize, index: u64, record: *const u8, record_len: usize) -> i64;
        pub fn pdfr_add_picture(handle: u64, p: *const u8, n: usize, index: u64, record: *const u8, record_len: usize, width: u64, height: u64, pixels: *const u8, len: usize) -> i64;
        pub fn pdfr_change_annotation(handle: u64, p: *const u8, n: usize, record: *const u8, record_len: usize) -> i64;
        pub fn pdfr_delete_annotation(handle: u64, p: *const u8, n: usize, id: u64) -> i64;
        pub fn pdfr_undo_annotation(handle: u64, p: *const u8, n: usize, redo: u32) -> i64;
        pub fn pdfr_lines(handle: u64, p: *const u8, n: usize, index: u64) -> i64;
        #[allow(clippy::too_many_arguments)]
        pub fn pdfr_change_line(handle: u64, p: *const u8, n: usize, index: u64, line: u64, was: *const u8, was_len: usize, text: *const u8, text_len: usize) -> i64;
        pub fn pdfr_flow_line(handle: u64, p: *const u8, n: usize, index: u64, line: u64, was: *const u8, was_len: usize, text: *const u8, text_len: usize) -> i64;
        pub fn pdfr_pictures(handle: u64, p: *const u8, n: usize, index: u64) -> i64;
        #[allow(clippy::too_many_arguments)]
        pub fn pdfr_change_picture(handle: u64, p: *const u8, n: usize, index: u64, number: u64, areas: *const f64, areas_len: usize, w: u64, h: u64, bytes: *const u8, bytes_len: usize) -> i64;
        pub fn pdfr_can_undo(handle: u64, p: *const u8, n: usize) -> i64;
        #[cfg(feature = "signatures")]
        pub fn pdfr_signatures(handle: u64, p: *const u8, n: usize, trusted: *const u8, trusted_len: usize, now: i64) -> i64;
        #[cfg(feature = "signatures")]
        #[allow(clippy::too_many_arguments)]
        pub fn pdfr_sign(
            handle: u64, p: *const u8, n: usize, key: *const u8, key_len: usize, password: *const u8, password_len: usize,
            certs: *const u8, certs_len: usize, words: *const u8, words_len: usize, index: u64, area: *const f64, area_len: usize,
            permits: u64, now: i64,
        ) -> i64;
        #[cfg(feature = "signatures")]
        pub fn pdfr_refusal(handle: u64, p: *const u8, n: usize) -> i64;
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
    /// The page needs a PDF feature the renderer does not have yet, or a field does not take the value.
    Unsupported,
    /// The file is encrypted, and the password given, or none, does not open it.
    Locked,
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
            Error::Locked => "needs a password, or another one",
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
        -9 => Err(Error::Locked),
        _ => Err(Error::Internal),
    }
}

/// Rendered pixels: premultiplied RGBA8, row-major, `width * 4` bytes per row.
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Bitmap {
    /// Puts a drawn page on paper of color `paper`, with `ink` for black, both 0xRRGGBB. With paper darker than the ink, light and
    /// dark trade places while red stays red. Pictures on the page change too.
    pub fn recolor(&mut self, paper: u32, ink: u32) {
        enter_thread();
        // SAFETY: the pixels are exclusively borrowed.
        unsafe { ffi::pdfr_recolor(self.rgba.as_mut_ptr(), self.rgba.len(), paper, ink) };
    }
}

/// A pixel rectangle of a page drawn at some scale. Parts past the page's edge come out white.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tile {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// A change that every open handle has to make for itself, in the same order.
#[derive(Clone)]
enum Edit {
    Look(look::Look),
    Made(Call),
    /// One after which the form's scripts may ask for something.
    Scripted(Call),
}

/// Makes a change in a handle to the document with these bytes. Every kind comes from the method of its own that makes it, and nothing else
/// names what it calls, so an app that never uses the method does not carry the code either.
type Call = Arc<dyn Fn(u64, *const u8, usize) -> i64 + Send + Sync>;

impl Edit {
    fn made(call: impl Fn(u64, *const u8, usize) -> i64 + Send + Sync + 'static) -> Self { Self::Made(Arc::new(call)) }
    fn scripted(call: impl Fn(u64, *const u8, usize) -> i64 + Send + Sync + 'static) -> Self { Self::Scripted(Arc::new(call)) }
}

/// An open PDF document. Cheap to clone; safe to share across threads, which render
/// in parallel.
#[derive(Clone)]
pub struct Document(Arc<Inner>);

struct Inner {
    bytes: Source,
    /// What opens the file; empty when it needs nothing.
    password: Box<[u8]>,
    pages: usize,
    /// Open handles no thread is using, with how many of `edits` each has seen. A thread that finds none
    /// opens another, so there are as many as threads that ever rendered at once.
    idle: Mutex<Vec<(u64, usize)>>,
    /// Everything done to the document so far.
    edits: Mutex<Arc<Vec<Edit>>>,
    /// What the form asked for and nobody took yet.
    asked: Mutex<Vec<Request>>,
    /// The text found in pictures, once some was.
    scans: OnceLock<Box<dyn scan::Overlay>>,
    /// A picture was changed, which an undo may take back.
    repainted: AtomicBool,
}

fn enter_thread() {
    // SAFETY: called once on each thread, before any other call into the library.
    thread_local!(static ENTERED: () = unsafe { ffi::blood_thread_enter(); });
    ENTERED.with(|_| {});
}

/// Starts the engine, which the first call would do otherwise: up to a third of a millisecond, once for each process. A program can do
/// it on another thread before anyone opens a file.
pub fn start() {
    // No file is this short, and the answer does not matter.
    let _ = open_handle(&[], &[]);
}

fn open_handle(bytes: &[u8], password: &[u8]) -> Result<(u64, usize), Error> {
    enter_thread();
    let mut handle = 0u64;
    #[cfg(feature = "rust-engine")]
    blood_pdf_native::engine::fonts::look_with(fonts::to_keep);
    // SAFETY: both slices are valid for the call and not written by anyone; `handle` is ours.
    let pages = check(unsafe { ffi::pdfr_open(bytes.as_ptr(), bytes.len(), password.as_ptr(), password.len(), &mut handle) })?;
    // A trapped call returns 0 without storing a handle.
    if handle == 0 { return Err(Error::Internal); }
    Ok((handle, pages as usize))
}

/// What a call answers when the page needs a font from the system.
const FONT_WANTED: i64 = -8;
/// What a refused call answers.
const NOT_DONE: i64 = -4;
/// A page has no room for the lines that its text would take.
const NO_ROOM: i64 = -10;

impl Inner {
    /// Gives `handle` the system font its last call stopped for.
    fn supply_font(&self, handle: u64) -> i64 {
        let (p, n) = (self.bytes.as_ptr(), self.bytes.len());
        let mut names = [0u8; 1024];
        // SAFETY: the document's bytes, `names` and the font are valid for each call, and `names` is
        // exclusively borrowed.
        unsafe {
            let slot = ffi::pdfr_font_wanted(handle, p, n);
            if slot < 0 { return slot; }
            let len = ffi::pdfr_font_files(slot as u64, names.as_mut_ptr(), names.len());
            let names = std::str::from_utf8(&names[..len.max(0) as usize]).unwrap_or("");
            let font = fonts::first_of(names);
            ffi::pdfr_add_font(handle, p, n, slot as u64, font.as_ptr(), font.len())
        }
    }

    /// Runs `call` with a handle of this thread's own, again for each system font it turns out to need.
    fn with_handle(&self, call: impl FnMut(u64) -> i64) -> Result<i64, Error> {
        let edits = self.edits.lock().unwrap_or_else(|e| e.into_inner()).clone();
        self.with_handle_at(&edits, 0, call)
    }

    fn put(&self, handle: u64, edit: &Edit) -> i64 {
        let (p, n) = (self.bytes.as_ptr(), self.bytes.len());
        // SAFETY: the document's bytes are valid for each call and read-only.
        unsafe {
            match edit {
                Edit::Look(look::Look::Layer(i, shown)) => ffi::pdfr_show_layer(handle, p, n, *i as u64, u32::from(*shown)),
                Edit::Look(look::Look::Turn(quarters)) => ffi::pdfr_turn_view(handle, p, n, *quarters),
                Edit::Made(call) | Edit::Scripted(call) => call(handle, p, n),
            }
        }
    }

    fn look(&self, look: look::Look) { Arc::make_mut(&mut self.edits.lock().unwrap_or_else(|e| e.into_inner())).push(Edit::Look(look)); }

    /// Makes a change, and has the other handles make it before they are used again. Does nothing when it is refused.
    fn edit(&self, edit: Edit) -> Result<i64, Error> {
        let mut edits = self.edits.lock().unwrap_or_else(|e| e.into_inner());
        let scripted = matches!(edit, Edit::Scripted(_));
        let answer = self.with_handle_at(&edits, 1, |h| {
            if !scripted { return self.put(h, &edit); }
            // Changes made again for this handle asked for the same things before.
            self.requests(h);
            let code = self.put(h, &edit);
            // SAFETY: reads this thread's trap state.
            if code == 0 && unsafe { ffi::blood_last_trap_code() } != 0 { return code; }
            let asked = self.requests(h);
            if !asked.is_empty() { self.asked.lock().unwrap_or_else(|e| e.into_inner()).extend(asked); }
            code
        })?;
        Arc::make_mut(&mut edits).push(edit);
        Ok(answer)
    }

    /// Takes what the form asked for in `handle`.
    fn requests(&self, handle: u64) -> Vec<Request> {
        let (p, n) = (self.bytes.as_ptr(), self.bytes.len());
        // SAFETY: the document's bytes are valid and read-only, and `out` is exclusively borrowed and sized as asked.
        unsafe {
            let len = ffi::pdfr_requests(handle, p, n);
            if len <= 0 { return Vec::new(); }
            let mut out = vec![0u8; len as usize];
            if ffi::pdfr_copy(handle, p, n, out.as_mut_ptr(), out.len()) < 0 { return Vec::new(); }
            navigate::Reader(&out).requests().unwrap_or_default()
        }
    }

    /// Like `with_handle`, with a handle that has seen exactly `edits`. `call` itself makes `more` edits when it succeeds.
    fn with_handle_at(&self, edits: &[Edit], more: usize, mut call: impl FnMut(u64) -> i64) -> Result<i64, Error> {
        enter_thread();
        let idle = {
            let mut idle = self.idle.lock().unwrap_or_else(|e| e.into_inner());
            // One that has seen later edits is of no use to a caller that has not.
            idle.iter().rposition(|h| h.1 <= edits.len()).map(|i| idle.remove(i))
        };
        let (handle, seen) = match idle {
            Some(h) => h,
            None => (open_handle(&self.bytes, &self.password)?.0, 0),
        };
        for edit in &edits[seen..] { while self.put(handle, edit) == FONT_WANTED && self.supply_font(handle) == 0 {} }
        let mut code = call(handle);
        while code == FONT_WANTED {
            code = self.supply_font(handle);
            if code == 0 { code = call(handle); }
        }
        // SAFETY: reads this thread's trap state.
        if code == 0 && unsafe { ffi::blood_last_trap_code() } != 0 {
            // The trapped call never gave the document back, so the handle is spent.
            return Err(Error::Internal);
        }
        self.idle.lock().unwrap_or_else(|e| e.into_inner()).push((handle, edits.len() + if code < 0 { 0 } else { more }));
        check(code)
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        enter_thread();
        for (h, _) in self.idle.get_mut().unwrap_or_else(|e| e.into_inner()).drain(..) {
            // SAFETY: the handle came from `pdfr_open` and nothing uses it any more.
            unsafe { ffi::pdfr_close(h) };
        }
    }
}

impl Document {
    /// Parses `bytes` and finds its pages. [`Error::Locked`] asks for [`Document::open_with_password`].
    /// [`Source::file`] opens a file without reading all of it.
    pub fn open(bytes: impl Into<Source>) -> Result<Self, Error> { Self::open_with_password(bytes, "") }

    /// Opens an encrypted file with its user or owner password. Other files open too.
    pub fn open_with_password(bytes: impl Into<Source>, password: &str) -> Result<Self, Error> {
        let bytes = bytes.into();
        let password: Box<[u8]> = password.as_bytes().into();
        let (handle, pages) = open_handle(&bytes, &password)?;
        Ok(Self(Arc::new(Inner { bytes, password, pages, idle: Mutex::new(vec![(handle, 0)]), edits: Mutex::default(), asked: Mutex::default(), scans: OnceLock::new(), repainted: AtomicBool::new(false) })))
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

    /// The part of the file's own space that `page` shows, and how many quarters it is turned clockwise.
    pub(crate) fn page_place(&self, page: usize) -> Result<([f64; 4], u8), Error> {
        let mut v = [0f64; 7];
        let bytes = &self.0.bytes;
        // SAFETY: as in `page_size`.
        self.0.with_handle(|h| unsafe { ffi::pdfr_page_size(h, bytes.as_ptr(), bytes.len(), page as u64, v.as_mut_ptr(), v.len()) })?;
        Ok(([v[2], v[3], v[4], v[5]], v[6] as u8 % 4))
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
        self.render_into(page, scale, Tile { x, y, width, height }, &mut rgba)?;
        Ok(Bitmap { width, height, rgba })
    }

    /// Like [`Document::render_tile`], with `threads` threads, this one among them, each drawing strips of the tile. Every thread
    /// reads the page for itself, so this pays off on large bitmaps of pages that take long, and less on plain text. The first
    /// time, each of them also opens the document and decodes its fonts, its images, and of large JPEG and JPEG 2000 images its part.
    pub fn render_tile_parallel(&self, page: usize, scale: f64, tile: Tile, threads: usize) -> Result<Bitmap, Error> {
        let Tile { x, y, width, height } = tile;
        let threads = threads.min(height as usize / 64);
        if threads < 2 { return self.render_tile(page, scale, tile); }
        let len = u64::from(width) * u64::from(height) * 4;
        if len == 0 || len > 256 * 1024 * 1024 { return Err(Error::TooLarge); }
        let mut rgba = vec![0u8; len as usize];
        // One strip for each thread: every strip costs a pass over the page's content, and one over a large image's data.
        let rows = (height as usize).div_ceil(threads);
        let strips = Mutex::new(rgba.chunks_mut(rows * width as usize * 4).enumerate());
        let work = || loop {
            let next = strips.lock().unwrap_or_else(|e| e.into_inner()).next();
            let Some((i, out)) = next else { return Ok(()) };
            let strip = Tile { x, y: y.saturating_add((i * rows) as u32), width, height: (out.len() / 4 / width as usize) as u32 };
            self.render_into(page, scale, strip, out)?;
        };
        std::thread::scope(|s| {
            let others: Vec<_> = (1..threads).map(|_| s.spawn(work)).collect();
            let mine = work();
            others.into_iter().map(|t| t.join().unwrap_or(Err(Error::Internal))).fold(mine, Result::and)
        })?;
        Ok(Bitmap { width, height, rgba })
    }

    /// Draws `tile` into `out`, which holds just its pixels.
    fn render_into(&self, page: usize, scale: f64, tile: Tile, out: &mut [u8]) -> Result<(), Error> {
        let Tile { x, y, width, height } = tile;
        let bytes = &self.0.bytes;
        // SAFETY: `out` is exclusively borrowed, and its length is checked on the other side; the input slice is read-only.
        self.0.with_handle(|h| unsafe {
            ffi::pdfr_render(
                h, bytes.as_ptr(), bytes.len(), page as u64, scale, x, y, width, height, out.as_mut_ptr(), out.len(),
            )
        })?;
        Ok(())
    }

    /// The text of `page`, with a box for each character, and behind it what was found in its pictures; see [`Document::read_scan`].
    pub fn text(&self, page: usize) -> Result<PageText, Error> {
        let mut text = self.page_text(page)?;
        if let Some(scans) = self.0.scans.get() { scans.add(page, self.view_turns(), &mut text); }
        Ok(text)
    }

    /// The text that the page itself has.
    pub(crate) fn page_text(&self, page: usize) -> Result<PageText, Error> {
        let bytes = &self.0.bytes;
        let (p, n) = (bytes.as_ptr(), bytes.len());
        let (mut text, mut offsets, mut boxes) = (Vec::new(), Vec::new(), Vec::new());
        self.0.with_handle(|h| {
            let mut size = [0u64; 2];
            // SAFETY: `size` is exclusively borrowed, and the input slice is read-only.
            let code = unsafe { ffi::pdfr_text(h, p, n, page as u64, size.as_mut_ptr(), size.len()) };
            if code != 0 { return code; }
            text = vec![0u8; size[0] as usize];
            offsets = vec![0u32; size[1] as usize];
            boxes = vec![0f32; size[1] as usize * 4];
            // SAFETY: the three buffers are exclusively borrowed and sized as asked.
            unsafe {
                ffi::pdfr_text_copy(
                    h, p, n, text.as_mut_ptr(), text.len(), offsets.as_mut_ptr(), offsets.len(), boxes.as_mut_ptr(), boxes.len(),
                )
            }
        })?;
        let chars = offsets.iter().zip(boxes.chunks_exact(4)).map(|(&at, b)| (at, Rect { x0: b[0], y0: b[1], x1: b[2], y1: b[3] }));
        Ok(PageText { chars: chars.collect(), text: String::from_utf8(text).map_err(|_| Error::Internal)? })
    }

    /// Where `needle` occurs on each of `pages`, looked for on `threads` threads: the pages that have it, in order, with byte ranges into
    /// their [`Document::text`]. Pages that cannot be read are passed over.
    pub fn search(&self, pages: Range<usize>, needle: &str, options: FindOptions, threads: usize) -> Vec<(usize, Vec<Range<usize>>)> {
        let next = AtomicUsize::new(pages.start);
        let end = pages.end.min(self.page_count());
        let look = || {
            let mut out = Vec::new();
            loop {
                // A few pages that follow each other, which mostly share their fonts and objects.
                let from = next.fetch_add(16, Ordering::Relaxed);
                if from >= end { return out; }
                for page in from..(from + 16).min(end) {
                    let Ok(text) = self.text(page) else { continue };
                    let hits = find_with(&text.text, needle, options);
                    if !hits.is_empty() { out.push((page, hits)); }
                }
            }
        };
        let mut out = std::thread::scope(|scope| {
            let others: Vec<_> = (1..threads.max(1)).map(|_| scope.spawn(look)).collect();
            let mut out = look();
            for other in others { out.extend(other.join().unwrap_or_default()); }
            out
        });
        out.sort_by_key(|hit| hit.0);
        out
    }

    /// The parts of `page` in reading order: headings, paragraphs, lists, tables and figures. They are the document's own when it
    /// is tagged, and worked out from the page when it is not. The text is that of [`Document::text`].
    pub fn structure(&self, page: usize) -> Result<Structure, Error> {
        // SAFETY: as in `links`.
        let record = self.record(|h, p, n| unsafe { ffi::pdfr_structure(h, p, n, page as u64) })?;
        let mut parts = structure::read(&record).ok_or(Error::Internal)?;
        if let Some(scans) = self.0.scans.get() { scans.add_parts(page, self.view_turns(), &mut parts); }
        Ok(parts)
    }

    /// Some pages as plain text, Markdown or an HTML page. Paragraphs that a page's end cuts are put together.
    pub fn export(&self, pages: std::ops::Range<usize>, format: Format) -> Result<String, Error> {
        // SAFETY: as in `links`.
        let text = self.record(|h, p, n| unsafe { ffi::pdfr_export(h, p, n, pages.start as u64, pages.end as u64, format as u32) })?;
        String::from_utf8(text).map_err(|_| Error::Internal)
    }

    /// The links of `page`. Where two overlap, the later one is on top.
    pub fn links(&self, page: usize) -> Result<Vec<Link>, Error> {
        // SAFETY: the document's bytes are valid for the call and read-only.
        let record = self.record(|h, p, n| unsafe { ffi::pdfr_links(h, p, n, page as u64) })?;
        navigate::Reader(&record).links().ok_or(Error::Internal)
    }

    /// The document's outline (its bookmarks), each item followed by its children. Empty when it has none.
    pub fn outline(&self) -> Result<Vec<OutlineItem>, Error> {
        // SAFETY: as in `links`.
        let record = self.record(|h, p, n| unsafe { ffi::pdfr_outline(h, p, n) })?;
        navigate::Reader(&record).outline().ok_or(Error::Internal)
    }

    /// What the document calls each of its pages, such as `iv` or `A-3`. Empty when it does not say; pages
    /// then go by their number.
    pub fn page_labels(&self) -> Result<Vec<String>, Error> {
        // SAFETY: as in `links`.
        let record = self.record(|h, p, n| unsafe { ffi::pdfr_page_labels(h, p, n) })?;
        navigate::Reader(&record).list(|r| r.string()).ok_or(Error::Internal)
    }

    /// The document's title, author and the like.
    pub fn info(&self) -> Result<Info, Error> {
        // SAFETY: as in `links`.
        let record = self.record(|h, p, n| unsafe { ffi::pdfr_info(h, p, n) })?;
        navigate::Reader(&record).info().ok_or(Error::Internal)
    }

    /// The layers a reader can switch on and off, in the order of the file.
    pub fn layers(&self) -> Result<Vec<Layer>, Error> {
        // SAFETY: as in `links`.
        let record = self.record(|h, p, n| unsafe { ffi::pdfr_layers(h, p, n) })?;
        navigate::Reader(&record).layers().ok_or(Error::Internal)
    }

    /// Shows or hides layer `i` of [`Document::layers`], in this document and every clone. The file does not change.
    pub fn show_layer(&self, i: usize, shown: bool) { self.0.look(look::Look::Layer(i, shown)); }

    /// Turns every page clockwise by quarter turns, or back when `quarters` is negative, in this document and every clone. Sizes, text,
    /// links and fields turn along, so ask for them again. The file does not change.
    pub fn turn_view(&self, quarters: i32) { self.0.look(look::Look::Turn(quarters % 4)); }

    /// How the document asks to be opened.
    pub fn opening(&self) -> Result<Opening, Error> {
        // SAFETY: as in `links`.
        let record = self.record(|h, p, n| unsafe { ffi::pdfr_opening(h, p, n) })?;
        navigate::Reader(&record).opening().ok_or(Error::Internal)
    }

    /// The form fields of `page`, in drawing order.
    pub fn fields(&self, page: usize) -> Result<Vec<Field>, Error> {
        // SAFETY: as in `links`.
        let record = self.record(|h, p, n| unsafe { ffi::pdfr_fields(h, p, n, page as u64) })?;
        navigate::Reader(&record).fields().ok_or(Error::Internal)
    }

    /// Fills in a field, everywhere it shows and in every clone of this document. Pages then draw with the new value, and
    /// [`Document::save`] writes it. [`Error::Unsupported`] says that the field is read-only or takes no such value. Text is cut
    /// to the field's limit. The form's checks run first, and the fields that depend on this one follow, so read the fields again. When the
    /// form refuses the value, its reason is a message in [`Document::take_requests`].
    pub fn set_field(&self, id: FieldId, value: FieldValue) -> Result<(), Error> {
        let id = u64::from(id.0);
        // SAFETY: the document's bytes and the value are valid for the call and read-only.
        let edit = match value {
            FieldValue::Text(s) => Edit::scripted(move |h, p, n| unsafe { ffi::pdfr_set_text(h, p, n, id, s.as_ptr(), s.len()) }),
            FieldValue::On(on) => Edit::scripted(move |h, p, n| unsafe { ffi::pdfr_set_on(h, p, n, id, u32::from(on)) }),
            FieldValue::Picked(rows) => {
                let rows: Vec<u32> = rows.iter().map(|&r| u32::try_from(r).unwrap_or(u32::MAX)).collect();
                Edit::scripted(move |h, p, n| unsafe { ffi::pdfr_set_picked(h, p, n, id, rows.as_ptr(), rows.len()) })
            }
        };
        self.0.edit(edit).map(|_| ())
    }

    /// Gives the form's scripts the time and runs those for the moment a document is opened. Call it once, before the first field is filled
    /// in. `now` is in milliseconds since 1970 on the reader's clock and in their time zone.
    pub fn start(&self, now: f64) -> Result<(), Error> {
        // SAFETY: as in `set_field`.
        self.0.edit(Edit::scripted(move |h, p, n| unsafe { ffi::pdfr_start(h, p, n, now) })).map(|_| ())
    }

    /// Does what a click on a push button asks for, such as clearing the form. What it cannot do by itself waits in
    /// [`Document::take_requests`].
    pub fn press(&self, id: FieldId) -> Result<(), Error> {
        // SAFETY: as in `set_field`.
        self.0.edit(Edit::scripted(move |h, p, n| unsafe { ffi::pdfr_press(h, p, n, u64::from(id.0)) })).map(|_| ())
    }

    /// Puts every field back to what the form started with.
    pub fn reset(&self) -> Result<(), Error> {
        // SAFETY: as in `set_field`.
        self.0.edit(Edit::scripted(|h, p, n| unsafe { ffi::pdfr_reset(h, p, n) })).map(|_| ())
    }

    /// What the form asked for since the last call, in every clone of this document. The library does none of it; ask the reader before
    /// opening or sending anything, since the file decides what is asked.
    pub fn take_requests(&self) -> Vec<Request> { std::mem::take(&mut *self.0.asked.lock().unwrap_or_else(|e| e.into_inner())) }

    /// The data that `submit` asks to send. Nothing is sent from here.
    pub fn submission(&self, submit: &Submit) -> Result<Vec<u8>, Error> {
        let names: Vec<u8> = submit.fields.iter().flat_map(|f| f.bytes().chain([0])).collect();
        // SAFETY: as in `links`; `names` is valid for the call.
        self.record(|h, p, n| unsafe { ffi::pdfr_submission(h, p, n, submit.format as u32, names.as_ptr(), names.len(), u32::from(submit.empty)) })
    }

    /// The annotations of `page` in drawing order, with the answers to others among them. Links and form fields have calls of their own.
    pub fn annotations(&self, page: usize) -> Result<Vec<Annotation>, Error> {
        // SAFETY: as in `links`.
        let record = self.record(|h, p, n| unsafe { ffi::pdfr_annotations(h, p, n, page as u64) })?;
        navigate::Reader(&record).annotations().ok_or(Error::Internal)
    }

    /// Puts `annotation` on `page`, above what is there, in every clone of this document. [`Document::save`] writes it, with a drawing for
    /// programs that make none. [`Error::Unsupported`] says that it lacks the points or the area its kind needs.
    pub fn add_annotation(&self, page: usize, annotation: &Annotation) -> Result<AnnotationId, Error> {
        let record = annotation.record();
        // SAFETY: as in `set_field`.
        let edit = Edit::made(move |h, p, n| unsafe { ffi::pdfr_add_annotation(h, p, n, page as u64, record.as_ptr(), record.len()) });
        self.0.edit(edit).map(|id| AnnotationId(id as u64))
    }

    /// Puts a picture on `page` as a stamp, like [`Document::add_annotation`]. It fills the area of `annotation` and stands upright; what
    /// that says of its author, text, subject and dates holds, and its opacity goes into the picture. `rgba` has red, green, blue and how
    /// much it covers (0 to 255, the colors not multiplied by it) for each pixel, row by row from the top. Up to 16 million pixels.
    pub fn add_picture(&self, page: usize, annotation: &Annotation, width: u32, height: u32, rgba: Vec<u8>) -> Result<AnnotationId, Error> {
        if rgba.len() as u64 != u64::from(width) * u64::from(height) * 4 { return Err(Error::Unsupported); }
        let record = annotation.record();
        // SAFETY: as in `set_field`.
        let edit = Edit::made(move |h, p, n| unsafe {
            ffi::pdfr_add_picture(h, p, n, page as u64, record.as_ptr(), record.len(), u64::from(width), u64::from(height), rgba.as_ptr(), rgba.len())
        });
        self.0.edit(edit).map(|id| AnnotationId(id as u64))
    }

    /// Makes the annotation with the number of `annotation` look and say what that does. Take one from [`Document::annotations`] and
    /// change it. Its kind and what it answers stay.
    pub fn change_annotation(&self, annotation: &Annotation) -> Result<(), Error> {
        let record = annotation.record();
        // SAFETY: as in `set_field`.
        self.0.edit(Edit::made(move |h, p, n| unsafe { ffi::pdfr_change_annotation(h, p, n, record.as_ptr(), record.len()) })).map(|_| ())
    }

    /// Deletes an annotation, with the answers to it.
    pub fn delete_annotation(&self, id: AnnotationId) -> Result<(), Error> {
        // SAFETY: as in `set_field`.
        self.0.edit(Edit::made(move |h, p, n| unsafe { ffi::pdfr_delete_annotation(h, p, n, id.0) })).map(|_| ())
    }

    /// Takes back the last change to an annotation, a line of text or a picture. Answers the page it was on, or `None` when there is nothing to take back.
    pub fn undo_annotation(&self) -> Result<Option<usize>, Error> { self.undo(false) }

    /// Puts back the last change to an annotation, a line of text or a picture that was taken back.
    pub fn redo_annotation(&self) -> Result<Option<usize>, Error> { self.undo(true) }

    fn undo(&self, redo: bool) -> Result<Option<usize>, Error> {
        // SAFETY: as in `set_field`.
        match self.0.edit(Edit::made(move |h, p, n| unsafe { ffi::pdfr_undo_annotation(h, p, n, u32::from(redo)) })) {
            Ok(page) => {
                if self.0.repainted.load(Ordering::Relaxed) { self.forget_scan(page as usize); }
                Ok(Some(page as usize))
            }
            Err(Error::Unsupported) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Whether there is a change to an annotation, a line of text or a picture to take back, and one to put back.
    pub fn can_undo(&self) -> Result<(bool, bool), Error> {
        let (p, n) = (self.0.bytes.as_ptr(), self.0.bytes.len());
        // SAFETY: as in `links`.
        self.0.with_handle(|h| unsafe { ffi::pdfr_can_undo(h, p, n) }).map(|bits| (bits & 1 != 0, bits & 2 != 0))
    }

    /// The file with what was filled in, and the annotations, lines of text and pictures that changed: the original, then the objects that changed. It stays encrypted if the original is.
    pub fn save(&self) -> Result<Vec<u8>, Error> {
        // SAFETY: as in `links`.
        self.record(|h, p, n| unsafe { ffi::pdfr_save(h, p, n) })
    }

    /// Runs `find`, which answers a length, and copies out what it found.
    fn record(&self, mut find: impl FnMut(u64, *const u8, usize) -> i64) -> Result<Vec<u8>, Error> {
        let (p, n) = (self.0.bytes.as_ptr(), self.0.bytes.len());
        let mut out = Vec::new();
        self.0.with_handle(|h| {
            let len = find(h, p, n);
            if len <= 0 { return len; }
            out = vec![0u8; len as usize];
            // SAFETY: `out` is exclusively borrowed and sized as asked.
            unsafe { ffi::pdfr_copy(h, p, n, out.as_mut_ptr(), out.len()) }
        })?;
        Ok(out)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn a_file_without_a_password_may_be_printed_as_it_is() {
        let doc = Document::open(sample()).unwrap();
        assert_eq!(doc.permissions(), Ok(Permissions::ALL));
        assert_eq!(doc.print_copy(), Ok(sample()));
    }

    #[test]
    fn a_file_is_read_in_place() {
        let path = std::env::temp_dir().join(format!("blood-pdf-{}.pdf", std::process::id()));
        std::fs::write(&path, sample()).unwrap();
        let (file, memory) = (Document::open(Source::file(&path).unwrap()).unwrap(), Document::open(sample()).unwrap());
        assert_eq!(file.text(0).unwrap().text, memory.text(0).unwrap().text);
        std::fs::write(&path, "").unwrap();
        assert_eq!(Source::file(&path).unwrap().len(), 0);
        std::fs::remove_file(&path).unwrap();
        assert!(Source::file(&path).is_err());
    }

    #[test]
    fn threads_find_the_same_as_one() {
        let doc = Document::open(one_page("BT /F 12 Tf 10 50 Td (Letters and letters) Tj ET")).unwrap();
        let text = doc.text(0).unwrap().text;
        let word = text.split_whitespace().next().unwrap();
        let one = doc.search(0..usize::MAX, word, FindOptions::default(), 1);
        assert_eq!(one[0], (0, find(&text, word)));
        for threads in [0, 2, 5] { assert_eq!(doc.search(0..usize::MAX, word, FindOptions::default(), threads), one); }
        assert!(doc.search(1..1, word, FindOptions::default(), 2).is_empty());
    }

    #[test]
    fn strips_drawn_in_parallel_make_the_same_page() {
        let doc = Document::open(one_page("0.2 0.5 0.9 rg 10 10 m 90 20 l 40 95 l h f BT /F 12 Tf 10 50 Td (Letters) Tj ET 3 w 5 5 m 95 60 l S")).unwrap();
        let tile = Tile { x: 30, y: 10, width: 300, height: 500 };
        let whole = doc.render_tile(0, 5.0, tile).unwrap();
        for threads in [0, 1, 3, 64] {
            let parts = doc.render_tile_parallel(0, 5.0, tile, threads).unwrap();
            assert_eq!((parts.width, parts.height), (300, 500));
            let most = whole.rgba.iter().zip(&parts.rgba).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(most <= Some(1), "{most:?} with {threads} threads");
        }
        assert_eq!(doc.render_tile_parallel(3, 5.0, tile, 4).err(), Some(Error::NoSuchPage));
    }

    /// A one-page PDF with two shapes, one of them clipped.
    pub(crate) fn sample() -> Vec<u8> {
        one_page("q 10 10 m 90 20 l 40 95 l h W n 0.2 0.5 0.9 rg 0 0 100 100 re f Q 3 w 5 5 m 95 60 l S")
    }

    /// A one-page PDF that draws `content` and may use Helvetica as `/F`, which it does not carry.
    pub(crate) fn one_page(content: &str) -> Vec<u8> {
        let objects = [
            "<</Type/Catalog/Pages 2 0 R>>".to_string(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_string(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]/Contents 4 0 R/Resources<</Font<</F<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>>>>>>>".to_string(),
            format!("<</Length {}>>\nstream\n{content}\nendstream", content.len()),
        ];
        file_of(&objects)
    }

    pub(crate) fn file_of(objects: &[String]) -> Vec<u8> {
        let mut out = String::from("%PDF-1.4\n");
        let mut offsets = Vec::new();
        for (i, o) in objects.iter().enumerate() {
            offsets.push(out.len());
            out += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
        }
        let xref = out.len();
        out += &format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
        for o in offsets { out += &format!("{o:010} 00000 n \n"); }
        out += &format!("trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1);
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
    fn a_locked_file_opens_with_its_password() {
        // The page is empty, so only the dictionary has to be real. It was written by qpdf.
        let lock = "trailer\n<</ID[<31415926535897932384626433832795><31415926535897932384626433832795>]/Encrypt<</Filter/Standard/V 1/R 2/P -12\
            /O<853fee3f6550fc3bc212797eaed99cc9be53347583a738e25fdfb1242bf93366>\
            /U<d233a934f8a794e352f70550015850f781b97a386736c78724ffbb51bebc0b59>>>";
        let file = String::from_utf8(one_page("")).unwrap().replace("trailer\n<<", lock).into_bytes();
        assert_eq!(Document::open(file.clone()).err(), Some(Error::Locked));
        assert_eq!(Document::open_with_password(file.clone(), "x").err(), Some(Error::Locked));
        let doc = Document::open_with_password(file, "u").unwrap();
        // A second thread opens the file again.
        std::thread::scope(|s| {
            for _ in 0..3 { s.spawn(|| assert!(doc.render(0, 1.0).unwrap().rgba.iter().all(|&v| v == 255))); }
        });
    }

    #[test]
    fn text_comes_with_boxes() {
        let doc = Document::open(one_page("BT /F 20 Tf 10 70 Td (Hello) Tj 0 -30 Td (big) Tj 40 0 Td (World) Tj ET")).unwrap();
        let t = doc.text(0).unwrap();
        assert_eq!(t.text, "Hello\nbig World");
        let hit = t.find("world");
        assert_eq!(hit, vec![10..15]);
        let r = t.rects(hit[0].clone())[0];
        // The baseline is 60 points down the page.
        assert!((r.x0 - 50.0).abs() < 0.01 && r.x1 > 80.0 && r.y0 < 45.0 && r.y1 > 60.0 && r.y1 < 70.0, "{r:?}");
        assert_eq!(t.offset_at(r.x0 + 1.0, 55.0), Some(10));
        assert_eq!(doc.text(1).err(), Some(Error::NoSuchPage));
    }

    #[test]
    fn parts_copy_whole_words_and_export() {
        let line = |y: i32, s: &str| format!("BT /F 10 Tf 10 {y} Td ({s}) Tj ET ");
        let doc = Document::open(one_page(&(line(80, "One para-") + &line(68, "graph here.") + &line(30, "Two.")))).unwrap();
        let s = doc.structure(0).unwrap();
        assert_eq!(s.text, doc.text(0).unwrap().text);
        assert_eq!(s.parts.iter().map(|p| p.role).collect::<Vec<_>>(), [Role::Paragraph, Role::Paragraph]);
        assert_eq!(s.copied(0..s.text.len()), "One paragraph here.\n\nTwo.");
        assert_eq!(doc.export(0..1, Format::Markdown).unwrap(), "One paragraph here.\n\nTwo.\n");
        assert!(doc.export(0..1, Format::Html).unwrap().contains("<p>One paragraph here.</p>"));
    }

    #[test]
    fn a_page_names_its_fonts_and_its_time() {
        let page = "<</Type/Page/Parent 2 0 R/MediaBox[0 0 9 9]/Dur 1.5/Resources<</Font<</F<</Subtype/TrueType/BaseFont/ABCDEF+Noto>>>>>>>>";
        let doc = Document::open(file_of(&[
            "<</Type/Catalog/Pages 2 0 R>>".into(),
            "<</Type/Pages/Kids[3 0 R 4 0 R]/Count 2>>".into(),
            page.into(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 9 9]>>".into(),
        ])).unwrap();
        assert_eq!(doc.fonts(0), Ok(vec![FontInfo { name: "Noto".into(), kind: "TrueType".into(), embedded: false, subset: true }]));
        assert_eq!(doc.fonts(1), Ok(vec![]));
        assert_eq!((doc.page_time(0), doc.page_time(1)), (Ok(Some(std::time::Duration::from_millis(1500))), Ok(None)));
    }

    #[test]
    fn a_drawing_states_its_scale() {
        let doc = Document::open(file_of(&[
            "<</Type/Catalog/Pages 2 0 R>>".to_string(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_string(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]/VP[<</BBox[0 0 50 100]/Measure<</R(1:2)/X[<</U(m)/C 2>>]>>>>]>>".to_string(),
        ])).unwrap();
        let area = Rect { x0: 0.0, y0: 0.0, x1: 50.0, y1: 100.0 };
        let scale = Scale { area, name: "1:2".into(), length: 2.0, length_unit: "m".into(), surface: 4.0, surface_unit: "sq m".into() };
        assert_eq!(doc.scales(0), Ok(vec![scale]));
        assert!(doc.scales(1).is_err());
    }

    #[test]
    fn links_and_the_outline_lead_to_places() {
        let doc = Document::open(file_of(&[
            r"<</Type/Catalog/Pages 2 0 R/PageLabels<</Nums[0<</S/r/St 4>>]>>/Outlines<</First<</Title(Caf\351)/C[0 0 1]/F 2/Dest[3 0 R/FitR 10 20 30 40]>>>>>>".to_string(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_string(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]/Annots[<</Subtype/Link/Rect[10 20 30 40]/A<</S/URI/URI(https://a.b)>>>>\
                <</Subtype/Link/Rect[0 0 9 9]/Dest[3 0 R/XYZ null 80 0]>>]>>".to_string(),
        ])).unwrap();
        let area = Rect { x0: 10.0, y0: 60.0, x1: 30.0, y1: 80.0 };
        let links = doc.links(0).unwrap();
        assert_eq!(links[0], Link { areas: vec![area], target: Target::Uri("https://a.b".into()) });
        assert_eq!(links[1].target, Target::Page(Destination { page: 0, fit: Fit::Keep, x: None, y: Some(20.0) }));
        let to = Destination { page: 0, fit: Fit::Area(area), x: Some(10.0), y: Some(60.0) };
        let item = OutlineItem { title: "Café".into(), depth: 0, open: false, bold: true, italic: false, color: 255, target: Target::Page(to) };
        assert_eq!(doc.outline(), Ok(vec![item]));
        assert_eq!(doc.links(1), Err(Error::NoSuchPage));
        assert_eq!(doc.page_labels(), Ok(vec!["iv".to_string()]));
        assert_eq!(doc.info(), Ok(Info::default()));
        assert_eq!(Document::open(sample()).unwrap().outline(), Ok(vec![]));
    }

    #[test]
    fn looks_reach_every_thread() {
        let doc = Document::open(file_of(&[
            "<</Type/Catalog/Pages 2 0 R/PageLayout/TwoPageRight/OCProperties<</OCGs[5 0 R]/D<<>>>>>>".to_string(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_string(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 50]/Contents 4 0 R/Resources<</Properties<</A 5 0 R>>>>>>".to_string(),
            "<</Length 42>>stream\n/OC /A BDC 1 0 0 rg 0 0 100 50 re f EMC   \nendstream".to_string(),
            "<</Type/OCG/Name(Red)>>".to_string(),
        ])).unwrap();
        assert_eq!(doc.opening().unwrap().layout, PageLayout::BookPages);
        assert_eq!(doc.layers(), Ok(vec![Layer { name: "Red".into(), shown: true }]));
        let is = |color: [u8; 4]| doc.render(0, 1.0).unwrap().rgba.chunks(4).all(|p| p == color);
        assert!(is([255, 0, 0, 255]));
        std::thread::scope(|s| { for _ in 0..3 { s.spawn(|| assert!(is([255, 0, 0, 255]))); } });
        doc.show_layer(0, false);
        doc.turn_view(-1);
        std::thread::scope(|s| {
            for _ in 0..3 { s.spawn(|| { assert!(is([255; 4])); assert_eq!(doc.page_size(0), Ok((50.0, 100.0))); }); }
        });
        let mut page = doc.render(0, 1.0).unwrap();
        page.recolor(0x202124, 0xe8eaed);
        assert_eq!(page.rgba[..4], [0x20, 0x21, 0x24, 255]);
    }

    #[test]
    fn a_form_works_things_out_and_asks() {
        let field = |y: u32, rest: &str| format!("<</Subtype/Widget/Rect[10 {y} 90 {}]/DA(/Helv 12 Tf 0 g){rest}>>", y + 15);
        let doc = Document::open(file_of(&[
            "<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[4 0 R 5 0 R 6 0 R]/CO[5 0 R]>>/OpenAction<</S/JavaScript/JS(app.alert('hello'))>>>>".to_string(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_string(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]/Annots[4 0 R 5 0 R 6 0 R]>>".to_string(),
            field(70, "/FT/Tx/T(a)/AA<</V<</S/JavaScript/JS(AFRange_Validate\\(false, 0, true, 9\\);)>>>>"),
            field(40, "/FT/Tx/T(total)/Ff 1/AA<</C<</S/JavaScript/JS(var n = 0; for \\(var i = 0; i < 3; i++\\) n += getField\\('a'\\).value; event.value = n;)>>>>"),
            field(10, "/FT/Btn/Ff 65536/T(send)/A<</S/SubmitForm/F(https://example.org/)/Flags 4/Next<</S/ResetForm>>>>"),
        ])).unwrap();
        doc.start(0.0).unwrap();
        let hello = [Request::Alert("hello".into())];
        assert_eq!(doc.take_requests(), if cfg!(feature = "scripts") { &hello[..] } else { &[] });
        let id = |i: usize| doc.fields(0).unwrap()[i].id.unwrap();
        let value = |i: usize| doc.fields(0).unwrap()[i].value.clone();
        doc.set_field(id(0), FieldValue::Text("4".into())).unwrap();
        // Every thread has a document of its own behind the scenes, and what it does again asks for nothing new.
        std::thread::scope(|s| { for _ in 0..4 { s.spawn(|| assert_eq!(value(1), if cfg!(feature = "scripts") { "12" } else { "" })); } });
        assert_eq!(doc.set_field(id(0), FieldValue::Text("10".into())), Err(Error::Unsupported));
        let asked = doc.take_requests();
        assert!(matches!(&asked[..], [Request::Alert(why)] if why.contains("less than or equal to 9")), "{asked:?}");
        let names = |f: &[&str]| f.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let submit = Submit { url: String::new(), format: SubmitFormat::Html, fields: names(&["a"]), empty: false };
        assert_eq!(doc.submission(&submit).unwrap(), b"a=4");
        doc.press(id(2)).unwrap();
        assert_eq!(value(0), "");
        assert_eq!(doc.take_requests(), [Request::Submit(Submit { url: "https://example.org/".into(), fields: names(&["a", "total"]), ..submit })]);
    }

    #[test]
    fn a_form_is_filled_in_and_saved() {
        let doc = Document::open(file_of(&[
            "<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[4 0 R 5 0 R]>>>>".to_string(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_string(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]/Annots[4 0 R 5 0 R]>>".to_string(),
            "<</Subtype/Widget/FT/Tx/T(name)/Rect[10 60 90 80]/DA(/Helv 12 Tf 0 g)/MaxLen 9>>".to_string(),
            "<</Subtype/Widget/FT/Ch/T(pick)/Rect[10 20 90 50]/DA(/Helv 12 Tf 0 g)/Opt[(One)(Two)]>>".to_string(),
        ])).unwrap();
        let blank = doc.render(0, 1.0).unwrap().rgba;
        let fields = doc.fields(0).unwrap();
        assert_eq!((fields[0].kind, fields[0].limit, fields[1].kind), (FieldKind::Text, Some(9), FieldKind::List));
        assert_eq!(fields[0].area, Rect { x0: 10.0, y0: 20.0, x1: 90.0, y1: 40.0 });
        let id = fields[0].id.unwrap();
        assert_eq!(doc.set_field(id, FieldValue::On(true)), Err(Error::Unsupported));
        doc.set_field(id, FieldValue::Text("Zoë and more".into())).unwrap();
        doc.set_field(fields[1].id.unwrap(), FieldValue::Picked(vec![1])).unwrap();
        // Every thread has a document of its own behind the scenes.
        std::thread::scope(|s| {
            for _ in 0..4 { s.spawn(|| assert_ne!(doc.render(0, 1.0).unwrap().rgba, blank)); }
        });
        let again = Document::open(doc.save().unwrap()).unwrap();
        let fields = again.fields(0).unwrap();
        assert_eq!((fields[0].value.as_str(), fields[1].value.as_str(), &fields[1].picked), ("Zoë and m", "Two", &vec![1]));
        assert_eq!(again.render(0, 1.0).unwrap().rgba, doc.render(0, 1.0).unwrap().rgba);
    }

    #[test]
    fn a_picture_is_a_stamp_in_every_thread_and_in_the_saved_file() {
        let doc = Document::open(one_page("")).unwrap();
        let mark = Annotation { subject: "Mine".into(), ..Annotation::new(AnnotationKind::Stamp, Rect { x0: 10.0, y0: 10.0, x1: 30.0, y1: 30.0 }) };
        assert_eq!(doc.add_picture(0, &mark, 2, 1, vec![0; 4]), Err(Error::Unsupported));
        let id = doc.add_picture(0, &mark, 2, 1, vec![255, 0, 0, 255, 0, 0, 255, 0]).unwrap();
        let shows = |d: &Document| {
            let all = d.annotations(0).unwrap();
            assert_eq!((all.len(), all[0].kind, all[0].subject.as_str()), (1, AnnotationKind::Stamp, "Mine"));
            let c = d.render(0, 1.0).unwrap();
            let at = |x: usize, y: usize| { let i = (y * c.width as usize + x) * 4; [c.rgba[i], c.rgba[i + 1], c.rgba[i + 2]] };
            assert_eq!((at(14, 20), at(26, 20)), ([255, 0, 0], [255, 255, 255]));
        };
        std::thread::scope(|s| { for _ in 0..3 { s.spawn(|| shows(&doc)); } });
        shows(&Document::open(doc.save().unwrap()).unwrap());
        doc.delete_annotation(id).unwrap();
        assert_eq!(doc.annotations(0).unwrap(), vec![]);
    }

    #[test]
    fn annotations_change_in_every_thread_and_in_the_saved_file() {
        let doc = Document::open(one_page("BT /F 20 Tf 10 70 Td (Hello) Tj ET")).unwrap();
        let blank = doc.render(0, 1.0).unwrap().rgba;
        let text = doc.text(0).unwrap();
        let mut mark = Annotation::mark(AnnotationKind::Highlight, &text.rects(0..5), 0xffff00);
        mark.text = "Größe".into();
        let every_thread = |check: &(dyn Fn(&Document) + Sync)| std::thread::scope(|s| { for _ in 0..4 { s.spawn(|| check(&doc)); } });
        every_thread(&|d| assert_eq!(d.annotations(0), Ok(vec![])));
        let id = doc.add_annotation(0, &mark).unwrap();
        let note = Annotation { text: "Why?".into(), author: "Ada".into(), reply_to: Some(id), hidden: true, ..Annotation::new(AnnotationKind::Note, mark.area) };
        doc.add_annotation(0, &note).unwrap();
        every_thread(&|d| {
            let all = d.annotations(0).unwrap();
            assert_eq!((all.len(), all[0].id, all[1].reply_to, all[0].text.as_str()), (2, Some(id), Some(id), "Größe"));
            assert_ne!(d.render(0, 1.0).unwrap().rgba, blank);
        });
        let again = Document::open(doc.save().unwrap()).unwrap();
        assert_eq!(again.render(0, 1.0).unwrap().rgba, doc.render(0, 1.0).unwrap().rgba);
        let mut kept = again.annotations(0).unwrap().remove(0);
        kept.color = Some(0xff);
        again.change_annotation(&kept).unwrap();
        assert_eq!(again.annotations(0).unwrap()[0].color, Some(0xff));
        doc.delete_annotation(id).unwrap();
        every_thread(&|d| assert_eq!(d.render(0, 1.0).unwrap().rgba, blank));
        assert_eq!(doc.can_undo(), Ok((true, false)));
        assert_eq!((doc.undo_annotation(), doc.redo_annotation(), doc.redo_annotation()), (Ok(Some(0)), Ok(Some(0)), Ok(None)));
        every_thread(&|d| assert_eq!(d.annotations(0), Ok(vec![])));
        assert_eq!(doc.delete_annotation(id), Err(Error::Unsupported));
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
