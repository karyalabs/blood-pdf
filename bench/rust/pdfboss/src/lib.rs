//! pdfboss drawing everything it can (its `Full` tier), with one cache for the whole document.
use pdfboss_core::{Document, Page};
use pdfboss_render::{render_page_with_options, GlyphPainting, Pixmap, RenderCache, RenderOptions, SubstituteSource};
use std::sync::Arc;

include!("../../common.rs");

const NAME: &std::ffi::CStr = c"pdfboss";
const VERSION: &std::ffi::CStr = c"2.18.0";

/// There is nothing to start.
fn start() {}

pub struct Doc {
    doc: Document,
    options: RenderOptions,
    page: Option<(usize, Page)>,
    last: Option<Pixmap>,
}

impl Doc {
    fn open(bytes: &'static [u8]) -> Option<Doc> {
        let options = RenderOptions {
            glyph_painting: GlyphPainting::Full,
            substitutes: SubstituteSource::Builtin,
            oc: None,
            cache: Some(Arc::new(RenderCache::default())),
        };
        Some(Doc { doc: Document::load(bytes.to_vec()).ok()?, options, page: None, last: None })
    }
    fn pages(&mut self) -> usize { self.doc.page_count() }
    fn page(&mut self, page: usize) -> Option<&Page> {
        if self.page.as_ref().is_none_or(|p| p.0 != page) { self.page = Some((page, self.doc.page(page).ok()?)); }
        self.page.as_ref().map(|p| &p.1)
    }
    fn size(&mut self, page: usize) -> Option<(f64, f64)> {
        let (w, h) = self.page(page)?.size();
        Some((w.into(), h.into()))
    }
    fn draw(&mut self, page: usize, scale: f64) -> Option<(&[u8], u32, u32)> {
        self.page(page)?;
        self.last = None;
        let pix = render_page_with_options(&self.doc, &self.page.as_ref()?.1, scale as f32, &self.options).ok()?;
        let pix = self.last.insert(pix);
        Some((&pix.data, pix.width, pix.height))
    }
}
