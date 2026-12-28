//! Fields that depend on others: checks and formats for what is filled in, sums in the order the form gives, and the buttons that put
//! fields back, show and hide them, or ask for something. This is `render/work.blood` in Rust. `script/` works out the values from a copy
//! of the fields.
use crate::fields::{FieldId, FieldKind, FieldValue, Request, Submit, SubmitFormat};
use crate::file::{Entries, Update, even_lines, name, number, plain, put_dict, put_name, put_text, set, text, words};
use crate::form::*;
use crate::look::{HIDDEN, NO_VIEW, flags, state};
use crate::ops::Ops;
use crate::script::{Event, Item, Runner};
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::object::{Array, Dict, MaybeRef, Object, String as PdfString};
use std::collections::{BTreeSet, HashMap};

/// Actions that one click may set off, one after another.
const MAX_ACTIONS: usize = 64;
/// Scripts of the document, and nodes of the trees that hold them.
const MAX_SCRIPTS: usize = 500;
/// How deep the parts of a name may go in data that is sent.
const MAX_PARTS: usize = 64;
const PRINT: i64 = 4;

/// A form and what it is filled in with.
pub struct Work<'a> {
    pdf: &'a Pdf,
    all: Vec<Widget<'a>>,
    runner: Runner,
    /// Whether scripts run.
    on: bool,
    /// The field that each of `all` shows, and the first widget of each field.
    item_of: Vec<usize>,
    first: Vec<usize>,
    /// The fields with a calculation, in the order they are worked out.
    order: Vec<usize>,
    /// The fields that a script locked or unlocked.
    locks: BTreeSet<usize>,
    /// How many times a field came to look different.
    changes: usize,
    /// Widgets that need a new drawing.
    pub redraw: BTreeSet<u32>,
    /// What scripts have fields show, as in [`Form`].
    pub formats: HashMap<u32, (String, bool)>,
    /// Whether other programs have to draw some field themselves.
    pub undrawn: bool,
}

fn root(pdf: &Pdf) -> Dict<'_> { pdf.xref().get::<Dict<'_>>(pdf.xref().root_id()).unwrap_or_default() }

/// What each pair of a name tree has. One that contains itself ends at the limit.
fn tree<'a, T>(top: Option<Dict<'a>>, mut each: impl FnMut(PdfString<'a>, Object<'a>) -> Option<T>) -> Vec<T> {
    let (mut nodes, mut out, mut at) = (Vec::from_iter(top), vec![], 0);
    while let Some(node) = nodes.get(at).cloned().filter(|_| at < MAX_SCRIPTS && out.len() < MAX_SCRIPTS) {
        at += 1;
        nodes.extend(node.get::<Array<'a>>("Kids").iter().flat_map(|kids| kids.iter::<Dict<'a>>().take(MAX_SCRIPTS)));
        if let Some(pairs) = node.get::<Array<'a>>("Names") {
            let mut pairs = pairs.flex_iter();
            while let (Some(key), Some(v)) = (pairs.next::<PdfString<'a>>(), pairs.next::<Object<'a>>()) {
                out.extend(each(key, v));
            }
        }
    }
    out
}

/// The scripts of the document, which serve all others.
fn library(pdf: &Pdf) -> Vec<String> {
    let top = root(pdf).get::<Dict<'_>>("Names").and_then(|d| d.get::<Dict<'_>>("JavaScript"));
    tree(top, |_, v| action_script(&v.into_dict()?))
}

/// How `F` says a field shows: 0 shown, 1 hidden, 2 not printed, 3 only printed.
fn display_of(flags: i64) -> u8 {
    match flags {
        f if f & HIDDEN != 0 => 1,
        f if f & NO_VIEW != 0 => 3,
        f if f & PRINT == 0 => 2,
        _ => 0,
    }
}

fn display_flags(flags: i64, display: u8) -> i64 {
    let rest = flags & !(HIDDEN | NO_VIEW | PRINT);
    rest | match display {
        1 => HIDDEN | PRINT,
        2 => 0,
        3 => NO_VIEW | PRINT,
        _ => PRINT,
    }
}

