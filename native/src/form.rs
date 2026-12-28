//! The fields of a form: finding them, and what they hold. This is `render/fields.blood` in Rust; `work.rs` has what the form does by
//! itself.
use crate::fields::{Field, FieldId, FieldKind, FieldValue};
use crate::file::{Entries, Update, even_lines, follow, name, number, plain, put_name, put_text, text, words};
use crate::look::{HIDDEN, NO_VIEW, annotations, flags, state};
use crate::typeset::{Fonts, FormFonts};
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::object::{Dict, Name, Object, Stream, String as PdfString};
use hayro_interpret::hayro_syntax::page::Page;
use hayro_interpret::kurbo::Rect;
use hayro_interpret::{InterpreterSettings, TransformExt};
use std::collections::HashMap;

pub const READ_ONLY: i64 = 1;
pub const REQUIRED: i64 = 1 << 1;
pub const MULTILINE: i64 = 1 << 12;
pub const PASSWORD: i64 = 1 << 13;
pub const RADIO: i64 = 1 << 15;
pub const PUSH: i64 = 1 << 16;
pub const COMBO: i64 = 1 << 17;
const EDITABLE: i64 = 1 << 18;
const SEVERAL: i64 = 1 << 21;
pub const COMB: i64 = 1 << 24;
const UNISON: i64 = 1 << 25;
/// How many fields may be above one another.
const ABOVE: usize = 32;

/// What the fields of a document share.
pub struct Form<'a> {
    pub fonts: Fonts<'a>,
    da: String,
    quad: f64,
    /// The file asks for fields to be drawn from their values, whatever streams they bring.
    pub rewrite: bool,
    /// What fields show in place of their value, by object number, and whether in red. Others go by their own format.
    pub formats: HashMap<u32, (String, bool)>,
}

impl<'a> Form<'a> {
    pub fn new(pdf: &'a Pdf, cache: FormFonts<'a>, settings: InterpreterSettings) -> Self {
        let all = pdf.xref().get::<Dict<'a>>(pdf.xref().root_id()).and_then(|root| root.get::<Dict<'a>>("AcroForm")).unwrap_or_default();
        Self {
            fonts: Fonts::new(all.get::<Dict<'a>>("DR"), cache, settings),
            da: text(&all, "DA").unwrap_or_default(),
            quad: number(&all, "Q").unwrap_or(0.0),
            rewrite: all.get::<bool>("NeedAppearances").unwrap_or(false),
            formats: HashMap::new(),
        }
    }

    /// The operators that `a` sets its text with.
    pub fn da(&self, a: &Dict<'a>) -> String { inherited(a, "DA").and_then(Object::into_string).map_or(self.da.clone(), |s| words(s.as_bytes())) }

    /// 0 sets text left, 1 centered, 2 right.
    pub fn quad(&self, a: &Dict<'a>) -> u8 {
        let q = inherited_number(a, "Q").unwrap_or(self.quad);
        if q == 1.0 || q == 2.0 { q as u8 } else { 0 }
    }

    /// What `a` shows for `value` by its format, and whether in red.
    pub fn formatted(&self, a: &Dict<'a>, value: &str) -> Option<(String, bool)> {
        if let Some(had) = a.obj_id().and_then(|id| self.formats.get(&id.obj_number)) {
            return Some(had.clone());
        }
        crate::script::formatted(&field_script(a, "F")?, value)
    }
}

/// Entry `key` of field `a`, or of the closest field above it that has one.
pub fn inherited<'a>(a: &Dict<'a>, key: &str) -> Option<Object<'a>> {
    std::iter::successors(Some(a.clone()), |d| d.get::<Dict<'a>>("Parent")).take(ABOVE).find_map(|d| d.get::<Object<'a>>(key))
}

