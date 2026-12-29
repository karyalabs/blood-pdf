//! The scripts of forms: what they see and may change, and what runs them. This is `script/` in Rust. The host copies fields in and
//! changes out, so a script never touches the document, a file or the network.
#![cfg_attr(not(feature = "scripts"), allow(dead_code))]
mod date;
mod helpers;
#[cfg(feature = "scripts")]
mod host;
#[cfg(feature = "scripts")]
mod lex;
#[cfg(feature = "scripts")]
mod library;
mod number;
#[cfg(feature = "scripts")]
mod parse;
mod plain;
#[cfg(feature = "scripts")]
mod regex;
#[cfg(feature = "scripts")]
mod run;
#[cfg(all(test, feature = "scripts"))]
mod tests;
#[cfg(feature = "scripts")]
mod value;

use crate::fields::{FieldKind, Request};
use std::collections::HashMap;

/// Colors of a field: none, or 0, 1, 3 or 4 components from 0 to 1, where 0 components are clear.
#[derive(Default, Clone)]
pub struct Paint {
    pub fill: Option<Vec<f64>>,
    pub ink: Option<Vec<f64>>,
    pub line: Option<Vec<f64>>,
}

/// One field. Several places on the pages that share a name are one.
pub struct Item {
    pub name: String,
    pub kind: FieldKind,
    /// The text, what a choice stores, or the state of a button.
    pub value: String,
    /// What a reset puts back.
    pub initial: String,
    /// For a choice, what it stores and what it shows.
    pub options: Vec<(String, String)>,
    /// For a check box or radio button, the states its places are on in.
    pub states: Vec<String>,
    pub read_only: bool,
    pub required: bool,
    pub multiline: bool,
    pub limit: usize,
    pub page: usize,
    pub label: String,
    /// 0 shown, 1 hidden, 2 shown but not printed, 3 printed but not shown.
    pub display: u8,
    pub paint: Paint,
    /// What it held before a script changed that, until the host looks.
    pub had: Option<String>,
    /// What else a script set.
    pub redrawn: bool,
    pub painted: bool,
    pub locked: bool,
}

impl Item {
    pub fn new(name: String, kind: FieldKind) -> Self {
        Self {
            name,
            kind,
            value: String::new(),
            initial: String::new(),
            options: vec![],
            states: vec![],
            read_only: false,
            required: false,
            multiline: false,
            limit: 0,
            page: 0,
            label: String::new(),
            display: 0,
            paint: Paint::default(),
            had: None,
            redrawn: false,
            painted: false,
            locked: false,
        }
    }

    /// Whether it holds something to reset or send.
    pub fn holds(&self) -> bool { !matches!(self.kind, FieldKind::Button | FieldKind::Signature) }
}

/// What happened. A script answers by changing `value` and `ok`.
#[derive(Clone)]
pub struct Event {
    /// `Keystroke`, `Validate`, `Calculate`, `Format`, `Mouse Up` or `Open`.
    pub name: &'static str,
    /// The field it happened to, and the one whose change led to it.
    pub target: Option<usize>,
    pub source: Option<usize>,
    pub value: String,
    /// What is typed in place of the characters from `from` to `to`, before the value is kept.
    pub change: String,
    pub from: usize,
    pub to: usize,
    pub commit: bool,
    pub ok: bool,
    /// Whether a format asks for red.
    pub red: bool,
}

impl Event {
    pub fn new(name: &'static str, target: Option<usize>, value: String) -> Self {
        Self { name, target, source: None, value, change: String::new(), from: 0, to: 0, commit: true, ok: true, red: false }
    }
}

/// A script may ask for this much in one go.
pub const MAX_REQUESTS: usize = 64;

pub struct World {
    pub items: Vec<Item>,
    by_name: HashMap<String, usize>,
    pub event: Event,
    pub requests: Vec<Request>,
    /// Milliseconds since 1970 on the reader's clock and in their time zone.
    pub now: f64,
    pub page_count: usize,
    pub page: usize,
    pub title: String,
    /// Scripts of the document, which bring functions for the others.
    pub library: Vec<String>,
    /// What went wrong in scripts, and what they print.
    pub messages: Vec<String>,
}

impl Default for World {
    fn default() -> Self {
        Self {
            items: vec![],
            by_name: HashMap::new(),
            event: Event::new("", None, String::new()),
            requests: vec![],
            now: 0.0,
            page_count: 1,
            page: 0,
            title: String::new(),
            library: vec![],
            messages: vec![],
        }
    }
}

