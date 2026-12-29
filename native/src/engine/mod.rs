//! An open document as the crate in `rust/` uses it: with what was filled in, added and switched so far. [`calls`] has the functions that
//! the crate calls, which have the names and meanings of the Blood engine's.
pub mod calls;
pub mod fonts;
mod making;
mod records;

use crate::annotate::{Annotation, AnnotationId};
pub use crate::edits::NewPicture;
use crate::lines::{self, Changed};
pub use crate::lines::{EditLine, LineBar};
use crate::edits::Pixels;
use crate::facts::{self, FontInfo, Layer, Opening, Scale, hidden, layers};
use crate::fields::{FieldId, FieldValue, Request, Submit, SubmitFormat};
use crate::file::EditError;
use crate::reading::{Flow, export::Writer};
use crate::navigate::{Fit, Link, OutlineItem, Target};
use crate::structure::Format;
use crate::{Cache, Edits, PagePicture, PageText, Part, Places, Rect};
use hayro_interpret::InterpreterSettings;
use hayro_interpret::hayro_syntax::page::Rotation;
use hayro_interpret::hayro_syntax::{DecryptionError, LoadPdfError, Pdf, PdfData};
use hayro_interpret::kurbo::{self, Affine, Point};
use std::sync::Arc;

/// Why a call failed, as the number it answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i64)]
pub enum Fault {
    Unreadable = -1,
    NoSuchPage = -2,
    OutTooSmall = -3,
    Unsupported = -4,
    Limit = -5,
    PasswordNeeded = -9,
    /// A signature; the reason is kept.
    #[cfg(feature = "signatures")]
    Refused = -10,
}

impl From<EditError> for Fault {
    fn from(e: EditError) -> Self {
        match e {
            EditError::Damaged => Fault::Unreadable,
            EditError::NoSuchPage => Fault::NoSuchPage,
            EditError::TooLarge => Fault::Limit,
            EditError::Refused | EditError::NoRandom => Fault::Unsupported,
        }
    }
}

impl From<LoadPdfError> for Fault {
    fn from(e: LoadPdfError) -> Self {
        match e {
            LoadPdfError::Decryption(DecryptionError::PasswordProtected) => Fault::PasswordNeeded,
            LoadPdfError::Decryption(DecryptionError::UnsupportedAlgorithm) => Fault::Unsupported,
            _ => Fault::Unreadable,
        }
    }
}

/// A file as it is read and drawn.
struct Loaded {
    /// What was made from `pdf`, so it goes first.
    cache: Cache<'static>,
    places: Option<Places<'static>>,
    pdf: Arc<Pdf>,
}

impl Loaded {
    fn new(data: impl Into<PdfData>, password: &str) -> Result<Self, Fault> {
        let pdf = Pdf::new_with_password(data, password)?;
        if pdf.pages().is_empty() { Err(Fault::Unreadable) } else { Ok(Self { cache: Cache::default(), places: None, pdf: Arc::new(pdf) }) }
    }

    /// The parsed file for as long as `self.pdf` is there. Only what is in this struct, or in [`Engine::edits`], may keep it.
    fn pdf(&self) -> &'static Pdf {
        // SAFETY: the file is behind an `Arc` that neither moves nor drops it, and everything borrowed from it is dropped first: `cache`
        // and `places` here, and `edits` in `Engine`. Nothing that borrows from it is handed out.
        unsafe { &*Arc::as_ptr(&self.pdf) }
    }

    fn places(&mut self) -> &Places<'static> {
        let pdf = self.pdf();
        self.places.get_or_insert_with(|| Places::new(pdf))
    }
}

/// A change to the document, kept to make it again when one before it is taken back.
#[derive(Clone)]
enum Change {
    /// Scripts for the moment a document is opened, at this time.
    Start(f64),
    Fill(FieldId, FieldValue),
    Press(FieldId),
    Reset,
    Add(usize, Annotation),
    /// A stamp that is a picture of this width and height, on a page turned by so many quarters more.
    Picture(usize, Annotation, u32, u32, Arc<[u8]>, u8),
    Alter(Annotation),
    Delete(AnnotationId),
    /// Another content for a page, and a picture that it shows by this name.
    Content(usize, Arc<[u8]>, Option<(String, Arc<NewPicture>)>),
}

