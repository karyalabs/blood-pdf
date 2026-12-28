//! The functions that the language itself brings.
use super::date::{date_in, date_text, moment_of, time_of};
use super::host::has_host_method;
use super::lex::BadScript;
use super::number::{exact_text, fixed_text, grouped_text, loose_number, number_text};
use super::parse::parse;
use super::regex::Groups;
use super::run::power;
use super::value::*;
use std::sync::Arc;

pub fn is_global_function(s: &str) -> bool {
    matches!(
        s,
        "parseInt"
            | "parseFloat"
            | "isNaN"
            | "isFinite"
            | "String"
            | "Number"
            | "Boolean"
            | "Array"
            | "Object"
            | "Function"
            | "Date"
            | "RegExp"
            | "Error"
            | "TypeError"
            | "RangeError"
            | "SyntaxError"
            | "eval"
            | "escape"
            | "unescape"
            | "encodeURIComponent"
            | "decodeURIComponent"
            | "encodeURI"
            | "decodeURI"
            | "Array.isArray"
            | "Object.keys"
            | "String.fromCharCode"
            | "Date.now"
            | "Date.UTC"
            | "Date.parse"
            | "Number.isNaN"
            | "Number.isFinite"
            | "Number.isInteger"
            | "Number.parseFloat"
            | "Number.parseInt"
    )
}

/// Whether values of kind `k` have method `s`.
pub fn has_method(k: char, s: &str) -> bool {
    match k {
        's' => matches!(
            s,
            "charAt"
                | "charCodeAt"
                | "indexOf"
                | "lastIndexOf"
                | "includes"
                | "startsWith"
                | "endsWith"
                | "slice"
                | "substring"
                | "substr"
                | "toUpperCase"
                | "toLowerCase"
                | "toLocaleUpperCase"
                | "toLocaleLowerCase"
                | "trim"
                | "trimStart"
                | "trimEnd"
                | "split"
                | "replace"
                | "replaceAll"
                | "match"
                | "search"
                | "concat"
                | "repeat"
                | "padStart"
                | "padEnd"
                | "toString"
                | "valueOf"
                | "localeCompare"
        ),
        'a' => matches!(
            s,
            "push"
                | "pop"
                | "shift"
                | "unshift"
                | "slice"
                | "splice"
                | "concat"
                | "join"
                | "reverse"
                | "sort"
                | "indexOf"
                | "lastIndexOf"
                | "includes"
                | "forEach"
                | "map"
                | "filter"
                | "some"
                | "every"
                | "reduce"
                | "find"
                | "findIndex"
                | "fill"
                | "toString"
                | "hasOwnProperty"
        ),
        'n' => matches!(s, "toFixed" | "toString" | "toPrecision" | "valueOf" | "toLocaleString"),
        'f' => matches!(s, "call" | "apply" | "bind" | "toString"),
        'r' => matches!(s, "test" | "exec" | "toString"),
        'd' => {
            ((s.starts_with("get") || s.starts_with("set")) && s.len() > 6)
                || matches!(
                    s,
                    "getDay"
                        | "valueOf"
                        | "toString"
                        | "toDateString"
                        | "toLocaleDateString"
                        | "toLocaleTimeString"
                        | "toLocaleString"
                        | "toISOString"
                        | "toTimeString"
                )
        }
        'o' => matches!(s, "hasOwnProperty" | "toString" | "valueOf"),
        'M' => matches!(
            s,
            "abs"
                | "ceil"
                | "floor"
                | "round"
                | "trunc"
                | "sqrt"
                | "cbrt"
                | "sin"
                | "cos"
                | "tan"
                | "asin"
                | "acos"
                | "atan"
                | "atan2"
                | "exp"
                | "log"
                | "log10"
                | "log2"
                | "pow"
                | "min"
                | "max"
                | "random"
                | "sign"
                | "hypot"
        ),
        _ => has_host_method(k, s),
    }
}

pub fn math_value(s: &str) -> Option<f64> {
    use std::f64::consts::*;
    Some(match s {
        "PI" => PI,
        "E" => E,
        "LN2" => LN_2,
        "LN10" => LN_10,
        "LOG2E" => LOG2_E,
        "LOG10E" => LOG10_E,
        "SQRT2" => SQRT_2,
        "SQRT1_2" => FRAC_1_SQRT_2,
        _ => return None,
    })
}

pub fn arg(args: &[Val], i: usize) -> Val { args.get(i).copied().unwrap_or(Val::Undef) }

/// A place given by a script: from the end when below 0.
fn place_in(v: f64, n: usize) -> usize { if v < 0.0 { n.saturating_sub(-v as usize) } else { (v as usize).min(n) } }

fn find(s: &[char], what: &[char], from: usize) -> Option<usize> {
    if what.is_empty() {
        return Some(from);
    }
    s.get(from..)?.windows(what.len()).position(|w| w == what).map(|i| from + i)
}