fn item(w: &Widget<'_>, page: usize) -> Item {
    let a = &w.dict;
    let (kind, has) = (kind_of(a).unwrap_or(FieldKind::Signature), field_flags(a));
    let initial = match inherited(a, "DV") {
        Some(Object::Name(n)) => plain(n.to_vec()),
        Some(Object::Array(list)) => list.iter::<Object<'_>>().next().map_or(String::new(), said),
        Some(Object::String(s)) => words(s.as_bytes()),
        _ => String::new(),
    };
    Item {
        value: match kind {
            FieldKind::Text => even_lines(&value_text(a)),
            FieldKind::List | FieldKind::Combo => chosen(a).into_iter().next().unwrap_or_default(),
            FieldKind::Check | FieldKind::Radio => {
                let v = inherited(a, "V").map_or_else(|| state(a), |v| v.into_name().map_or(vec![], |n| n.to_vec()));
                if v.is_empty() { "Off".to_owned() } else { plain(v) }
            }
            _ => String::new(),
        },
        initial,
        options: if matches!(kind, FieldKind::List | FieldKind::Combo) { options(a) } else { vec![] },
        read_only: has & READ_ONLY != 0,
        required: has & REQUIRED != 0,
        multiline: kind == FieldKind::Text && has & MULTILINE != 0,
        limit: limit(a),
        page,
        label: inherited(a, "TU").map_or(String::new(), said),
        display: display_of(flags(a)),
        ..Item::new(w.name.clone(), kind)
    }
}

impl<'a> Work<'a> {
    /// `now` turns the form's scripts on.
    pub fn new(pdf: &'a Pdf, now: Option<f64>, title: String) -> Self {
        let mut out = Self {
            pdf,
            all: vec![],
            runner: Runner::default(),
            on: now.is_some(),
            item_of: vec![],
            first: vec![],
            order: vec![],
            locks: BTreeSet::new(),
            changes: 0,
            redraw: BTreeSet::new(),
            formats: HashMap::new(),
            undrawn: false,
        };
        let world = &mut out.runner.world;
        (world.now, world.title, world.page_count) = (now.unwrap_or(0.0), title, pdf.pages().len());
        if out.on {
            world.library = library(pdf);
        }
        for (p, page) in pdf.pages().iter().enumerate() {
            for w in widgets(pdf, page) {
                // Fields of one name are one field, even where the file has them apart.
                let i = world.add(&w.name, || item(&w, p));
                if i == out.first.len() {
                    out.first.push(out.all.len());
                }
                if matches!(world.items[i].kind, FieldKind::Check | FieldKind::Radio) {
                    let state = plain(on_name(&w.dict));
                    if !world.items[i].states.contains(&state) {
                        world.items[i].states.push(state);
                    }
                }
                out.item_of.push(i);
                out.all.push(w);
            }
        }
        if out.on {
            out.order = out.calculation_order();
        }
        out
    }

    /// The fields the form's `CO` lists, or all with a calculation when it has none.
    fn calculation_order(&self) -> Vec<usize> {
        let Some(form) = root(self.pdf).get::<Dict<'_>>("AcroForm") else { return vec![] };
        let Some(list) = form.get::<Array<'_>>("CO") else { return (0..self.first.len()).filter(|&i| self.script(i, "C").is_some()).collect() };
        let numbers: HashMap<u32, usize> = self.all.iter().zip(&self.item_of).flat_map(|(w, &i)| [(w.num, i), (w.owner, i)]).collect();
        let (mut out, mut seen) = (vec![], BTreeSet::new());
        for one in list.raw_iter() {
            let MaybeRef::Ref(r) = one else { continue };
            out.extend(numbers.get(&r.obj_number).filter(|&&i| r.obj_number != 0 && seen.insert(i)));
        }
        out
    }

    fn script(&self, i: usize, trigger: &str) -> Option<String> { field_script(&self.all[self.first[i]].dict, trigger) }

