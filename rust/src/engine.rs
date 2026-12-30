//! The engines that can do the work, behind one set of calls. The rest of the crate calls [`ffi`] with a [`Handle`], which knows whose it
//! is, and names no engine itself. To add one: a feature, a variant of [`Engine`] and of [`Handle`], and a line in each `match` here.

use std::sync::atomic::{AtomicU8, Ordering};

#[cfg(not(any(feature = "rust-engine", feature = "blood-engine")))]
compile_error!("choose an engine: the feature `rust-engine`, `blood-engine`, or both");

/// What reads and draws a document. Which ones a program has is up to the Cargo features `rust-engine` and `blood-engine`. Both give the
/// same calls; `docs/engines.md` tells them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Engine {
    /// The one in `native/`, which Cargo builds like any other crate.
    Rust,
    /// The one written in Blood, which needs its compiler or a library built before.
    Blood,
}

/// The place in [`BUILT_IN`] of the one that [`crate::Document::open`] takes.
static CHOSEN: AtomicU8 = AtomicU8::new(0);

const BUILT_IN: &[Engine] = &[
    #[cfg(feature = "rust-engine")]
    Engine::Rust,
    #[cfg(feature = "blood-engine")]
    Engine::Blood,
];

impl Engine {
    /// The engines this program has, the one it takes unasked first.
    pub fn built_in() -> &'static [Self] { BUILT_IN }

    /// The engine for documents that are opened without naming one.
    pub fn chosen() -> Self { BUILT_IN[usize::from(CHOSEN.load(Ordering::Relaxed))] }

    /// Has the whole program open documents with this engine from now on. Those that are open keep theirs. Answers whether it is built in;
    /// nothing changes when it is not.
    pub fn choose(self) -> bool {
        let at = BUILT_IN.iter().position(|&e| e == self);
        if let Some(at) = at { CHOSEN.store(at as u8, Ordering::Relaxed); }
        at.is_some()
    }

    /// Its name in settings and on command lines: `rust` or `blood`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::Blood => "blood",
        }
    }

    /// The engine with this [`Engine::name`], if it is built in.
    pub fn named(name: &str) -> Option<Self> { BUILT_IN.iter().copied().find(|e| e.name() == name) }
}

/// Something open in an engine: a document or a new file.
#[derive(Clone, Copy)]
pub(crate) enum Handle {
    #[cfg(feature = "rust-engine")]
    Rust(u64),
    #[cfg(feature = "blood-engine")]
    Blood(u64),
}

impl Handle {
    pub fn engine(self) -> Engine {
        match self {
            #[cfg(feature = "rust-engine")]
            Self::Rust(_) => Engine::Rust,
            #[cfg(feature = "blood-engine")]
            Self::Blood(_) => Engine::Blood,
        }
    }

    /// The number the engine knows it by, for a call that takes two of the same engine.
    pub fn number(self) -> u64 {
        match self {
            #[cfg(feature = "rust-engine")]
            Self::Rust(h) => h,
            #[cfg(feature = "blood-engine")]
            Self::Blood(h) => h,
        }
    }

    /// Whether the engine's last call on this thread broke off, for a bug. It answered 0 then, and what the handle stands for is spent.
    pub fn trapped(self) -> bool {
        match self {
            // SAFETY: both read this thread's trap state.
            #[cfg(feature = "rust-engine")]
            Self::Rust(_) => unsafe { rust::blood_last_trap_code() != 0 },
            #[cfg(feature = "blood-engine")]
            Self::Blood(_) => unsafe { ffi::blood::blood_last_trap_code() != 0 },
        }
    }
}

#[cfg(feature = "rust-engine")]
use blood_pdf_native::engine::calls as rust;

/// Tells the engines about this thread, which has to come before any other call on it.
pub(crate) fn enter_thread() {
    #[cfg(feature = "blood-engine")]
    {
        // SAFETY: called once on each thread, before any other call into the library.
        thread_local!(static ENTERED: () = unsafe { ffi::blood::blood_thread_enter(); });
        ENTERED.with(|_| {});
    }
}

