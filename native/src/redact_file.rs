//! The new file that a document with taken-out content goes into, as `render/redact_file.blood` has it. Beyond the marked pages it must
//! not tell what was there either: only what a page still names is copied with it, and the places where a file keeps second copies of its
//! content are left out: attachments, scripts of the whole document, the structure tree with its spoken texts, details in XML, thumbnails,
//! and what programs left for themselves. A title or a detail that has the removed words in it goes too.
use crate::copier::{Clean, Copier, Writer};
use crate::file::{EditError, dicts_in, name, put_name, sound_box, text};
use crate::look::annotations;
use crate::redact::{Cut, Erased, New, erase_page};
use crate::redact_image::NewImage;
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::object::{Array, Dict, MaybeRef, Name, ObjRef, Object, Stream};
use hayro_interpret::hayro_syntax::page::{Page, Resources};
use hayro_interpret::kurbo::{Affine, Rect};
use hayro_interpret::{InterpreterSettings, TransformExt};
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::BTreeSet;
use std::rc::Rc;

/// Entries of any dictionary that may repeat what a page shows, or lead to the structure tree that is gone.
const TELLTALES: [&str; 12] = [
    "PieceInfo", "Thumb", "Metadata", "Alternates", "OPI", "StructParent", "StructParents", "LastModified", "Measure", "PtData", "SeparationInfo", "Tabs",
];

/// The least letters of a word, or of all that was taken out in one go, that are looked for elsewhere.
const LEAST_TELLING: usize = 4;
const MOST_NESTED: usize = 16;

/// An area to clear of a page, in points from the top left corner of the page as shown, and the color it gets.
#[derive(Clone, Copy)]
pub struct Mark {
    pub page: usize,
    pub area: Rect,
    pub color: Option<u32>,
}

/// [`Removals::find`].
pub type Eraser<'a> = fn(&'a Pdf, &InterpreterSettings, &[Mark], BTreeSet<usize>) -> Result<Rc<dyn Clean<'a> + 'a>, EditError>;

/// What a page loses.
struct Removal<'a> {
    areas: Vec<Rect>,
    colors: Vec<Option<u32>>,
    erased: Erased<'a>,
}

/// What a document loses.
pub struct Removals<'a> {
    pdf: &'a Pdf,
    /// By the number of the page.
    pages: FxHashMap<usize, Removal<'a>>,
    /// The words that were taken out, in small letters.
    gone: Vec<String>,
    /// Annotations and fields that go.
    left: FxHashSet<ObjRef>,
}

type Names = FxHashSet<Vec<u8>>;

impl<'a> Removals<'a> {
    /// Goes through the pages that are marked, and through the others of `taken` for what must not stay there either.
    pub fn find(pdf: &'a Pdf, settings: &InterpreterSettings, marks: &[Mark], taken: BTreeSet<usize>) -> Result<Rc<dyn Clean<'a> + 'a>, EditError> {
        if marks.iter().any(|m| m.page >= pdf.pages().len()) {
            return Err(EditError::NoSuchPage);
        }
        if marks.iter().any(|m| !m.area.is_finite() || m.area.x1 < m.area.x0 || m.area.y1 < m.area.y0) {
            return Err(EditError::Refused);
        }
        let mut all = Removals { pdf, pages: FxHashMap::default(), gone: vec![], left: FxHashSet::default() };
        let (marked, others): (Vec<usize>, Vec<usize>) = taken.iter().partition(|p| marks.iter().any(|m| m.page == **p));
        let mut known = FxHashSet::default();
        for page in marked {
            let (areas, colors): (Vec<_>, _) = marks.iter().filter(|m| m.page == page).map(|m| (m.area, m.color)).unzip();
            let erased = erase_page(pdf, page, settings, &areas, None)?;
            all.note(&erased.words);
            known.extend(erased.wiped.iter().copied());
            all.pages.insert(page, Removal { areas, colors, erased });
        }
        for page in others {
            // One that cannot be gone through might show what was taken out elsewhere.
            let erased = erase_page(pdf, page, settings, &[], Some(&known))?;
            if erased.cuts[0].hits > 0 {
                all.pages.insert(page, Removal { areas: vec![], colors: vec![], erased });
            }
        }
        all.find_left();
        Ok(Rc::new(all))
    }

