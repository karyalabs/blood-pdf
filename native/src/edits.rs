//! Filling in a form and commenting on a file. Changes are kept apart from the file until [`Edits::save`] writes a copy with them at its
//! end; open that to see them drawn.
use crate::annotate::{Annotation, AnnotationId};
use crate::fields::{FieldId, FieldValue};
use crate::file::{EditError, Update, follow, put_dict, put_name, put_value, set};
use crate::form::{Form, Widget, fill, note_changes, widgets};
use crate::look::{Look, written};
use crate::marks::{Entry, annotation, change_mark, list, new_mark};
use crate::ops::Ops;
use crate::typeset::FormFonts;
use hayro_interpret::InterpreterSettings;
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::object::{Dict, ObjRef};
use std::collections::{BTreeMap, BTreeSet};

pub struct Edits<'a> {
    pdf: &'a Pdf,
    settings: InterpreterSettings,
    update: Update<'a>,
    /// Every field on a page, once one is filled in.
    widgets: Option<Vec<Widget<'a>>>,
    /// Fields and annotations that may need a new drawing.
    fields: BTreeSet<u32>,
    marks: BTreeSet<u32>,
    /// Whether other programs have to draw some field themselves.
    undrawn: bool,
    /// The lists of the pages where one was added or deleted, or moved out of its page's object.
    pages: BTreeMap<usize, Vec<Entry<'a>>>,
}

impl<'a> Edits<'a> {
    pub fn new(pdf: &'a Pdf, settings: &InterpreterSettings) -> Result<Self, EditError> {
        Ok(Self {
            pdf,
            settings: settings.clone(),
            update: Update::new(pdf)?,
            widgets: None,
            fields: BTreeSet::new(),
            marks: BTreeSet::new(),
            undrawn: false,
            pages: BTreeMap::new(),
        })
    }

    /// Fills in a field that [`crate::fields`] listed, everywhere it shows. Text is cut to the field's limit. The form's scripts do not run.
    pub fn set_field(&mut self, id: FieldId, value: &FieldValue) -> Result<(), EditError> {
        let pdf = self.pdf;
        let all = self.widgets.get_or_insert_with(|| pdf.pages().iter().flat_map(|p| widgets(pdf, p)).collect());
        let (redraw, undrawn) = fill(&mut self.update, pdf, all, id, value)?;
        self.fields.extend(redraw);
        self.undrawn |= undrawn;
        Ok(())
    }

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
        let id = AnnotationId(num.into());
        all.push(Entry { id, at: Some(ObjRef::new(num, 0)), dict: Dict::default(), answers: a.reply_to });
        self.pages.insert(page, all);
        Ok(id)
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
            new_mark(&mut made, a, on, r.obj_number)?;
            let entries = self.update.entries(r.obj_number, 0, None);
            made.extend(entries.drain(..).filter(|e| matches!(e.0, "IRT" | "RT" | "P")));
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
    pub fn save(mut self) -> Result<Vec<u8>, EditError> {
        if self.update.is_empty() && self.pages.is_empty() {
            return Ok(self.pdf.data().as_ref().to_vec());
        }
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
            set(self.update.entries(id.obj_number, id.gen_number, Some(raw.clone())), "Annots", Some(out));
        }
        // The drawings are made from the file as it will be.
        let file = self.update.file();
        let pdf = Pdf::new(file).map_err(|_| EditError::Damaged)?;
        if pdf.pages().len() != self.pdf.pages().len() {
            return Err(EditError::Damaged);
        }
        let form = Form::new(&pdf, FormFonts::default(), self.settings.clone());
        for (num, field) in self.fields.iter().map(|n| (*n, true)).chain(self.marks.iter().map(|n| (*n, false))) {
            let generation = self.update.generation(num);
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
                self.undrawn = true;
            }
            let (head, data) = drawing(&a, look, field);
            let n = self.update.add_stream(head, data);
            let entries = self.update.entries(num, generation, None);
            set(entries, "AP", Some(format!("<</N {n} 0 R>>").into_bytes()));
            set(entries, "AS", None);
        }
        note_changes(&mut self.update, self.pdf, self.undrawn);
        Ok(self.update.file())
    }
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