/// Writes what takes a match's place, where `$1` is a group and `$&` the match.
fn put_replacement(out: &mut String, with: &str, s: &[char], m: &Groups) {
    let mut rest = with;
    while let Some(i) = rest.find('$') {
        // The caller stops the script for it.
        if out.len() > MAX_TEXT {
            return;
        }
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        let digits = |n: usize| rest.get(..n).filter(|d| d.bytes().all(|c| c.is_ascii_digit())).and_then(|d| d.parse::<usize>().ok());
        let group = |n: usize| digits(n).filter(|g| (1..m.len()).contains(g)).map(|g| (g, n));
        if rest.starts_with('$') {
            out.push('$');
            rest = &rest[1..];
        } else if let Some((g, n)) = group(2).or(group(1)).or(rest.starts_with('&').then_some((0, 1))) {
            if let Some((a, b)) = m[g] {
                out.extend(&s[a..b]);
            }
            rest = &rest[n..];
        } else {
            out.push('$');
        }
    }
    out.push_str(rest);
}

/// The number at the start of `s` in `base`, which 0 leaves open.
fn parse_int(s: &str, base: f64) -> f64 {
    let t = s.trim();
    let digits = t.strip_prefix(['-', '+']).unwrap_or(t);
    let hex = digits.strip_prefix("0x").or(digits.strip_prefix("0X")).filter(|_| base == 0.0 || base == 16.0);
    let base = if hex.is_some() {
        16
    } else if (2.0..=36.0).contains(&base) {
        base as u32
    } else { 10 };
    let mut all = hex.unwrap_or(digits).chars().map_while(|c| c.to_digit(base)).peekable();
    if all.peek().is_none() {
        return f64::NAN;
    }
    let v = all.fold(0.0, |v, d| v * f64::from(base) + f64::from(d));
    if t.starts_with('-') { -v } else { v }
}

/// A date in text, as scripts write them.
fn read_date(s: &str, now: f64) -> f64 {
    let iso = s.as_bytes().get(4) == Some(&b'-') && s.len() >= 10;
    let (pattern, text) =
        if iso { ("yyyy-mm-dd HH:MM:ss", s.split('.').next().unwrap_or(s).get(..19).unwrap_or(s)) } else { ("m/d/yyyy HH:MM:ss", s) };
    date_in(pattern, text, now).unwrap_or(f64::NAN)
}

impl Vm {
    pub fn fill_globals(&mut self) -> Run<()> {
        for i in 0..PROTOS.len() {
            self.add_obj(Obj::new(Class::Plain, u32::from(i > 0)))?;
        }
        let all = [
            (Class::Doc, "this"),
            (Class::Event, "event"),
            (Class::App, "app"),
            (Class::Util, "util"),
            (Class::Console, "console"),
            (Class::Math, "Math"),
            (Class::Plain, "global"),
            (Class::Plain, "color"),
        ];
        let mut last = 0;
        for (class, name) in all {
            last = self.add_obj(Obj::new(class, Proto::Object as u32))?;
            if class == Class::Doc {
                self.doc = last;
            }
            let key = self.atom(name);
            self.globals.insert(key, Val::Obj(last));
        }
        for (name, v) in [("undefined", Val::Undef), ("NaN", Val::Num(f64::NAN)), ("Infinity", Val::Num(f64::INFINITY))] {
            let key = self.atom(name);
            self.globals.insert(key, v);
        }
        let colors: [(&str, &[f64]); 12] = [
            ("transparent", &[]),
            ("black", &[0.0]),
            ("white", &[1.0]),
            ("red", &[1.0, 0.0, 0.0]),
            ("green", &[0.0, 1.0, 0.0]),
            ("blue", &[0.0, 0.0, 1.0]),
            ("cyan", &[1.0, 0.0, 0.0, 0.0]),
            ("magenta", &[0.0, 1.0, 0.0, 0.0]),
            ("yellow", &[0.0, 0.0, 1.0, 0.0]),
            ("dkGray", &[0.25]),
            ("gray", &[0.5]),
            ("ltGray", &[0.75]),
        ];
        for (name, parts) in colors {
            let list = self.color_list(parts)?;
            let name = self.atom(name);
            self.set_prop(last, name, list)?;
        }
        Ok(())
    }

    pub fn num_arg(&mut self, args: &[Val], i: usize, other: f64) -> Run<f64> {
        match arg(args, i) {
            Val::Undef => Ok(other),
            v => self.number_of(v).map(|v| if v.is_nan() { 0.0 } else { v }),
        }
    }

    pub fn str_arg(&mut self, args: &[Val], i: usize) -> Run<Arc<str>> { self.text_of(arg(args, i)) }

    pub fn method(&mut self, k: char, s: &str, this: Val, args: &[Val]) -> Run<Val> {
        match k {
            's' => self.string_method(s, this, args),
            'a' => self.array_method(s, this, args),
            'n' => self.number_method(s, this, args),
            'd' => self.date_method(s, this, args),
            'r' => self.regex_method(s, this, args),
            'f' => match s {
                "toString" => self.new_str("function () {}"),
                "bind" => Ok(this),
                "apply" => {
                    self.tick(self.list(arg(args, 1)).map_or(0, |l| l.len() / 8))?;
                    let rest = self.list(arg(args, 1)).cloned().unwrap_or_default();
                    self.call_value(this, arg(args, 0), &rest)
                }
                _ => self.call_value(this, arg(args, 0), args.get(1..).unwrap_or(&[])),
            },
            'o' => match s {
                "valueOf" => Ok(this),
                "toString" => self.new_str(self.to_text(this)),
                _ => {
                    let name = self.str_arg(args, 0)?;
                    let Val::Obj(o) = this else { return Ok(Val::Bool(false)) };
                    Ok(Val::Bool(self.objs[o as usize].props.iter().any(|p| self.names[p.0 as usize] == name)))
                }
            },
            'M' => self.math(s, args).map(Val::Num),
            _ => self.host_method(k, s, this, args),
        }
    }

