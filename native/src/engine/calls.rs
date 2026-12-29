//! The functions of the Blood engine's C interface that `rust/` calls, with the same names, arguments and answers, over this engine. See
//! `render/cabi*.blood` for what each does. What is not here yet answers that it is not supported.
//!
//! # Safety
//! Pointers must be valid for the lengths given with them, for the length of the call, and those written through must not be shared. The
//! exception is the document of [`pdfr_open`], which must stay as it is until [`pdfr_close`]. A handle must come from [`pdfr_open`], must not
//! be closed yet, and is used by one thread at a time.
#![allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
use super::records::{Record, list};
use super::{Answer, Engine, Fault};
use crate::annotate::{Annotation, AnnotationId};
use crate::fields::{FieldId, FieldValue, Submit, SubmitFormat};
use crate::navigate::Reader;
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

const BAD_HANDLE: i64 = -7;
/// What a call answers when a page needs a font from the system, which never happens here.
const FONT_WANTED: i64 = -8;
const NOT_YET: i64 = Fault::Unsupported as i64;

thread_local!(static TRAP: Cell<i32> = const { Cell::new(0) });

/// Not 0 when the last call on this thread broke off, for a bug. Its document cannot be used any more.
pub unsafe extern "C" fn blood_last_trap_code() -> i32 { TRAP.get() }

pub unsafe extern "C" fn blood_thread_enter() -> i32 { 0 }

/// Runs `f`. When it panics, the answer is 0 and [`blood_last_trap_code`] tells.
fn guarded(f: impl FnOnce() -> i64) -> i64 {
    TRAP.set(0);
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| {
        TRAP.set(1);
        0
    })
}

/// Runs `f` with the document behind `handle`.
unsafe fn with(handle: u64, f: impl FnOnce(&mut Engine) -> Answer<i64>) -> i64 {
    let at = handle as usize as *mut Engine;
    if at.is_null() {
        return BAD_HANDLE;
    }
    // SAFETY: the handle comes from `pdfr_open`, is open, and nobody else uses it now.
    let engine = unsafe { &mut *at };
    guarded(|| f(engine).unwrap_or_else(|e| e as i64))
}

/// Like `with`, for a call that keeps what it found for `pdfr_copy` and answers its length.
unsafe fn held(handle: u64, f: impl FnOnce(&mut Engine) -> Answer<Vec<u8>>) -> i64 {
    unsafe {
        with(handle, |e| {
            let bytes = f(e)?;
            Ok(e.hold(bytes))
        })
    }
}

unsafe fn slice<'a, T>(p: *const T, n: usize) -> &'a [T] { if n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(p, n) } } }

unsafe fn slice_mut<'a, T>(p: *mut T, n: usize) -> &'a mut [T] { if n == 0 { &mut [] } else { unsafe { std::slice::from_raw_parts_mut(p, n) } } }

/// A document's bytes, which the caller keeps.
struct Lent(*const u8, usize);

// SAFETY: they are only read, and nobody writes them.
unsafe impl Send for Lent {}
unsafe impl Sync for Lent {}

impl AsRef<[u8]> for Lent {
    fn as_ref(&self) -> &[u8] { unsafe { slice(self.0, self.1) } }
}

pub unsafe extern "C" fn pdfr_open(p: *const u8, n: usize, password: *const u8, password_len: usize, handle: *mut u64) -> i64 {
    unsafe { *handle = 0 };
    let password = String::from_utf8_lossy(unsafe { slice(password, password_len) });
    guarded(|| match Engine::open(Arc::new(Lent(p, n)), &password) {
        Ok(e) => {
            let pages = e.page_count() as i64;
            unsafe { *handle = Box::into_raw(Box::new(e)) as usize as u64 };
            pages
        }
        Err(e) => e as i64,
    })
}

pub unsafe extern "C" fn pdfr_close(handle: u64) -> i64 {
    if handle == 0 {
        return BAD_HANDLE;
    }
    // SAFETY: it was made by `Box::into_raw` and is closed once.
    let engine = unsafe { Box::from_raw(handle as usize as *mut Engine) };
    guarded(|| {
        drop(engine);
        0
    })
}

pub unsafe extern "C" fn pdfr_page_size(handle: u64, _: *const u8, _: usize, index: u64, size: *mut f64, size_len: usize) -> i64 {
    let size = unsafe { slice_mut(size, size_len) };
    let put = |e: &mut Engine| {
        let (w, h) = e.page_size(index as usize)?;
        size.get_mut(..2).ok_or(Fault::OutTooSmall)?.copy_from_slice(&[w, h]);
        if let Some(more) = size.get_mut(2..7) {
            let (area, turns) = e.page_place(index as usize)?;
            more[..4].copy_from_slice(&area);
            more[4] = turns.into();
        }
        Ok(0)
    };
    unsafe { with(handle, put) }
}

