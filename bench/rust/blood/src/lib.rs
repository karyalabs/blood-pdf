//! This repository's engine, through the Rust crate that apps use.
use blood_pdf::{Bitmap as Pixels, Document, Source};

include!("../../common.rs");

const NAME: &std::ffi::CStr = c"blood-pdf";
const VERSION: &std::ffi::CStr = match std::ffi::CStr::from_bytes_with_nul(concat!(env!("BENCH_COMMIT"), "\0").as_bytes()) {
    Ok(v) => v,
    Err(_) => c"?",
};

/// The runtime of the language, as PDFium's `FPDF_InitLibrary` and MuPDF's context.
fn start() { blood_pdf::start() }

pub struct Doc {
    doc: Document,
    last: Option<Pixels>,
}

impl Doc {
    fn open(bytes: &'static [u8]) -> Option<Doc> { Some(Doc { doc: Document::open(Source::from_static(bytes)).ok()?, last: None }) }
    fn pages(&mut self) -> usize { self.doc.page_count() }
    fn size(&mut self, page: usize) -> Option<(f64, f64)> { self.doc.page_size(page).ok() }
    fn draw(&mut self, page: usize, scale: f64) -> Option<(&[u8], u32, u32)> {
        self.last = None;
        let b = self.last.insert(self.doc.render(page, scale).ok()?);
        Some((&b.rgba, b.width, b.height))
    }
}