    fn math(&mut self, s: &str, args: &[Val]) -> Run<f64> {
        let all = args.iter().map(|&a| self.number_of(a)).collect::<Run<Vec<f64>>>()?;
        let v = all.first().copied().unwrap_or(f64::NAN);
        let y = all.get(1).copied().unwrap_or(f64::NAN);
        Ok(match s {
            "min" | "max" if all.iter().any(|v| v.is_nan()) => f64::NAN,
            "min" => all.iter().fold(f64::INFINITY, |a, &b| a.min(b)),
            "max" => all.iter().fold(f64::NEG_INFINITY, |a, &b| a.max(b)),
            "random" => {
                // Nothing in a form should depend on it, so any spread will do.
                self.seed = self.seed * 48271 % 2_147_483_647;
                self.seed as f64 / 2_147_483_647.0
            }
            "hypot" => all.iter().map(|v| v * v).sum::<f64>().sqrt(),
            "abs" => v.abs(),
            "ceil" => v.ceil(),
            "floor" => v.floor(),
            "round" => (v + 0.5).floor(),
            "trunc" => v.trunc(),
            "sqrt" => v.sqrt(),
            "cbrt" => v.cbrt(),
            "sin" => v.sin(),
            "cos" => v.cos(),
            "tan" => v.tan(),
            "asin" => v.asin(),
            "acos" => v.acos(),
            "atan" => v.atan(),
            "atan2" => v.atan2(y),
            "exp" => v.exp(),
            "log" => v.ln(),
            "log10" => v.log10(),
            "log2" => v.log2(),
            "pow" => power(v, y),
            _ if v == 0.0 || v.is_nan() => v,
            _ => v.signum(),
        })
    }

    fn string_method(&mut self, name: &str, this: Val, args: &[Val]) -> Run<Val> {
        let text = self.text_of(this)?;
        self.tick(text.len() / 8)?;
        match name {
            "toString" | "valueOf" => return self.new_str(text),
            "trim" => return self.new_str(text.trim()),
            "trimStart" => return self.new_str(text.trim_start()),
            "trimEnd" => return self.new_str(text.trim_end()),
            "concat" => {
                let mut out = text.to_string();
                for &a in args {
                    out += &*self.text_of(a)?;
                    if out.len() > MAX_TEXT {
                        return Err(Stop::Limit);
                    }
                }
                return self.new_str(out);
            }
            "localeCompare" => {
                let other = self.str_arg(args, 0)?;
                return Ok(Val::Num(f64::from(text.cmp(&other) as i8)));
            }
            "repeat" => {
                let n = self.num_arg(args, 0, 0.0)?;
                if n < 0.0 || n * text.len() as f64 > MAX_TEXT as f64 || n > 1e7 {
                    return Err(Stop::Limit);
                }
                return self.new_str(text.repeat(n as usize));
            }
            "split" => return self.split(&text, args),
            "replace" | "replaceAll" => return self.replace(&text, args, name == "replaceAll"),
            "toUpperCase" | "toLocaleUpperCase" => return self.new_str(text.to_uppercase()),
            "toLowerCase" | "toLocaleLowerCase" => return self.new_str(text.to_lowercase()),
            _ => {}
        }
        let s: Vec<char> = text.chars().collect();
        let n = s.len();
        match name {
            "match" => {
                let re = self.regex_arg(arg(args, 0))?;
                let p = self.pattern_index(re);
                if !self.patterns[p].global {
                    return self.regex_method("exec", Val::Obj(re), &[this]);
                }
                let (mut out, mut at) = (vec![], 0);
                while at <= n {
                    let Some((a, b)) = self.run_pattern(p, &s, at)?.and_then(|m| m[0]) else { break };
                    out.push(self.piece(&s[a..b])?);
                    at = if b == a { b + 1 } else { b };
                }
                if out.is_empty() { Ok(Val::Null) } else { self.new_array(out) }
            }
            "search" => {
                let re = self.regex_arg(arg(args, 0))?;
                let found = self.run_pattern(self.pattern_index(re), &s, 0)?.and_then(|m| m[0]);
                Ok(Val::Num(found.map_or(-1.0, |m| m.0 as f64)))
            }
            "charAt" => {
                let i = self.num_arg(args, 0, 0.0)?;
                let c = if i >= 0.0 { s.get(i as usize) } else { None };
                self.new_str(c.map_or(String::new(), char::to_string))
            }
            "charCodeAt" => {
                let i = self.num_arg(args, 0, 0.0)?;
                let c = if i >= 0.0 { s.get(i as usize) } else { None };
                Ok(Val::Num(c.map_or(f64::NAN, |&c| u32::from(c).into())))
            }
            "indexOf" | "includes" | "startsWith" | "endsWith" | "lastIndexOf" => {
                let what: Vec<char> = self.str_arg(args, 0)?.chars().collect();
                let end = matches!(name, "lastIndexOf" | "endsWith");
                let from = self.num_arg(args, 1, if end { n as f64 } else { 0.0 })?.clamp(0.0, n as f64) as usize;
                // Comparing goes on where the start is alike.
                self.tick(what.len().min(n) / 8)?;
                let at = match name {
                    "startsWith" => return Ok(Val::Bool(s[from..].starts_with(&what))),
                    "endsWith" => return Ok(Val::Bool(s[..from].ends_with(&what))),
                    "lastIndexOf" => (0..=from).rev().find(|&i| s[i..].starts_with(&what)),
                    _ => find(&s, &what, from),
                };
                Ok(if name == "includes" { Val::Bool(at.is_some()) } else { Val::Num(at.map_or(-1.0, |i| i as f64)) })
            }
            "slice" | "substring" | "substr" => {
                let a = self.num_arg(args, 0, 0.0)?;
                let b = self.num_arg(args, 1, n as f64)?;
                let (from, to) = match name {
                    "slice" => (place_in(a, n), place_in(b, n)),
                    "substr" => {
                        let from = place_in(a, n);
                        (from, from.saturating_add(b.max(0.0) as usize).min(n))
                    }
                    _ => {
                        let (a, b) = (place_in(a.max(0.0), n), place_in(b.max(0.0), n));
                        (a.min(b), a.max(b))
                    }
                };
                self.piece(s.get(from..to).unwrap_or(&[]))
            }
            _ => {
                // padStart and padEnd
                let want = self.num_arg(args, 0, 0.0)?;
                if want > 1e6 {
                    return Err(Stop::Limit);
                }
                let fill = if args.len() > 1 { self.str_arg(args, 1)? } else { " ".into() };
                let pad: String = fill.chars().cycle().take((want.max(0.0) as usize).saturating_sub(n)).collect();
                self.new_str(if name == "padStart" { pad + &text } else { text.to_string() + &pad })
            }
        }
    }

