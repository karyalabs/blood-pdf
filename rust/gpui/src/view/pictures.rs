//! Moving, resizing, replacing and deleting the pictures of a page. A drag only draws a frame; the page changes once, when the button comes up.

use std::{collections::BTreeMap, path::PathBuf, sync::Mutex};

use blood_pdf::{NewPicture, PagePicture};
use image::{ImageDecoder, ImageReader};

use super::{marks::Sketch, *};

/// The words around changing pictures.
#[derive(Debug, Clone, PartialEq)]
pub struct PictureWords {
    pub hint: SharedString,
    pub replace: SharedString,
    pub delete: SharedString,
    /// The picture is in a form object, which other places may use too.
    pub shared: SharedString,
    pub refused: SharedString,
    /// The file that was chosen is no picture that can be read.
    pub bad_file: SharedString,
    pub undo: SharedString,
    pub redo: SharedString,
}

impl Default for PictureWords {
    fn default() -> Self {
        Self {
            hint: "Click a picture, then drag it, or drag a corner to resize it".into(),
            replace: "Replace".into(),
            delete: "Delete".into(),
            shared: "This picture is part of a drawing and cannot be changed".into(),
            refused: "This picture cannot be changed like that".into(),
            bad_file: "That file is not a picture that can be used here".into(),
            undo: "Undo".into(),
            redo: "Redo".into(),
        }
    }
}

/// A drag of the picked picture, in points on its page.
#[derive(Clone, Copy)]
struct Hold {
    from: (f32, f32),
    to: (f32, f32),
    /// The corner that is dragged: whether it is a right one, and a lower one.
    corner: Option<(bool, bool)>,
    /// Its sides may change by themselves.
    free: bool,
}

#[derive(Default)]
pub(super) struct Placing {
    /// The pictures of the pages read so far.
    pages: BTreeMap<usize, Vec<PagePicture>>,
    asked: Option<usize>,
    /// A press whose page is not read yet: the page and the point.
    click: Option<(usize, (f32, f32))>,
    /// Where the pointer is.
    pointer: Option<(usize, (f32, f32))>,
    picked: Option<PagePicture>,
    hold: Option<Hold>,
    /// A change is on its way.
    busy: bool,
    note: Option<SharedString>,
    /// Asks for a file.
    choosing: Option<Task<()>>,
}

impl Placing {
    pub fn forget(&mut self) { *self = Self::default(); }

    /// The answer of a job that is out will not come, and pictures may lie elsewhere.
    pub fn interrupted(&mut self) { (self.asked, self.hold) = (None, None); self.pages.clear(); }
}

/// The smallest side a drag makes, in points.
const LEAST: f32 = 4.0;

fn holds(r: Rect, (x, y): (f32, f32), slack: f32) -> bool { x >= r.x0 - slack && x <= r.x1 + slack && y >= r.y0 - slack && y <= r.y1 + slack }

/// `r` after a drag.
fn held(r: Rect, h: Hold) -> Rect {
    let (dx, dy) = (h.to.0 - h.from.0, h.to.1 - h.from.1);
    let Some((right, low)) = h.corner else { return Rect { x0: r.x0 + dx, y0: r.y0 + dy, x1: r.x1 + dx, y1: r.y1 + dy } };
    let (w, h_) = ((r.x1 - r.x0).max(0.1), (r.y1 - r.y0).max(0.1));
    let (mut a, mut b) = ((if right { w + dx } else { w - dx }).max(LEAST), (if low { h_ + dy } else { h_ - dy }).max(LEAST));
    if !h.free {
        let k = (a / w).max(b / h_);
        (a, b) = (w * k, h_ * k);
    }
    // The corner across stays.
    let (x0, x1) = if right { (r.x0, r.x0 + a) } else { (r.x1 - a, r.x1) };
    let (y0, y1) = if low { (r.y0, r.y0 + b) } else { (r.y1 - b, r.y1) };
    Rect { x0, y0, x1, y1 }
}