pub fn inherited_number(a: &Dict<'_>, key: &str) -> Option<f64> { inherited(a, key)?.into_number().map(|n| n.as_f64()) }

pub fn field_type(a: &Dict<'_>) -> Vec<u8> { inherited(a, "FT").and_then(Object::into_name).map_or(vec![], |n| n.to_vec()) }

pub fn field_flags(a: &Dict<'_>) -> i64 { inherited_number(a, "Ff").unwrap_or(0.0) as i64 }

/// The most characters a text field takes, or 0.
pub fn limit(a: &Dict<'_>) -> usize { inherited_number(a, "MaxLen").unwrap_or(0.0).max(0.0) as usize }

pub fn kind_of(a: &Dict<'_>) -> Option<FieldKind> {
    let flags = field_flags(a);
    Some(match &field_type(a)[..] {
        b"Tx" => FieldKind::Text,
        b"Ch" if flags & COMBO != 0 => FieldKind::Combo,
        b"Ch" => FieldKind::List,
        b"Btn" if flags & PUSH != 0 => FieldKind::Button,
        b"Btn" if flags & RADIO != 0 => FieldKind::Radio,
        b"Btn" => FieldKind::Check,
        b"Sig" => FieldKind::Signature,
        _ => return None,
    })
}

/// The action that field `a`, or one above it, has for `trigger`.
pub fn trigger_action<'a>(a: &Dict<'a>, trigger: &str) -> Option<Dict<'a>> {
    let own = |d: Dict<'a>| d.get::<Dict<'a>>("AA")?.get::<Dict<'a>>(trigger);
    std::iter::successors(Some(a.clone()), |d| d.get::<Dict<'a>>("Parent")).take(ABOVE).find_map(own)
}

/// The text of an action, when it is a script with one.
pub fn action_script(action: &Dict<'_>) -> Option<String> {
    let js = action.get::<Object<'_>>("JS").filter(|_| name(action, "S") == b"JavaScript")?;
    Some(said(js)).filter(|s| !s.is_empty())
}

pub fn field_script(a: &Dict<'_>, trigger: &str) -> Option<String> { action_script(&trigger_action(a, trigger)?) }

fn is_off(state: &[u8]) -> bool { state.is_empty() || state == b"Off" }

/// Whether a check box or radio button shows its mark. A check box without a state goes by its value.
pub fn is_on(a: &Dict<'_>) -> bool {
    let mut now = state(a);
    if now.is_empty() && field_flags(a) & RADIO == 0 {
        now = inherited(a, "V").and_then(Object::into_name).map_or(vec![], |n| n.to_vec());
    }
    !is_off(&now)
}

/// What button `a` calls being on.
pub fn on_name(a: &Dict<'_>) -> Vec<u8> {
    let states = a.get::<Dict<'_>>("AP");
    let named = ["N", "D"].iter().find_map(|key| {
        // A stream has entries too, but they are no states.
        let Object::Dict(d) = states.as_ref()?.get::<Object<'_>>(*key)? else { return None };
        d.keys().map(|k: Name<'_>| k.to_vec()).find(|k| !is_off(k))
    });
    let now = state(a);
    named.unwrap_or(if is_off(&now) { b"Yes".to_vec() } else { now })
}

pub fn said(o: Object<'_>) -> String {
    match o {
        Object::String(s) => words(s.as_bytes()),
        Object::Name(n) => words(&n),
        Object::Stream(s) => Stream::decoded(&s).map_or(String::new(), |b| words(&b)),
        _ => String::new(),
    }
}

pub fn value_text(a: &Dict<'_>) -> String { inherited(a, "V").map_or(String::new(), said) }

/// The options of a choice field, as (what it stores, what it shows).
pub fn options(a: &Dict<'_>) -> Vec<(String, String)> {
    let Some(list) = inherited(a, "Opt").and_then(Object::into_array) else { return vec![] };
    let each = |o| match o {
        Object::Array(pair) => {
            let mut parts = pair.iter::<PdfString<'_>>().map(|s| words(s.as_bytes()));
            let stored = parts.next().unwrap_or_default();
            let shown = parts.next().unwrap_or(stored.clone());
            (stored, shown)
        }
        one => {
            let s = said(one);
            (s.clone(), s)
        }
    };
    list.iter::<Object<'_>>().take(100_000).map(each).collect()
}

/// The values a choice field holds.
pub fn chosen(a: &Dict<'_>) -> Vec<String> {
    match inherited(a, "V") {
        Some(Object::Array(list)) => list.iter::<Object<'_>>().take(100_000).map(said).collect(),
        Some(Object::Null(_)) | None => vec![],
        Some(one) => vec![said(one)],
    }
}

/// Which options a choice field has picked. Options may share a stored value; `I` then tells them apart, and counts for nothing where it
/// disagrees with the values.
pub fn picked(a: &Dict<'_>, options: &[(String, String)]) -> Vec<usize> {
    let values = chosen(a);
    if let Some(list) = inherited(a, "I").and_then(Object::into_array) {
        let rows: Vec<usize> = crate::file::numbers_in(&list, 100_000).iter().map(|v| v.max(0.0) as usize).collect();
        if !rows.is_empty() && rows.len() == values.len() && rows.iter().all(|&r| options.get(r).is_some_and(|o| values.contains(&o.0))) {
            return rows;
        }
    }
    values.iter().filter_map(|v| options.iter().position(|o| o.0 == *v)).collect()
}

/// What a drop-down list shows: the option its value picks, or the value itself.
pub fn chosen_text(a: &Dict<'_>) -> String {
    let options = options(a);
    match picked(a, &options).first() {
        Some(&row) => options[row].1.clone(),
        None => chosen(a).into_iter().next().unwrap_or_default(),
    }
}

/// One place on a page where a field shows.
pub struct Widget<'a> {
    pub dict: Dict<'a>,
    /// Its object number, 0 when it is not an object of its own.
    pub num: u32,
    pub generation: i32,
    /// The object that holds the value: the widget, or the field above it. 0 when that is no object of its own.
    pub owner: u32,
    owner_generation: i32,
    pub name: String,
}

pub fn widgets<'a>(pdf: &'a Pdf, page: &Page<'a>) -> Vec<Widget<'a>> {
    let mut out: Vec<Widget<'a>> = vec![];
    for (r, dict) in annotations(pdf, page) {
        if name(&dict, "Subtype") != b"Widget" {
            continue;
        }
        let (num, generation) = r.map_or((0, 0), |r| (r.obj_number, r.gen_number));
        let mut w = Widget { num, generation, owner: num, owner_generation: generation, name: String::new(), dict: dict.clone() };
        let (mut at, mut names) = (dict, vec![]);
        for _ in 0..ABOVE {
            names.extend(text(&at, "T").filter(|part| !part.is_empty()));
            let Some(up) = at.get::<Dict<'a>>("Parent") else { break };
            // The value belongs to the lowest one with a name.
            if names.is_empty() {
                let r = at.get_ref("Parent");
                (w.owner, w.owner_generation) = r.map_or((0, 0), |r| (r.obj_number, r.gen_number));
            }
            at = up;
        }
        names.reverse();
        w.name = names.join(".");
        out.push(w);
    }
    out
}

fn field(w: &Widget<'_>, page: &Page<'_>) -> Option<Field> {
    let a = &w.dict;
    let (kind, has) = (kind_of(a)?, field_flags(a));
    if flags(a) & (HIDDEN | NO_VIEW) != 0 {
        return None;
    }
    let area = shown(page, crate::file::sound_box(a, "Rect")?);
    let fixed = w.num == 0 || w.owner == 0 || kind == FieldKind::Signature;
    let button = matches!(kind, FieldKind::Check | FieldKind::Radio);
    let choice = matches!(kind, FieldKind::List | FieldKind::Combo);
    let options = if choice { options(a) } else { vec![] };
    let now = state(a);
    Some(Field {
        id: (!fixed).then_some(FieldId(w.num)),
        name: w.name.clone(),
        label: inherited(a, "TU").map_or(String::new(), said),
        kind,
        area,
        value: match kind {
            FieldKind::Text => even_lines(&value_text(a)),
            _ if button => plain(now.clone()),
            _ if choice => chosen_text(a),
            _ => String::new(),
        },
        on: button && !is_off(&now),
        picked: if choice { picked(a, &options) } else { vec![] },
        options: if button { vec![plain(on_name(a))] } else { options.into_iter().map(|o| o.1).collect() },
        read_only: has & READ_ONLY != 0,
        required: has & REQUIRED != 0,
        multiline: kind == FieldKind::Text && has & MULTILINE != 0,
        password: kind == FieldKind::Text && has & PASSWORD != 0,
        several: kind == FieldKind::List && has & SEVERAL != 0,
        editable: kind == FieldKind::Combo && has & EDITABLE != 0,
        limit: Some(limit(a)).filter(|&n| n > 0 && kind == FieldKind::Text),
    })
}

/// A box of the page's own space, on the page as shown.
pub fn shown(page: &Page<'_>, r: Rect) -> crate::Rect {
    let b = page.initial_transform(true).to_kurbo().transform_rect_bbox(r);
    crate::Rect { x0: b.x0 as f32, y0: b.y0 as f32, x1: b.x1 as f32, y1: b.y1 as f32 }
}

/// The form fields on page `page`, counted from 0, in drawing order.
pub fn fields(pdf: &Pdf, page: usize) -> Option<Vec<Field>> {
    let page = pdf.pages().get(page)?;
    Some(widgets(pdf, page).iter().filter_map(|w| field(w, page)).collect())
}

pub enum Holding {
    Text(String),
    Rows(Vec<usize>),
    /// The state's name, and the widgets that are in it.
    State(Vec<u8>, Vec<u32>),
}

/// The places that show field `w`.
fn places<'b, 'a>(all: &'b [Widget<'a>], w: &Widget<'a>) -> Vec<&'b Widget<'a>> {
    // Fields of one name are one field, even where the file has them apart.
    let same = |o: &&Widget<'a>| o.num != 0 && o.owner != 0 && (o.owner == w.owner || (!w.name.is_empty() && o.name == w.name));
    all.iter().filter(same).collect()
}

/// What field `w` comes to hold with `value`; `None` when it does not take that.
pub fn answer(all: &[Widget<'_>], w: &Widget<'_>, value: &FieldValue) -> Option<Holding> {
    let kind = kind_of(&w.dict).filter(|_| w.num != 0 && w.owner != 0)?;
    holding(w, kind, value, &places(all, w))
}

/// Puts what [`answer`] gave in field `w`, everywhere it shows. Answers the widgets that need a new drawing, and whether other programs
/// have to draw some button themselves.
pub fn place<'a>(update: &mut Update<'a>, pdf: &'a Pdf, all: &[Widget<'a>], w: &Widget<'a>, holds: &Holding) -> (Vec<u32>, bool) {
    let places = places(all, w);
    let (mut redraw, mut undrawn) = (vec![], false);
    for p in &places {
        let entries = update.entries(p.num, p.generation, Some(p.dict.clone()));
        // The value goes to the field; one that a widget has of its own would hide it.
        for key in ["V", "I", "RV"] {
            crate::file::set(entries, key, None);
        }
        if let Holding::State(name, on) = holds {
            let mut now = vec![];
            put_name(&mut now, if on.contains(&p.num) { name } else { b"Off" });
            crate::file::set(entries, "AS", Some(now));
            undrawn |= !p.dict.contains_key("AP");
        } else {
            redraw.push(p.num);
        }
    }
    let mut done = vec![];
    for p in &places {
        if done.contains(&p.owner) {
            continue;
        }
        done.push(p.owner);
        let base = follow(pdf, hayro_interpret::hayro_syntax::object::ObjRef::new(p.owner, p.owner_generation));
        put_value(update.entries(p.owner, p.owner_generation, base), &p.dict, holds);
    }
    (redraw, undrawn)
}

fn holding(w: &Widget<'_>, kind: FieldKind, value: &FieldValue, places: &[&Widget<'_>]) -> Option<Holding> {
    let (a, has) = (&w.dict, field_flags(&w.dict));
    match (value, kind) {
        (FieldValue::Text(s), FieldKind::Combo) => {
            let s = even_lines(s);
            match options(a).iter().position(|o| o.1 == s) {
                Some(row) => Some(Holding::Rows(vec![row])),
                None if has & EDITABLE != 0 || s.is_empty() => Some(Holding::Text(s)),
                None => None,
            }
        }
        (FieldValue::Text(s), FieldKind::Text) => {
            let mut s = even_lines(s);
            if has & MULTILINE == 0 {
                s = s.replace('\n', " ");
            }
            let most = limit(a);
            Some(Holding::Text(if most > 0 { s.chars().take(most).collect() } else { s }))
        }
        (FieldValue::Picked(rows), FieldKind::List | FieldKind::Combo) => {
            let mut sorted = rows.clone();
            sorted.sort_unstable();
            sorted.dedup();
            let count = options(a).len();
            let too_many = rows.len() > 1 && (has & SEVERAL == 0 || kind == FieldKind::Combo);
            if too_many || sorted.len() < rows.len() || sorted.iter().any(|&r| r >= count) {
                return None;
            }
            Some(Holding::Rows(sorted))
        }
        (FieldValue::On(true), FieldKind::Check | FieldKind::Radio) => {
            let name = on_name(a);
            // Radio buttons that share a state go on one at a time, unless the field says otherwise.
            let together = kind == FieldKind::Check || has & UNISON != 0;
            let lit = places.iter().filter(|p| p.num == w.num || (together && on_name(&p.dict) == name)).map(|p| p.num).collect();
            Some(Holding::State(name, lit))
        }
        (FieldValue::On(false), FieldKind::Check | FieldKind::Radio) => Some(Holding::State(b"Off".to_vec(), vec![])),
        _ => None,
    }
}

fn put_value(entries: &mut Entries, a: &Dict<'_>, holds: &Holding) {
    let (mut v, mut rows_out) = (vec![], None);
    match holds {
        Holding::Text(s) => put_text(&mut v, s),
        Holding::State(name, _) => put_name(&mut v, name),
        Holding::Rows(rows) => {
            let options = options(a);
            if rows.len() != 1 {
                v.push(b'[');
            }
            // Another field of the same name may offer less.
            rows.iter().filter_map(|&r| options.get(r)).for_each(|o| put_text(&mut v, &o.0));
            if rows.len() != 1 {
                v.push(b']');
            }
            rows_out = Some(format!("{rows:?}").replace(',', "").into_bytes());
        }
    }
    crate::file::set(entries, "V", Some(v));
    crate::file::set(entries, "I", rows_out);
    crate::file::set(entries, "RV", None);
}

/// What changes to the form say of the whole file. A second copy of the form in XML would hide the values from programs that prefer it,
/// and the rights that Adobe's programs can add to a file end with a change to it.
pub fn note_changes<'a>(update: &mut Update<'a>, pdf: &'a Pdf, undrawn: bool) {
    let id = pdf.xref().root_id();
    let Some(root) = pdf.xref().get::<Dict<'a>>(id) else { return };
    if root.get::<Dict<'_>>("Perms").is_some_and(|p| !p.contains_key("DocMDP")) {
        crate::file::set(update.entries(id.obj_number, id.gen_number, Some(root.clone())), "Perms", None);
    }
    let Some(form) = root.get::<Dict<'a>>("AcroForm") else { return };
    if !undrawn && !form.contains_key("XFA") {
        return;
    }
    let mut changes: Entries = vec![("XFA", None)];
    if undrawn {
        changes.push(("NeedAppearances", Some(b"true".to_vec())));
    }
    if let Some(r) = root.get_ref("AcroForm") {
        let entries = update.entries(r.obj_number, r.gen_number, Some(form));
        changes.into_iter().for_each(|(key, v)| crate::file::set(entries, key, v));
    } else {
        let mut out = vec![];
        crate::file::put_dict(&mut out, Some(&form), &changes, 0);
        crate::file::set(update.entries(id.obj_number, id.gen_number, Some(root)), "AcroForm", Some(out));
    }
}