    fn piece(&mut self, s: &[char]) -> Run<Val> { self.new_str(s.iter().collect::<String>()) }

    fn regex_arg(&mut self, v: Val) -> Run<u32> {
        let made = if self.class(v) == Some(Class::Regex) {
            v
        } else {
            let s = if matches!(v, Val::Undef) { "".into() } else { self.text_of(v)? };
            self.new_regex(&s, "")?
        };
        if let Val::Obj(o) = made { Ok(o) } else { Err(Stop::Thrown) }
    }

    fn pattern_index(&self, re: u32) -> usize { if let Some(Val::Num(n)) = self.objs[re as usize].items.first() { *n as usize } else { 0 } }

    /// Runs a pattern, with its steps on the script's account.
    fn run_pattern(&mut self, p: usize, s: &[char], from: usize) -> Run<Option<Groups>> {
        let left = MAX_STEPS.saturating_sub(self.steps);
        let mut steps = left;
        let out = self.patterns[p].find(s, from, &mut steps);
        if steps == 0 {
            self.steps = MAX_STEPS + 1;
            return Err(Stop::Limit);
        }
        self.steps += (left - steps) / 4;
        Ok(out)
    }

    /// The groups of a match as values.
    fn group_values(&mut self, s: &[char], groups: &[Option<(usize, usize)>], out: &mut Vec<Val>) -> Run<()> {
        for g in groups {
            out.push(match *g {
                Some((a, b)) => self.piece(&s[a..b])?,
                None => Val::Undef,
            });
        }
        Ok(())
    }

    fn split(&mut self, text: &str, args: &[Val]) -> Run<Val> {
        if matches!(arg(args, 0), Val::Undef) {
            let all = self.new_str(text)?;
            return self.new_array(vec![all]);
        }
        let most = self.num_arg(args, 1, 1e9)?.max(0.0) as usize;
        let mut out = vec![];
        if self.class(args[0]) == Some(Class::Regex) {
            let s: Vec<char> = text.chars().collect();
            let re = self.regex_arg(args[0])?;
            let p = self.pattern_index(re);
            let (mut from, mut at) = (0, 0);
            while at < s.len() {
                let Some(m) = self.run_pattern(p, &s, at)? else { break };
                let Some((a, b)) = m[0].filter(|m| m.0 < s.len()) else { break };
                if b == a && a == from {
                    at += 1;
                    continue;
                }
                out.push(self.piece(&s[from..a])?);
                self.group_values(&s, &m[1..], &mut out)?;
                from = b;
                at = if b == a { b + 1 } else { b };
            }
            out.push(self.piece(&s[from..])?);
        } else {
            let what = self.str_arg(args, 0)?;
            if what.is_empty() {
                for c in text.chars().take(most) {
                    out.push(self.new_str(c.to_string())?);
                }
            } else {
                for part in text.split(&*what).take(most) {
                    out.push(self.new_str(part)?);
                }
            }
        }
        out.truncate(most);
        self.new_array(out)
    }