/// Opens a document and answers its pages with it, or a negative code. A call that broke off answers a handle of 0.
///
/// # Safety
/// `bytes` must stay where they are, unchanged, until the handle is closed.
pub(crate) unsafe fn open(engine: Engine, bytes: &[u8], password: &[u8]) -> Result<(Handle, i64), i64> {
    enter_thread();
    let mut h = 0u64;
    let (p, n, word, len) = (bytes.as_ptr(), bytes.len(), password.as_ptr(), password.len());
    // SAFETY, for both: the slices are valid for the call, and `h` is ours.
    let (handle, code): (fn(u64) -> Handle, i64) = match engine {
        #[cfg(feature = "rust-engine")]
        Engine::Rust => {
            blood_pdf_native::engine::fonts::look_with(crate::fonts::to_keep);
            (Handle::Rust, unsafe { rust::pdfr_open(p, n, word, len, &mut h) })
        }
        #[cfg(feature = "blood-engine")]
        Engine::Blood => (Handle::Blood, unsafe { ffi::blood::pdfr_open(p, n, word, len, &mut h) }),
        #[allow(unreachable_patterns)]
        _ => return Err(crate::NOT_DONE),
    };
    if code < 0 { Err(code) } else { Ok((handle(h), code)) }
}

/// Starts a new file.
pub(crate) fn new_file(engine: Engine) -> Result<Handle, crate::Error> {
    enter_thread();
    let mut h = 0u64;
    // SAFETY, for both: `h` is ours.
    let (handle, code): (fn(u64) -> Handle, i64) = match engine {
        #[cfg(feature = "rust-engine")]
        Engine::Rust => (Handle::Rust, unsafe { rust::pdfr_edit_new(&mut h) }),
        #[cfg(feature = "blood-engine")]
        Engine::Blood => (Handle::Blood, unsafe { ffi::blood::pdfr_edit_new(&mut h) }),
        #[allow(unreachable_patterns)]
        _ => return Err(crate::Error::Unsupported),
    };
    crate::check(code)?;
    if h == 0 { Err(crate::Error::Internal) } else { Ok(handle(h)) }
}

pub(crate) fn recolor(rgba: &mut [u8], paper: u32, ink: u32) {
    enter_thread();
    // SAFETY, for both: the pixels are exclusively borrowed.
    match Engine::chosen() {
        #[cfg(feature = "rust-engine")]
        Engine::Rust => unsafe { rust::pdfr_recolor(rgba.as_mut_ptr(), rgba.len(), paper, ink) },
        #[cfg(feature = "blood-engine")]
        Engine::Blood => unsafe { ffi::blood::pdfr_recolor(rgba.as_mut_ptr(), rgba.len(), paper, ink) },
        #[allow(unreachable_patterns)]
        _ => 0,
    };
}

/// Names, split by `|`, of files with a font that `handle` wants for `slot`.
pub(crate) fn font_files(handle: Handle, slot: u64) -> String {
    let mut names = [0u8; 1024];
    // SAFETY, for both: `names` is exclusively borrowed.
    let len = match handle {
        // It finds fonts by itself, with what `open` gave it.
        #[cfg(feature = "rust-engine")]
        Handle::Rust(_) => unsafe { rust::pdfr_font_files(slot, names.as_mut_ptr(), names.len()) },
        #[cfg(feature = "blood-engine")]
        Handle::Blood(_) => unsafe { ffi::blood::pdfr_font_files(slot, names.as_mut_ptr(), names.len()) },
    };
    std::str::from_utf8(&names[..len.max(0) as usize]).unwrap_or("").to_owned()
}