pub unsafe extern "C" fn pdfr_render(
    handle: u64, _: *const u8, _: usize, index: u64, scale: f64, x: u32, y: u32, w: u32, h: u32, out: *mut u8, out_len: usize,
) -> i64 {
    let bytes = u64::from(w) * u64::from(h) * 4;
    if (out_len as u64) < bytes {
        return Fault::OutTooSmall as i64;
    }
    let out = unsafe { slice_mut(out, bytes as usize) };
    unsafe { with(handle, |e| e.render(index as usize, scale, x, y, w, h, out).map(|()| bytes as i64)) }
}

pub unsafe extern "C" fn pdfr_font_wanted(_: u64, _: *const u8, _: usize) -> i64 { FONT_WANTED }

pub unsafe extern "C" fn pdfr_font_files(_: u64, _: *mut u8, _: usize) -> i64 { 0 }

pub unsafe extern "C" fn pdfr_add_font(_: u64, _: *const u8, _: usize, _: u64, _: *const u8, _: usize) -> i64 { 0 }

pub unsafe extern "C" fn pdfr_text(handle: u64, _: *const u8, _: usize, index: u64, size: *mut u64, size_len: usize) -> i64 {
    let size = unsafe { slice_mut(size, size_len) };
    let put = |e: &mut Engine| {
        let text = e.text(index as usize)?;
        size.get_mut(..2).ok_or(Fault::OutTooSmall)?.copy_from_slice(&[text.text.len() as u64, text.chars.len() as u64]);
        Ok(0)
    };
    unsafe { with(handle, put) }
}

pub unsafe extern "C" fn pdfr_text_copy(
    handle: u64, _: *const u8, _: usize, text: *mut u8, text_len: usize, offsets: *mut u32, offsets_len: usize, boxes: *mut f32, boxes_len: usize,
) -> i64 {
    let (text, offsets, boxes) = unsafe { (slice_mut(text, text_len), slice_mut(offsets, offsets_len), slice_mut(boxes, boxes_len)) };
    let put = |e: &mut Engine| {
        let from = &e.text;
        if text.len() < from.text.len() || offsets.len() < from.chars.len() || boxes.len() < from.chars.len() * 4 {
            return Err(Fault::OutTooSmall);
        }
        text[..from.text.len()].copy_from_slice(from.text.as_bytes());
        for ((c, at), b) in from.chars.iter().zip(offsets).zip(boxes.chunks_exact_mut(4)) {
            *at = c.0;
            b.copy_from_slice(&[c.1.x0, c.1.y0, c.1.x1, c.1.y1]);
        }
        Ok(0)
    };
    unsafe { with(handle, put) }
}

pub unsafe extern "C" fn pdfr_copy(handle: u64, _: *const u8, _: usize, out: *mut u8, out_len: usize) -> i64 {
    let out = unsafe { slice_mut(out, out_len) };
    let put = |e: &mut Engine| {
        out.get_mut(..e.held.len()).ok_or(Fault::OutTooSmall)?.copy_from_slice(&e.held);
        Ok(0)
    };
    unsafe { with(handle, put) }
}

pub unsafe extern "C" fn pdfr_links(_: u64, _: *const u8, _: usize, _: u64) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_structure(_: u64, _: *const u8, _: usize, _: u64) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_export(_: u64, _: *const u8, _: usize, _: u64, _: u64, _: u32) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_outline(_: u64, _: *const u8, _: usize) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_page_labels(_: u64, _: *const u8, _: usize) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_info(_: u64, _: *const u8, _: usize) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_fields(handle: u64, _: *const u8, _: usize, index: u64) -> i64 {
    unsafe { held(handle, |e| Ok(list(&e.fields(index as usize)?, Record::field))) }
}

unsafe fn fill(handle: u64, id: u64, value: FieldValue) -> i64 { unsafe { with(handle, |e| e.fill(FieldId(id as u32), value).map(|()| 0)) } }

pub unsafe extern "C" fn pdfr_set_text(handle: u64, _: *const u8, _: usize, id: u64, text: *const u8, text_len: usize) -> i64 {
    match std::str::from_utf8(unsafe { slice(text, text_len) }) {
        Ok(s) => unsafe { fill(handle, id, FieldValue::Text(s.to_owned())) },
        Err(_) => Fault::Unsupported as i64,
    }
}

pub unsafe extern "C" fn pdfr_set_on(handle: u64, _: *const u8, _: usize, id: u64, on: u32) -> i64 { unsafe { fill(handle, id, FieldValue::On(on != 0)) } }