    fn replace(&mut self, text: &str, args: &[Val], all: bool) -> Run<Val> {
        let s: Vec<char> = text.chars().collect();
        let by = arg(args, 1);
        let run = matches!(by, Val::Obj(_));
        let with = if run { "".into() } else { self.text_of(by)? };
        let (mut out, mut from, mut at) = (String::new(), 0, 0);
        let (mut p, mut what) = (None, vec![]);
        if self.class(arg(args, 0)) == Some(Class::Regex) {
            let re = self.regex_arg(args[0])?;
            p = Some(self.pattern_index(re));
        } else {
            what = self.str_arg(args, 0)?.chars().collect();
        }
        let many = all || p.is_some_and(|p| self.patterns[p].global);
        while at <= s.len() {
            let m = match p {
                Some(p) => self.run_pattern(p, &s, at)?,
                None => {
                    self.tick(1 + (what.len() / 8))?;
                    find(&s, &what, at).map(|i| vec![Some((i, i + what.len()))])
                }
            };
            let Some((m, (a, b))) = m.and_then(|m| m[0].map(|whole| (m, whole))) else { break };
            out.extend(&s[from..a]);
            if run {
                let mut given = vec![];
                self.group_values(&s, &m, &mut given)?;
                given.push(Val::Num(a as f64));
                given.push(self.new_str(text)?);
                let v = self.call_value(by, Val::Undef, &given)?;
                out += &*self.text_of(v)?;
            } else {
                self.tick(1 + with.len() / 8)?;
                put_replacement(&mut out, &with, &s, &m);
            }
            if out.len() > MAX_TEXT {
                return Err(Stop::Limit);
            }
            (from, at) = (b, b);
            if b == a {
                out.extend(s.get(b));
                (from, at) = ((b + 1).min(s.len()), b + 1);
            }
            if !many {
                break;
            }
        }
        out.extend(&s[from..]);
        self.new_str(out)
    }

    fn regex_method(&mut self, name: &str, this: Val, args: &[Val]) -> Run<Val> {
        if name == "toString" {
            return self.new_str(self.to_text(this));
        }
        let Val::Obj(re) = this else { return Ok(Val::Null) };
        if self.class(this) != Some(Class::Regex) {
            return self.raise("TypeError", "that is not a pattern");
        }
        let p = self.pattern_index(re);
        let text = self.str_arg(args, 0)?;
        self.tick(text.len() / 8)?;
        let s: Vec<char> = text.chars().collect();
        let global = self.patterns[p].global;
        let from = if global { self.objs[re as usize].num.max(0.0) as usize } else { 0 };
        let found = if from <= s.len() { self.run_pattern(p, &s, from)? } else { None };
        let Some((m, (a, b))) = found.and_then(|m| m[0].map(|whole| (m, whole))) else {
            self.objs[re as usize].num = 0.0;
            return Ok(if name == "test" { Val::Bool(false) } else { Val::Null });
        };
        if global {
            self.objs[re as usize].num = (if b == a { b + 1 } else { b }) as f64;
        }
        if name == "test" {
            return Ok(Val::Bool(true));
        }
        let mut items = vec![];
        self.group_values(&s, &m, &mut items)?;
        let whole = self.new_str(text)?;
        let out = self.new_array(items)?;
        if let Val::Obj(o) = out {
            let (index, input) = (self.atom("index"), self.atom("input"));
            self.set_prop(o, index, Val::Num(a as f64))?;
            self.set_prop(o, input, whole)?;
        }
        Ok(out)
    }

    pub fn number_method(&mut self, name: &str, this: Val, args: &[Val]) -> Run<Val> {
        if let Val::Bool(b) = this {
            return if name == "valueOf" { Ok(this) } else { self.new_str(b.to_string()) };
        }
        let v = self.number_of(this)?;
        let sign = if v < 0.0 { "-" } else { "" };
        let text = match name {
            "valueOf" => return Ok(Val::Num(v)),
            "toFixed" => {
                let k = self.num_arg(args, 0, 0.0)?;
                if !(0.0..=100.0).contains(&k) {
                    return self.raise("RangeError", "toFixed takes 0 to 100");
                }
                let s = exact_text(v, k as usize);
                if loose_number(&s).unwrap_or(0.0) == 0.0 { s } else { format!("{sign}{s}") }
            }
            "toPrecision" => {
                if matches!(arg(args, 0), Val::Undef) || v == 0.0 || !v.is_finite() {
                    return self.new_str(number_text(v));
                }
                let k = self.num_arg(args, 0, 6.0)?.clamp(1.0, 21.0);
                let whole = v.abs().log10().floor() + 1.0;
                if whole > k { number_text(v) } else { format!("{sign}{}", fixed_text(v, (k - whole) as usize)) }
            }
            "toLocaleString" => {
                let places = number_text(v.abs()).split_once('.').map_or(0, |(_, rest)| rest.len().min(3));
                format!("{sign}{}", grouped_text(v, places, 0))
            }
            _ => {
                let base = self.num_arg(args, 0, 10.0)?;
                if base == 10.0 || !(2.0..=36.0).contains(&base) || !v.is_finite() || v.abs() > 9e15 {
                    return self.new_str(number_text(v));
                }
                let (mut left, base) = (v.abs() as u64, base as u32);
                let mut digits = vec![];
                loop {
                    digits.extend(char::from_digit((left % u64::from(base)) as u32, base));
                    left /= u64::from(base);
                    if left == 0 {
                        break;
                    }
                }
                sign.chars().chain(digits.into_iter().rev()).collect()
            }
        };
        self.new_str(text)
    }

