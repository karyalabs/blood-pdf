// The C side of `engines/engine.h` for an engine written in Rust. The including crate defines `start` and `Doc` with `open`,
// `pages`, `size` and `draw`. A panic counts as a failure, not as a crash.
use std::panic::{catch_unwind, AssertUnwindSafe};

#[repr(C)]
pub struct Bitmap {
    data: *const u8,
    width: i32,
    height: i32,
    stride: usize,
    bgr: i32,
}

fn guard<T>(default: T, f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(default)
}

#[no_mangle]
pub extern "C" fn engine_name() -> *const std::ffi::c_char { NAME.as_ptr() }
#[no_mangle]
pub extern "C" fn engine_version() -> *const std::ffi::c_char { VERSION.as_ptr() }
#[no_mangle]
pub extern "C" fn engine_wants_threads() -> i32 { 0 }
#[no_mangle]
pub extern "C" fn engine_init() {
    std::panic::set_hook(Box::new(|_| {}));
    start();
}

/// # Safety
/// `bytes` holds `len` bytes that outlive the document.
#[no_mangle]
pub unsafe extern "C" fn engine_open(bytes: *const u8, len: usize) -> *mut Doc {
    let bytes: &'static [u8] = unsafe { std::slice::from_raw_parts(bytes, len) };
    guard(std::ptr::null_mut(), || Doc::open(bytes).map_or(std::ptr::null_mut(), |d| Box::into_raw(Box::new(d))))
}

/// # Safety
/// `doc` came from `engine_open`, here and below.
#[no_mangle]
pub unsafe extern "C" fn engine_pages(doc: *mut Doc) -> i32 { guard(0, || unsafe { &mut *doc }.pages() as i32) }

/// # Safety
/// `width` and `height` can be written.
#[no_mangle]
pub unsafe extern "C" fn engine_size(doc: *mut Doc, page: i32, width: *mut f64, height: *mut f64) -> i32 {
    guard(0, || {
        let Some((w, h)) = unsafe { &mut *doc }.size(page as usize) else { return 0 };
        unsafe { (*width, *height) = (w, h) };
        i32::from(w > 0.0 && h > 0.0)
    })
}

/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn engine_draw(doc: *mut Doc, page: i32, scale: f64, out: *mut Bitmap) -> i32 {
    guard(0, || {
        let Some((data, width, height)) = unsafe { &mut *doc }.draw(page as usize, scale) else { return 0 };
        unsafe { *out = Bitmap { data: data.as_ptr(), width: width as i32, height: height as i32, stride: width as usize * 4, bgr: 0 } };
        1
    })
}
