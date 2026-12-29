//! An experiment: this project's way of drawing pages (`render/`), in Rust, behind hayro's PDF reader. hayro reads the file, its
//! fonts and its images and says what to draw; everything from there to the pixels, or to the page's text, is here,
//! and so are the fields of forms and the comments, also changing them, and what a form does by itself. See README.md for what it
//! showed.
mod attached;
mod blend;
mod copier;
mod draw;
mod edits;
mod field;
mod file;
mod form;
mod jpeg;
mod look;
mod marks;
mod markup;
mod newfile;
mod ops;
mod px;
mod raster;
mod redact;
mod redact_file;
mod redact_image;
mod redact_shapes;
mod said;
mod scale;
mod rights;
mod script;
mod seal;
mod shrink;
mod stroke;
mod typeset;
mod work;
/// Search, highlights and finding letters by their place are those of the Rust crate.
#[path = "../../rust/src/text.rs"]
mod text;
/// So are the types that say what a field or an annotation is. What reads them from the Blood engine's records is not used here.
#[allow(dead_code)]
#[path = "../../rust/src/annotate.rs"]
mod annotate;
#[allow(dead_code)]
#[path = "../../rust/src/form.rs"]
mod fields;
#[allow(dead_code)]
#[path = "../../rust/src/navigate.rs"]
mod navigate;

pub use annotate::{Annotation, AnnotationId, AnnotationKind, LineEnd};
pub use attached::{Attachment, attachment, attachments};
use draw::{Canvas, Draw, Shared};
pub use edits::Edits;
pub use fields::{Field, FieldId, FieldKind, FieldValue, Request, Submit, SubmitFormat};
pub use file::EditError;
pub use form::fields;
pub use newfile::{Detail, NewFile, Pick};
pub use rights::{permissions, print_copy};
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::kurbo::{self, Affine};
use hayro_interpret::{Context, InterpreterCache, InterpreterSettings, RenderContent, TransformExt, interpret_page};
pub use text::{FindOptions, PageText, Rect, find, find_with};

/// What is kept from page to page of a document: fonts, letters, scaled pictures.
#[derive(Default)]
pub struct Cache<'a> {
    read: InterpreterCache<'a>,
    shared: Shared,
    /// The fonts of fields and comments whose drawing is written here.
    fonts: typeset::FormFonts<'a>,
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
    let area = draw::Rect { x0: 0, y0: 0, x1: w, y1: h };
    let whole = kurbo::Rect::new(0.0, 0.0, f64::from(w), f64::from(h));
    // hayro draws only annotations that bring a drawing.
    let mut content = settings.clone();
    content.render_content.remove(RenderContent::ANNOTATIONS);
    let mut context = Context::new(tf, whole, &cache.read, page.xref(), content);
    let mut draw = Draw::new(&mut cache.shared, Canvas::new(area, u32::MAX), area);
    interpret_page(page, &mut context, &mut draw);
    if settings.render_content.contains(RenderContent::ANNOTATIONS) && page.raw().contains_key("Annots") {
        let form = form::Form::new(pdf, cache.fonts.clone(), settings.clone());
        look::draw(pdf, page, &form, &mut context, &mut draw);
    }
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

/// The annotations of page `page`, counted from 0, in drawing order, with the answers to others among them. Links and form fields are
/// left out.
pub fn annotations(pdf: &Pdf, page: usize) -> Option<Vec<Annotation>> {
    let on = pdf.pages().get(page)?;
    Some(marks::list(pdf, on, page).iter().filter_map(|e| marks::annotation(e, on)).collect())
}

/// Takes everything within `areas` out of page `page`, counted from 0: text, pixels, drawings, comments and fields, whether they show or
/// not. The areas are in points from the top left corner of the page as shown, and are painted over with `color` (0xRRGGBB) if there is
/// one. Returns a new file that has nothing of the old one but what still shows: no earlier versions, attachments, scripts of the whole
/// document or tags. It has no password.
///
/// [`EditError::Refused`] means that there is no such page or an area is not sound, and [`EditError::TooLarge`] that something on a page
/// cannot be gone through.
pub fn redact(pdf: &Pdf, page: usize, areas: &[Rect], color: Option<u32>, settings: &InterpreterSettings) -> Result<Vec<u8>, EditError> {
    let areas: Vec<_> = areas.iter().map(|a| kurbo::Rect::new(a.x0.into(), a.y0.into(), a.x1.into(), a.y1.into())).collect();
    if page >= pdf.pages().len() || areas.iter().any(|a| !a.is_finite() || a.x1 < a.x0 || a.y1 < a.y0) {
        return Err(EditError::Refused);
    }
    copier::cleaned(pdf, redact_file::Removals::find(pdf, settings, page, &areas, color)?)
}
