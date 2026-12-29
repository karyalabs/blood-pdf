//! Filling in a form and commenting on a file. Changes are kept apart from the file until [`Edits::save`] writes a copy with them at its
//! end; open that to see them drawn.
use crate::annotate::{Annotation, AnnotationId, AnnotationKind};
use crate::fields::{FieldId, FieldValue, Request, Submit};
use crate::file::{EditError, Update, deflated, follow, put_dict, put_name, put_value, set};
use crate::form::{Form, note_changes};
use crate::look::{Look, written};
use crate::marks::{Entry, annotation, change_mark, dragged, list, new_mark};
use crate::ops::Ops;
use crate::typeset::FormFonts;
use crate::work::Work;
use hayro_interpret::{InterpreterSettings, TransformExt};
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::object::{Dict, ObjRef};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub struct Edits<'a> {
    pdf: &'a Pdf,
    settings: InterpreterSettings,
    update: Update<'a>,
    /// The form at work, once something asks for it.
    work: Option<Work<'a>>,
    /// Annotations that may need a new drawing.
    marks: BTreeSet<u32>,
    /// Those that were added, as they are now.
    added: BTreeMap<u32, Annotation>,
    /// The lists of the pages where one was added or deleted, or moved out of its page's object.
    pages: BTreeMap<usize, Vec<Entry<'a>>>,
    /// The content of the pages whose words or pictures changed.
    contents: BTreeMap<usize, Content>,
}

#[derive(Default)]
struct Content {
    body: Arc<[u8]>,
    /// Pictures that the file does not have, by their names in the content.
    pictures: Vec<(String, Arc<NewPicture>)>,
}

/// A picture that takes the place of one on a page.
#[derive(Debug)]
pub enum NewPicture {
    Pixels { width: u32, height: u32, rgba: Vec<u8> },
    /// A JPEG file, which goes into the document as it is.
    Jpeg(Vec<u8>),
}

impl NewPicture {
    fn add(&self, update: &mut Update<'_>) -> Option<u32> {
        match self {
            Self::Pixels { width, height, rgba } => add_image(update, &Pixels { width: *width, height: *height, rgba }, 1.0),
            Self::Jpeg(file) => Some(update.add_stream(jpeg_head(file)?, file.clone())),
        }
    }

    pub fn is_sound(&self) -> bool {
        match self {
            Self::Pixels { width, height, rgba } => {
                let size = u64::from(*width) * u64::from(*height);
                size > 0 && size <= MAX_PIXELS && rgba.len() as u64 == size * 4
            }
            Self::Jpeg(file) => jpeg_head(file).is_some(),
        }
    }
}

/// The entries of the image in JPEG file `s`.
fn jpeg_head(s: &[u8]) -> Option<Vec<u8>> {
    let two = |at: usize| Some(usize::from(u16::from_be_bytes([*s.get(at)?, *s.get(at + 1)?])));
    if two(0)? != 0xffd8 {
        return None;
    }
    let (mut at, mut adobe) = (2, false);
    loop {
        while *s.get(at)? == 0xff && *s.get(at + 1)? == 0xff {
            at += 1;
        }
        if s[at] != 0xff {
            return None;
        }
        let (mark, len) = (s[at + 1], two(at + 2)?);
        match mark {
            0xc0..=0xcf if !matches!(mark, 0xc4 | 0xc8 | 0xcc) => break,
            0xda | 0xd9 => return None,
            _ => adobe |= mark == 0xee && s.get(at + 4..at + 9)? == b"Adobe",
        }
        at += 2 + len;
    }
    let (bits, h, w, channels) = (*s.get(at + 4)?, two(at + 5)?, two(at + 7)?, *s.get(at + 9)?);
    if bits != 8 || w == 0 || h == 0 {
        return None;
    }
    let space = match channels {
        1 => "Gray",
        3 => "RGB",
        // Adobe's programs write such ones with 0 for full ink.
        4 if adobe => "CMYK/Decode[1 0 1 0 1 0 1 0]",
        4 => "CMYK",
        _ => return None,
    };
    Some(format!("/Type/XObject/Subtype/Image/Width {w}/Height {h}/BitsPerComponent 8/ColorSpace/Device{space}/Filter/DCTDecode").into_bytes())
}

