//! A small JavaScript interpreter for the scripts that call more than the standard functions: its values, and what objects hold. It knows
//! the language as forms use it: all of ES5 but getters and `with`, and `let`, `const`, arrows, templates and `for of` from later.
//!
//! Every step and every piece of memory counts against a limit, and a script that passes it stops. Nothing is freed one by one: the host
//! starts anew when much has piled up.
use super::World;
use super::date::date_text;
use super::library::{has_method, is_global_function, math_value};
use super::number::number_text;
use super::parse::{Code, Node};
use super::regex::Pattern;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::sync::Arc;

/// Steps one event may take, bytes it may use, and how deep calls and expressions may nest.
pub const MAX_STEPS: u64 = 3_000_000;
const MAX_BYTES: usize = 48 * 1024 * 1024;
pub const MAX_DEPTH: u32 = 240;
/// The most text one value turns into.
pub const MAX_TEXT: usize = 8 * 1024 * 1024;
/// How many objects may be above one another.
const ABOVE: usize = 64;

#[derive(Clone, Copy)]
pub enum Val {
    Undef,
    Null,
    Bool(bool),
    Num(f64),
    /// These two are places in `Vm::strs` and `Vm::objs`.
    Str(u32),
    Obj(u32),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Plain,
    Array,
    Func,
    Native,
    Date,
    Regex,
    Error,
    Field,
    Doc,
    App,
    Event,
    Util,
    Console,
    Math,
    Wrapped,
}

pub struct Obj {
    pub class: Class,
    /// 0 for none.
    pub proto: u32,
    pub props: Vec<(u32, Val)>,
    pub items: Vec<Val>,
    /// A time, or where a regular expression goes on.
    pub num: f64,
    /// A function's code, or the name of a native or a field, or a regular expression's text.
    pub code: u32,
    /// A function's scope, a regular expression's flags, or the kind of value whose method a native is.
    pub scope: u32,
    /// An arrow's `this`, or what is wrapped.
    pub held: Val,
}

impl Obj {
    pub fn new(class: Class, proto: u32) -> Self {
        Self { class, proto, props: vec![], items: vec![], num: 0.0, code: 0, scope: 0, held: Val::Undef }
    }
}

/// Why a script stopped. What was thrown is in `Vm::thrown`; a limit cannot be caught.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Thrown,
    Limit,
}

/// How a whole script went.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ran {
    Through,
    Unread,
    Stopped,
}

pub type Run<T> = Result<T, Stop>;

#[derive(Default)]
pub struct Scope {
    pub vars: Vec<(u32, Val)>,
    pub up: u32,
}

/// Objects 1 to 8 are what others are made after.
#[derive(Clone, Copy)]
pub enum Proto {
    Object = 1,
    Array,
    Function,
    String,
    Number,
    Date,
    Regex,
    Error,
}

pub const PROTOS: [(&str, char); 8] =
    [("Object", 'o'), ("Array", 'a'), ("Function", 'f'), ("String", 's'), ("Number", 'n'), ("Date", 'd'), ("RegExp", 'r'), ("Error", 'o')];

pub struct Vm {
    /// The host's side, while a script runs.
    pub w: World,
    pub names: Vec<Arc<str>>,
    atoms: HashMap<Arc<str>, u32>,
    pub strs: Vec<Arc<str>>,
    pub nodes: Vec<Node>,
    pub kids: Vec<u32>,
    pub codes: Vec<Code>,
    pub objs: Vec<Obj>,
    /// The first is the global one.
    pub scopes: Vec<Scope>,
    pub thrown: Val,
    pub steps: u64,
    pub bytes: usize,
    /// Everything since the interpreter started.
    pub total: usize,
    pub depth: u32,
    /// Scripts that were read before, by their text.
    pub known: HashMap<String, u32>,
    pub fields: HashMap<String, u32>,
    pub doc: u32,
    pub globals: HashMap<u32, Val>,
    pub patterns: Vec<Pattern>,
    pattern_of: HashMap<(u32, u32), usize>,
    pub seed: u64,
}