pub unsafe extern "C" fn pdfr_set_picked(handle: u64, _: *const u8, _: usize, id: u64, rows: *const u32, rows_len: usize) -> i64 {
    let rows = unsafe { slice(rows, rows_len) }.iter().map(|&r| r as usize).collect();
    unsafe { fill(handle, id, FieldValue::Picked(rows)) }
}

pub unsafe extern "C" fn pdfr_start(handle: u64, _: *const u8, _: usize, now: f64) -> i64 {
    unsafe { with(handle, |e| e.start(if now.is_finite() { now } else { 0.0 }).map(|()| 0)) }
}

pub unsafe extern "C" fn pdfr_press(handle: u64, _: *const u8, _: usize, id: u64) -> i64 { unsafe { with(handle, |e| e.press(FieldId(id as u32)).map(|()| 0)) } }

pub unsafe extern "C" fn pdfr_reset(handle: u64, _: *const u8, _: usize) -> i64 { unsafe { with(handle, |e| e.reset().map(|()| 0)) } }

pub unsafe extern "C" fn pdfr_requests(handle: u64, _: *const u8, _: usize) -> i64 { unsafe { held(handle, |e| Ok(list(&e.requests(), Record::request))) } }

pub unsafe extern "C" fn pdfr_submission(handle: u64, _: *const u8, _: usize, format: u32, names: *const u8, names_len: usize, empty: u32) -> i64 {
    let mut fields: Vec<String> = unsafe { slice(names, names_len) }.split(|&b| b == 0).map(|n| String::from_utf8_lossy(n).into_owned()).collect();
    // Each has a zero behind it.
    fields.pop();
    let format = match format {
        0 => SubmitFormat::Html,
        2 => SubmitFormat::Xfdf,
        3 => SubmitFormat::Pdf,
        _ => SubmitFormat::Fdf,
    };
    unsafe { held(handle, |e| e.submission(&Submit { url: String::new(), format, fields, empty: empty != 0 })) }
}

pub unsafe extern "C" fn pdfr_save(handle: u64, _: *const u8, _: usize) -> i64 { unsafe { held(handle, Engine::save) } }

pub unsafe extern "C" fn pdfr_permissions(_: u64, _: *const u8, _: usize) -> i64 { u32::MAX.into() }

pub unsafe extern "C" fn pdfr_print_copy(handle: u64, _: *const u8, _: usize) -> i64 { unsafe { held(handle, Engine::save) } }

pub unsafe extern "C" fn pdfr_layers(handle: u64, _: *const u8, _: usize) -> i64 { unsafe { held(handle, |e| Ok(list(&e.layers, Record::layer))) } }

pub unsafe extern "C" fn pdfr_show_layer(handle: u64, _: *const u8, _: usize, i: u64, shown: u32) -> i64 {
    unsafe {
        with(handle, |e| {
            e.show_layer(i as usize, shown != 0);
            Ok(0)
        })
    }
}

pub unsafe extern "C" fn pdfr_redact(_: u64, _: *const u8, _: usize, _: u64, _: *const f64, _: usize, _: i64) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_turn_view(handle: u64, _: *const u8, _: usize, quarters: i32) -> i64 {
    unsafe {
        with(handle, |e| {
            e.turn_view(quarters);
            Ok(0)
        })
    }
}

pub unsafe extern "C" fn pdfr_scales(handle: u64, _: *const u8, _: usize, index: u64) -> i64 {
    unsafe { held(handle, |e| Ok(list(&e.scales(index as usize)?, Record::scale))) }
}

pub unsafe extern "C" fn pdfr_fonts(handle: u64, _: *const u8, _: usize, index: u64) -> i64 {
    unsafe { held(handle, |e| Ok(list(&e.fonts(index as usize)?, Record::font))) }
}

pub unsafe extern "C" fn pdfr_page_time(handle: u64, _: *const u8, _: usize, index: u64) -> i64 {
    unsafe { with(handle, |e| Ok(e.page_time(index as usize)?.map_or(0, |t| (t * 1000.0) as i64 + 1))) }
}

pub unsafe extern "C" fn pdfr_opening(handle: u64, _: *const u8, _: usize) -> i64 {
    let make = |e: &mut Engine| {
        let mut out = Record::default();
        out.opening(&e.opening());
        Ok(out.0)
    };
    unsafe { held(handle, make) }
}

pub unsafe extern "C" fn pdfr_recolor(pixels: *mut u8, len: usize, paper: u32, ink: u32) -> i64 {
    crate::facts::recolor(unsafe { slice_mut(pixels, len) }, paper, ink);
    0
}

pub unsafe extern "C" fn pdfr_annotations(handle: u64, _: *const u8, _: usize, index: u64) -> i64 {
    unsafe { held(handle, |e| Ok(list(&e.annotations(index as usize)?, Record::annotation))) }
}

