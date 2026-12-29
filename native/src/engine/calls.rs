//! The functions of the Blood engine's C interface that `rust/` calls, with the same names, arguments and answers, over this engine. See
//! `render/cabi*.blood` for what each does. What is not here yet answers that it is not supported.
//!
//! # Safety
//! Pointers must be valid for the lengths given with them, for the length of the call, and those written through must not be shared. The
//! exception is the document of [`pdfr_open`], which must stay as it is until [`pdfr_close`]. A handle must come from [`pdfr_open`], must not
//! be closed yet, and is used by one thread at a time.
#![allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
use super::making::Making;
use super::records::{Record, list, record};
use super::{Answer, Engine, Fault};
use crate::annotate::{Annotation, AnnotationId};
use crate::fields::{FieldId, FieldValue, Submit, SubmitFormat};
use crate::Detail;
use crate::navigate::Reader;
use crate::structure::Format;
#[cfg(feature = "signatures")]
use crate::sign::{self, Signer, Trust, Wish};
#[cfg(feature = "signatures")]
use crate::Rect;
use crate::edits::NewPicture;
use hayro_interpret::kurbo;
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

const BAD_HANDLE: i64 = -7;
/// What a call answers when a page needs a font from the system, which never happens here.
const FONT_WANTED: i64 = -8;
/// The page has no room for another line.
const NO_ROOM: i64 = -10;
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

pub unsafe extern "C" fn pdfr_links(handle: u64, _: *const u8, _: usize, index: u64) -> i64 {
    unsafe { held(handle, |e| Ok(list(&e.links(index as usize)?, Record::link))) }
}

pub unsafe extern "C" fn pdfr_structure(handle: u64, _: *const u8, _: usize, index: u64) -> i64 {
    unsafe { held(handle, |e| e.flow(index as usize).map(|f| record(|r| r.structure(&f)))) }
}

pub unsafe extern "C" fn pdfr_export(handle: u64, _: *const u8, _: usize, from: u64, to: u64, format: u32) -> i64 {
    let format = [Format::Plain, Format::Markdown, Format::Html].get(format as usize).copied();
    unsafe { held(handle, |e| Ok(e.export(from as usize, to as usize, format.ok_or(Fault::Unsupported)?)?.into_bytes())) }
}

pub unsafe extern "C" fn pdfr_outline(handle: u64, _: *const u8, _: usize) -> i64 {
    unsafe { held(handle, |e| Ok(list(&e.outline()?, Record::outline_item))) }
}

pub unsafe extern "C" fn pdfr_page_labels(handle: u64, _: *const u8, _: usize) -> i64 {
    unsafe { held(handle, |e| Ok(list(&crate::page_labels(&e.current()?.pdf), |r, s| r.string(s)))) }
}

pub unsafe extern "C" fn pdfr_info(handle: u64, _: *const u8, _: usize) -> i64 {
    unsafe { held(handle, |e| Ok(record(|r| r.info(&crate::info(&e.file.pdf))))) }
}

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

pub unsafe extern "C" fn pdfr_permissions(handle: u64, _: *const u8, _: usize) -> i64 {
    unsafe { with(handle, |e| Ok(crate::permissions(&e.file.pdf).into())) }
}

pub unsafe extern "C" fn pdfr_print_copy(handle: u64, _: *const u8, _: usize) -> i64 {
    unsafe { held(handle, |e| Ok(crate::print_copy(&e.current()?.pdf)?)) }
}

pub unsafe extern "C" fn pdfr_layers(handle: u64, _: *const u8, _: usize) -> i64 { unsafe { held(handle, |e| Ok(list(&e.layers, Record::layer))) } }

pub unsafe extern "C" fn pdfr_show_layer(handle: u64, _: *const u8, _: usize, i: u64, shown: u32) -> i64 {
    unsafe {
        with(handle, |e| {
            e.show_layer(i as usize, shown != 0);
            Ok(0)
        })
    }
}

