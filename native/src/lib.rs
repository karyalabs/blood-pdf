//! An experiment: this project's way of drawing pages (`render/`), in Rust, behind hayro's PDF reader. hayro reads the file, its
//! fonts and its images and says what to draw; everything from there to the pixels, or to the page's text, is here. See README.md for what it showed.
mod blend;
mod draw;
mod px;
mod raster;
mod said;
mod scale;
mod stroke;
/// Search, highlights and finding letters by their place are those of the Rust crate.
#[path = "../../rust/src/text.rs"]
mod text;

use draw::{Canvas, Draw, Rect, Shared};
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::kurbo::{self, Affine};
use hayro_interpret::{Context, InterpreterCache, InterpreterSettings, TransformExt, interpret_page};
pub use text::{FindOptions, PageText, Rect as TextRect, find, find_with};

/// What is kept from page to page of a document: fonts, letters, scaled pictures.
#[derive(Default)]
pub struct Cache<'a> {
    read: InterpreterCache<'a>,
    shared: Shared,
}

pub struct Bitmap {
    /// Red, green, blue and opacity of each pixel, a byte each, red in the lowest.
    pub pixels: Vec<u32>,
    pub width: u32,
    pub height: u32,
}

/// Draws page `page`, counted from 0, on white, at `scale` pixels for each point.
pub fn render<'a>(pdf: &'a Pdf, page: usize, scale: f64, cache: &mut Cache<'a>, settings: &InterpreterSettings) -> Option<Bitmap> {
    let page = pdf.pages().get(page)?;
    let (w, h) = page.render_dimensions();
    let size = |points: f32| (f64::from(points) * scale - 1e-3).ceil().clamp(1.0, 32768.0) as i32;
    let (w, h) = (size(w), size(h));
    let tf = Affine::scale(scale) * page.initial_transform(true).to_kurbo();
    let area = Rect { x0: 0, y0: 0, x1: w, y1: h };
    let whole = kurbo::Rect::new(0.0, 0.0, f64::from(w), f64::from(h));
    let mut context = Context::new(tf, whole, &cache.read, page.xref(), settings.clone());
    let mut draw = Draw::new(&mut cache.shared, Canvas::new(area, u32::MAX), area);
    interpret_page(page, &mut context, &mut draw);
    Some(Bitmap { pixels: draw.finish(), width: w as u32, height: h as u32 })
}

/// What page `page`, counted from 0, says, for selecting, copying and searching.
pub fn page_text<'a>(pdf: &'a Pdf, page: usize, cache: &mut Cache<'a>, settings: &InterpreterSettings) -> Option<PageText> {
    let page = pdf.pages().get(page)?;
    let (w, h) = page.render_dimensions();
    let whole = kurbo::Rect::new(0.0, 0.0, w.into(), h.into());
    let mut context = Context::new(page.initial_transform(true).to_kurbo(), whole, &cache.read, page.xref(), settings.clone());
    let mut said = said::Said::new(whole);
    interpret_page(page, &mut context, &mut said);
    Some(said.finish())
}
