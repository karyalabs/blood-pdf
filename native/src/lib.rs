//! An experiment: this project's way of drawing pages (`render/`), in Rust, behind hayro's PDF reader. hayro reads the file, its
//! fonts and its images and says what to draw; everything from there to the pixels, or to the page's text, is here,
//! and so are the fields of forms and the comments, also changing them, what a form does by itself, and links and the
//! outline. See README.md for what it showed.
mod about;
mod attached;
mod bidi;
mod blend;
mod copier;
mod cut;
mod draw;
mod edits;
pub mod engine;
pub mod facts;
mod field;
mod file;
mod form;
mod jpeg;
mod letters;
mod lines;
mod look;
mod marks;
mod markup;
mod newfile;
mod ops;
mod pictures;
mod places;
mod px;
mod raster;
mod reading;
mod redact;
mod redact_file;
mod redact_image;
mod redact_shapes;
mod said;
mod rights;
mod scale;
mod script;
#[cfg(feature = "signatures")]
pub mod sign;
mod seal;
mod shapes;
mod shown;
mod shrink;
mod stroke;
mod typeset;
mod work;
/// Search, highlights and finding letters by their place are those of the Rust crate.
#[path = "../../rust/src/text.rs"]
mod text;
#[allow(dead_code)]
#[path = "../../rust/src/structure.rs"]
mod structure;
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

pub use about::{info, page_labels};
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
pub use navigate::{Destination, Fit, Info, Link, OutlineItem, Target};
pub use places::Places;
pub use shown::PagePicture;
pub use text::{FindOptions, PageText, Rect, find, find_with};

/// What is kept from page to page of a document: fonts, letters, scaled pictures.
#[derive(Default)]
pub struct Cache<'a> {
    read: InterpreterCache<'a>,
    shared: Shared,
    /// The fonts of fields and comments whose drawing is written here.
    fonts: typeset::FormFonts<'a>,
    /// The structure of the document, once a page's text was asked for.
    tags: Option<reading::tags::Tags>,
}

pub struct Bitmap {
    /// Red, green, blue and opacity of each pixel, a byte each, red in the lowest.
    pub pixels: Vec<u32>,
    pub width: u32,
    pub height: u32,
}

/// A part of a page: the pixels of the whole page, drawn at `scale` pixels for each point, that `area` has, with the page turned clockwise
/// by `turns` more quarters.
#[derive(Debug, Clone, Copy)]
pub struct Part {
    pub scale: f64,
    pub turns: u8,
    /// Left, top, right and bottom.
    pub area: [i32; 4],
}

impl Part {
    fn size(&self) -> (u32, u32) {
        let [x0, y0, x1, y1] = self.area;
        ((x1 - x0).max(0) as u32, (y1 - y0).max(0) as u32)
    }
}

/// Takes what is on a page of `w` by `h` points to where it is when the page is turned clockwise by `turns` quarters.
pub fn turned(turns: u8, w: f64, h: f64) -> Affine {
    match turns % 4 {
        1 => Affine::new([0.0, 1.0, -1.0, 0.0, h, 0.0]),
        2 => Affine::new([-1.0, 0.0, 0.0, -1.0, w, h]),
        3 => Affine::new([0.0, -1.0, 1.0, 0.0, 0.0, w]),
        _ => Affine::IDENTITY,
    }
}

/// Draws page `page`, counted from 0, on white, at `scale` pixels for each point.
pub fn render<'a>(pdf: &'a Pdf, page: usize, scale: f64, cache: &mut Cache<'a>, settings: &InterpreterSettings) -> Option<Bitmap> {
    let (w, h) = pdf.pages().get(page)?.render_dimensions();
    let size = |points: f32| (f64::from(points) * scale - 1e-3).ceil().clamp(1.0, 32768.0) as i32;
    render_part(pdf, page, Part { scale, turns: 0, area: [0, 0, size(w), size(h)] }, cache, settings)
}

/// Draws a part of page `page`.
pub fn render_part<'a>(pdf: &'a Pdf, page: usize, part: Part, cache: &mut Cache<'a>, settings: &InterpreterSettings) -> Option<Bitmap> {
    let (width, height) = part.size();
    let mut pixels = vec![0; width as usize * height as usize];
    render_onto(pdf, page, part, &mut pixels, cache, settings)?;
    Some(Bitmap { pixels, width, height })
}

/// The same in `out`, as [`Bitmap`] has them. `None` without such a page, or when `out` has not the size of the part.
pub fn render_onto<'a>(pdf: &'a Pdf, page: usize, part: Part, out: &mut [u32], cache: &mut Cache<'a>, settings: &InterpreterSettings) -> Option<()> {
    let (width, height) = part.size();
    if out.len() != width as usize * height as usize {
        return None;
    }
    let page = pdf.pages().get(page)?;
    let (w, h) = page.render_dimensions();
    let tf = Affine::scale(part.scale) * turned(part.turns, w.into(), h.into()) * page.initial_transform(true).to_kurbo();
    let [x0, y0, x1, y1] = part.area;
    let area = draw::Rect { x0, y0, x1, y1 };
    let whole = kurbo::Rect::new(x0.into(), y0.into(), x1.into(), y1.into());
    // hayro draws only annotations that bring a drawing.
    let mut content = settings.clone();
    content.render_content.remove(RenderContent::ANNOTATIONS);
    let mut context = Context::new(tf, whole, &cache.read, page.xref(), content);
    let mut draw = Draw::new(&mut cache.shared, Canvas::lent(area, u32::MAX, out), area);
    interpret_page(page, &mut context, &mut draw);
    if settings.render_content.contains(RenderContent::ANNOTATIONS) && page.raw().contains_key("Annots") {
        let form = form::Form::new(pdf, cache.fonts.clone(), settings.clone());
        look::draw(pdf, page, &form, &mut context, &mut draw);
    }
    Some(())
}