impl<'a> Edits<'a> {
    pub fn new(pdf: &'a Pdf, settings: &InterpreterSettings) -> Result<Self, EditError> {
        Ok(Self { pdf, settings: settings.clone(), update: Update::new(pdf), work: None, marks: BTreeSet::new(), added: BTreeMap::new(), pages: BTreeMap::new(), contents: BTreeMap::new() })
    }

    /// Like [`Edits::new`], with the form's scripts at work: those for the moment a document is opened run here, and then those that go
    /// with each change. `now` is in milliseconds since 1970 on the reader's clock and in their time zone. Scripts see the form's fields
    /// and nothing else, and are stopped when they take too long.
    pub fn with_scripts(pdf: &'a Pdf, settings: &InterpreterSettings, now: f64) -> Result<Self, EditError> {
        let mut e = Self::new(pdf, settings)?;
        e.begin(now, true);
        Ok(e)
    }

    /// Puts the form's scripts to work, and with `open` those for the moment a document is opened.
    pub fn begin(&mut self, now: f64, open: bool) {
        let mut work = Work::new(self.pdf, Some(now), self.update.title());
        if open {
            work.open(&mut self.update);
        }
        self.work = Some(work);
    }

    pub fn has_begun(&self) -> bool { self.work.is_some() }

    /// Whether a copy would differ from the file.
    pub fn is_changed(&self) -> bool { !(self.update.is_empty() && self.pages.is_empty() && self.contents.is_empty()) }

    fn work(&mut self) -> (&mut Work<'a>, &mut Update<'a>) {
        let pdf = self.pdf;
        (self.work.get_or_insert_with(|| Work::new(pdf, None, String::new())), &mut self.update)
    }

    /// Fills in a field that [`crate::fields`] listed, everywhere it shows. Text is cut to the field's limit. A box also does what a click on it asks
    /// for. With scripts, the form's
    /// checks run first, and the fields that depend on this one follow. When the form refuses the value, its reason is a message in
    /// [`Edits::take_requests`].
    pub fn set_field(&mut self, id: FieldId, value: &FieldValue) -> Result<(), EditError> {
        let (work, update) = self.work();
        work.fill(update, id, value).ok_or(EditError::Refused)
    }

    /// Does what a click on a push button asks for, such as clearing the form. What it cannot do by itself waits in
    /// [`Edits::take_requests`].
    pub fn press(&mut self, id: FieldId) -> Result<(), EditError> {
        let (work, update) = self.work();
        work.press(update, id).ok_or(EditError::Refused)
    }

    /// Puts every field back to what the form started with.
    pub fn reset(&mut self) {
        let (work, update) = self.work();
        work.reset(update);
    }

    /// What the form asked for since the last call. Nothing here does any of it; ask the reader before opening or sending anything, since
    /// the file decides what is asked.
    pub fn take_requests(&mut self) -> Vec<Request> { self.work.as_mut().map_or(vec![], Work::take_requests) }

    /// What the form's scripts printed, and what went wrong in them, since the last call. For whoever writes the form.
    pub fn take_messages(&mut self) -> Vec<String> { self.work.as_mut().map_or(vec![], Work::take_messages) }

    /// The data that `submit` asks to send. Nothing is sent from here. `None` for the whole file, which [`Edits::save`] gives.
    pub fn submission(&mut self, submit: &Submit) -> Option<Vec<u8>> { self.work().0.submission(submit) }