    /// Adds the words in `s` to those that must not stay.
    fn note(&mut self, s: &str) {
        let all = plain_words(s);
        for w in all.split(' ').filter(|w| w.chars().map(|c| if c >= '\u{1100}' { 2 } else { 1 }).sum::<usize>() >= LEAST_TELLING) {
            if !self.gone.iter().any(|g| g == w) {
                self.gone.push(w.to_owned());
            }
        }
    }

    /// Finds the annotations that reach into an area, with their notes and answers, and the fields that show nowhere else.
    fn find_left(&mut self) {
        let mut gone = FxHashSet::default();
        for (index, page) in self.pdf.pages().iter().enumerate() {
            let Some(r) = self.pages.get(&index) else { continue };
            let Some(list) = page.raw().get::<Array<'_>>("Annots") else { continue };
            let all = dicts_in(self.pdf, &list);
            let mut said = vec![];
            for (id, a) in &all {
                let Some(id) = id.filter(|_| is_under(page, &r.areas, a)) else { continue };
                gone.insert(id);
                said.extend(["Contents", "RC", "V", "Subj"].iter().filter_map(|k| text(a, k)));
                gone.extend(a.get_ref("Popup"));
            }
            // Answers to one that went, and answers to those.
            for _ in 0..8 {
                let had = gone.len();
                for (id, a) in &all {
                    let leads = |key: &str| a.get_ref(key).is_some_and(|to| gone.contains(&to));
                    if let Some(id) = id.filter(|_| leads("IRT") || (name(a, "Subtype") == b"Popup" && leads("Parent"))) {
                        gone.insert(id);
                    }
                }
                if gone.len() == had {
                    break;
                }
            }
            said.iter().for_each(|s| self.note(s));
        }
        let form = self.pdf.xref().get::<Dict<'_>>(self.pdf.xref().root_id()).and_then(|r| r.get::<Dict<'_>>("AcroForm"));
        if let Some(list) = form.and_then(|f| f.get::<Array<'_>>("Fields")) {
            let mut seen = FxHashSet::default();
            for (id, f) in dicts_in(self.pdf, &list) {
                field_stays(self.pdf, id, &f, &mut gone, &mut seen, 0);
            }
        }
        self.left = gone;
    }
}

/// Whether anything of field `f` still shows. What does not is added to `gone`.
fn field_stays<'a>(pdf: &'a Pdf, num: Option<ObjRef>, f: &Dict<'a>, gone: &mut FxHashSet<ObjRef>, seen: &mut FxHashSet<ObjRef>, depth: usize) -> bool {
    if num.is_some_and(|n| gone.contains(&n)) {
        return false;
    }
    if depth > 32 || num.is_some_and(|n| !seen.insert(n)) {
        return true;
    }
    let Some(kids) = f.get::<Array<'_>>("Kids") else { return true };
    let kids = dicts_in(pdf, &kids);
    // One without any parts never showed.
    let mut any = kids.is_empty();
    for (id, kid) in &kids {
        any |= field_stays(pdf, *id, kid, gone, seen, depth + 1);
    }
    if !any {
        gone.extend(num);
    }
    any
}

/// Whether annotation `a` reaches into one of `areas`. One that does not say where it is may be anywhere.
fn is_under(page: &Page<'_>, areas: &[Rect], a: &Dict<'_>) -> bool {
    if areas.is_empty() || name(a, "Subtype") == b"Popup" {
        return false;
    }
    if !a.contains_key("Rect") {
        return true;
    }
    // Hidden fields have a place without a size.
    let Some(b) = sound_box(a, "Rect") else { return false };
    let at = page.initial_transform(true).to_kurbo().transform_rect_bbox(b);
    areas.iter().any(|m| at.x1 > m.x0 && at.x0 < m.x1 && at.y1 > m.y0 && at.y0 < m.y1)
}