impl World {
    /// Adds a field, or finds the one that has its name.
    pub fn add(&mut self, name: &str, item: impl FnOnce() -> Item) -> usize {
        if let Some(i) = self.find(name) {
            return i;
        }
        self.items.push(item());
        self.by_name.insert(name.to_owned(), self.items.len() - 1);
        self.items.len() - 1
    }

    pub fn ask(&mut self, r: Request) {
        if self.requests.len() < MAX_REQUESTS {
            self.requests.push(r);
        }
    }

    /// Notes a message for whoever writes the form.
    pub fn say(&mut self, s: &str) {
        if self.messages.len() < MAX_REQUESTS {
            self.messages.push(s.to_owned());
        }
    }

    pub fn find(&self, name: &str) -> Option<usize> { self.by_name.get(name).copied() }

    /// The fields called `name`, or those below it.
    pub fn under(&self, name: &str) -> Vec<usize> {
        if let Some(i) = self.find(name) {
            return vec![i];
        }
        let below = |n: &str| n.strip_prefix(name).is_some_and(|rest| rest.starts_with('.'));
        self.items.iter().enumerate().filter(|(_, it)| below(&it.name)).map(|(i, _)| i).collect()
    }

    /// Puts `value` in field `i`, as a script does.
    pub fn put(&mut self, i: usize, value: &str) {
        let it = &mut self.items[i];
        if it.value != value {
            let had = std::mem::replace(&mut it.value, value.to_owned());
            it.had.get_or_insert(had);
        }
    }

    fn target_name(&self) -> &str { self.event.target.and_then(|i| self.items.get(i)).map_or("", |it| &it.name) }

    /// Refuses the event's value and says why.
    fn refuse(&mut self, why: String) {
        self.event.ok = false;
        self.ask(Request::Alert(why));
    }
}

/// Runs scripts one after another, and keeps what they leave for each other.
#[derive(Default)]
pub struct Runner {
    pub world: World,
    #[cfg(feature = "scripts")]
    vm: Option<Box<value::Vm>>,
    /// How many scripts had to be stopped. After a few, none run any more.
    #[cfg(feature = "scripts")]
    stopped: u32,
}

impl Runner {
    /// Runs `source`, and tells whether it could be read at all.
    #[cfg(not(feature = "scripts"))]
    pub fn run(&mut self, source: &str) -> bool { plain::run(&mut self.world, source) }

    /// Runs `source`, and tells whether it could be read at all. Scripts of the document run first, once.
    #[cfg(feature = "scripts")]
    pub fn run(&mut self, source: &str) -> bool {
        // A script of the document may bring a function under a standard name.
        if self.vm.is_none() && self.world.library.is_empty() && plain::run(&mut self.world, source) {
            return true;
        }
        if self.stopped >= 3 {
            return false;
        }
        let mut vm = match self.vm.take().filter(|vm| !vm.is_full()) {
            Some(vm) => vm,
            None => self.start(),
        };
        let good = self.run_in(&mut vm, source);
        self.vm = Some(vm);
        good
    }

    #[cfg(feature = "scripts")]
    fn start(&mut self) -> Box<value::Vm> {
        let mut vm = Box::new(value::Vm::new());
        let event = std::mem::replace(&mut self.world.event, Event::new("Open", None, String::new()));
        let library = std::mem::take(&mut self.world.library);
        for source in &library {
            self.run_in(&mut vm, source);
        }
        self.world.library = library;
        self.world.event = event;
        vm
    }

    /// The interpreter holds the world while it runs.
    #[cfg(feature = "scripts")]
    fn run_in(&mut self, vm: &mut value::Vm, source: &str) -> bool {
        std::mem::swap(&mut vm.w, &mut self.world);
        let out = vm.run_source(source);
        std::mem::swap(&mut vm.w, &mut self.world);
        self.stopped += u32::from(out == value::Ran::Stopped);
        out != value::Ran::Unread
    }
}

/// What the standard functions in `source` make of `value` for show, and whether in red. `None` when it holds anything else.
pub fn formatted(source: &str, value: &str) -> Option<(String, bool)> {
    let mut w = World { event: Event::new("Format", None, value.to_owned()), ..World::default() };
    plain::run(&mut w, source).then_some((w.event.value, w.event.red))
}