/// The pictures on page `page`, counted from 0, in drawing order, so the last one at a place is on top.
pub fn pictures<'a>(pdf: &'a Pdf, page: usize, cache: &Cache<'a>, settings: &InterpreterSettings) -> Option<Vec<PagePicture>> {
    Some(pictures_shown(pdf, page, cache, settings, 0)?.iter().map(shown::Found::picture).collect())
}

/// The same with the page turned clockwise by `turns` more quarters, for changing them.
pub(crate) fn pictures_shown<'a>(pdf: &'a Pdf, page: usize, cache: &Cache<'a>, settings: &InterpreterSettings, turns: u8) -> Option<Vec<shown::Found>> {
    let mut shown = shown::Shown::default();
    let view = watch(pdf, page, cache, settings, turns, &mut shown)?;
    Some(shown.all(pdf.pages()[page].page_stream().unwrap_or_default(), view))
}

/// Shows the content of page `page`, turned clockwise by `turns` more quarters, to `device`. Returns what takes the page to how it is shown.
fn watch<'a>(pdf: &'a Pdf, page: usize, cache: &Cache<'a>, settings: &InterpreterSettings, turns: u8, device: &mut impl hayro_interpret::Device<'a>) -> Option<Affine> {
    let page = pdf.pages().get(page)?;
    let (w, h) = page.render_dimensions();
    let view = turned(turns, w.into(), h.into()) * page.initial_transform(true).to_kurbo();
    let mut settings = settings.clone();
    settings.render_content.remove(RenderContent::ANNOTATIONS);
    let mut context = Context::new(view, kurbo::Rect::new(0.0, 0.0, w.into(), h.into()), &cache.read, page.xref(), settings);
    interpret_page(page, &mut context, device);
    Some(view)
}

/// The letters on page `page`, turned clockwise by `turns` more quarters, for changing its lines.
pub(crate) fn typed<'a>(pdf: &'a Pdf, page: usize, cache: &Cache<'a>, settings: &InterpreterSettings, turns: u8) -> Option<lines::Typist<'a>> {
    let mut out = lines::Typist::default();
    watch(pdf, page, cache, settings, turns, &mut out)?;
    Some(out)
}

/// What page `page`, counted from 0, says, in the order it is drawn, but with text from right to left as it is read.
fn said<'a>(pdf: &'a Pdf, page: usize, cache: &mut Cache<'a>, settings: &InterpreterSettings) -> Option<said::Said> {
    let page = pdf.pages().get(page)?;
    let (w, h) = page.render_dimensions();
    let whole = kurbo::Rect::new(0.0, 0.0, w.into(), h.into());
    // The drawings of annotations come after, as in `render`.
    let mut content = settings.clone();
    content.render_content.remove(RenderContent::ANNOTATIONS);
    let mut context = Context::new(page.initial_transform(true).to_kurbo(), whole, &cache.read, page.xref(), content);
    let mut said = said::Said::new(whole);
    interpret_page(page, &mut context, &mut said);
    if page.raw().contains_key("Annots") {
        let form = form::Form::new(pdf, cache.fonts.clone(), settings.clone());
        look::draw(pdf, page, &form, &mut context, &mut said);
    }
    said.finish();
    Some(said)
}

/// What page `page`, counted from 0, says, in reading order, for selecting, copying and searching.
pub fn page_text<'a>(pdf: &'a Pdf, page: usize, cache: &mut Cache<'a>, settings: &InterpreterSettings) -> Option<PageText> {
    Some(page_flow(pdf, page, cache, settings)?.text())
}

/// The same with the parts of the page.
fn page_flow<'a>(pdf: &'a Pdf, page: usize, cache: &mut Cache<'a>, settings: &InterpreterSettings) -> Option<reading::Flow> {
    let said = said(pdf, page, cache, settings)?;
    let tags = cache.tags.get_or_insert_with(|| reading::tags::Tags::read(pdf));
    Some(reading::arrange(&said, tags, page))
}

/// The annotations of page `page`, counted from 0, in drawing order, with the answers to others among them. Links and form fields are
/// left out.
pub fn annotations(pdf: &Pdf, page: usize) -> Option<Vec<Annotation>> {
    let on = pdf.pages().get(page)?;
    Some(marks::list(pdf, on, page).iter().filter_map(|e| marks::annotation(e, on)).collect())
}

/// Takes everything within `areas` out of page `page`, counted from 0, and returns a new file with nothing left of it. The file keeps its
/// password. See [`NewFile::redact`], which can do more at once.
pub fn redact(pdf: &Pdf, page: usize, areas: &[Rect], color: Option<u32>, settings: &InterpreterSettings) -> Result<Vec<u8>, EditError> {
    NewFile::new().all(pdf).redact(pdf, page, areas, color, settings).save()
}