/// Letters and digits of `s`, in small letters, with one blank between words.
fn plain_words(s: &str) -> String {
    let mut out = String::new();
    let mut blank = false;
    for c in s.chars() {
        if c.is_whitespace() || (c.is_ascii() && !c.is_ascii_alphanumeric()) {
            blank = !out.is_empty();
            continue;
        }
        if std::mem::take(&mut blank) {
            out.push(' ');
        }
        out.extend(c.to_lowercase());
    }
    out
}

/// The names in content `s`: whatever follows a slash, wherever it stands. That may be too many, but never too few.
fn names_in(s: &[u8], out: &mut Names) {
    for at in s.iter().enumerate().filter(|b| *b.1 == b'/').map(|b| b.0 + 1) {
        let end = s[at..].iter().position(|c| c.is_ascii_whitespace() || b"\0()<>[]{}/%".contains(c)).map_or(s.len(), |n| at + n);
        let raw = &s[at..end];
        out.insert(raw.to_vec());
        if let Some(n) = raw.contains(&b'#').then(|| Name::new_escaped(raw)).flatten() {
            out.insert(n.to_vec());
        }
    }
}

/// The drawings of a font's letters, one after the other.
fn letters_of(font: &Dict<'_>) -> Vec<u8> {
    let Some(all) = font.get::<Dict<'_>>("CharProcs") else { return vec![] };
    let mut out = vec![];
    for data in all.keys().filter_map(|k| all.get::<Stream<'_>>(&k)?.decoded_data().ok().map(|d| d.into_owned())) {
        out.extend(data);
        out.push(b' ');
    }
    out
}

/// Adds the names used by what `names` lead to in `res` when that has no resources of its own, and so looks in `res` too.
fn names_below(res: &Resources<'_>, names: &mut Names) {
    let mut seen = Names::default();
    for _ in 0..MOST_NESTED {
        let had = names.len();
        for (kind, group) in [(0u8, &res.x_objects), (1, &res.patterns), (2, &res.fonts)] {
            for key in group.keys().filter(|k| names.contains(&k[..])).collect::<Vec<_>>() {
                if !seen.insert([&[kind], &key[..]].concat()) {
                    continue;
                }
                if kind == 2 {
                    if let Some(font) = group.get::<Dict<'_>>(&key).filter(|f| !f.contains_key("Resources")) {
                        names_in(&letters_of(&font), names);
                    }
                } else if let Some(s) = group.get::<Stream<'_>>(&key).filter(|s| !s.dict().contains_key("Resources") && name(s.dict(), "Subtype") != b"Image") {
                    names_in(&s.decoded_data().unwrap_or_default(), names);
                }
            }
        }
        if names.len() == had {
            break;
        }
    }
}

/// Writes an entry that refers to object `num`.
fn put_ref(out: &mut Vec<u8>, key: &[u8], num: u32) {
    put_name(out, key);
    out.extend(format!(" {num} 0 R").as_bytes());
}