    /// Runs a script, and tells whether it could.
    fn run(&mut self, source: Option<String>, event: Event) -> bool {
        let Some(source) = source.filter(|_| self.on) else { return false };
        self.runner.world.event = event;
        self.runner.run(&source)
    }

    fn event(name: &'static str, i: usize, source: Option<usize>, value: String) -> Event { Event { source, ..Event::new(name, Some(i), value) } }

    /// What gives field `i` the value that a script or a reset has for it, and the widget to put it in. `None` when the field cannot hold it.
    fn answer_for(&self, i: usize, value: &str) -> Option<(usize, Holding)> {
        let it = &self.runner.world.items[i];
        let mut k = self.first[i];
        let what = match it.kind {
            FieldKind::Text => FieldValue::Text(value.to_owned()),
            FieldKind::List | FieldKind::Combo => {
                let row = it.options.iter().position(|o| o.0 == value).or_else(|| it.options.iter().position(|o| o.1 == value));
                match row {
                    Some(row) => FieldValue::Picked(vec![row]),
                    None if it.kind == FieldKind::List || value.is_empty() => FieldValue::Picked(vec![]),
                    None => FieldValue::Text(value.to_owned()),
                }
            }
            FieldKind::Check | FieldKind::Radio => {
                let on = value != "Off" && !value.is_empty();
                if on {
                    k = (0..self.all.len()).find(|&k| self.item_of[k] == i && plain(on_name(&self.all[k].dict)) == value)?;
                }
                FieldValue::On(on)
            }
            _ => return None,
        };
        Some((k, answer(&self.all, &self.all[k], &what)?))
    }

    /// Puts `value` in field `i` for a script or a reset, without the checks for readers.
    fn put(&mut self, update: &mut Update<'a>, i: usize, value: &str) {
        let had = self.runner.world.items[i].had.take();
        match (self.answer_for(i, value), had) {
            (Some((k, holds)), _) => self.keep(update, i, k, &holds),
            (None, Some(had)) => self.runner.world.items[i].value = had,
            _ => {}
        }
    }

    /// Puts `holds` in field `i`, in the copy too, and has its format say how it shows.
    fn keep(&mut self, update: &mut Update<'a>, i: usize, k: usize, holds: &Holding) {
        let (redraw, undrawn) = place(update, self.pdf, &self.all, &self.all[k], holds);
        self.redraw.extend(redraw);
        self.undrawn |= undrawn;
        self.changes += 1;
        let it = &mut self.runner.world.items[i];
        let mut shown = None;
        it.value = match holds {
            Holding::Text(s) => s.clone(),
            Holding::State(name, _) => plain(name.clone()),
            Holding::Rows(rows) => {
                let row = rows.first().and_then(|&r| it.options.get(r));
                shown = row.map(|o| o.1.clone());
                row.map_or(String::new(), |o| o.0.clone())
            }
        };
        if !self.on || !matches!(it.kind, FieldKind::Text | FieldKind::Combo) {
            return;
        }
        let event = Event::new("Format", Some(i), shown.unwrap_or(it.value.clone()));
        let ran = self.run(self.script(i, "F"), event);
        for (w, _) in self.all.iter().zip(&self.item_of).filter(|(w, n)| **n == i && w.num != 0) {
            if ran {
                let e = &self.runner.world.event;
                self.formats.insert(w.num, (e.value.clone(), e.red));
            } else {
                self.formats.remove(&w.num);
            }
        }
    }

    /// Puts what a script changed in the copy into the form.
    fn carry_out(&mut self, update: &mut Update<'a>) {
        for i in 0..self.runner.world.items.len() {
            if self.runner.world.items[i].had.is_some() {
                let value = self.runner.world.items[i].value.clone();
                self.put(update, i, &value);
            }
            let it = &mut self.runner.world.items[i];
            let (redrawn, painted) = (std::mem::take(&mut it.redrawn), std::mem::take(&mut it.painted));
            if std::mem::take(&mut it.locked) {
                self.locks.insert(i);
            }
            if !redrawn && !painted {
                continue;
            }
            self.changes += 1;
            let it = &self.runner.world.items[i];
            for (w, _) in self.all.iter().zip(&self.item_of).filter(|(w, n)| **n == i && w.num != 0) {
                let entries = update.entries(w.num, w.generation, Some(w.dict.clone()));
                if redrawn {
                    set(entries, "F", Some(display_flags(flags(&w.dict), it.display).to_string().into_bytes()));
                }
                if painted && crate::field::holds_text(&w.dict) {
                    paint(entries, self.pdf, &w.dict, it);
                    self.redraw.insert(w.num);
                }
            }
        }
    }

    /// Works out the fields that depend on others, once each, in order.
    fn calculate_all(&mut self, update: &mut Update<'a>, source: Option<usize>) {
        for n in 0..self.order.len() {
            let i = self.order[n];
            let had = self.runner.world.items[i].value.clone();
            if !self.run(self.script(i, "C"), Self::event("Calculate", i, source, had.clone())) {
                continue;
            }
            let event = self.runner.world.event.clone();
            self.carry_out(update);
            if !event.ok || event.value == had {
                continue;
            }
            // The check of a field sees what is worked out for it too; many forms show and hide their totals there.
            let mut value = event.value;
            if self.run(self.script(i, "V"), Self::event("Validate", i, source, value.clone())) {
                let event = self.runner.world.event.clone();
                self.carry_out(update);
                if !event.ok {
                    continue;
                }
                value = event.value;
            }
            self.put(update, i, &value);
        }
    }

    /// Keeps what a script did, and works out the fields that build on it.
    fn after_script(&mut self, update: &mut Update<'a>, item: Option<usize>) {
        let had = self.changes;
        self.carry_out(update);
        if self.changes > had {
            self.calculate_all(update, item);
        }
    }

    /// Runs a script for entering or leaving a field.
    fn visit(&mut self, update: &mut Update<'a>, a: &Dict<'a>, i: usize, trigger: &str) {
        let name = if trigger == "Fo" { "Focus" } else { "Blur" };
        let event = Self::event(name, i, Some(i), self.runner.world.items[i].value.clone());
        if self.run(field_script(a, trigger), event) {
            self.after_script(update, Some(i));
        }
    }

    /// Runs the script that field `a` has for `trigger`, and gives the event's value; `None` when it refuses that.
    fn check(&mut self, a: &Dict<'a>, trigger: &str, event: Event) -> Option<Event> {
        let asked = self.runner.world.requests.len();
        if !self.run(field_script(a, trigger), event.clone()) {
            return Some(event);
        }
        let world = &mut self.runner.world;
        if world.event.ok {
            return Some(world.event.clone());
        }
        // Only the reason goes out.
        let why = matches!(world.requests.get(asked), Some(Request::Alert(_)));
        world.requests.truncate(asked + usize::from(why));
        for it in &mut world.items {
            if let Some(had) = it.had.take() {
                it.value = had;
            }
        }
        None
    }

    /// Fills in a field for a reader: checks the text as the form asks, keeps it, and works out what depends on it.
    pub fn fill(&mut self, update: &mut Update<'a>, id: FieldId, value: &FieldValue) -> Option<()> {
        let mut k = self.all.iter().position(|w| id.0 != 0 && w.num == id.0)?;
        let (i, a) = (self.item_of[k], self.all[k].dict.clone());
        let it = &self.runner.world.items[i];
        if if self.locks.contains(&i) { it.read_only } else { field_flags(&a) & READ_ONLY != 0 } {
            return None;
        }
        let mut holds = answer(&self.all, &self.all[k], value)?;
        // A box takes its value from a click, which may do more.
        let boxed = matches!(value, FieldValue::On(_)).then_some(k);
        if let Some(k) = boxed {
            self.click(update, k, true);
        }
        self.visit(update, &a, i, "Fo");
        let it = &self.runner.world.items[i];
        if self.on && matches!(it.kind, FieldKind::Text | FieldKind::Combo) {
            let text = match &holds {
                Holding::Rows(rows) => rows.first().and_then(|&r| it.options.get(r)).map_or(String::new(), |o| o.0.clone()),
                Holding::Text(s) => s.clone(),
                Holding::State(..) => String::new(),
            };
            if text != it.value {
                let better = if it.kind == FieldKind::Text { self.typed(&a, i, &text)? } else { text.clone() };
                let event = self.check(&a, "K", Self::event("Keystroke", i, Some(i), better))?;
                let now = self.check(&a, "V", Event { name: "Validate", ..event })?.value;
                self.carry_out(update);
                if let Some(better) = self.answer_for(i, &now).filter(|_| now != text) {
                    (k, holds) = better;
                }
            }
        }
        self.keep(update, i, k, &holds);
        self.calculate_all(update, Some(i));
        self.visit(update, &a, i, "Bl");
        if let Some(k) = boxed {
            self.click(update, k, false);
        }
        Some(())
    }

    /// What a script for key strokes makes of `text` typed at once, such as capitals. `None` when it refuses.
    fn typed(&mut self, a: &Dict<'a>, i: usize, text: &str) -> Option<String> {
        if text.is_empty() || !field_script(a, "K").is_some_and(|js| js.contains("change")) {
            return Some(text.to_owned());
        }
        let event = Event { change: text.to_owned(), commit: false, ..Self::event("Keystroke", i, Some(i), String::new()) };
        Some(self.check(a, "K", event)?.change)
    }

    /// The fields that `T` or `Fields` of an action names: names or fields, one or several.
    fn action_items(&self, action: &Dict<'a>, key: &str) -> Option<Vec<usize>> {
        let list = match action.get::<Object<'a>>(key)? {
            Object::Array(list) => list.raw_iter().collect(),
            _ => vec![action.get_raw::<Object<'a>>(key)?],
        };
        let (mut out, mut seen) = (vec![], BTreeSet::new());
        for one in list {
            let (num, to) = match one {
                MaybeRef::Ref(r) => (r.obj_number, self.pdf.xref().get::<Object<'a>>(r.into())),
                MaybeRef::NotRef(o) => (0, Some(o)),
            };
            let world = &self.runner.world;
            let found = match to {
                Some(Object::String(s)) => world.under(&words(s.as_bytes())),
                Some(Object::Dict(d)) if num != 0 => {
                    let fields = self.all.iter().zip(&self.item_of).filter(|(w, _)| w.num == num || w.owner == num);
                    let found: Vec<usize> = fields.map(|(_, &i)| i).collect();
                    // A name above several fields.
                    if found.is_empty() { world.under(&full_name(d)) } else { found }
                }
                _ => vec![],
            };
            out.extend(found.into_iter().filter(|&i| seen.insert(i)));
        }
        Some(out)
    }

    /// The fields a reset or a submission takes: those listed, all others when its first flag says so, or all when there is no list.
    /// Buttons and signatures hold nothing to take.
    fn chosen_items(&self, action: &Dict<'a>, flags: i64) -> Vec<usize> {
        let listed = self.action_items(action, "Fields").map(BTreeSet::from_iter);
        let taken = |i: &usize| listed.as_ref().is_none_or(|l| l.contains(i) != (flags & 1 != 0));
        (0..self.first.len()).filter(|&i| self.runner.world.items[i].holds()).filter(taken).collect()
    }

    fn reset_items(&mut self, update: &mut Update<'a>, items: Vec<usize>) {
        for i in items {
            let it = &self.runner.world.items[i];
            if it.initial != it.value {
                let v = it.initial.clone();
                self.put(update, i, &v);
            }
        }
        self.calculate_all(update, None);
    }

    /// Runs `action` and those that follow it.
    fn run_actions(&mut self, update: &mut Update<'a>, action: Dict<'a>, event: &'static str, item: Option<usize>) {
        let mut left = vec![action];
        for _ in 0..MAX_ACTIONS {
            let Some(action) = left.pop() else { return };
            match action.get::<Object<'a>>("Next") {
                Some(Object::Dict(next)) => left.push(next),
                Some(Object::Array(list)) => {
                    let next: Vec<Dict<'a>> = list.iter::<Object<'a>>().take(MAX_ACTIONS).filter_map(Object::into_dict).collect();
                    left.extend(next.into_iter().rev());
                }
                _ => {}
            }
            let flags = number(&action, "Flags").unwrap_or(0.0) as i64;
            match &name(&action, "S")[..] {
                b"JavaScript" => {
                    let value = item.map_or(String::new(), |i| self.runner.world.items[i].value.clone());
                    if self.run(action_script(&action), Event::new(event, item, value)) {
                        self.after_script(update, item);
                    }
                }
                b"ResetForm" => {
                    let items = self.chosen_items(&action, flags);
                    self.reset_items(update, items);
                }
                b"Hide" => {
                    let hide = action.get::<bool>("H").unwrap_or(true);
                    for i in self.action_items(&action, "T").unwrap_or_default() {
                        let it = &mut self.runner.world.items[i];
                        (it.display, it.redrawn) = (u8::from(hide), true);
                    }
                    self.carry_out(update);
                }
                b"SubmitForm" => {
                    let format = match flags {
                        f if f & 256 != 0 => SubmitFormat::Pdf,
                        f if f & 32 != 0 => SubmitFormat::Xfdf,
                        f if f & 4 != 0 => SubmitFormat::Html,
                        _ => SubmitFormat::Fdf,
                    };
                    let fields = self.chosen_items(&action, flags).into_iter().map(|i| self.runner.world.items[i].name.clone()).collect();
                    self.runner.world.ask(Request::Submit(Submit { url: address(&action), format, fields, empty: flags & 2 != 0 }));
                }
                b"Named" => match &name(&action, "N")[..] {
                    b"Print" => self.runner.world.ask(Request::Print),
                    b"FirstPage" => self.runner.world.ask(Request::Page(0)),
                    b"LastPage" => self.runner.world.ask(Request::Page(self.pdf.pages().len().saturating_sub(1))),
                    _ => {}
                },
                b"GoTo" => {
                    if let Some(page) = action.get::<Object<'a>>("D").and_then(|d| page_of(self.pdf, d)) {
                        self.runner.world.ask(Request::Page(page));
                    }
                }
                b"URI" => {
                    if let Some(s) = action.get::<PdfString<'a>>("URI") {
                        self.runner.world.ask(Request::Open(plain(s.as_bytes().to_vec())));
                    }
                }
                _ => {}
            }
        }
    }

    /// Runs what the document has for the moment it is opened.
    pub fn open(&mut self, update: &mut Update<'a>) {
        if !self.runner.world.library.is_empty() && self.run(Some(String::new()), Event::new("Open", None, String::new())) {
            self.after_script(update, None);
        }
        // It can be a place too, and other kinds of action are for whoever shows the pages.
        let first = root(self.pdf).get::<Object<'a>>("OpenAction").and_then(Object::into_dict);
        if let Some(first) = first.filter(|a| name(a, "S") == b"JavaScript") {
            self.run_actions(update, first, "Open", None);
        }
    }

    /// Does what widget `k` has for the mouse going down on it, or for letting go of it.
    fn click(&mut self, update: &mut Update<'a>, k: usize, down: bool) {
        let a = self.all[k].dict.clone();
        let own = a.get::<Dict<'a>>("A").filter(|_| !down);
        let (event, trigger) = if down { ("Mouse Down", "D") } else { ("Mouse Up", "U") };
        for action in own.into_iter().chain(trigger_action(&a, trigger)) {
            self.run_actions(update, action, event, Some(self.item_of[k]));
        }
    }

    pub fn press(&mut self, update: &mut Update<'a>, id: FieldId) -> Option<()> {
        let k = self.all.iter().position(|w| id.0 != 0 && w.num == id.0)?;
        self.click(update, k, true);
        self.click(update, k, false);
        Some(())
    }

    pub fn reset(&mut self, update: &mut Update<'a>) {
        let all = (0..self.first.len()).filter(|&i| self.runner.world.items[i].holds()).collect();
        self.reset_items(update, all);
    }

    pub fn take_requests(&mut self) -> Vec<Request> { std::mem::take(&mut self.runner.world.requests) }

    pub fn take_messages(&mut self) -> Vec<String> { std::mem::take(&mut self.runner.world.messages) }

    /// The data for `submit`. `None` for the whole file.
    pub fn submission(&self, submit: &Submit) -> Option<Vec<u8>> {
        let world = &self.runner.world;
        let has = |it: &&Item| submit.empty || !(it.value.is_empty() || it.value == "Off");
        let items = submit.fields.iter().filter_map(|name| Some(&world.items[world.find(name)?])).filter(has);
        let mut out = vec![];
        let (before, xml, after) = match submit.format {
            SubmitFormat::Pdf => return None,
            SubmitFormat::Html => {
                for it in items {
                    if !out.is_empty() {
                        out.push(b'&');
                    }
                    put_escaped(&mut out, &it.name);
                    out.push(b'=');
                    put_escaped(&mut out, &it.value);
                }
                return Some(out);
            }
            SubmitFormat::Xfdf => (
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xfdf xmlns=\"http://ns.adobe.com/xfdf/\" xml:space=\"preserve\"><fields>",
                true,
                "</fields></xfdf>\n",
            ),
            SubmitFormat::Fdf => ("%FDF-1.2\n1 0 obj\n<</FDF<</Fields[", false, "]>>>>\nendobj\ntrailer\n<</Root 1 0 R>>\n%%EOF\n"),
        };
        let mut top = Branch::default();
        for it in items {
            // Parts that go deeper stay together.
            let last = it.name.splitn(MAX_PARTS, '.').fold(&mut top, |at, part| at.below(part));
            last.item = Some(it);
        }
        out.extend(before.as_bytes());
        put_branch(&mut out, &top, xml);
        out.extend(after.as_bytes());
        Some(out)
    }
}