/// The page of a change that can be taken back.
type Step = (Change, Option<usize>);

pub struct Engine {
    /// The changes made. It borrows from `file`, so it goes first.
    edits: Option<Edits<'static>>,
    /// The file with the changes; `None` when there are none.
    now: Option<Loaded>,
    file: Loaded,
    password: String,
    settings: InterpreterSettings,
    /// Whether `now` is behind `edits`.
    stale: bool,
    made: Vec<Step>,
    /// What was taken back, last, with its place in `made`.
    undone: Vec<(usize, Step)>,
    layers: Vec<Layer>,
    turns: u8,
    held: Vec<u8>,
    /// What a new file made of this one leaves out: areas of pages, in points on the page as shown, and the color they get.
    pub redacted: Vec<(usize, Vec<Rect>, Option<u32>)>,
    /// Why the last signature was refused.
    #[cfg(feature = "signatures")]
    pub refusal: String,
    text: PageText,
}

// SAFETY: a document is used by one thread at a time. What it shares inside itself, by `Rc`, all moves along with it.
unsafe impl Send for Engine {}

type Answer<T> = Result<T, Fault>;

impl Engine {
    pub fn open(data: impl Into<PdfData>, password: &str) -> Answer<Self> {
        let file = Loaded::new(data, password)?;
        let layers = layers(&file.pdf);
        let mut e = Self {
            edits: None, now: None, file, password: password.to_owned(), settings: fonts::settings(), stale: false,
            made: vec![], undone: vec![], layers, turns: 0, held: vec![], redacted: vec![],
            #[cfg(feature = "signatures")]
            refusal: String::new(),
            text: PageText::default(),
        };
        e.show_layers();
        Ok(e)
    }

    pub fn page_count(&self) -> usize { self.file.pdf.pages().len() }

    fn show_layers(&mut self) { self.settings.hidden_layers = (!self.layers.is_empty()).then(|| Arc::new(hidden(&self.layers))); }

    /// The document as it is now.
    fn current(&mut self) -> Answer<&mut Loaded> {
        if self.stale {
            self.stale = false;
            self.now = None;
            if let Some(e) = self.edits.as_ref().filter(|e| e.is_changed()) {
                self.now = Some(Loaded::new(e.save()?, &self.password)?);
            }
        }
        Ok(self.now.as_mut().unwrap_or(&mut self.file))
    }

    fn page(&mut self, page: usize) -> Answer<&mut Loaded> { if page < self.page_count() { self.current() } else { Err(Fault::NoSuchPage) } }

    /// From the page as the file shows it to the page as it is turned here.
    fn turn(&mut self, page: usize) -> Answer<Affine> {
        let turns = self.turns;
        let (w, h) = self.page(page)?.pdf.pages()[page].render_dimensions();
        Ok(crate::turned(turns, w.into(), h.into()))
    }

    pub fn page_size(&mut self, page: usize) -> Answer<(f64, f64)> {
        let odd = self.turns % 2 == 1;
        let (w, h) = self.page(page)?.pdf.pages()[page].render_dimensions();
        Ok(if odd { (h.into(), w.into()) } else { (w.into(), h.into()) })
    }

    /// The part of the file's own space that a page shows, and how many quarters it is turned clockwise.
    pub fn page_place(&mut self, page: usize) -> Answer<([f64; 4], u8)> {
        let more = self.turns;
        let page = &self.page(page)?.pdf.pages()[page];
        let b = page.intersected_crop_box();
        let own = match page.rotation() {
            Rotation::None => 0,
            Rotation::Horizontal => 1,
            Rotation::Flipped => 2,
            Rotation::FlippedHorizontal => 3,
        };
        Ok(([b.x0, b.y0, b.x1, b.y1], (own + more) % 4))
    }