pub unsafe extern "C" fn pdfr_redact(handle: u64, _: *const u8, _: usize, page: u64, areas: *const f64, areas_len: usize, color: i64) -> i64 {
    let areas = unsafe { slice(areas, areas_len) };
    unsafe { with(handle, |e| e.redact(page as usize, areas, u32::try_from(color).ok()).map(|()| 0)) }
}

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
    unsafe { held(handle, |e| e.opening().map(|o| record(|r| r.opening(&o)))) }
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
    handle: u64, _: *const u8, _: usize, index: u64, record: *const u8, record_len: usize, width: u64, height: u64, pixels: *const u8, len: usize,
) -> i64 {
    let put = |e: &mut Engine| {
        let size = |v: u64| u32::try_from(v).map_err(|_| Fault::Unsupported);
        let (a, pixels) = unsafe { (annotation(record, record_len)?, slice(pixels, len)) };
        Ok(e.add_picture(index as usize, a, size(width)?, size(height)?, pixels)?.0 as i64)
    };
    unsafe { with(handle, put) }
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

pub unsafe extern "C" fn pdfr_lines(handle: u64, _: *const u8, _: usize, index: u64) -> i64 {
    unsafe { held(handle, |e| Ok(list(&e.lines(index as usize)?, Record::line))) }
}

/// Shared by the two calls below.
unsafe fn line_says(handle: u64, index: u64, line: u64, was: &[u8], text: &[u8], flows: bool) -> i64 {
    let (Ok(was), Ok(text)) = (std::str::from_utf8(was), std::str::from_utf8(text)) else { return NOT_YET };
    unsafe { with(handle, |e| Ok(e.change_line(index as usize, line as usize, was, text, flows)?.map_or(NO_ROOM, |lacks| e.hold(lacks.into_bytes())))) }
}

pub unsafe extern "C" fn pdfr_change_line(handle: u64, _: *const u8, _: usize, index: u64, line: u64, was: *const u8, n: usize, text: *const u8, len: usize) -> i64 {
    unsafe { line_says(handle, index, line, slice(was, n), slice(text, len), false) }
}

pub unsafe extern "C" fn pdfr_flow_line(handle: u64, _: *const u8, _: usize, index: u64, line: u64, was: *const u8, n: usize, text: *const u8, len: usize) -> i64 {
    unsafe { line_says(handle, index, line, slice(was, n), slice(text, len), true) }
}

pub unsafe extern "C" fn pdfr_pictures(handle: u64, _: *const u8, _: usize, index: u64) -> i64 {
    unsafe { held(handle, |e| Ok(list(&e.pictures(index as usize)?, Record::picture))) }
}

pub unsafe extern "C" fn pdfr_change_picture(
    handle: u64, _: *const u8, _: usize, index: u64, number: u64, areas: *const f64, count: usize, w: u64, h: u64, bytes: *const u8, len: usize,
) -> i64 {
    let (areas, bytes) = unsafe { (slice(areas, count), slice(bytes, len)) };
    let area = |v: &[f64]| kurbo::Rect::new(v[0], v[1], v[2], v[3]);
    let (was, to) = match areas.len() {
        4 => (area(areas), None),
        8 => (area(areas), Some(area(&areas[4..]))),
        _ => return NOT_YET,
    };
    let size = |v: u64| u32::try_from(v).unwrap_or(0);
    let new = match (w, h) {
        _ if bytes.is_empty() => None,
        (0, 0) => Some(NewPicture::Jpeg(bytes.to_vec())),
        _ => Some(NewPicture::Pixels { width: size(w), height: size(h), rgba: bytes.to_vec() }),
    };
    unsafe { with(handle, |e| e.change_picture(index as usize, number as usize, was, to, new).map(|()| 0)) }
}

pub unsafe extern "C" fn pdfr_attachments(handle: u64, _: *const u8, _: usize) -> i64 {
    unsafe { held(handle, |e| Ok(list(&crate::attachments(&e.current()?.pdf), Record::attachment))) }
}

pub unsafe extern "C" fn pdfr_attachment(handle: u64, _: *const u8, _: usize, index: u64) -> i64 {
    unsafe { held(handle, |e| crate::attachment(&e.current()?.pdf, index as usize).ok_or(Fault::Unsupported)) }
}

#[cfg(feature = "signatures")]
pub unsafe extern "C" fn pdfr_signatures(handle: u64, _: *const u8, _: usize, trusted: *const u8, trusted_len: usize, now: i64) -> i64 {
    unsafe {
        held(handle, |e| {
            let mut trust = Trust::new(now);
            trust.add(slice(trusted, trusted_len));
            Ok(sign::record(&sign::check(&e.file.pdf, &trust)))
        })
    }
}

/// `texts` are the name of the field, the reason and the place, with a 0 between them.
#[cfg(feature = "signatures")]
pub unsafe extern "C" fn pdfr_sign(
    handle: u64, _: *const u8, _: usize, key: *const u8, key_len: usize, password: *const u8, password_len: usize, certs: *const u8, certs_len: usize,
    texts: *const u8, texts_len: usize, page: u64, area: *const f64, area_len: usize, permits: u64, now: i64,
) -> i64 {
    unsafe {
        held(handle, |e| {
            let mut texts = words(texts, texts_len)?.split('\0').map(str::to_owned);
            let mut next = || texts.next().unwrap_or_default();
            let area = <[f64; 4]>::try_from(slice(area, area_len)).ok().map(|a| a.map(|v| v as f32));
            let wish = Wish {
                field: next(),
                reason: next(),
                place: next(),
                page: page as usize,
                area: area.map(|[x0, y0, x1, y1]| Rect { x0, y0, x1, y1 }),
                permits: permits.min(3) as _,
            };
            let signer = Signer::open(slice(key, key_len), slice(certs, certs_len), words(password, password_len)?);
            signer.and_then(|who| sign::sign(&e.file.pdf, &who, &wish, now)).map_err(|why| {
                e.refusal = why.refusal().to_owned();
                Fault::Refused
            })
        })
    }
}

#[cfg(feature = "signatures")]
pub unsafe extern "C" fn pdfr_refusal(handle: u64, _: *const u8, _: usize) -> i64 { unsafe { held(handle, |e| Ok(e.refusal.clone().into_bytes())) } }

unsafe fn making(handle: u64, f: impl FnOnce(&mut Making) -> Answer<i64>) -> i64 {
    let at = handle as usize as *mut Making;
    if at.is_null() {
        return BAD_HANDLE;
    }
    // SAFETY: the handle comes from `pdfr_edit_new`, is open, and nobody else uses it now.
    let new = unsafe { &mut *at };
    guarded(|| f(new).unwrap_or_else(|e| e as i64))
}

unsafe fn words<'a>(p: *const u8, n: usize) -> Answer<&'a str> { std::str::from_utf8(unsafe { slice(p, n) }).map_err(|_| Fault::Unsupported) }

pub unsafe extern "C" fn pdfr_edit_new(handle: *mut u64) -> i64 {
    unsafe { *handle = Box::into_raw(Box::new(Making::default())) as usize as u64 };
    guarded(|| 0)
}

pub unsafe extern "C" fn pdfr_edit_close(handle: u64) -> i64 {
    if handle == 0 {
        return BAD_HANDLE;
    }
    // SAFETY: it was made by `Box::into_raw` and is closed once.
    let new = unsafe { Box::from_raw(handle as usize as *mut Making) };
    guarded(|| {
        drop(new);
        0
    })
}

pub unsafe extern "C" fn pdfr_edit_unlock(handle: u64) -> i64 { unsafe { making(handle, |m| m.set(|new| new.unlock())) } }

/// The random bytes are not needed: this engine asks the system itself.
pub unsafe extern "C" fn pdfr_edit_lock(
    handle: u64, user: *const u8, user_len: usize, owner: *const u8, owner_len: usize, rights: u32, _: *const u8, _: usize,
) -> i64 {
    unsafe {
        making(handle, |m| {
            let (user, owner) = (words(user, user_len)?, words(owner, owner_len)?);
            m.set(|new| new.lock(user, owner, rights))
        })
    }
}

pub unsafe extern "C" fn pdfr_edit_smaller(handle: u64, dots: f64, quality: u32) -> i64 {
    unsafe { making(handle, |m| m.set(|new| new.smaller_pictures(dots, quality))) }
}

pub unsafe extern "C" fn pdfr_edit_detail(handle: u64, which: u32, text: *const u8, len: usize) -> i64 {
    use Detail::*;
    let which = [Title, Author, Subject, Keywords, Creator, Producer, Created, Modified].get(which as usize).copied();
    unsafe {
        making(handle, |m| {
            let (which, text) = (which.ok_or(Fault::Unsupported)?, words(text, len)?);
            m.set(|new| new.detail(which, text))
        })
    }
}

pub unsafe extern "C" fn pdfr_edit_leave_out(handle: u64, index: u64) -> i64 {
    unsafe {
        making(handle, |m| {
            m.left_out.push(index as usize);
            Ok(0)
        })
    }
}

pub unsafe extern "C" fn pdfr_edit_take(handle: u64, doc: u64, _: *const u8, _: usize, picks: *const u32, picks_len: usize) -> i64 {
    unsafe {
        let mut taken = None;
        let code = with(doc, |e| {
            taken = Some((e.current()?.pdf.clone(), e.redacted.clone(), e.settings.clone()));
            Ok(0)
        });
        let Some((doc, redacted, settings)) = taken else { return code };
        making(handle, |m| m.take(doc, slice(picks, picks_len), &redacted, &settings))
    }
}

pub unsafe extern "C" fn pdfr_edit_object(handle: u64, text: *const u8, len: usize, body: *const u8, body_len: usize, keep: *const u32, keep_len: usize) -> i64 {
    unsafe {
        making(handle, |m| {
            let (text, body, keep) = (words(text, len)?, slice(body, body_len), slice(keep, keep_len));
            Ok(if keep.is_empty() { m.new.object(text, body) } else { m.new.font(text, body, keep) }.into())
        })
    }
}

pub unsafe extern "C" fn pdfr_edit_put_on(
    handle: u64, index: u64, flags: u32, body: *const u8, body_len: usize, resources: *const u8, resources_len: usize,
) -> i64 {
    unsafe {
        making(handle, |m| {
            m.additions.push((index as usize, flags, slice(body, body_len).to_vec(), words(resources, resources_len)?.to_owned()));
            Ok(0)
        })
    }
}

pub unsafe extern "C" fn pdfr_edit_blank(handle: u64, width: f64, height: f64) -> i64 { unsafe { making(handle, |m| Ok(m.blank(width, height))) } }

pub unsafe extern "C" fn pdfr_edit_attach(
    handle: u64, name: *const u8, name_len: usize, mime: *const u8, mime_len: usize, description: *const u8, description_len: usize, body: *const u8,
    body_len: usize,
) -> i64 {
    unsafe {
        making(handle, |m| {
            let (name, mime, description) = (words(name, name_len)?, words(mime, mime_len)?, words(description, description_len)?);
            m.set(|new| new.attach(name, mime, description, slice(body, body_len)))
        })
    }
}

pub unsafe extern "C" fn pdfr_edit_order(handle: u64, order: *const u32, len: usize) -> i64 {
    unsafe {
        making(handle, |m| {
            m.order = Some(slice(order, len).to_vec());
            Ok(0)
        })
    }
}

pub unsafe extern "C" fn pdfr_edit_outline(handle: u64, record: *const u8, len: usize) -> i64 {
    unsafe {
        making(handle, |m| {
            let items = Reader(slice(record, len)).outline().ok_or(Fault::Unsupported)?;
            m.set(|new| new.outline(items))
        })
    }
}

pub unsafe extern "C" fn pdfr_edit_finish(handle: u64) -> i64 { unsafe { making(handle, Making::finish) } }

pub unsafe extern "C" fn pdfr_edit_copy(handle: u64, out: *mut u8, out_len: usize) -> i64 {
    unsafe {
        making(handle, |m| {
            slice_mut(out, out_len).get_mut(..m.made.len()).ok_or(Fault::OutTooSmall)?.copy_from_slice(&m.made);
            Ok(0)
        })
    }
}