/// The largest box of the shape `w` by `h` in the middle of `r`.
fn fitted(r: Rect, w: u32, h: u32) -> Rect {
    let k = ((r.x1 - r.x0) / w.max(1) as f32).min((r.y1 - r.y0) / h.max(1) as f32);
    let (a, b) = (w as f32 * k / 2.0, h as f32 * k / 2.0);
    let (x, y) = ((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0);
    Rect { x0: x - a, y0: y - b, x1: x + a, y1: y + b }
}

fn near(a: Rect, b: Rect) -> bool { (a.x0 - b.x0).abs() + (a.y0 - b.y0).abs() + (a.x1 - b.x1).abs() + (a.y1 - b.y1).abs() < 0.2 }

/// Pixels that `Document::replace_picture` takes at most.
const MOST_PIXELS: f64 = 16_000_000.0;

/// The picture in a file, with its size. A JPEG that stands upright goes in as it is, unless `anew`.
fn picture_in(bytes: &[u8], anew: bool) -> Option<(NewPicture, u32, u32)> {
    let reader = ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let jpeg = reader.format() == Some(image::ImageFormat::Jpeg);
    let mut decoder = reader.into_decoder().ok()?;
    let turned = decoder.orientation().ok()?;
    if jpeg && !anew && turned == image::metadata::Orientation::NoTransforms {
        let (w, h) = decoder.dimensions();
        return Some((NewPicture::Jpeg(bytes.to_vec()), w, h));
    }
    let mut picture = image::DynamicImage::from_decoder(decoder).ok()?;
    picture.apply_orientation(turned);
    let over = f64::from(picture.width()) * f64::from(picture.height()) / MOST_PIXELS;
    if over > 1.0 {
        let k = over.sqrt();
        picture = picture.thumbnail((f64::from(picture.width()) / k) as u32, (f64::from(picture.height()) / k) as u32);
    }
    let (width, height) = (picture.width(), picture.height());
    Some((NewPicture::Pixels { width, height, rgba: picture.into_rgba8().into_raw() }, width, height))
}

impl PdfView {
    /// Whether the document lets its reader change the pictures on its pages.
    pub fn can_edit_pictures(&self) -> bool { self.document().is_some() && self.rights.change }

    /// The picture that the reader picked with [`Tool::EditPicture`].
    pub fn picked_picture(&self) -> Option<PagePicture> { self.placing.picked }

    /// Why the last thing the reader tried with a picture did not work. The view shows it too.
    pub fn picture_note(&self) -> Option<&SharedString> { self.placing.note.as_ref() }

    fn read_pictures(&mut self, page: usize, cx: &mut Context<Self>) {
        if self.placing.pages.contains_key(&page) || self.placing.asked == Some(page) { return; }
        self.placing.asked = Some(page);
        self.answer(cx, move |doc| doc.pictures(page), move |view, all, cx| {
            if view.placing.asked == Some(page) { view.placing.asked = None; }
            // A page that cannot be read has none.
            view.placing.pages.insert(page, all.and_then(Result::ok).unwrap_or_default());
            if let Some((on, at)) = view.placing.click.take_if(|c| c.0 == page) { view.pick_picture(on, at, cx); }
            cx.notify();
        });
    }

    /// The topmost picture at a point.
    fn picture_at(&self, page: usize, at: (f32, f32)) -> Option<PagePicture> { self.placing.pages.get(&page)?.iter().rfind(|p| holds(p.area, at, 0.0)).copied() }

    fn pick_picture(&mut self, page: usize, at: (f32, f32), cx: &mut Context<Self>) {
        self.placing.picked = self.picture_at(page, at);
        if self.placing.picked.is_some_and(|p| p.shared) { (self.placing.picked, self.placing.note) = (None, Some(self.words.pictures.shared.clone())); }
        cx.notify();
    }

    /// The corner of the picked picture at a point.
    fn corner_at(&self, page: usize, at: (f32, f32)) -> Option<(bool, bool)> {
        let p = self.placing.picked.filter(|p| p.page == page)?;
        let is_on = |c: &(bool, bool)| holds(self.handle_at(if c.0 { p.area.x1 } else { p.area.x0 }, if c.1 { p.area.y1 } else { p.area.y0 }), at, 0.0);
        [(true, true), (false, true), (true, false), (false, false)].into_iter().find(is_on)
    }

    pub(super) fn hover_picture(&mut self, x: f64, y: f64, cx: &mut Context<Self>) {
        let (page, at) = self.on_page(x, y);
        self.read_pictures(page, cx);
        let before = self.picture_below();
        self.placing.pointer = Some((page, at));
        if before != self.picture_below() { cx.notify(); }
    }

    /// What the frame under the pointer goes around.
    fn picture_below(&self) -> Option<PagePicture> { self.placing.pointer.and_then(|(page, at)| self.picture_at(page, at)).filter(|p| !p.shared) }

    /// Takes a press with the tool for pictures. With `free` a corner changes each side by itself.
    pub(super) fn press_picture(&mut self, x: f64, y: f64, free: bool, cx: &mut Context<Self>) {
        (self.selection, self.placing.note) = (None, None);
        cx.notify();
        if self.placing.busy { return; }
        let (page, at) = self.on_page(x, y);
        let corner = self.corner_at(page, at);
        if corner.is_none() {
            if !self.placing.pages.contains_key(&page) {
                (self.placing.picked, self.placing.click) = (None, Some((page, at)));
                return self.read_pictures(page, cx);
            }
            // One that is picked already keeps the drag, also under others.
            if !self.placing.picked.is_some_and(|p| p.page == page && holds(p.area, at, 0.0)) || self.picture_at(page, at) != self.placing.picked { self.pick_picture(page, at, cx); }
            if self.placing.picked.is_none() { return; }
        }
        self.placing.hold = Some(Hold { from: at, to: at, corner, free });
        self.drag = Drag::Picture;
    }

    pub(super) fn drag_picture(&mut self, x: f64, y: f64, cx: &mut Context<Self>) {
        let (Some(p), Some(mut hold)) = (self.placing.picked, self.placing.hold) else { return };
        let (s, k, (w, h)) = (self.layout.page_spot(p.page), self.layout.scale().max(1e-6), self.page_points(p.page));
        hold.to = ((((x - s.x) / k) as f32).clamp(0.0, w), (((y - s.y) / k) as f32).clamp(0.0, h));
        self.placing.hold = Some(hold);
        cx.notify();
    }

    pub(super) fn drop_picture(&mut self, cx: &mut Context<Self>) {
        let (Some(p), Some(hold)) = (self.placing.picked, self.placing.hold.take()) else { return };
        let far = (3.0 * self.layout.backing / self.layout.scale().max(1e-6)) as f32;
        if (hold.to.0 - hold.from.0).abs().max((hold.to.1 - hold.from.1).abs()) < far { return; }
        self.place_picture(held(p.area, hold), cx);
    }

    /// Has the picked picture fill `to`, in points on its page.
    pub fn place_picture(&mut self, to: Rect, cx: &mut Context<Self>) {
        let refused = self.words.pictures.refused.clone();
        self.change_picked(cx, move |doc, p| doc.place_picture(p, to).map(|_| Some(to)), refused);
    }

    /// Takes the picked picture off the page. Returns whether there was one. The original's bytes stay in a saved copy; see [`Tool::Redact`] for what must go for good.
    pub fn delete_picture(&mut self, cx: &mut Context<Self>) -> bool {
        if self.placing.picked.is_none() || self.placing.busy { return false; }
        let refused = self.words.pictures.refused.clone();
        self.change_picked(cx, |doc, p| doc.delete_picture(p).map(|_| None), refused);
        true
    }

    /// Shows the picture in `bytes`, a file, in place of the picked one: as large as fits there, in its middle.
    pub fn replace_picture(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) { self.replace_with(move || Some(bytes), cx); }

    fn replace_with(&mut self, read: impl FnOnce() -> Option<Vec<u8>> + Send + 'static, cx: &mut Context<Self>) {
        let bad = self.words.pictures.bad_file.clone();
        let change = move |doc: &Document, p: &PagePicture| {
            let bytes = read().ok_or(Error::Unsupported)?;
            let (new, w, h) = picture_in(&bytes, false).ok_or(Error::Unsupported)?;
            let to = fitted(p.area, w, h);
            let plain = matches!(new, NewPicture::Pixels { .. });
            match doc.replace_picture(p, to, new) {
                // Some kinds of JPEG are not for PDF.
                Err(_) if !plain => doc.replace_picture(p, to, picture_in(&bytes, true).ok_or(Error::Unsupported)?.0)?,
                done => done?,
            }
            Ok(Some(to))
        };
        self.change_picked(cx, change, bad);
    }

    /// Asks for a file with the system's own window.
    fn ask_to_replace(&mut self, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(gpui::PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
        let picked = self.placing.picked;
        self.placing.choosing = Some(cx.spawn(async move |view, cx| {
            let Ok(answer) = asked.await else { return };
            let _ = view.update(cx, |view, cx| match answer {
                Ok(Some(paths)) => if let Some(path) = paths.into_iter().next().filter(|_| view.placing.picked == picked) { view.replace_from(path, cx) },
                Ok(None) => {}
                Err(e) => cx.emit(PdfEvent::FilesNotAsked(e.to_string().into())),
            });
        }));
    }

    pub(super) fn replace_from(&mut self, path: PathBuf, cx: &mut Context<Self>) { self.replace_with(move || std::fs::read(path).ok(), cx); }

    /// Changes the picked picture. `change` answers what the one that is there then fills, and that one is picked.
    fn change_picked(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&Document, &PagePicture) -> Result<Option<Rect>, Error> + Send + 'static, trouble: SharedString) {
        let Some(p) = self.placing.picked.filter(|_| !self.placing.busy) else { return };
        (self.placing.busy, self.placing.note) = (true, None);
        let now = Arc::new(Mutex::new(None));
        let tell = now.clone();
        let edit = move |doc: &Document| {
            if let Some(to) = change(doc, &p)? {
                let found = doc.pictures(p.page)?.into_iter().rfind(|q| near(q.area, to));
                *tell.lock().unwrap_or_else(|e| e.into_inner()) = found;
            }
            Ok(vec![(p.page, None)])
        };
        self.edit_marks_then(cx, edit, move |view, done, cx| {
            view.placing.busy = false;
            if done.is_err() { view.placing.note = Some(trouble); return cx.notify(); }
            view.refresh(cx);
            if view.tool == Tool::EditPicture { view.placing.picked = now.lock().unwrap_or_else(|e| e.into_inner()).take(); }
            cx.emit(PdfEvent::Edited);
        });
    }

    /// Lets go of the picked picture. Returns whether there was one.
    pub(super) fn drop_picked(&mut self) -> bool { self.placing.hold = None; self.placing.picked.take().is_some() }

    /// The frames of the picked picture and of the one under the pointer.
    pub(super) fn picture_frames(&self) -> Vec<Sketch> {
        if self.tool != Tool::EditPicture { return Vec::new(); }
        let color = self.theme.selection.alpha(1.0);
        let frame = |page, area, filled| Sketch::Box { page, area, round: false, color, filled };
        let Some(p) = self.placing.picked else { return self.picture_below().map(|p| frame(p.page, p.area, false)).into_iter().collect() };
        let r = self.placing.hold.map_or(p.area, |h| held(p.area, h));
        let mut out = vec![frame(p.page, r, false)];
        for (x, y) in [(r.x0, r.y0), (r.x1, r.y0), (r.x0, r.y1), (r.x1, r.y1)] { out.push(frame(p.page, self.handle_at(x, y), true)); }
        out
    }

    pub(super) fn over_corner(&self) -> Option<bool> {
        let corner = match self.placing.hold { Some(h) => h.corner, None => self.placing.pointer.and_then(|(page, at)| self.corner_at(page, at)) };
        corner.map(|(right, low)| right == low)
    }

    pub(super) fn over_picture(&self) -> bool { self.placing.hold.is_some() || self.picture_below().is_some() }

    pub(super) fn picture_note_shown(&self) -> Option<SharedString> { self.placing.note.clone().filter(|_| self.tool == Tool::EditPicture) }

    pub(super) fn picture_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let words = self.words.pictures.clone();
        let ((undo, redo), picked) = (self.can_undo(), self.placing.picked.is_some());
        let shown = |on: bool, button: gpui::Stateful<gpui::Div>| div().when(!on, |d| d.opacity(0.4)).child(button);
        div().flex().flex_none().flex_wrap().items_center().gap_1().p_1().bg(self.theme.panel).border_b_1().border_color(self.theme.border)
            .child(div().px_2().child(words.hint))
            // All are always there: a bar that grew would move the page under the pointer.
            .child(shown(picked, self.button("replace-picture", words.replace, cx, |view, _, cx| if view.placing.picked.is_some() { view.ask_to_replace(cx) })))
            .child(shown(picked, self.button("delete-picture", words.delete, cx, |view, _, cx| { view.delete_picture(cx); })))
            .child(shown(undo, self.button("undo-picture", words.undo, cx, |view, _, cx| if view.can_undo().0 { view.undo(cx) })))
            .child(shown(redo, self.button("redo-picture", words.redo, cx, |view, _, cx| if view.can_undo().1 { view.redo(cx) })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOX: Rect = Rect { x0: 10.0, y0: 20.0, x1: 50.0, y1: 40.0 };

    #[test]
    fn a_corner_keeps_the_shape_and_the_corner_across() {
        let hold = |corner, dx, dy, free| Hold { from: (0.0, 0.0), to: (dx, dy), corner, free };
        assert_eq!(held(BOX, hold(None, 5.0, -5.0, false)), Rect { x0: 15.0, y0: 15.0, x1: 55.0, y1: 35.0 });
        assert_eq!(held(BOX, hold(Some((true, true)), 40.0, 0.0, false)), Rect { x0: 10.0, y0: 20.0, x1: 90.0, y1: 60.0 });
        assert_eq!(held(BOX, hold(Some((false, false)), -40.0, 0.0, false)), Rect { x0: -30.0, y0: 0.0, x1: 50.0, y1: 40.0 });
        assert_eq!(held(BOX, hold(Some((true, false)), 10.0, 100.0, true)), Rect { x0: 10.0, y0: 36.0, x1: 60.0, y1: 40.0 });
    }

    #[test]
    fn another_picture_keeps_its_shape() {
        assert_eq!(fitted(BOX, 100, 100), Rect { x0: 20.0, y0: 20.0, x1: 40.0, y1: 40.0 });
        assert_eq!(fitted(BOX, 400, 100), Rect { x0: 10.0, y0: 25.0, x1: 50.0, y1: 35.0 });
    }
}