/// Writes the resources `res` for content `body`: only what it names, and what `cut` made.
fn put_resources<'a>(w: &mut Writer, c: &mut Copier<'a>, out: &mut Vec<u8>, res: &Resources<'a>, body: &[u8], cut: Option<(&Erased<'a>, &Cut<'a>)>) {
    let (mut states, mut things) = (vec![], vec![]);
    for m in cut.iter().flat_map(|(_, cut)| &cut.made) {
        let erased = cut.unwrap().0;
        match &m.what {
            New::Form(i) => put_ref(&mut things, m.name.as_bytes(), put_cut(w, c, erased, &erased.cuts[*i])),
            New::Image(Some(image), layer) => put_ref(&mut things, m.name.as_bytes(), put_image(w, c, image, layer.as_ref())),
            // Nothing is drawn for a name that is not there.
            New::Image(None, _) => {}
            New::State(state, i) => {
                let num = put_cut(w, c, erased, &erased.cuts[*i]);
                put_name(&mut states, m.name.as_bytes());
                states.extend(b"<<");
                c.entries(w, &mut states, state, &[b"SMask"]);
                states.extend(b"/SMask<<");
                if let Some(mask) = state.get::<Dict<'_>>("SMask") {
                    c.entries(w, &mut states, &mask, &[b"G"]);
                }
                put_ref(&mut states, b"G", num);
                states.extend(b">>>>");
            }
        }
    }
    let mut names: Names = ["DefaultGray", "DefaultRGB", "DefaultCMYK"].iter().map(|n| n.as_bytes().to_vec()).collect();
    names_in(body, &mut names);
    names_below(res, &mut names);
    out.extend(b"<<");
    let groups: [(&str, &Dict<'a>, &[u8]); 7] = [
        ("Font", &res.fonts, b""),
        ("XObject", &res.x_objects, &things),
        ("ExtGState", &res.ext_g_states, &states),
        ("ColorSpace", &res.color_spaces, b""),
        ("Pattern", &res.patterns, b""),
        ("Shading", &res.shadings, b""),
        ("Properties", &res.properties, b""),
    ];
    for (kind, group, more) in groups {
        let mut text = vec![];
        for (key, v) in group.entries().filter(|e| names.contains(&e.0[..])) {
            if kind == "Pattern" && cut.is_some_and(|c| c.1.dropped.contains(&key[..])) {
                // An empty one in its place, since readers paint black where there is none.
                let blank = w.stream(b"/PatternType 1/PaintType 1/TilingType 1/BBox[0 0 1 1]/XStep 1/YStep 1/Resources<<>>", b" ");
                put_ref(&mut text, &key, blank);
                continue;
            }
            put_name(&mut text, &key);
            text.push(b' ');
            c.value(w, &mut text, &v);
        }
        text.extend(more);
        if !text.is_empty() {
            put_name(out, kind.as_bytes());
            out.extend(b"<<");
            out.extend(text);
            out.extend(b">>");
        }
    }
    out.extend(b">>");
}

/// Writes a form without what was taken out, and returns its number.
fn put_cut<'a>(w: &mut Writer, c: &mut Copier<'a>, erased: &Erased<'a>, cut: &Cut<'a>) -> u32 {
    let mut out = vec![];
    if let Some(d) = cut.source.as_ref().map(|s| s.dict()) {
        // A cell of a pattern becomes a form of its own.
        if d.contains_key("PatternType") {
            out.extend(b"/Type/XObject/Subtype/Form");
            if let Some(b) = d.get_raw::<Object<'_>>("BBox") {
                out.extend(b"/BBox ");
                c.value(w, &mut out, &b);
            }
        } else {
            c.entries(w, &mut out, d, &[b"Length", b"Filter", b"DecodeParms", b"Resources", b"F", b"FFilter", b"FDecodeParms", b"DL"]);
        }
    }
    out.extend(b"/Resources");
    put_resources(w, c, &mut out, &cut.resources, &cut.body, Some((erased, cut)));
    w.stream(&out, &cut.body)
}

fn put_image<'a>(w: &mut Writer, c: &mut Copier<'a>, i: &NewImage, layer: Option<&MaybeRef<Object<'a>>>) -> u32 {
    let mut out = format!("/Type/XObject/Subtype/Image/Width {}/Height {}{}", i.w, i.h, i.kind).into_bytes();
    if i.smooth {
        out.extend(b"/Interpolate true");
    }
    if let Some(layer) = layer {
        out.extend(b"/OC ");
        c.value(w, &mut out, layer);
    }
    if let Some((mw, mh, px)) = &i.mask {
        let about = format!("/Type/XObject/Subtype/Image/Width {mw}/Height {mh}/ColorSpace/DeviceGray/BitsPerComponent 8");
        put_ref(&mut out, b"SMask", w.stream(about.as_bytes(), px));
    }
    if i.jpeg {
        out.extend(b"/Filter/DCTDecode");
        let num = w.number();
        return w.put_stream(num, &out, i.body.clone());
    }
    w.stream(&out, &i.body)
}