    fn list(&self, page: usize) -> Option<Vec<Entry<'a>>> {
        let on = self.pdf.pages().get(page)?;
        Some(self.pages.get(&page).cloned().unwrap_or_else(|| list(self.pdf, on, page)))
    }

    /// Puts `a` on `page`, above what is there. Refuses a kind that needs points and has none.
    pub fn add_annotation(&mut self, page: usize, a: &Annotation) -> Result<AnnotationId, EditError> {
        let mut all = self.list(page).ok_or(EditError::Refused)?;
        let answered = a.reply_to.map(|to| all.iter().find(|e| e.id == to).and_then(|e| e.at).ok_or(EditError::Refused)).transpose()?;
        let on = &self.pdf.pages()[page];
        let num = self.update.new_number();
        let mut entries = vec![];
        new_mark(&mut entries, a, on, num)?;
        if let Some(to) = answered {
            entries.push(("IRT", Some(format!("{} {} R", to.obj_number, to.gen_number).into_bytes())));
            entries.push(("RT", Some(b"/R".to_vec())));
        }
        if let Some(p) = on.raw().obj_id() {
            entries.push(("P", Some(format!("{} {} R", p.obj_number, p.gen_number).into_bytes())));
        }
        *self.update.entries(num, 0, None) = entries;
        self.marks.insert(num);
        self.added.insert(num, a.clone());
        let id = AnnotationId(num.into());
        all.push(Entry { id, at: Some(ObjRef::new(num, 0)), dict: Dict::default(), answers: a.reply_to });
        self.pages.insert(page, all);
        Ok(id)
    }

    /// Puts `picture` on `page` as a stamp that fills the area of `a`, upright when the page is turned by `turns` quarters more than the file
    /// says. The opacity of `a` goes into the picture. Kind, name, color and points of `a` do not count.
    pub fn add_picture(&mut self, page: usize, a: &Annotation, picture: &Pixels, turns: u8) -> Result<AnnotationId, EditError> {
        let on = self.pdf.pages().get(page).ok_or(EditError::Refused)?;
        let (w, h) = on.render_dimensions();
        let view = crate::turned(turns, w.into(), h.into()) * on.initial_transform(true).to_kurbo();
        let [ma, mb, mc, md, ..] = view.inverse().as_coeffs();
        let own = Annotation { kind: AnnotationKind::Stamp, name: String::new(), color: None, points: vec![], opacity: 1.0, ..a.clone() };
        // Refused before anything is written.
        new_mark(&mut vec![], &own, on, 0)?;
        let image = add_image(&mut self.update, picture, a.opacity).ok_or(EditError::Refused)?;
        let mut head = Ops::default();
        head.say(&format!("/Type/XObject/Subtype/Form/BBox[0 0 {} {}]/Matrix", picture.width, picture.height));
        head.list(&[ma, mb, -mc, -md, 0.0, 0.0]);
        head.say(&format!("/Resources<</XObject<</Im {image} 0 R>>>>"));
        let form = self.update.add_stream(head.0, format!("{} 0 0 {} 0 0 cm /Im Do\n", picture.width, picture.height).into_bytes());
        let id = self.add_annotation(page, &own)?;
        set(self.update.entries(id.0 as u32, 0, None), "AP", Some(format!("<</N {form} 0 R>>").into_bytes()));
        Ok(id)
    }

    /// Gives `page` another content, which may show `picture` by a name that the page has not used before.
    pub fn set_content(&mut self, page: usize, body: Arc<[u8]>, picture: Option<(String, Arc<NewPicture>)>) -> Result<(), EditError> {
        self.pdf.pages().get(page).and_then(|p| p.raw().obj_id()).ok_or(EditError::Refused)?;
        let content = self.contents.entry(page).or_default();
        content.body = body;
        content.pictures.extend(picture);
        Ok(())
    }

    /// Puts the changed contents of pages into `update`.
    fn put_contents(&self, update: &mut Update<'a>) -> Result<(), EditError> {
        for (page, content) in &self.contents {
            let raw = self.pdf.pages()[*page].raw();
            let id = raw.obj_id().ok_or(EditError::Damaged)?;
            let shown = |name: &str| content.body.windows(name.len() + 4).any(|w| w[0] == b'/' && &w[1..=name.len()] == name.as_bytes() && w.ends_with(b" Do"));
            let mut names = vec![];
            for (name, picture) in content.pictures.iter().filter(|p| shown(&p.0)) {
                put_name(&mut names, name.as_bytes());
                names.extend(format!(" {} 0 R", picture.add(update).ok_or(EditError::Refused)?).as_bytes());
            }
            let body = update.add_stream(b"/Filter/FlateDecode".to_vec(), deflated(&content.body, 6));
            let entries = update.entries(id.obj_number, id.gen_number, Some(raw.clone()));
            set(entries, "Contents", Some(format!("{body} 0 R").into_bytes()));
            if names.is_empty() {
                continue;
            }
            let above = std::iter::successors(Some(raw.clone()), |d| d.get::<Dict<'a>>("Parent")).take(64).find_map(|d| d.get::<Dict<'a>>("Resources"));
            let mut list = b"<<".to_vec();
            for (key, v) in above.iter().filter_map(|r| r.get::<Dict<'a>>("XObject")).flat_map(|x| x.entries().collect::<Vec<_>>()) {
                put_name(&mut list, &key);
                list.push(b' ');
                put_value(&mut list, &v, 0);
            }
            list.extend(names);
            list.extend(b">>");
            let mut all = vec![];
            put_dict(&mut all, above.as_ref(), &[("XObject", Some(list))], 0);
            set(entries, "Resources", Some(all));
        }
        Ok(())
    }

    fn find(&self, id: AnnotationId) -> Result<(usize, Vec<Entry<'a>>, usize), EditError> {
        let on = |page| {
            let all = self.list(page)?;
            let i = all.iter().position(|e| e.id == id)?;
            Some((page, all, i))
        };
        (0..self.pdf.pages().len()).find_map(on).ok_or(EditError::Refused)
    }

    /// Makes the annotation with the number of `a` look and say what `a` does, whatever earlier changes said. Its kind and what it answers
    /// stay.
    pub fn change_annotation(&mut self, a: &Annotation) -> Result<(), EditError> {
        let (page, mut all, i) = self.find(a.id.ok_or(EditError::Refused)?)?;
        let on = &self.pdf.pages()[page];
        let e = all[i].clone();
        let mut made = vec![];
        if e.dict.is_empty() {
            // One that was added is written anew.
            let r = e.at.ok_or(EditError::Refused)?;
            let entries = self.update.entries(r.obj_number, 0, None);
            let dragged = self.added.get(&r.obj_number).and_then(|was| dragged(was, a, entries, on));
            let (a, area) = dragged.map_or_else(|| (a.clone(), None), |(a, area)| (a, Some(area)));
            new_mark(&mut made, &a, on, r.obj_number)?;
            if area.is_some() {
                set(&mut made, "Rect", area);
            }
            self.added.insert(r.obj_number, a);
            made.extend(entries.drain(..).filter(|e| matches!(e.0, "IRT" | "RT" | "P" | "AP")));
            *entries = made;
            return Ok(());
        }
        let now = annotation(&e, on).ok_or(EditError::Refused)?;
        change_mark(&mut made, &e, &now, a, on)?;
        let r = match e.at {
            Some(r) => r,
            None if made.is_empty() => return Ok(()),
            None => {
                let r = ObjRef::new(self.update.new_number(), 0);
                all[i].at = Some(r);
                self.pages.insert(page, all);
                r
            }
        };
        self.update.forget(r.obj_number);
        self.marks.remove(&r.obj_number);
        if e.at.is_none() || !made.is_empty() {
            *self.update.entries(r.obj_number, r.gen_number, Some(e.dict)) = made;
            self.marks.insert(r.obj_number);
        }
        Ok(())
    }

    /// Deletes an annotation, with the answers to it and the window it opens in.
    pub fn delete_annotation(&mut self, id: AnnotationId) -> Result<(), EditError> {
        let (page, all, i) = self.find(id)?;
        if !all[i].dict.is_empty() && annotation(&all[i], &self.pdf.pages()[page]).is_none() {
            return Err(EditError::Refused);
        }
        let mut gone = BTreeSet::from([id.0]);
        // An answer can stand before what it answers.
        loop {
            let above = |e: &Entry<'_>| {
                let window = || e.dict.get_ref("Parent").filter(|_| crate::file::name(&e.dict, "Subtype") == b"Popup");
                e.answers.map(|a| a.0).or_else(|| window().map(|r| r.obj_number.into()))
            };
            let more: Vec<u64> = all.iter().filter(|e| !gone.contains(&e.id.0) && above(e).is_some_and(|a| gone.contains(&a))).map(|e| e.id.0).collect();
            if more.is_empty() {
                break;
            }
            gone.extend(more);
        }
        let (out, stay): (Vec<_>, Vec<_>) = all.into_iter().partition(|e| gone.contains(&e.id.0));
        for r in out.iter().filter_map(|e| e.at) {
            self.update.forget(r.obj_number);
            self.marks.remove(&r.obj_number);
        }
        self.pages.insert(page, stay);
        Ok(())
    }

    /// A copy of the file with the changes: the original byte for byte, and what changed after it.
    /// Encrypted like the original, if that is.
    pub fn save(&self) -> Result<Vec<u8>, EditError> {
        if !self.is_changed() {
            return Ok(self.pdf.data().as_ref().to_vec());
        }
        let mut update = self.update.clone();
        self.put_contents(&mut update)?;
        for (page, all) in &self.pages {
            let raw = self.pdf.pages()[*page].raw();
            let id = raw.obj_id().ok_or(EditError::Damaged)?;
            let mut out = b"[".to_vec();
            for e in all {
                match e.at {
                    Some(r) => out.extend(format!("{} {} R ", r.obj_number, r.gen_number).as_bytes()),
                    None => put_dict(&mut out, Some(&e.dict), &[], 0),
                }
            }
            out.push(b']');
            set(update.entries(id.obj_number, id.gen_number, Some(raw.clone())), "Annots", Some(out));
        }
        // The drawings are made from the file as it will be.
        let open = |update: &Update<'a>| self.pdf.reopen(update.file()?).map_err(|_| EditError::Damaged);
        let mut pdf = open(&update)?;
        if pdf.pages().len() != self.pdf.pages().len() {
            list_pages(&mut update, self.pdf)?;
            pdf = open(&update)?;
        }
        if pdf.pages().len() != self.pdf.pages().len() {
            return Err(EditError::Damaged);
        }
        let mut form = Form::new(&pdf, FormFonts::default(), self.settings.clone());
        let (mut fields, mut undrawn) = (BTreeSet::new(), false);
        if let Some(work) = &self.work {
            (fields, undrawn, form.formats) = (work.redraw.clone(), work.undrawn, work.formats.clone());
        }
        for (num, field) in fields.iter().map(|n| (*n, true)).chain(self.marks.iter().map(|n| (*n, false))) {
            let generation = update.generation(num);
            let a = follow(&pdf, ObjRef::new(num, generation)).ok_or(EditError::Damaged)?;
            if !field && a.contains_key("AP") {
                continue;
            }
            let Some(look) = written(&a, &form) else { continue };
            if look.lacks {
                // Other programs may have a font for it. A field asks them to look; a comment without a drawing does so by itself.
                if !field {
                    continue;
                }
                undrawn = true;
            }
            let (head, data) = drawing(&a, look, field);
            let n = update.add_stream(head, data);
            let entries = update.entries(num, generation, None);
            set(entries, "AP", Some(format!("<</N {n} 0 R>>").into_bytes()));
            set(entries, "AS", None);
        }
        note_changes(&mut update, self.pdf, undrawn);
        update.file()
    }
}