    fn array_method(&mut self, name: &str, this: Val, args: &[Val]) -> Run<Val> {
        let (Val::Obj(o), true) = (this, self.list(this).is_some()) else {
            // Such as `Array.prototype.slice.call("abc")`.
            if let Val::Str(s) = this {
                let text = self.strs[s as usize].clone();
                let none = self.new_str("")?;
                let all = self.split(&text, &[none])?;
                return self.array_method(name, all, args);
            }
            return self.raise("TypeError", "that is not a list");
        };
        let o = o as usize;
        let n = self.objs[o].items.len();
        self.tick(n / 8)?;
        match name {
            "push" => {
                self.charge(args.len() * 16)?;
                self.objs[o].items.extend(args);
                return Ok(Val::Num((n + args.len()) as f64));
            }
            "pop" => return Ok(self.objs[o].items.pop().unwrap_or(Val::Undef)),
            "shift" => {
                return Ok(if n == 0 { Val::Undef } else { self.objs[o].items.remove(0) });
            }
            "unshift" => {
                self.charge(args.len() * 16)?;
                self.objs[o].items.splice(0..0, args.iter().copied());
                return Ok(Val::Num((n + args.len()) as f64));
            }
            "slice" => {
                let from = place_in(self.num_arg(args, 0, 0.0)?, n);
                let to = place_in(self.num_arg(args, 1, n as f64)?, n);
                let out = self.objs[o].items.get(from..to).map_or(vec![], <[Val]>::to_vec);
                return self.new_array(out);
            }
            "splice" => {
                let from = place_in(self.num_arg(args, 0, 0.0)?, n);
                let count = if args.len() < 2 { n - from } else { self.num_arg(args, 1, 0.0)?.clamp(0.0, (n - from) as f64) as usize };
                self.charge(args.len() * 16)?;
                // What the arguments run may have made the list shorter.
                let left = self.objs[o].items.len();
                let more = args.get(2..).unwrap_or(&[]).iter().copied();
                let gone = self.objs[o].items.splice(from.min(left)..(from + count).min(left), more).collect();
                return self.new_array(gone);
            }
            "concat" => {
                let mut out = self.objs[o].items.clone();
                for &a in args {
                    match self.list(a) {
                        Some(more) => out.extend(more),
                        None => out.push(a),
                    }
                }
                return self.new_array(out);
            }
            "join" | "toString" => {
                let by = if matches!(arg(args, 0), Val::Undef) { ",".into() } else { self.str_arg(args, 0)? };
                let mut out = String::new();
                for i in 0..n {
                    if i > 0 {
                        out += &by;
                    }
                    let v = arg(&self.objs[o].items, i);
                    if !matches!(v, Val::Undef | Val::Null) {
                        out += &*self.text_of(v)?;
                    }
                    if out.len() > MAX_TEXT {
                        return Err(Stop::Limit);
                    }
                }
                return self.new_str(out);
            }
            "reverse" => {
                self.objs[o].items.reverse();
                return Ok(this);
            }
            "indexOf" | "includes" | "lastIndexOf" => {
                let what = arg(args, 0);
                let mut found = None;
                for i in 0..n {
                    let v = self.objs[o].items[i];
                    if self.same(v, what) {
                        found = Some(i);
                        if name != "lastIndexOf" {
                            break;
                        }
                    }
                }
                self.tick(0)?;
                return Ok(if name == "includes" { Val::Bool(found.is_some()) } else { Val::Num(found.map_or(-1.0, |i| i as f64)) });
            }
            "fill" => {
                self.objs[o].items.fill(arg(args, 0));
                return Ok(this);
            }
            "hasOwnProperty" => {
                let s = self.str_arg(args, 0)?;
                return Ok(Val::Bool(&*s == "length" || index_of(&s).is_some_and(|i| i < n)));
            }
            "sort" => {
                let items = self.objs[o].items.clone();
                self.objs[o].items = self.sorted(items, arg(args, 0))?;
                return Ok(this);
            }
            _ => {}
        }
        // The rest call a function for each item.
        let f = arg(args, 0);
        let (mut out, mut sum) = (vec![], arg(args, 1));
        for i in 0..n {
            let Some(&v) = self.objs[o].items.get(i) else { break };
            let at = Val::Num(i as f64);
            if name == "reduce" {
                sum = if i == 0 && args.len() < 2 { v } else { self.call_value(f, Val::Undef, &[sum, v, at, this])? };
                continue;
            }
            let r = self.call_value(f, arg(args, 1), &[v, at, this])?;
            let yes = self.truthy(r);
            match name {
                "map" => out.push(r),
                "filter" if yes => out.push(v),
                "some" if yes => return Ok(Val::Bool(true)),
                "every" if !yes => return Ok(Val::Bool(false)),
                "find" if yes => return Ok(v),
                "findIndex" if yes => return Ok(at),
                _ => {}
            }
        }
        match name {
            "map" | "filter" => self.new_array(out),
            "some" => Ok(Val::Bool(false)),
            "every" => Ok(Val::Bool(true)),
            "findIndex" => Ok(Val::Num(-1.0)),
            "reduce" => Ok(sum),
            _ => Ok(Val::Undef),
        }
    }