/// A number written in a script or in text. NaN when it is none.
pub fn js_number(s: &str) -> f64 {
    let t = s.trim();
    if let Some(hex) = t.strip_prefix("0x").or(t.strip_prefix("0X")).filter(|h| !h.is_empty()) {
        return hex.chars().try_fold(0.0, |v, c| Some(v * 16.0 + f64::from(c.to_digit(16)?))).unwrap_or(f64::NAN);
    }
    match t {
        "" => 0.0,
        "Infinity" | "+Infinity" => f64::INFINITY,
        "-Infinity" => f64::NEG_INFINITY,
        _ if number_end(t) == t.len() => t.parse().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}

/// How much of the start of `t` is a decimal number.
pub fn number_end(t: &str) -> usize {
    let t = t.as_bytes();
    let run = |from: usize| from + t[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let sign = |at: usize| at + usize::from(matches!(t.get(at), Some(b'-' | b'+')));
    let from = sign(0);
    let mut i = run(from);
    let mut digits = i - from;
    if t.get(i) == Some(&b'.') {
        let end = run(i + 1);
        digits += end - i - 1;
        i = end;
    }
    if digits == 0 {
        return 0;
    }
    if matches!(t.get(i), Some(b'e' | b'E')) {
        let k = sign(i + 1);
        let end = run(k);
        i = if end > k { end } else { i };
    }
    i
}

/// Text that is a place in a list.
pub fn index_of(s: &str) -> Option<usize> {
    let good = s.len() <= 9 && s.bytes().all(|c| c.is_ascii_digit()) && (s.len() == 1 || !s.starts_with('0'));
    if good { s.parse().ok() } else { None }
}

/// A number that is a place in a list.
fn place(key: Val) -> Option<usize> {
    match key {
        Val::Num(n) if (0.0..1e9).contains(&n) && n == n.trunc() => Some(n as usize),
        _ => None,
    }
}

impl Vm {
    pub fn new() -> Self {
        let mut vm = Self {
            w: World::default(),
            names: vec![],
            atoms: HashMap::new(),
            strs: vec![],
            nodes: vec![Node::Nothing],
            kids: vec![],
            codes: vec![],
            objs: vec![Obj::new(Class::Plain, 0)],
            scopes: vec![Scope::default()],
            thrown: Val::Undef,
            steps: 0,
            bytes: 0,
            total: 0,
            depth: 0,
            known: HashMap::new(),
            fields: HashMap::new(),
            doc: 0,
            globals: HashMap::new(),
            patterns: vec![],
            pattern_of: HashMap::new(),
            seed: 20_261_225,
        };
        vm.atom("");
        // Far below any limit.
        let _ = vm.fill_globals();
        vm
    }

    /// Whether so much has piled up that it is better to start anew.
    pub fn is_full(&self) -> bool { self.total > MAX_BYTES * 2 }

    pub fn atom(&mut self, s: &str) -> u32 {
        if let Some(&n) = self.atoms.get(s) {
            return n;
        }
        let name: Arc<str> = s.into();
        self.names.push(name.clone());
        self.atoms.insert(name, self.names.len() as u32 - 1);
        self.names.len() as u32 - 1
    }

    pub fn name(&self, n: u32) -> Arc<str> { self.names[n as usize].clone() }

    pub fn charge(&mut self, bytes: usize) -> Run<()> {
        self.bytes += bytes;
        self.total += bytes;
        if self.bytes > MAX_BYTES { Err(Stop::Limit) } else { Ok(()) }
    }

    /// Counts `n` steps.
    pub fn tick(&mut self, n: usize) -> Run<()> {
        self.steps += n as u64;
        if self.steps > MAX_STEPS { Err(Stop::Limit) } else { Ok(()) }
    }

    pub fn new_str(&mut self, s: impl Into<Arc<str>>) -> Run<Val> {
        let s = s.into();
        self.charge(s.len() + 24)?;
        self.strs.push(s);
        Ok(Val::Str(self.strs.len() as u32 - 1))
    }

    pub fn add_obj(&mut self, o: Obj) -> Run<u32> {
        self.charge(128 + o.items.len() * 16)?;
        self.objs.push(o);
        Ok(self.objs.len() as u32 - 1)
    }

    pub fn new_plain(&mut self) -> Run<u32> { self.add_obj(Obj::new(Class::Plain, Proto::Object as u32)) }

    pub fn new_array(&mut self, items: Vec<Val>) -> Run<Val> {
        self.add_obj(Obj { items, ..Obj::new(Class::Array, Proto::Array as u32) }).map(Val::Obj)
    }

    /// The native function `name`, a method of values of kind `k`, or a global one when that is 0.
    pub fn native(&mut self, k: char, name: &str) -> Run<Val> {
        let code = self.atom(name);
        self.add_obj(Obj { code, scope: k.into(), ..Obj::new(Class::Native, Proto::Function as u32) }).map(Val::Obj)
    }

    pub fn new_error(&mut self, kind: &str, message: &str) -> Run<Val> {
        let (k, m) = (self.new_str(kind)?, self.new_str(message)?);
        let props = vec![(self.atom("name"), k), (self.atom("message"), m)];
        self.add_obj(Obj { props, ..Obj::new(Class::Error, Proto::Error as u32) }).map(Val::Obj)
    }

    /// Throws an error of the given kind.
    pub fn raise<T>(&mut self, kind: &str, message: &str) -> Run<T> {
        self.thrown = self.new_error(kind, message)?;
        Err(Stop::Thrown)
    }

    pub fn class(&self, v: Val) -> Option<Class> { if let Val::Obj(o) = v { Some(self.objs[o as usize].class) } else { None } }

    /// The items of a list.
    pub fn list(&self, v: Val) -> Option<&Vec<Val>> {
        match v {
            Val::Obj(o) if self.objs[o as usize].class == Class::Array => Some(&self.objs[o as usize].items),
            _ => None,
        }
    }

    fn plain_number(&mut self, v: Val) -> Run<f64> {
        Ok(match v {
            Val::Undef | Val::Obj(_) => f64::NAN,
            Val::Null => 0.0,
            Val::Bool(b) => f64::from(u8::from(b)),
            Val::Num(n) => n,
            Val::Str(s) => {
                let s = self.strs[s as usize].clone();
                self.tick(s.len() / 16)?;
                js_number(&s)
            }
        })
    }

    pub fn number_of(&mut self, v: Val) -> Run<f64> {
        match v {
            Val::Num(n) => Ok(n),
            Val::Obj(o) if self.objs[o as usize].class == Class::Date => Ok(self.objs[o as usize].num),
            _ => {
                let p = self.primitive(v)?;
                self.plain_number(p)
            }
        }
    }

    /// Runs a script's own `valueOf` or `toString`, or takes what an object stands for.
    pub fn primitive(&mut self, v: Val) -> Run<Val> {
        let Val::Obj(o) = v else { return Ok(v) };
        if self.objs[o as usize].class == Class::Wrapped {
            return Ok(self.objs[o as usize].held);
        }
        for key in ["valueOf", "toString"] {
            let name = self.atom(key);
            if let Some(f) = self.own_value(v, name).filter(|&f| self.class(f) == Some(Class::Func)) {
                let out = self.call_value(f, v, &[])?;
                if !matches!(out, Val::Obj(_)) {
                    return Ok(out);
                }
            }
        }
        let s = self.to_text(v);
        self.new_str(s)
    }

    pub fn text_of(&mut self, v: Val) -> Run<Arc<str>> {
        let s: Arc<str> = match self.primitive(v)? {
            Val::Str(s) => self.strs[s as usize].clone(),
            p => self.to_text(p).into(),
        };
        // Nearly every caller reads or copies it.
        self.tick(s.len() / 32)?;
        Ok(s)
    }

    /// `v` as text, without running anything.
    pub fn to_text(&self, v: Val) -> String {
        let mut out = String::new();
        self.put_val(v, 0, &mut out);
        out
    }

    fn put_val(&self, v: Val, depth: u32, out: &mut String) {
        let o = match v {
            Val::Undef => return out.push_str("undefined"),
            Val::Null => return out.push_str("null"),
            Val::Bool(b) => return out.push_str(if b { "true" } else { "false" }),
            Val::Num(n) => return out.push_str(&number_text(n)),
            Val::Str(s) => return out.push_str(&self.strs[s as usize]),
            Val::Obj(o) => &self.objs[o as usize],
        };
        match o.class {
            Class::Array if depth < 8 => {
                for (i, &item) in o.items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    if out.len() > MAX_TEXT {
                        return;
                    }
                    if !matches!(item, Val::Undef | Val::Null) {
                        self.put_val(item, depth + 1, out);
                    }
                }
            }
            Class::Array => {}
            Class::Date if o.num.is_nan() => out.push_str("Invalid Date"),
            Class::Date => out.push_str(&date_text("ddd mmm dd yyyy HH:MM:ss", o.num)),
            Class::Error if depth < 8 => {
                self.put_val(self.prop(o, "name"), depth + 1, out);
                out.push_str(": ");
                self.put_val(self.prop(o, "message"), depth + 1, out);
            }
            Class::Regex => {
                let _ = write!(out, "/{}/{}", self.names[o.code as usize], self.names[o.scope as usize]);
            }
            Class::Func | Class::Native => out.push_str("function () {}"),
            Class::Wrapped => self.put_val(o.held, depth + 1, out),
            Class::Field => out.push_str("[object Field]"),
            Class::Doc => out.push_str("[object Doc]"),
            _ => out.push_str("[object Object]"),
        }
    }

    /// The property `key` that `o` itself has, by its text.
    pub fn prop(&self, o: &Obj, key: &str) -> Val { o.props.iter().find(|p| &*self.names[p.0 as usize] == key).map_or(Val::Undef, |p| p.1) }

    /// What a script put on `on` or on what it is made after.
    pub fn own_value(&mut self, on: Val, name: u32) -> Option<Val> {
        let mut at = match on {
            Val::Obj(o) => o,
            Val::Str(_) => Proto::String as u32,
            Val::Num(_) => Proto::Number as u32,
            _ => return None,
        };
        for _ in 0..ABOVE {
            let o = &self.objs[at as usize];
            self.steps += o.props.len() as u64 / 8;
            if let Some(p) = o.props.iter().find(|p| p.0 == name) {
                return Some(p.1);
            }
            at = o.proto;
            if at == 0 {
                break;
            }
        }
        None
    }

    pub fn set_prop(&mut self, o: u32, name: u32, v: Val) -> Run<()> {
        self.tick(self.objs[o as usize].props.len() / 8)?;
        if let Some(p) = self.objs[o as usize].props.iter_mut().find(|p| p.0 == name) {
            p.1 = v;
            return Ok(());
        }
        self.charge(32)?;
        self.objs[o as usize].props.push((name, v));
        Ok(())
    }

    pub fn remove_own(&mut self, on: Val, name: u32) {
        let Val::Obj(o) = on else { return };
        let o = &mut self.objs[o as usize];
        if let Some(i) = o.props.iter().position(|p| p.0 == name) {
            o.props.remove(i);
        } else if let Some(item) = index_of(&self.names[name as usize]).filter(|_| o.class == Class::Array).and_then(|i| o.items.get_mut(i)) {
            *item = Val::Undef;
        }
    }

    pub fn keys_of(&mut self, v: Val) -> Run<Vec<Arc<str>>> {
        let mut out: Vec<Arc<str>> = vec![];
        let numbered = |n: usize| (0..n).map(|i| i.to_string().into());
        match v {
            Val::Str(s) => out.extend(numbered(self.strs[s as usize].chars().count())),
            Val::Obj(o) => {
                out.extend(numbered(self.objs[o as usize].items.len()));
                let (mut at, mut seen) = (o, HashSet::new());
                for _ in 0..ABOVE {
                    for p in &self.objs[at as usize].props {
                        let k = &self.names[p.0 as usize];
                        if &**k != "constructor" && seen.insert(p.0) {
                            out.push(k.clone());
                        }
                    }
                    at = self.objs[at as usize].proto;
                    if at <= Proto::Error as u32 {
                        break;
                    }
                }
            }
            _ => {}
        }
        self.tick(out.len() / 8)?;
        self.charge(out.len() * 16)?;
        Ok(out)
    }

    fn char_at(&mut self, s: u32, i: usize) -> Run<Option<char>> {
        let t = self.strs[s as usize].clone();
        self.tick(i.min(t.len()) / 16)?;
        Ok(t.chars().nth(i))
    }

    /// Which set of methods a value has.
    pub fn kind(&self, v: Val) -> char {
        let o = match v {
            Val::Str(_) => return 's',
            Val::Num(_) | Val::Bool(_) => return 'n',
            Val::Undef | Val::Null => return '-',
            Val::Obj(o) => o,
        };
        match self.objs[o as usize].class {
            Class::Plain if (1..=PROTOS.len()).contains(&(o as usize)) => PROTOS[o as usize - 1].1,
            Class::Plain | Class::Error => 'o',
            Class::Array => 'a',
            Class::Func | Class::Native => 'f',
            Class::Date => 'd',
            Class::Regex => 'r',
            Class::Field => 'F',
            Class::Doc => 'D',
            Class::App => 'A',
            Class::Util => 'U',
            Class::Console => 'C',
            Class::Event => 'E',
            Class::Math => 'M',
            Class::Wrapped if matches!(self.objs[o as usize].held, Val::Str(_)) => 's',
            Class::Wrapped => 'n',
        }
    }

    fn of_nothing<T>(&mut self, on: Val, name: u32) -> Run<T> {
        let what = format!("{} of {}", self.names[name as usize], self.to_text(on));
        self.raise("TypeError", &what)
    }

    pub fn get_member(&mut self, on: Val, name: u32) -> Run<Val> {
        if matches!(on, Val::Undef | Val::Null) {
            return self.of_nothing(on, name);
        }
        if let Some(v) = self.own_value(on, name) {
            return Ok(v);
        }
        let s = self.name(name);
        let inside = if let Val::Obj(o) = on { self.objs[o as usize].held } else { on };
        if let (Val::Str(t), 's') = (inside, self.kind(on)) {
            if &*s == "length" {
                let t = self.strs[t as usize].clone();
                self.tick(t.len() / 64)?;
                return Ok(Val::Num(t.chars().count() as f64));
            }
            if let Some(i) = index_of(&s) {
                return self.char_at(t, i)?.map_or(Ok(Val::Undef), |c| self.new_str(c.to_string()));
            }
        }
        if let Val::Obj(id) = on {
            let o = &self.objs[id as usize];
            let found = match o.class {
                Class::Array if &*s == "length" => Some(Val::Num(o.items.len() as f64)),
                Class::Array => index_of(&s).map(|i| o.items.get(i).copied().unwrap_or(Val::Undef)),
                Class::Func | Class::Native => self.function_value(id, &s)?,
                Class::Regex => match &*s {
                    "source" => Some(self.new_str(self.name(o.code))?),
                    "global" => Some(Val::Bool(self.names[o.scope as usize].contains('g'))),
                    "lastIndex" => Some(Val::Num(o.num)),
                    _ => None,
                },
                Class::Math => math_value(&s).map(Val::Num),
                Class::Field | Class::Doc | Class::App | Class::Event => self.host_value(id, &s)?,
                _ => None,
            };
            if let Some(v) = found {
                return Ok(v);
            }
        }
        let k = self.kind(on);
        if has_method(k, &s) { self.native(k, &s) } else { Ok(Val::Undef) }
    }

    pub fn get_at(&mut self, on: Val, key: Val) -> Run<Val> {
        if let Some(i) = place(key) {
            if let Some(items) = self.list(on) {
                return Ok(items.get(i).copied().unwrap_or(Val::Undef));
            }
            if let Val::Str(s) = on {
                return self.char_at(s, i)?.map_or(Ok(Val::Undef), |c| self.new_str(c.to_string()));
            }
        }
        let name = self.key(key)?;
        self.get_member(on, name)
    }

    /// The name that `key` stands for between brackets.
    pub fn key(&mut self, key: Val) -> Run<u32> {
        let s = self.text_of(key)?;
        self.charge(s.len())?;
        Ok(self.atom(&s))
    }

    fn set_item(&mut self, o: u32, i: usize, v: Val) -> Run<()> {
        let n = self.objs[o as usize].items.len();
        if i >= n {
            if i > n + 1_000_000 {
                return Err(Stop::Limit);
            }
            self.charge((i + 1 - n) * 16)?;
            self.objs[o as usize].items.resize(i + 1, Val::Undef);
        }
        self.objs[o as usize].items[i] = v;
        Ok(())
    }

    pub fn set_at(&mut self, on: Val, key: Val, v: Val) -> Run<()> {
        if let (Some(i), Val::Obj(o), Some(_)) = (place(key), on, self.list(on)) {
            return self.set_item(o, i, v);
        }
        let name = self.key(key)?;
        self.set_member(on, name, v)
    }

    pub fn set_member(&mut self, on: Val, name: u32, v: Val) -> Run<()> {
        let o = match on {
            Val::Undef | Val::Null => return self.of_nothing(on, name),
            Val::Obj(o) => o,
            _ => return Ok(()),
        };
        let s = self.name(name);
        let class = self.objs[o as usize].class;
        match class {
            Class::Array => {
                if let Some(i) = index_of(&s) {
                    return self.set_item(o, i, v);
                }
                if &*s == "length" {
                    let n = self.number_of(v)?;
                    if n >= 0.0 && n < self.objs[o as usize].items.len() as f64 {
                        self.objs[o as usize].items.truncate(n as usize);
                    } else if (1.0..=1e6).contains(&n) {
                        self.set_item(o, n as usize - 1, Val::Undef)?;
                    }
                    return Ok(());
                }
            }
            Class::Regex if &*s == "lastIndex" => {
                self.objs[o as usize].num = self.number_of(v)?;
                return Ok(());
            }
            Class::Doc => {
                return if self.set_doc(&s, v)? { Ok(()) } else { self.assign_name(0, name, v) };
            }
            Class::Field if self.set_field_value(o, &s, v)? => return Ok(()),
            Class::Event if self.set_event(&s, v)? => return Ok(()),
            _ => {}
        }
        self.set_prop(o, name, v)
    }

    fn function_value(&mut self, o: u32, s: &str) -> Run<Option<Val>> {
        let code = self.objs[o as usize].code;
        if self.objs[o as usize].class == Class::Func {
            return Ok(Some(match s {
                "prototype" => {
                    let p = self.new_plain()?;
                    let (key, back) = (self.atom("prototype"), self.atom("constructor"));
                    self.set_prop(p, back, Val::Obj(o))?;
                    self.set_prop(o, key, Val::Obj(p))?;
                    Val::Obj(p)
                }
                "length" => Val::Num(self.codes[code as usize].params.len() as f64),
                "name" => self.new_str(self.name(self.codes[code as usize].name))?,
                _ => return Ok(None),
            }));
        }
        let name = self.name(code);
        if self.objs[o as usize].scope != 0 {
            return Ok(None);
        }
        if s == "prototype" {
            return Ok(PROTOS.iter().position(|p| p.0 == &*name).map(|i| Val::Obj(i as u32 + 1)));
        }
        if &*name == "Number" {
            let v = match s {
                "MAX_VALUE" => f64::MAX,
                "MIN_VALUE" => 5e-324,
                "NaN" => f64::NAN,
                "POSITIVE_INFINITY" => f64::INFINITY,
                "NEGATIVE_INFINITY" => f64::NEG_INFINITY,
                "MAX_SAFE_INTEGER" => 9_007_199_254_740_991.0,
                "EPSILON" => f64::EPSILON,
                _ => 0.0,
            };
            if v != 0.0 {
                return Ok(Some(Val::Num(v)));
            }
        }
        let full = format!("{name}.{s}");
        if is_global_function(&full) { self.native('\0', &full).map(Some) } else { Ok(None) }
    }

    pub fn is_instance(&mut self, v: Val, f: Val) -> Run<bool> {
        let Val::Obj(o) = v else { return Ok(false) };
        if let Val::Obj(g) = f {
            let made_by = &self.objs[g as usize];
            if made_by.class == Class::Native {
                let kind = &*self.names[made_by.code as usize];
                if kind == "Object" {
                    return Ok(true);
                }
                if self.objs[o as usize].class == Class::Error {
                    return Ok(kind == "Error" || self.to_text(self.prop(&self.objs[o as usize], "name")) == kind);
                }
            }
        }
        let key = self.atom("prototype");
        let Val::Obj(proto) = self.get_member(f, key)? else { return Ok(false) };
        let above = std::iter::successors(Some(self.objs[o as usize].proto), |&at| Some(self.objs[at as usize].proto));
        Ok(above.take_while(|&at| at != 0).take(ABOVE).any(|at| at == proto))
    }

    pub fn new_regex(&mut self, source: &str, flags: &str) -> Run<Val> {
        let key = (self.atom(source), self.atom(flags));
        let i = match self.pattern_of.get(&key) {
            Some(&i) => i,
            None => {
                self.tick(source.len())?;
                let Some(p) = Pattern::new(source, flags) else {
                    return self.raise("SyntaxError", &format!("a pattern that cannot be read: /{source}/"));
                };
                self.charge(p.size() + source.len())?;
                self.patterns.push(p);
                self.pattern_of.insert(key, self.patterns.len() - 1);
                self.patterns.len() - 1
            }
        };
        let items = vec![Val::Num(i as f64)];
        self.add_obj(Obj { code: key.0, scope: key.1, items, ..Obj::new(Class::Regex, Proto::Regex as u32) }).map(Val::Obj)
    }

    pub fn truthy(&self, v: Val) -> bool {
        match v {
            Val::Undef | Val::Null => false,
            Val::Bool(b) => b,
            Val::Num(n) => n != 0.0 && !n.is_nan(),
            Val::Str(s) => !self.strs[s as usize].is_empty(),
            Val::Obj(_) => true,
        }
    }

    pub fn same(&mut self, x: Val, y: Val) -> bool {
        match (x, y) {
            (Val::Undef, Val::Undef) | (Val::Null, Val::Null) => true,
            (Val::Bool(a), Val::Bool(b)) => a == b,
            (Val::Num(a), Val::Num(b)) => a == b,
            (Val::Str(a), Val::Str(b)) => {
                let (s, t) = (&self.strs[a as usize], &self.strs[b as usize]);
                self.steps += s.len().min(t.len()) as u64 / 64;
                a == b || s == t
            }
            (Val::Obj(a), Val::Obj(b)) => a == b,
            _ => false,
        }
    }

    pub fn loose(&mut self, x: Val, y: Val) -> Run<bool> {
        let nothing = |v| matches!(v, Val::Undef | Val::Null);
        if nothing(x) || nothing(y) {
            return Ok(nothing(x) && nothing(y));
        }
        if matches!((x, y), (Val::Obj(_), Val::Obj(_)) | (Val::Str(_), Val::Str(_))) {
            return Ok(self.same(x, y));
        }
        let (a, b) = (self.primitive(x)?, self.primitive(y)?);
        if matches!((a, b), (Val::Str(_), Val::Str(_))) {
            return Ok(self.same(a, b));
        }
        Ok(self.plain_number(a)? == self.plain_number(b)?)
    }
}