/// A picture: red, green, blue and how much it covers for each pixel, a byte each, from the top left corner row by row.
#[derive(Debug, Clone, Copy)]
pub struct Pixels<'p> {
    pub width: u32,
    pub height: u32,
    pub rgba: &'p [u8],
}

/// Pixels that a picture may have.
const MAX_PIXELS: u64 = 1 << 24;

/// Adds the image `p`, of which `opacity` covers, and answers its number.
pub fn add_image(update: &mut Update<'_>, p: &Pixels<'_>, opacity: f32) -> Option<u32> {
    let size = u64::from(p.width) * u64::from(p.height);
    if size == 0 || size > MAX_PIXELS || p.rgba.len() as u64 != size * 4 {
        return None;
    }
    let part = (opacity.clamp(0.0, 1.0) * 256.0 + 0.5) as u32;
    let px = p.rgba.as_chunks::<4>().0;
    let cover: Vec<u8> = px.iter().map(|p| ((u32::from(p[3]) * part) >> 8) as u8).collect();
    // What does not show takes no room.
    let colors: Vec<u8> = px.iter().zip(&cover).flat_map(|(p, c)| if *c == 0 { [255; 3] } else { [p[0], p[1], p[2]] }).collect();
    let about = format!("/Type/XObject/Subtype/Image/Width {}/Height {}/BitsPerComponent 8/Filter/FlateDecode", p.width, p.height);
    let mask = if cover.iter().all(|c| *c == 255) {
        String::new()
    } else {
        format!("/SMask {} 0 R", update.add_stream(format!("{about}/ColorSpace/DeviceGray").into_bytes(), deflated(&cover, 6)))
    };
    Some(update.add_stream(format!("{about}/ColorSpace/DeviceRGB{mask}").into_bytes(), deflated(&colors, 6)))
}

