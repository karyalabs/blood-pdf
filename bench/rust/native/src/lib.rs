//! `native/`: this project's way of drawing, in Rust, behind hayro's PDF reader.
use karya_pdf_native::{Bitmap as Pixels, Cache, render};
use hayro_interpret::InterpreterSettings;
use hayro_interpret::hayro_syntax::Pdf;

include!("../../common.rs");

const NAME: &std::ffi::CStr = c"native";
const VERSION: &std::ffi::CStr = match std::ffi::CStr::from_bytes_with_nul(concat!(env!("BENCH_COMMIT"), "\0").as_bytes()) {
    Ok(v) => v,
    Err(_) => c"?",
};

/// There is nothing to start.
fn start() {}

pub struct Doc {
    pdf: &'static Pdf,
    cache: Cache<'static>,
    settings: InterpreterSettings,
    last: Option<Pixels>,
}

impl Doc {
    fn open(bytes: &'static [u8]) -> Option<Doc> {
        // The cache borrows the document, so both live as long as the process.
        let pdf = Box::leak(Box::new(Pdf::new(std::sync::Arc::new(bytes)).ok()?));
        Some(Doc { pdf, cache: Cache::default(), settings: InterpreterSettings::default(), last: None })
    }
    fn pages(&mut self) -> usize { self.pdf.pages().len() }
    fn size(&mut self, page: usize) -> Option<(f64, f64)> {
        let (w, h) = self.pdf.pages().get(page)?.render_dimensions();
        Some((w.into(), h.into()))
    }
    fn draw(&mut self, page: usize, scale: f64) -> Option<(&[u8], u32, u32)> {
        self.last = None;
        let b = self.last.insert(render(self.pdf, page, scale, &mut self.cache, &self.settings)?);
        let bytes = unsafe { std::slice::from_raw_parts(b.pixels.as_ptr().cast(), b.pixels.len() * 4) };
        Some((bytes, b.width, b.height))
    }
}