/// Writes the colors of `it` where a field keeps its own, for programs that draw it again.
fn paint(entries: &mut Entries, pdf: &Pdf, a: &Dict<'_>, it: &Item) {
    let list = |c: &Vec<f64>| {
        let mut o = Ops::default();
        o.list(c);
        o.0
    };
    let colors: Entries =
        [("BG", &it.paint.fill), ("BC", &it.paint.line)].into_iter().filter_map(|(key, c)| Some((key, Some(list(c.as_ref()?))))).collect();
    if !colors.is_empty() {
        let mut mk = vec![];
        put_dict(&mut mk, a.get::<Dict<'_>>("MK").as_ref(), &colors, 0);
        set(entries, "MK", Some(mk));
    }
    let mut ink = Ops::default();
    if it.paint.ink.as_ref().is_some_and(|c| ink.color(c, true)) {
        let shared = || root(pdf).get::<Dict<'_>>("AcroForm").and_then(|f| text(&f, "DA"));
        let da = inherited(a, "DA").and_then(Object::into_string).map(|s| words(s.as_bytes())).or_else(shared).unwrap_or_default();
        let all = format!("{da} {}", String::from_utf8_lossy(&ink.0)).replace(|c| c < ' ', " ");
        let mut out = vec![];
        put_text(&mut out, all.trim_end());
        set(entries, "DA", Some(out));
    }
}

fn full_name(field: Dict<'_>) -> String {
    let mut names: Vec<String> = std::iter::successors(Some(field), |d| d.get::<Dict<'_>>("Parent")).take(32).filter_map(|d| text(&d, "T")).collect();
    names.retain(|n| !n.is_empty());
    names.reverse();
    names.join(".")
}

/// Where a submission goes, as the file has it.
fn address(action: &Dict<'_>) -> String {
    match action.get::<Object<'_>>("F") {
        Some(Object::String(s)) => plain(s.as_bytes().to_vec()),
        Some(Object::Dict(f)) => text(&f, "UF").filter(|s| !s.is_empty()).or_else(|| text(&f, "F")).unwrap_or_default(),
        _ => String::new(),
    }
}

/// The page that a destination leads to: an array, a dictionary with one, or a name for either.
fn page_of<'a>(pdf: &'a Pdf, mut to: Object<'a>) -> Option<usize> {
    let named = |wanted: &[u8]| {
        let top = root(pdf).get::<Dict<'a>>("Names").and_then(|d| d.get::<Dict<'a>>("Dests"));
        let mut found = tree(top, |key, v| (key.as_bytes() == wanted).then_some(v));
        found.truncate(1);
        found.pop().or_else(|| root(pdf).get::<Dict<'a>>("Dests")?.get::<Object<'a>>(wanted))
    };
    for _ in 0..4 {
        to = match to {
            Object::Array(list) => {
                let page = match list.raw_iter().next()? {
                    MaybeRef::Ref(r) => pdf.pages().iter().position(|p| p.raw().obj_id().is_some_and(|id| id.obj_number == r.obj_number))?,
                    // Meant for other files, but some use it for their own pages.
                    MaybeRef::NotRef(o) => o.into_number().map(|n| n.as_f64()).filter(|&n| n >= 0.0)? as usize,
                };
                return Some(page).filter(|&p| p < pdf.pages().len());
            }
            Object::Dict(d) => d.get::<Object<'a>>("D")?,
            Object::String(s) => named(s.as_bytes())?,
            Object::Name(n) => named(&n)?,
            _ => return None,
        };
    }
    None
}

