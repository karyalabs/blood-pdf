//! The pictures that a page shows. This is the list of `render/page_pictures.blood` in Rust.
use hayro_interpret::hayro_syntax::object::ObjectIdentifier;
use hayro_interpret::kurbo::{BezPath, Rect, Shape};
use hayro_interpret::font::GlyphRun;
use hayro_interpret::{BlendMode, ClipPath, Device, DrawMode, DrawProps, Image, ImageDrawProps, SoftMask};

/// A picture on a page. A stamp or another annotation is not one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PagePicture {
    /// What it fills, in points from the top left corner of the page as shown. What a cut around it hides does not count.
    pub area: crate::Rect,
    /// It is part of a drawing that other places may use too.
    pub shared: bool,
}

pub struct Shown {
    pub pictures: Vec<PagePicture>,
    /// The boxes of the cuts in force, each within the one before.
    cuts: Vec<Rect>,
    forms: usize,
}

impl Shown {
    pub fn new(page: Rect) -> Self { Self { pictures: vec![], cuts: vec![page], forms: 0 } }

    fn cut(&self) -> Rect { self.cuts[self.cuts.len() - 1] }
}

impl<'a> Device<'a> for Shown {
    fn draw_glyph_run(&mut self, _: &GlyphRun<'_, 'a>, _: DrawProps<'a>, _: &DrawMode) {}
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn draw_rect(&mut self, _: &Rect, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, cut: &ClipPath) { self.push_clip_rect(&cut.path.bounding_box()); }
    fn push_clip_rect(&mut self, cut: &Rect) { self.cuts.push(within(*cut, self.cut())); }

    fn pop_clip(&mut self) {
        if self.cuts.len() > 1 {
            self.cuts.pop();
        }
    }

    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) {}
    fn pop_transparency_group(&mut self) {}

    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        let at = props.transform.transform_rect_bbox(Rect::new(0.0, 0.0, image.width().into(), image.height().into()));
        let r = within(at, self.cut());
        if r.is_finite() && r.width() > 0.0 && r.height() > 0.0 {
            let area = crate::Rect { x0: r.x0 as f32, y0: r.y0 as f32, x1: r.x1 as f32, y1: r.y1 as f32 };
            self.pictures.push(PagePicture { area, shared: self.forms > 0 });
        }
    }

    fn begin_form(&mut self, _: Option<ObjectIdentifier>) { self.forms += 1; }
    fn end_form(&mut self) { self.forms = self.forms.saturating_sub(1); }
}

fn within(a: Rect, b: Rect) -> Rect {
    let r = a.intersect(b);
    if r.x1 > r.x0 && r.y1 > r.y0 { r } else { Rect::ZERO }
}
