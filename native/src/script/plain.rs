//! Scripts that only call the standard functions, one after another, which is most of them. They run without an interpreter.
use super::World;
use super::helpers::{Arg, call, is_helper};

struct Plain<'a> {
    s: &'a str,
}

impl<'a> Plain<'a> {
    fn skip(&mut self) {
        loop {
            self.s = self.s.trim_start_matches(|c| c <= ' ');
            if self.s.starts_with("//") {
                self.s = &self.s[self.s.find(['\n', '\r']).unwrap_or(self.s.len())..];
            } else if self.s.starts_with("/*") {
                self.s = self.s[2..].split_once("*/").map_or("", |(_, rest)| rest);
            } else {
                return;
            }
        }
    }

    fn takes(&mut self, c: char) -> bool {
        self.skip();
        let rest = self.s.strip_prefix(c);
        self.s = rest.unwrap_or(self.s);
        rest.is_some()
    }

    fn run(&mut self, good: impl Fn(char) -> bool) -> &'a str {
        self.skip();
        let (a, b) = self.s.split_at(self.s.find(|c| !good(c)).unwrap_or(self.s.len()));
        self.s = b;
        a
    }

    fn word(&mut self) -> &'a str { self.run(|c| c.is_ascii_alphanumeric() || c == '_') }

    fn quoted(&mut self) -> Option<String> {
        self.skip();
        let end = self.s.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let (text, rest) = self.s[1..].split_once(end)?;
        if text.contains(['\\', '\n']) {
            return None;
        }
        self.s = rest;
        Some(text.to_owned())
    }

    fn arg(&mut self) -> Option<Arg> {
        if let Some(s) = self.quoted() {
            return Some(Arg::Text(s));
        }
        let mut close = ']';
        if !self.takes('[') {
            let minus = self.takes('-');
            let digits = self.run(|c| c.is_ascii_digit() || c == '.');
            if !digits.is_empty() {
                let v = digits.parse::<f64>().ok()?;
                return Some(Arg::Num(if minus { -v } else { v }));
            }
            match self.word() {
                "true" if !minus => return Some(Arg::Flag(true)),
                "false" if !minus => return Some(Arg::Flag(false)),
                "new" if !minus && self.word() == "Array" && self.takes('(') => close = ')',
                _ => return None,
            }
        }
        let mut out = vec![];
        if self.takes(close) {
            return Some(Arg::List(out));
        }
        loop {
            out.push(self.quoted()?);
            if self.takes(close) {
                return Some(Arg::List(out));
            }
            if !self.takes(',') {
                return None;
            }
        }
    }
}

/// The calls in `source`, when it is nothing but calls of standard functions.
fn calls(source: &str) -> Option<Vec<(&str, Vec<Arg>)>> {
    let mut p = Plain { s: source };
    let mut out = vec![];
    loop {
        while p.takes(';') {}
        if p.s.is_empty() {
            return Some(out);
        }
        let name = p.word();
        if !name.starts_with("AF") || !p.takes('(') || !is_helper(name) {
            return None;
        }
        let mut args = vec![];
        if !p.takes(')') {
            loop {
                args.push(p.arg()?);
                if p.takes(')') {
                    break;
                }
                if !p.takes(',') {
                    return None;
                }
            }
        }
        out.push((name, args));
    }
}

/// Runs `source` if it only calls standard functions, and tells whether it does.
pub fn run(w: &mut World, source: &str) -> bool {
    let Some(calls) = calls(source) else { return false };
    for (name, args) in calls {
        if w.event.ok {
            call(w, name, &args);
        }
    }
    true
}