    pub fn render(&mut self, page: usize, scale: f64, x: u32, y: u32, w: u32, h: u32, out: &mut [u8]) -> Answer<()> {
        /// The sides of a page in pixels past which places are no longer exact.
        const FAR: u32 = 1 << 24;
        if !(scale > 0.0 && scale.is_finite()) || x > FAR || y > FAR || w > FAR || h > FAR {
            return Err(Fault::Limit);
        }
        let part = Part { scale, turns: self.turns, area: [x as i32, y as i32, (x + w) as i32, (y + h) as i32] };
        let settings = self.settings.clone();
        let now = self.page(page)?;
        // SAFETY: any bytes are numbers.
        let (before, px, _) = unsafe { out.align_to_mut::<u32>() };
        let size = w as usize * h as usize;
        if before.is_empty() && px.len() >= size && cfg!(target_endian = "little") {
            return crate::render_onto(now.pdf(), page, part, &mut px[..size], &mut now.cache, &settings).ok_or(Fault::Unreadable);
        }
        let drawn = crate::render_part(now.pdf(), page, part, &mut now.cache, &settings).ok_or(Fault::Unreadable)?;
        for (o, p) in out.chunks_exact_mut(4).zip(&drawn.pixels) {
            o.copy_from_slice(&p.to_le_bytes());
        }
        Ok(())
    }

    pub fn text(&mut self, page: usize) -> Answer<&PageText> {
        self.text = self.flow(page)?.text();
        Ok(&self.text)
    }

    fn pictures_shown(&mut self, page: usize) -> Answer<Vec<crate::shown::Found>> {
        let (settings, turns) = (self.settings.clone(), self.turns);
        let now = self.page(page)?;
        crate::pictures_shown(now.pdf(), page, &now.cache, &settings, turns).ok_or(Fault::Unreadable)
    }

    pub fn pictures(&mut self, page: usize) -> Answer<Vec<PagePicture>> { Ok(self.pictures_shown(page)?.iter().map(crate::shown::Found::picture).collect()) }

    /// Has picture `number` of `pictures`, which fills `was` now, fill `to`, or go without that. `new` is shown in its place.
    pub fn change_picture(&mut self, page: usize, number: usize, was: kurbo::Rect, to: Option<kurbo::Rect>, new: Option<NewPicture>) -> Answer<()> {
        if new.as_ref().is_some_and(|n| !n.is_sound()) {
            return Err(Fault::Unsupported);
        }
        let all = self.pictures_shown(page)?;
        let mut added = self.made.iter().filter(|s| matches!(&s.0, Change::Content(p, _, Some(_)) if *p == page)).count();
        let on = &self.page(page)?.pdf.pages()[page];
        let named = |name: &str| on.resources().x_objects.contains_key(name);
        let new = new.map(|n| {
            let name = loop {
                added += 1;
                let name = format!("Added{added}");
                if !named(&name) {
                    break name;
                }
            };
            (name, Arc::new(n))
        });
        let body = on.page_stream().unwrap_or_default();
        let body = crate::shown::change(body, &all, number, was, to, new.as_ref().map(|n| &n.0[..])).ok_or(Fault::Unsupported)?;
        self.change(Change::Content(page, body.into(), new), Some(page)).map(drop)
    }