/// Paints the areas over, in the page's own space.
fn put_covers(body: &mut Vec<u8>, r: &Removal<'_>, view: Affine) {
    for (a, color) in r.areas.iter().zip(&r.colors) {
        let Some(color) = color else { continue };
        let part = |shift: u32| f64::from(color >> shift & 255) / 255.0;
        let b = view.inverse().transform_rect_bbox(*a);
        let [r, g, b0] = [part(16), part(8), part(0)];
        body.extend(format!("q {r:.4} {g:.4} {b0:.4} rg {:.4} {:.4} {:.4} {:.4} re f Q\n", b.x0, b.y0, b.width(), b.height()).as_bytes());
    }
}

impl<'a> Clean<'a> for Removals<'a> {
    fn begin(&self, c: &mut Copier<'a>) { self.left.iter().for_each(|r| c.leave(*r)); }

    fn keeps(&self, _: &Dict<'a>, key: &[u8]) -> bool { !TELLTALES.iter().any(|t| t.as_bytes() == key) }

    fn resources(&self, w: &mut Writer, c: &mut Copier<'a>, owner: &Dict<'a>, stream: Option<&Stream<'a>>) -> Option<Vec<u8>> {
        let body = match stream {
            Some(s) => s.decoded_data().map(|d| d.into_owned()).unwrap_or_default(),
            None => letters_of(owner),
        };
        let res = owner.get::<Dict<'_>>("Resources").filter(|_| stream.is_some() || !body.is_empty())?;
        let mut out = vec![];
        put_resources(w, c, &mut out, &Resources::new(res), &body, None);
        Some(out)
    }

    fn page(&self, w: &mut Writer, c: &mut Copier<'a>, index: usize, num: u32, again: bool) -> Result<Vec<u8>, EditError> {
        let page = &self.pdf.pages()[index];
        let removal = self.pages.get(&index);
        let mut out = vec![];
        if let Some(r) = removal {
            let cut = &r.erased.cuts[0];
            let mut body = [b"q\n", &cut.body[..], b"\nQ\n"].concat();
            put_covers(&mut body, r, page.initial_transform(true).to_kurbo());
            put_ref(&mut out, b"Contents", w.stream(b"", &body));
            out.extend(b"/Resources");
            put_resources(w, c, &mut out, &cut.resources, &body, Some((&r.erased, cut)));
        } else {
            if let Some(v) = page.raw().get_raw::<Object<'_>>("Contents") {
                out.extend(b"/Contents");
                c.value(w, &mut out, &v);
            }
            out.extend(b"/Resources");
            put_resources(w, c, &mut out, page.resources(), page.page_stream().unwrap_or_default(), None);
        }
        out.extend(b"/Annots[");
        for (r, a) in annotations(self.pdf, page) {
            match r {
                Some(r) if c.is_left(r) => {}
                Some(r) if !again => match c.refer(w, r) {
                    0 => {}
                    to => out.extend(format!("{to} 0 R ").as_bytes()),
                },
                None if removal.is_some_and(|r| is_under(page, &r.areas, &a)) => {}
                _ => {
                    // An annotation belongs to one page.
                    let mut one = b"<<".to_vec();
                    c.entries(w, &mut one, &a, &[b"P", b"Popup", b"StructParent", b"IRT"]);
                    one.extend(format!("/P {num} 0 R>>").as_bytes());
                    let to = w.number();
                    w.put(to, one);
                    out.extend(format!("{to} 0 R ").as_bytes());
                }
            }
        }
        out.push(b']');
        Ok(out)
    }

    /// Also when the word is a part of a longer one.
    fn tells(&self, s: &str) -> bool {
        let all = plain_words(s);
        self.gone.iter().any(|w| all.contains(w))
    }
}
