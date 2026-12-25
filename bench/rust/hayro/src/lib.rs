//! hayro with its default settings and one cache for the whole document, as its documentation asks.
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::{color::palette::css::WHITE, Pixmap};
use hayro::{render, PixmapSettings, RenderCache, RenderSettings};

include!("../../common.rs");

const NAME: &std::ffi::CStr = c"hayro";
const VERSION: &std::ffi::CStr = c"0.10.0";

/// There is nothing to start.
fn start() {}

pub struct Doc {
    pdf: &'static Pdf,
    cache: RenderCache<'static>,
    settings: InterpreterSettings,
    last: Option<Pixmap>,
}

impl Doc {
    fn open(bytes: &'static [u8]) -> Option<Doc> {
        // The cache borrows the document, so both live as long as the process.
        let pdf = Box::leak(Box::new(Pdf::new(std::sync::Arc::new(bytes)).ok()?));
        Some(Doc { pdf, cache: RenderCache::new(), settings: InterpreterSettings::default(), last: None })
    }
    fn pages(&mut self) -> usize { self.pdf.pages().len() }
    fn size(&mut self, page: usize) -> Option<(f64, f64)> {
        let (w, h) = self.pdf.pages().get(page)?.render_dimensions();
        Some((w.into(), h.into()))
    }
    fn draw(&mut self, page: usize, scale: f64) -> Option<(&[u8], u32, u32)> {
        let page = self.pdf.pages().get(page)?;
        let (w, h) = page.render_dimensions();
        // hayro rounds the size down. A hair more scale gives the last, partly covered pixel that the others draw.
        let up = |points: f32| (((f64::from(points) * scale - 1e-3).ceil().max(1.0) + 1e-3) / f64::from(points)) as f32;
        let size = PixmapSettings { x_scale: up(w), y_scale: up(h), bg_color: WHITE };
        self.last = None;
        let p = self.last.insert(render(page, &self.cache, &self.settings, &RenderSettings::default(), &size));
        Some((p.data_as_u8_slice(), p.width().into(), p.height().into()))
    }
}