/// Reads what `Annotation::record` writes.
unsafe fn annotation(record: *const u8, len: usize) -> Answer<Annotation> {
    let record = [&1u32.to_le_bytes()[..], unsafe { slice(record, len) }].concat();
    Reader(&record).annotations().and_then(|mut all| all.pop()).ok_or(Fault::Unsupported)
}

pub unsafe extern "C" fn pdfr_add_annotation(handle: u64, _: *const u8, _: usize, index: u64, record: *const u8, record_len: usize) -> i64 {
    unsafe { with(handle, |e| Ok(e.add(index as usize, annotation(record, record_len)?)?.0 as i64)) }
}

pub unsafe extern "C" fn pdfr_add_picture(
    _: u64, _: *const u8, _: usize, _: u64, _: *const u8, _: usize, _: u64, _: u64, _: *const u8, _: usize,
) -> i64 {
    NOT_YET
}

pub unsafe extern "C" fn pdfr_change_annotation(handle: u64, _: *const u8, _: usize, record: *const u8, record_len: usize) -> i64 {
    unsafe { with(handle, |e| e.alter(annotation(record, record_len)?).map(|()| 0)) }
}

pub unsafe extern "C" fn pdfr_delete_annotation(handle: u64, _: *const u8, _: usize, id: u64) -> i64 {
    unsafe { with(handle, |e| e.delete(AnnotationId(id)).map(|()| 0)) }
}

pub unsafe extern "C" fn pdfr_undo_annotation(handle: u64, _: *const u8, _: usize, redo: u32) -> i64 {
    unsafe { with(handle, |e| e.undo(redo != 0).map(|page| page as i64).ok_or(Fault::Unsupported)) }
}

pub unsafe extern "C" fn pdfr_can_undo(handle: u64, _: *const u8, _: usize) -> i64 {
    unsafe {
        with(handle, |e| {
            let (undo, redo) = e.can_undo();
            Ok(i64::from(undo) + i64::from(redo) * 2)
        })
    }
}

pub unsafe extern "C" fn pdfr_lines(_: u64, _: *const u8, _: usize, _: u64) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_change_line(_: u64, _: *const u8, _: usize, _: u64, _: u64, _: *const u8, _: usize, _: *const u8, _: usize) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_flow_line(_: u64, _: *const u8, _: usize, _: u64, _: u64, _: *const u8, _: usize, _: *const u8, _: usize) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_pictures(_: u64, _: *const u8, _: usize, _: u64) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_change_picture(
    _: u64, _: *const u8, _: usize, _: u64, _: u64, _: *const f64, _: usize, _: u64, _: u64, _: *const u8, _: usize,
) -> i64 {
    NOT_YET
}

pub unsafe extern "C" fn pdfr_attachments(_: u64, _: *const u8, _: usize) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_attachment(_: u64, _: *const u8, _: usize, _: u64) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_signatures(_: u64, _: *const u8, _: usize, _: *const u8, _: usize, _: i64) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_sign(
    _: u64, _: *const u8, _: usize, _: *const u8, _: usize, _: *const u8, _: usize, _: *const u8, _: usize, _: *const u8, _: usize, _: u64,
    _: *const f64, _: usize, _: u64, _: i64,
) -> i64 {
    NOT_YET
}

pub unsafe extern "C" fn pdfr_refusal(_: u64, _: *const u8, _: usize) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_edit_new(_: *mut u64) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_edit_close(_: u64) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_edit_unlock(_: u64) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_edit_lock(_: u64, _: *const u8, _: usize, _: *const u8, _: usize, _: u32, _: *const u8, _: usize) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_edit_smaller(_: u64, _: f64, _: u32) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_edit_detail(_: u64, _: u32, _: *const u8, _: usize) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_edit_leave_out(_: u64, _: u64) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_edit_take(_: u64, _: u64, _: *const u8, _: usize, _: *const u32, _: usize) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_edit_object(_: u64, _: *const u8, _: usize, _: *const u8, _: usize, _: *const u32, _: usize) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_edit_put_on(_: u64, _: u64, _: u32, _: *const u8, _: usize, _: *const u8, _: usize) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_edit_blank(_: u64, _: f64, _: f64) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_edit_attach(_: u64, _: *const u8, _: usize, _: *const u8, _: usize, _: *const u8, _: usize, _: *const u8, _: usize) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_edit_order(_: u64, _: *const u32, _: usize) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_edit_outline(_: u64, _: *const u8, _: usize) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_edit_finish(_: u64) -> i64 { NOT_YET }

pub unsafe extern "C" fn pdfr_edit_copy(_: u64, _: *mut u8, _: usize) -> i64 { NOT_YET }