/// Writes a new page tree, for a file whose own does not lead to the pages that were found in it.
fn list_pages<'a>(update: &mut Update<'a>, pdf: &'a Pdf) -> Result<(), EditError> {
    let tree = update.new_number();
    let mut kids = b"[".to_vec();
    for page in pdf.pages().iter() {
        let id = page.raw().obj_id().ok_or(EditError::Damaged)?;
        set(update.entries(id.obj_number, id.gen_number, Some(page.raw().clone())), "Parent", Some(format!("{tree} 0 R").into_bytes()));
        kids.extend(format!("{} {} R ", id.obj_number, id.gen_number).as_bytes());
    }
    kids.push(b']');
    let count = pdf.pages().len().to_string().into_bytes();
    *update.entries(tree, 0, None) = vec![("Type", Some(b"/Pages".to_vec())), ("Count", Some(count)), ("Kids", Some(kids))];
    let root = pdf.xref().root_id();
    let dict = follow(pdf, ObjRef::new(root.obj_number, root.gen_number)).ok_or(EditError::Damaged)?;
    set(update.entries(root.obj_number, root.gen_number, Some(dict)), "Pages", Some(format!("{tree} 0 R").into_bytes()));
    Ok(())
}

/// The entries and the content of a form that draws `look`.
fn drawing(a: &Dict<'_>, look: Look<'_>, field: bool) -> (Vec<u8>, Vec<u8>) {
    let state = look.multiply || look.alpha < 1.0;
    let mut head = Ops::default();
    head.say("/Type/XObject/Subtype/Form/BBox");
    if let (true, Some((w, h))) = (field, look.size) {
        head.list(&[0.0, 0.0, w, h]);
        let [a, b, c, d, ..] = look.place.as_coeffs();
        head.say("/Matrix");
        head.list(&[a, b, c, d, 0.0, 0.0]);
    } else {
        let r = crate::file::sound_box(a, "Rect").unwrap_or_default();
        head.list(&[r.x0, r.y0, r.x1, r.y1]);
    }
    // A group, so that the parts of a shape do not show through each other.
    if look.alpha < 1.0 && !look.multiply {
        head.say("/Group<</S/Transparency>>");
    }
    head.say("/Resources<<");
    if state {
        let mode = if look.multiply { "Multiply" } else { "Normal" };
        head.say(&format!("/ExtGState<</G<</Type/ExtGState/BM/{mode}/ca {0:.4}/CA {0:.4}>>>>", look.alpha));
    }
    if let Some(fonts) = look.resources.as_ref().and_then(|r| r.get::<Dict<'_>>("Font")) {
        head.say("/Font<<");
        for (name, font) in fonts.entries() {
            let mut called = vec![];
            put_name(&mut called, &name);
            called.push(b' ');
            if look.ops.0.windows(called.len()).any(|w| w == called) {
                head.0.extend(called);
                put_value(&mut head.0, &font, 0);
            }
        }
        head.say(">>");
    }
    head.say(">>");
    let mut body = if state { b"/G gs\n".to_vec() } else { vec![] };
    body.extend(look.ops.0);
    (head.0, body)
}