    fn typed(&mut self, page: usize) -> Answer<lines::Typist<'_>> {
        let (settings, turns) = (self.settings.clone(), self.turns);
        let now = self.page(page)?;
        crate::typed(now.pdf(), page, &now.cache, &settings, turns).ok_or(Fault::Unreadable)
    }

    pub fn lines(&mut self, page: usize) -> Answer<Vec<EditLine>> { Ok(lines::lines(self.typed(page)?)) }

    /// Has line `line` of `lines` say `text` where it says `was` now. When it `flows`, words go on to the next line. Answers the letters that
    /// its font does not have, and then nothing has changed. `None` says that there is no room for another line.
    pub fn change_line(&mut self, page: usize, line: usize, was: &str, text: &str, flows: bool) -> Answer<Option<String>> {
        let size = self.page_size(page)?;
        let body = self.page(page)?.pdf.pages()[page].page_stream().unwrap_or_default().to_vec();
        match lines::change(self.typed(page)?, &body, line, was, text, flows.then_some(size)).ok_or(Fault::Unsupported)? {
            Changed::Same => Ok(Some(String::new())),
            Changed::Lacks(all) => Ok(Some(all)),
            Changed::NoRoom => Ok(None),
            Changed::Body(body) => self.change(Change::Content(page, body.into(), None), Some(page)).map(|_| Some(String::new())),
        }
    }

    /// A page's text with its parts, in reading order.
    pub fn flow(&mut self, page: usize) -> Answer<Flow> {
        let turn = self.turn(page)?;
        let settings = self.settings.clone();
        let now = self.page(page)?;
        let mut flow = crate::page_flow(now.pdf(), page, &mut now.cache, &settings).ok_or(Fault::Unreadable)?;
        if turn != Affine::IDENTITY {
            flow.letters.iter_mut().for_each(|l| l.at = through(turn, l.at));
            flow.nodes.iter_mut().filter(|n| n.area.x1 > n.area.x0).for_each(|n| n.area = through(turn, n.area));
        }
        Ok(flow)
    }

    /// Pages `from..to` as a file in `format`.
    pub fn export(&mut self, from: usize, to: usize, format: Format) -> Answer<String> {
        let mut w = Writer::new(format);
        for page in from..to.min(self.page_count()) {
            let flow = self.flow(page)?;
            let links = if format == Format::Plain { vec![] } else { self.links(page)? };
            w.page(page, &flow, &links);
        }
        let now = self.current()?;
        let lang = now.cache.tags.as_ref().map_or("", |t| &t.lang);
        Ok(w.finish(&if format == Format::Html { crate::info(&now.pdf).title } else { String::new() }, lang))
    }

    pub fn links(&mut self, page: usize) -> Answer<Vec<Link>> {
        let turn = self.turn(page)?;
        let mut all = self.page(page)?.places().links(page).ok_or(Fault::NoSuchPage)?;
        for l in &mut all {
            l.areas.iter_mut().for_each(|a| *a = through(turn, *a));
            self.turn_target(&mut l.target)?;
        }
        Ok(all)
    }

    pub fn outline(&mut self) -> Answer<Vec<OutlineItem>> {
        let mut all = self.current()?.places().outline();
        all.iter_mut().try_for_each(|i| self.turn_target(&mut i.target))?;
        Ok(all)
    }

    /// Turns the place that a link leads to along with its page.
    fn turn_target(&mut self, target: &mut Target) -> Answer<()> {
        let Target::Page(to) = target else { return Ok(()) };
        if self.turns == 0 {
            return Ok(());
        }
        let turn = self.turn(to.page)?;
        let at = turn * Point::new(to.x.unwrap_or(0.0).into(), to.y.unwrap_or(0.0).into());
        let (has_x, has_y) = if self.turns % 2 == 0 { (to.x.is_some(), to.y.is_some()) } else { (to.y.is_some(), to.x.is_some()) };
        (to.x, to.y) = (has_x.then_some(at.x as f32), has_y.then_some(at.y as f32));
        if let Fit::Area(a) = &mut to.fit {
            *a = through(turn, *a);
            (to.x, to.y) = (Some(a.x0), Some(a.y0));
        }
        Ok(())
    }

    /// Marks what is in `areas` of a page to be left out of new files, or nothing any more.
    pub fn redact(&mut self, page: usize, areas: &[f64], color: Option<u32>) -> Answer<()> {
        let back = self.turn(page)?.inverse();
        self.redacted.retain(|r| r.0 != page);
        let area = |a: &[f64]| through(back, Rect { x0: a[0] as f32, y0: a[1] as f32, x1: a[2] as f32, y1: a[3] as f32 });
        if !areas.is_empty() {
            self.redacted.push((page, areas.chunks_exact(4).map(area).collect(), color));
        }
        Ok(())
    }

    fn hold(&mut self, bytes: Vec<u8>) -> i64 {
        self.held = bytes;
        self.held.len() as i64
    }

    pub fn fields(&mut self, page: usize) -> Answer<Vec<crate::Field>> {
        let turn = self.turn(page)?;
        let mut all = crate::fields(&self.page(page)?.pdf, page).ok_or(Fault::NoSuchPage)?;
        all.iter_mut().for_each(|f| f.area = through(turn, f.area));
        Ok(all)
    }

    pub fn annotations(&mut self, page: usize) -> Answer<Vec<Annotation>> {
        let turn = self.turn(page)?;
        let mut all = crate::annotations(&self.page(page)?.pdf, page).ok_or(Fault::NoSuchPage)?;
        all.iter_mut().for_each(|a| turn_mark(turn, a));
        Ok(all)
    }

    /// Makes `change`, with the form's scripts at work for the first one that needs them.
    fn put(&mut self, change: &Change) -> Answer<Option<AnnotationId>> {
        self.stale = true;
        if self.edits.is_none() {
            self.edits = Some(Edits::new(self.file.pdf(), &self.settings)?);
        }
        let e = self.edits.as_mut().unwrap();
        if matches!(change, Change::Fill(..) | Change::Press(_) | Change::Reset) && !e.has_begun() {
            e.begin(0.0, false);
        }
        match change {
            Change::Start(now) => e.begin(*now, true),
            Change::Fill(id, value) => e.set_field(*id, value)?,
            Change::Press(id) => e.press(*id)?,
            Change::Reset => e.reset(),
            Change::Add(page, a) => return Ok(Some(e.add_annotation(*page, a)?)),
            Change::Picture(page, a, width, height, rgba, turns) => {
                return Ok(Some(e.add_picture(*page, a, &Pixels { width: *width, height: *height, rgba }, *turns)?));
            }
            Change::Alter(a) => e.change_annotation(a)?,
            Change::Delete(id) => e.delete_annotation(*id)?,
            Change::Content(page, body, picture) => e.set_content(*page, body.clone(), picture.clone())?,
        }
        Ok(None)
    }

    fn change(&mut self, change: Change, page: Option<usize>) -> Answer<Option<AnnotationId>> {
        let made = self.put(&change)?;
        self.made.push((change, page));
        if page.is_some() {
            self.undone.clear();
        }
        Ok(made)
    }

    pub fn start(&mut self, now: f64) -> Answer<()> {
        // A file that takes no changes has nothing to start.
        match self.change(Change::Start(now), None) {
            Err(Fault::Unsupported | Fault::Unreadable) | Ok(_) => Ok(()),
            Err(e) => Err(e),
        }
    }

    pub fn fill(&mut self, id: FieldId, value: FieldValue) -> Answer<()> { self.change(Change::Fill(id, value), None).map(drop) }

    pub fn press(&mut self, id: FieldId) -> Answer<()> { self.change(Change::Press(id), None).map(drop) }

    pub fn reset(&mut self) -> Answer<()> { self.change(Change::Reset, None).map(drop) }

    pub fn requests(&mut self) -> Vec<Request> { self.edits.as_mut().map_or(vec![], Edits::take_requests) }

    pub fn add(&mut self, page: usize, mut a: Annotation) -> Answer<AnnotationId> {
        let back = self.turn(page)?.inverse();
        turn_mark(back, &mut a);
        Ok(self.change(Change::Add(page, a), Some(page))?.expect("an annotation that is added has a number"))
    }

    pub fn add_picture(&mut self, page: usize, mut a: Annotation, width: u32, height: u32, rgba: &[u8]) -> Answer<AnnotationId> {
        let back = self.turn(page)?.inverse();
        turn_mark(back, &mut a);
        let change = Change::Picture(page, a, width, height, rgba.into(), self.turns);
        Ok(self.change(change, Some(page))?.expect("a stamp that is added has a number"))
    }

    /// The page an annotation is on.
    fn page_of(&mut self, id: AnnotationId) -> Answer<usize> {
        let now = self.current()?;
        let has = |page: &usize| crate::annotations(&now.pdf, *page).is_some_and(|all| all.iter().any(|a| a.id == Some(id)));
        (0..now.pdf.pages().len()).find(has).ok_or(Fault::Unsupported)
    }

    pub fn alter(&mut self, mut a: Annotation) -> Answer<()> {
        let page = self.page_of(a.id.ok_or(Fault::Unsupported)?)?;
        let back = self.turn(page)?.inverse();
        turn_mark(back, &mut a);
        self.change(Change::Alter(a), Some(page)).map(drop)
    }

    pub fn delete(&mut self, id: AnnotationId) -> Answer<()> {
        let page = self.page_of(id)?;
        self.change(Change::Delete(id), Some(page)).map(drop)
    }

    /// Whether there is a change to an annotation to take back, and one to put back.
    pub fn can_undo(&self) -> (bool, bool) { (self.made.iter().any(|s| s.1.is_some()), !self.undone.is_empty()) }

    /// Takes back the last change to an annotation, or puts it back. Answers its page.
    pub fn undo(&mut self, redo: bool) -> Option<usize> {
        let page = if redo {
            let (at, step) = self.undone.pop()?;
            let page = step.1;
            self.made.insert(at.min(self.made.len()), step);
            page
        } else {
            let at = self.made.iter().rposition(|s| s.1.is_some())?;
            let step = self.made.remove(at);
            let page = step.1;
            self.undone.push((at, step));
            page
        };
        self.again();
        page
    }

    /// Makes all changes anew.
    fn again(&mut self) {
        self.edits = None;
        self.stale = true;
        for (change, _) in self.made.clone() {
            // One that was made before is made again. What it asked for was taken then.
            let _ = self.put(&change);
        }
        self.requests();
    }

    pub fn save(&mut self) -> Answer<Vec<u8>> {
        match &self.edits {
            Some(e) => Ok(e.save()?),
            None => Ok(self.file.pdf.data().as_ref().to_vec()),
        }
    }

    /// The data that `submit` asks to send.
    pub fn submission(&mut self, submit: &Submit) -> Answer<Vec<u8>> {
        if submit.format == SubmitFormat::Pdf {
            return self.save();
        }
        if self.edits.is_none() {
            self.edits = Some(Edits::new(self.file.pdf(), &self.settings)?);
        }
        self.edits.as_mut().unwrap().submission(submit).ok_or(Fault::Unsupported)
    }

    pub fn opening(&mut self) -> Answer<Opening> {
        let mut opening = facts::opening(&self.file.pdf);
        self.turn_target(&mut opening.start)?;
        Ok(opening)
    }

    pub fn fonts(&mut self, page: usize) -> Answer<Vec<FontInfo>> {
        let pdf = &self.page(page)?.pdf;
        Ok(facts::fonts(pdf, &pdf.pages()[page]))
    }

    pub fn page_time(&mut self, page: usize) -> Answer<Option<f64>> { Ok(facts::page_time(&self.page(page)?.pdf.pages()[page])) }

    pub fn scales(&mut self, page: usize) -> Answer<Vec<Scale>> {
        let turn = self.turn(page)?;
        let mut all = facts::scales(&self.page(page)?.pdf.pages()[page]);
        all.iter_mut().for_each(|s| s.area = through(turn, s.area));
        Ok(all)
    }

    pub fn show_layer(&mut self, i: usize, shown: bool) {
        if let Some(l) = self.layers.get_mut(i) {
            l.shown = shown;
            self.show_layers();
            // Kept forms and tiles may have been drawn with other layers.
            for loaded in self.now.iter_mut().chain([&mut self.file]) {
                loaded.cache = Cache::default();
            }
        }
    }

    pub fn turn_view(&mut self, quarters: i32) { self.turns = (i32::from(self.turns) + quarters.rem_euclid(4)) as u8 % 4; }
}

fn through(t: Affine, r: Rect) -> Rect {
    if t == Affine::IDENTITY {
        return r;
    }
    let b = t.transform_rect_bbox(kurbo::Rect::new(r.x0.into(), r.y0.into(), r.x1.into(), r.y1.into()));
    Rect { x0: b.x0 as f32, y0: b.y0 as f32, x1: b.x1 as f32, y1: b.y1 as f32 }
}

fn turn_mark(t: Affine, a: &mut Annotation) {
    if t == Affine::IDENTITY {
        return;
    }
    a.area = through(t, a.area);
    for p in a.points.iter_mut().flatten() {
        let q = t * Point::new(p.0.into(), p.1.into());
        *p = (q.x as f32, q.y as f32);
    }
}