    /// Sorts by merging, since a script's own order may contradict itself or stop halfway.
    fn sorted(&mut self, items: Vec<Val>, by: Val) -> Run<Vec<Val>> {
        let mut from = items;
        let n = from.len();
        let mut width = 1;
        while width < n {
            let mut to = Vec::with_capacity(n);
            for start in (0..n).step_by(width * 2) {
                let (mid, end) = ((start + width).min(n), (start + width * 2).min(n));
                let (mut a, mut b) = (start, mid);
                while a < mid || b < end {
                    self.tick(1)?;
                    if b >= end || (a < mid && !self.comes_after(from[a], from[b], by)?) {
                        to.push(from[a]);
                        a += 1;
                    } else {
                        to.push(from[b]);
                        b += 1;
                    }
                }
            }
            from = to;
            width *= 2;
        }
        Ok(from)
    }

    /// Whether `a` belongs after `b`.
    fn comes_after(&mut self, a: Val, b: Val, by: Val) -> Run<bool> {
        if matches!(a, Val::Undef) || matches!(b, Val::Undef) {
            return Ok(!matches!(b, Val::Undef));
        }
        if matches!(by, Val::Obj(_)) {
            let v = self.call_value(by, Val::Undef, &[a, b])?;
            return Ok(self.number_of(v)? > 0.0);
        }
        let (s, t) = (self.to_text(a), self.to_text(b));
        self.tick((s.len() + t.len()) / 16)?;
        Ok(s > t)
    }

    fn date_parts(&mut self, args: &[Val]) -> Run<f64> {
        let mut v = [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0];
        for (v, &a) in v.iter_mut().zip(args) {
            *v = self.number_of(a)?;
        }
        if (0.0..=99.0).contains(&v[0]) {
            v[0] += 1900.0;
        }
        Ok(time_of(v))
    }

    pub fn new_date(&mut self, time: f64) -> Run<Val> { self.add_obj(Obj { num: time, ..Obj::new(Class::Date, Proto::Date as u32) }).map(Val::Obj) }

    pub fn construct_native(&mut self, name: &str, args: &[Val]) -> Run<Val> {
        match name {
            "Array" => match args {
                &[Val::Num(n)] => {
                    if !(0.0..=1e6).contains(&n) || n != n.trunc() {
                        return self.raise("RangeError", "Invalid array length");
                    }
                    self.new_array(vec![Val::Undef; n as usize])
                }
                _ => self.new_array(args.to_vec()),
            },
            "Object" => {
                if let Val::Obj(_) = arg(args, 0) {
                    Ok(args[0])
                } else {
                    self.new_plain().map(Val::Obj)
                }
            }
            "Date" => {
                let t = match args {
                    [] => self.w.now,
                    &[Val::Str(s)] => {
                        self.tick(self.strs[s as usize].len())?;
                        read_date(&self.strs[s as usize], self.w.now)
                    }
                    &[one] => self.number_of(one)?,
                    _ => self.date_parts(args)?,
                };
                self.new_date(t)
            }
            "RegExp" => {
                let first = arg(args, 0);
                let s = match first {
                    Val::Obj(r) if self.class(first) == Some(Class::Regex) => self.name(self.objs[r as usize].code),
                    _ => self.str_arg(args, 0)?,
                };
                let flags = if args.len() > 1 { self.str_arg(args, 1)? } else { "".into() };
                self.new_regex(&s, &flags)
            }
            "String" | "Number" | "Boolean" => {
                let held = self.call_global(name, args)?;
                let proto = if name == "String" { Proto::String } else { Proto::Number };
                self.add_obj(Obj { held, ..Obj::new(Class::Wrapped, proto as u32) }).map(Val::Obj)
            }
            "Error" | "TypeError" | "RangeError" | "SyntaxError" => {
                let text = if args.is_empty() { "".into() } else { self.str_arg(args, 0)? };
                self.new_error(name, &text)
            }
            "Function" => {
                let all = args.iter().map(|&a| self.text_of(a)).collect::<Run<Vec<_>>>()?;
                let (body, names) = all.split_last().map_or(("", &[][..]), |(body, names)| (&**body, names));
                let source = self.new_str(format!("(function({}){{{body}}})", names.join(",")))?;
                self.call_global("eval", &[source])
            }
            _ => self.raise("TypeError", &format!("{name} is not a constructor")),
        }
    }