/// Declares each call of the Blood engine and one of the same name here, which goes to the engine of its handle. Each is a function of its
/// own, and not in a table, so that the linker leaves out what an app never calls.
macro_rules! calls {
    ($($(#[$cfg:meta])? fn $name:ident($($arg:ident: $type:ty),*);)*) => {
        #[cfg(feature = "blood-engine")]
        pub mod blood {
            extern "C" {
                pub fn pdfr_open(p: *const u8, n: usize, password: *const u8, password_len: usize, handle: *mut u64) -> i64;
                pub fn pdfr_edit_new(handle: *mut u64) -> i64;
                pub fn pdfr_font_files(slot: u64, out: *mut u8, out_len: usize) -> i64;
                pub fn pdfr_recolor(pixels: *mut u8, len: usize, paper: u32, ink: u32) -> i64;
                pub fn blood_thread_enter() -> i32;
                pub fn blood_last_trap_code() -> i32;
                $($(#[$cfg])? pub fn $name(handle: u64, $($arg: $type),*) -> i64;)*
            }
        }
        $(
            $(#[$cfg])?
            #[inline]
            pub unsafe fn $name(handle: Handle, $($arg: $type),*) -> i64 {
                match handle {
                    #[cfg(feature = "rust-engine")]
                    Handle::Rust(h) => unsafe { super::rust::$name(h, $($arg),*) },
                    #[cfg(feature = "blood-engine")]
                    Handle::Blood(h) => unsafe { blood::$name(h, $($arg),*) },
                }
            }
        )*
    };
}

/// The calls. `render/cabi*.blood` tells what each does; pointers must be valid for the lengths given with them.
#[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
pub(crate) mod ffi {
    use super::Handle;

    calls! {
        fn pdfr_close();
        fn pdfr_page_size(p: *const u8, n: usize, index: u64, size: *mut f64, size_len: usize);
        fn pdfr_render(p: *const u8, n: usize, index: u64, scale: f64, x: u32, y: u32, w: u32, h: u32, out: *mut u8, out_len: usize);
        fn pdfr_font_wanted(p: *const u8, n: usize);
        fn pdfr_add_font(p: *const u8, n: usize, slot: u64, font: *const u8, font_len: usize);
        fn pdfr_text(p: *const u8, n: usize, index: u64, size: *mut u64, size_len: usize);
        fn pdfr_text_copy(p: *const u8, n: usize, text: *mut u8, text_len: usize, offsets: *mut u32, offsets_len: usize, boxes: *mut f32, boxes_len: usize);
        fn pdfr_links(p: *const u8, n: usize, index: u64);
        fn pdfr_structure(p: *const u8, n: usize, index: u64);
        fn pdfr_export(p: *const u8, n: usize, from: u64, to: u64, format: u32);
        fn pdfr_outline(p: *const u8, n: usize);
        fn pdfr_page_labels(p: *const u8, n: usize);
        fn pdfr_info(p: *const u8, n: usize);
        fn pdfr_fields(p: *const u8, n: usize, index: u64);
        fn pdfr_set_text(p: *const u8, n: usize, id: u64, text: *const u8, text_len: usize);
        fn pdfr_set_on(p: *const u8, n: usize, id: u64, on: u32);
        fn pdfr_set_picked(p: *const u8, n: usize, id: u64, rows: *const u32, rows_len: usize);
        fn pdfr_start(p: *const u8, n: usize, now: f64);
        fn pdfr_press(p: *const u8, n: usize, id: u64);
        fn pdfr_reset(p: *const u8, n: usize);
        fn pdfr_requests(p: *const u8, n: usize);
        fn pdfr_submission(p: *const u8, n: usize, format: u32, names: *const u8, names_len: usize, empty: u32);
        fn pdfr_save(p: *const u8, n: usize);
        fn pdfr_copy(p: *const u8, n: usize, out: *mut u8, out_len: usize);
        fn pdfr_permissions(p: *const u8, n: usize);
        fn pdfr_print_copy(p: *const u8, n: usize);
        fn pdfr_layers(p: *const u8, n: usize);
        fn pdfr_show_layer(p: *const u8, n: usize, i: u64, shown: u32);
        fn pdfr_redact(p: *const u8, n: usize, page: u64, areas: *const f64, areas_len: usize, color: i64);
        fn pdfr_turn_view(p: *const u8, n: usize, quarters: i32);
        fn pdfr_scales(p: *const u8, n: usize, index: u64);
        fn pdfr_fonts(p: *const u8, n: usize, index: u64);
        fn pdfr_page_time(p: *const u8, n: usize, index: u64);
        fn pdfr_opening(p: *const u8, n: usize);
        fn pdfr_annotations(p: *const u8, n: usize, index: u64);
        fn pdfr_add_annotation(p: *const u8, n: usize, index: u64, record: *const u8, record_len: usize);
        fn pdfr_add_picture(p: *const u8, n: usize, index: u64, record: *const u8, record_len: usize, width: u64, height: u64, pixels: *const u8, len: usize);
        fn pdfr_change_annotation(p: *const u8, n: usize, record: *const u8, record_len: usize);
        fn pdfr_delete_annotation(p: *const u8, n: usize, id: u64);
        fn pdfr_undo_annotation(p: *const u8, n: usize, redo: u32);
        fn pdfr_lines(p: *const u8, n: usize, index: u64);
        fn pdfr_change_line(p: *const u8, n: usize, index: u64, line: u64, was: *const u8, was_len: usize, text: *const u8, text_len: usize);
        fn pdfr_flow_line(p: *const u8, n: usize, index: u64, line: u64, was: *const u8, was_len: usize, text: *const u8, text_len: usize);
        fn pdfr_pictures(p: *const u8, n: usize, index: u64);
        fn pdfr_change_picture(p: *const u8, n: usize, index: u64, number: u64, areas: *const f64, areas_len: usize, w: u64, h: u64, bytes: *const u8, bytes_len: usize);
        fn pdfr_can_undo(p: *const u8, n: usize);
        #[cfg(feature = "signatures")]
        fn pdfr_signatures(p: *const u8, n: usize, trusted: *const u8, trusted_len: usize, now: i64);
        #[cfg(feature = "signatures")]
        fn pdfr_sign(p: *const u8, n: usize, key: *const u8, key_len: usize, password: *const u8, password_len: usize, certs: *const u8, certs_len: usize, words: *const u8, words_len: usize, index: u64, area: *const f64, area_len: usize, permits: u64, now: i64);
        #[cfg(feature = "signatures")]
        fn pdfr_refusal(p: *const u8, n: usize);
        fn pdfr_edit_close();
        fn pdfr_edit_unlock();
        fn pdfr_edit_lock(user: *const u8, user_len: usize, owner: *const u8, owner_len: usize, rights: u32, random: *const u8, random_len: usize);
        fn pdfr_edit_smaller(dots: f64, quality: u32);
        fn pdfr_edit_detail(which: u32, text: *const u8, len: usize);
        fn pdfr_edit_leave_out(index: u64);
        fn pdfr_edit_take(doc: u64, p: *const u8, n: usize, picks: *const u32, picks_len: usize);
        fn pdfr_edit_object(text: *const u8, len: usize, body: *const u8, body_len: usize, keep: *const u32, keep_len: usize);
        fn pdfr_edit_put_on(index: u64, flags: u32, body: *const u8, body_len: usize, resources: *const u8, resources_len: usize);
        fn pdfr_edit_blank(width: f64, height: f64);
        fn pdfr_edit_attach(name: *const u8, name_len: usize, mime: *const u8, mime_len: usize, description: *const u8, description_len: usize, body: *const u8, body_len: usize);
        fn pdfr_edit_order(order: *const u32, len: usize);
        fn pdfr_edit_outline(record: *const u8, len: usize);
        fn pdfr_edit_finish();
        fn pdfr_edit_copy(out: *mut u8, out_len: usize);
        fn pdfr_attachments(p: *const u8, n: usize);
        fn pdfr_attachment(p: *const u8, n: usize, index: u64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Annotation, AnnotationKind, Document, Error, NewFile, Rect};

    #[test]
    fn a_document_stays_with_its_engine() {
        let bytes = crate::tests::one_page("BT /F 20 Tf 10 70 Td (Hello) Tj ET");
        for engine in [Engine::Rust, Engine::Blood] {
            let doc = Document::open_with(engine, bytes.clone(), "");
            assert_eq!(Engine::named(engine.name()), doc.is_ok().then_some(engine));
            let Ok(doc) = doc else {
                assert_eq!(doc.err(), Some(Error::Unsupported));
                continue;
            };
            assert_eq!((doc.engine(), doc.text(0).unwrap().text.as_str()), (engine, "Hello"));
            assert_eq!(doc.reopen(bytes.clone()).unwrap().engine(), engine);
        }
        assert_eq!(Document::open(bytes).unwrap().engine(), Engine::built_in()[0]);
    }

    /// Every pair of the engines built in, so with one only that with itself.
    #[test]
    fn a_new_file_takes_pages_from_documents_of_several_engines() {
        let area = Rect { x0: 10.0, y0: 10.0, x1: 30.0, y1: 30.0 };
        let open = |engine: &Engine, text: &str| Document::open_with(*engine, crate::tests::one_page(&format!("BT /F 20 Tf 10 20 Td ({text}) Tj ET")), "").unwrap();
        for first in Engine::built_in() {
            for second in Engine::built_in() {
                let (a, b) = (open(first, "One"), open(second, "Two"));
                b.add_annotation(0, &Annotation::new(AnnotationKind::Rectangle, area)).unwrap();
                b.turn_view(1);
                let new = Document::open(NewFile::new().all(&b).all(&a).all(&b).save().unwrap()).unwrap();
                let texts: Vec<String> = (0..3).map(|i| new.text(i).unwrap().text).collect();
                assert_eq!(texts, ["Two", "One", "Two"], "{first:?} and {second:?}");
                assert_eq!([0, 1, 2].map(|i| new.annotations(i).unwrap().len()), [1, 0, 1]);
            }
        }
    }
}