/// The names of fields as a tree, one part of the name at each level.
#[derive(Default)]
struct Branch<'b> {
    part: &'b str,
    item: Option<&'b Item>,
    below: Vec<Branch<'b>>,
    /// Where each part is in `below`.
    places: HashMap<&'b str, usize>,
}

impl<'b> Branch<'b> {
    fn below(&mut self, part: &'b str) -> &mut Self {
        let next = self.below.len();
        let i = *self.places.entry(part).or_insert(next);
        if i == next {
            self.below.push(Branch { part, ..Branch::default() });
        }
        &mut self.below[i]
    }
}

fn put_xml(out: &mut Vec<u8>, s: &str) {
    for c in s.chars() {
        match c {
            '&' => out.extend(b"&amp;"),
            '<' => out.extend(b"&lt;"),
            '>' => out.extend(b"&gt;"),
            '"' => out.extend(b"&quot;"),
            _ if c >= ' ' || c == '\n' || c == '\t' => out.extend(c.encode_utf8(&mut [0; 4]).as_bytes()),
            _ => {}
        }
    }
}

fn put_escaped(out: &mut Vec<u8>, s: &str) {
    for c in s.bytes() {
        match c {
            b'-' | b'_' | b'.' | b'*' => out.push(c),
            _ if c.is_ascii_alphanumeric() => out.push(c),
            b' ' => out.push(b'+'),
            b'\n' => out.extend(b"%0D%0A"),
            _ => {
                out.push(b'%');
                out.extend(format!("{c:02X}").bytes());
            }
        }
    }
}

fn put_branch(out: &mut Vec<u8>, at: &Branch<'_>, xml: bool) {
    for b in &at.below {
        if xml {
            out.extend(b"<field name=\"");
            put_xml(out, b.part);
            out.extend(b"\">");
        } else {
            out.extend(b"<</T");
            put_text(out, b.part);
        }
        match b.item {
            Some(it) if xml => {
                out.extend(b"<value>");
                put_xml(out, &it.value);
                out.extend(b"</value>");
            }
            Some(it) => {
                out.extend(b"/V");
                match it.kind {
                    FieldKind::Check | FieldKind::Radio => put_name(out, if it.value.is_empty() { "Off" } else { &it.value }.as_bytes()),
                    _ => put_text(out, &it.value),
                }
            }
            None => {}
        }
        if !b.below.is_empty() {
            out.extend(if xml { &b""[..] } else { b"/Kids[" });
            put_branch(out, b, xml);
            out.extend(if xml { &b""[..] } else { b"]" });
        }
        out.extend(if xml { &b"</field>"[..] } else { b">>" });
    }
}