    pub fn call_global(&mut self, name: &str, args: &[Val]) -> Run<Val> {
        let first = arg(args, 0);
        Ok(match name {
            _ if name.starts_with("AF") => return self.call_helper(name, args),
            "String" => {
                let s = if args.is_empty() { "".into() } else { self.text_of(first)? };
                return self.new_str(s);
            }
            "Number" => Val::Num(if args.is_empty() { 0.0 } else { self.number_of(first)? }),
            "Boolean" => Val::Bool(self.truthy(first)),
            "parseInt" | "Number.parseInt" => {
                let s = self.text_of(first)?;
                Val::Num(parse_int(&s, self.num_arg(args, 1, 0.0)?))
            }
            "parseFloat" | "Number.parseFloat" => {
                let s = self.text_of(first)?;
                let s = s.trim();
                let end = number_end(s);
                Val::Num(if end > 0 {
                    js_number(&s[..end])
                } else if s.starts_with("Infinity") {
                    f64::INFINITY
                } else {
                    f64::NAN
                })
            }
            "isNaN" => Val::Bool(self.number_of(first)?.is_nan()),
            "isFinite" => Val::Bool(self.number_of(first)?.is_finite()),
            "Number.isNaN" => Val::Bool(matches!(first, Val::Num(v) if v.is_nan())),
            "Number.isFinite" => Val::Bool(matches!(first, Val::Num(v) if v.is_finite())),
            "Number.isInteger" => Val::Bool(matches!(first, Val::Num(v) if v.is_finite() && v == v.trunc())),
            "Array.isArray" => Val::Bool(self.list(first).is_some()),
            "Object.keys" => {
                let mut out = vec![];
                for k in self.keys_of(first)? {
                    out.push(self.new_str(k)?);
                }
                return self.new_array(out);
            }
            "String.fromCharCode" => {
                let mut s = String::new();
                for &a in args {
                    let v = self.number_of(a)?;
                    s.push(
                        if v >= 0.0 { char::from_u32(v as u32).filter(|&c| c <= '\u{ffff}') } else { None }.unwrap_or(char::REPLACEMENT_CHARACTER),
                    );
                }
                return self.new_str(s);
            }
            "Date" => return self.new_str(date_text("ddd mmm dd yyyy HH:MM:ss", self.w.now)),
            "Date.now" => Val::Num(self.w.now),
            "Date.UTC" => Val::Num(self.date_parts(args)?),
            "Date.parse" => {
                let s = self.text_of(first)?;
                self.tick(s.len())?;
                Val::Num(read_date(&s, self.w.now))
            }
            "eval" => {
                let Val::Str(s) = first else { return Ok(first) };
                let source = self.strs[s as usize].clone();
                self.tick(source.len())?;
                self.charge(source.len() * 40)?;
                let code = match parse(self, &source) {
                    Ok(code) => code,
                    Err(BadScript { why, .. }) => return self.raise("SyntaxError", &why),
                };
                self.deeper_call()?;
                let v = self.run_global(code, Val::Obj(self.doc))?;
                self.depth -= 1;
                v
            }
            "escape" | "encodeURIComponent" | "encodeURI" => {
                let s = self.text_of(first)?;
                self.tick(s.len() / 2)?;
                let mut out = String::new();
                for b in s.bytes() {
                    if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) || (name == "encodeURI" && b";/?:@&=+$,#".contains(&b)) {
                        out.push(char::from(b));
                    } else {
                        out += &format!("%{b:02X}");
                    }
                }
                return self.new_str(out);
            }
            "unescape" | "decodeURIComponent" | "decodeURI" => {
                let s = self.text_of(first)?;
                let (mut out, mut rest) = (vec![], s.as_bytes());
                while let Some((&b, more)) = rest.split_first() {
                    let coded = if b == b'%' { more.get(..2).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok()) } else { None };
                    out.push(coded.unwrap_or(b));
                    rest = if coded.is_some() { &more[2..] } else { more };
                }
                return self.new_str(String::from_utf8_lossy(&out));
            }
            _ => return self.construct_native(name, args),
        })
    }

    fn date_method(&mut self, name: &str, this: Val, args: &[Val]) -> Run<Val> {
        let Val::Obj(o) = this else { return Ok(Val::Undef) };
        let t = self.objs[o as usize].num;
        let m = moment_of(if t.is_nan() { 0.0 } else { t });
        let part = name.replace("UTC", "");
        if part.starts_with("get") || name == "valueOf" {
            if part == "getTimezoneOffset" {
                return Ok(Val::Num(0.0));
            }
            if t.is_nan() {
                return Ok(Val::Num(t));
            }
            return Ok(Val::Num(match &part[..] {
                "getFullYear" => m.year,
                "getYear" => m.year - 1900,
                "getMonth" => m.month,
                "getDate" => m.day,
                "getDay" => m.weekday,
                "getHours" => m.hour,
                "getMinutes" => m.minute,
                "getSeconds" => m.second,
                "getMilliseconds" => m.ms,
                _ => return Ok(Val::Num(t)),
            } as f64));
        }
        if part.starts_with("set") {
            let mut v = [m.year, m.month, m.day, m.hour, m.minute, m.second, m.ms].map(|v| v as f64);
            let parts = ["setFullYear", "setMonth", "setDate", "setHours", "setMinutes", "setSeconds", "setMilliseconds"];
            let now = match parts.iter().position(|p| *p == part) {
                Some(from) => {
                    for (v, &a) in v[from..].iter_mut().zip(args) {
                        *v = self.number_of(a)?;
                    }
                    time_of(v)
                }
                None => self.number_of(arg(args, 0))?,
            };
            self.objs[o as usize].num = now;
            return Ok(Val::Num(now));
        }
        if t.is_nan() {
            return self.new_str("Invalid Date");
        }
        self.new_str(match name {
            "toISOString" => format!("{}T{}.{:03}Z", date_text("yyyy-mm-dd", t), date_text("HH:MM:ss", t), m.ms),
            "toLocaleDateString" => date_text("m/d/yyyy", t),
            "toLocaleTimeString" => date_text("h:MM:ss tt", t).to_uppercase(),
            "toLocaleString" => date_text("m/d/yyyy, h:MM:ss tt", t).to_uppercase(),
            "toDateString" => date_text("ddd mmm dd yyyy", t),
            "toTimeString" => date_text("HH:MM:ss", t),
            _ => date_text("ddd mmm dd yyyy HH:MM:ss", t),
        })
    }
}
