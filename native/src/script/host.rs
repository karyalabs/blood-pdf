//! What scripts find around them in a PDF program: the document, its fields, `app`, `util`, `event` and `console`. All of it is about the
//! copy in [`World`]; what would reach further is only asked for, or does nothing.
use super::date::{date_in, date_text};
use super::helpers::{Arg, call, mask_takes, summed_names};
use super::library::arg;
use super::number::grouped_text;
use super::value::*;
use crate::fields::{FieldKind, Request, Submit, SubmitFormat};

pub fn has_host_method(k: char, s: &str) -> bool {
    match k {
        'D' => matches!(
            s,
            "getField"
                | "getNthFieldName"
                | "resetForm"
                | "submitForm"
                | "mailForm"
                | "print"
                | "calculateNow"
                | "gotoNamedDest"
                | "getAnnots"
                | "getURL"
        ),
        'F' => matches!(
            s,
            "getArray"
                | "getItemAt"
                | "setItems"
                | "setFocus"
                | "checkThisBox"
                | "isBoxChecked"
                | "defaultIsChecked"
                | "buttonGetCaption"
                | "clearItems"
        ),
        'A' => matches!(
            s,
            "alert"
                | "beep"
                | "launchURL"
                | "response"
                | "execMenuItem"
                | "setTimeOut"
                | "setInterval"
                | "clearTimeOut"
                | "clearInterval"
                | "popUpMenu"
                | "popUpMenuEx"
        ),
        'U' => matches!(s, "printd" | "printf" | "printx" | "scand"),
        'C' => matches!(s, "println" | "log" | "show" | "clear" | "hide"),
        _ => false,
    }
}

impl Vm {
    /// A field's value as scripts see it: a number when it reads as one.
    fn typed_value(&mut self, s: &str) -> Run<Val> {
        let digits = s.strip_prefix('-').unwrap_or(s).as_bytes();
        let led = digits.len() > 1 && digits[0] == b'0' && digits[1].is_ascii_digit();
        let good = !s.is_empty() && number_end(s) == s.len() && s.len() < 16 && !led && !s.starts_with('+') && !s.contains(['e', 'E']);
        if good { Ok(Val::Num(js_number(s))) } else { self.new_str(s) }
    }

    /// The fields called `name`, or below it.
    fn under(&mut self, name: &str) -> Run<Vec<usize>> {
        self.tick(name.len() / 32)?;
        if self.w.find(name).is_none() {
            self.tick(self.w.items.len() * (1 + name.len() / 64) / 8)?;
        }
        Ok(self.w.under(name))
    }

    /// The object for the fields called `name`; null when there are none.
    fn field_object(&mut self, name: &str) -> Run<Val> {
        let mut real = name;
        if self.under(name)?.is_empty() {
            // `name.0` is one place of a field with several.
            match name.rsplit_once('.') {
                Some((whole, i)) if index_of(i).is_some() && self.w.find(whole).is_some() => real = whole,
                _ => return Ok(Val::Null),
            }
        }
        if let Some(&o) = self.fields.get(real) {
            return Ok(Val::Obj(o));
        }
        let code = self.atom(real);
        let o = self.add_obj(Obj { code, ..Obj::new(Class::Field, Proto::Object as u32) })?;
        self.fields.insert(real.to_owned(), o);
        Ok(Val::Obj(o))
    }

    pub fn doc_value(&mut self, s: &str) -> Run<Option<Val>> {
        Ok(Some(match s {
            "numFields" => Val::Num(self.w.items.len() as f64),
            "numPages" => Val::Num(self.w.page_count as f64),
            "pageNum" => Val::Num(self.w.page as f64),
            "title" => self.new_str(self.w.title.clone())?,
            "documentFileName" | "path" | "URL" => self.new_str("")?,
            "info" => {
                let o = self.new_plain()?;
                let v = self.new_str(self.w.title.clone())?;
                for key in ["Title", "title"] {
                    let name = self.atom(key);
                    self.set_prop(o, name, v)?;
                }
                Val::Obj(o)
            }
            "dirty" | "external" => Val::Bool(false),
            "calculate" => Val::Bool(true),
            "layout" => self.new_str("SinglePage")?,
            "zoom" => Val::Num(100.0),
            _ if has_host_method('D', s) => self.native('D', s)?,
            _ => return Ok(None),
        }))
    }

    /// Sets `s` of the document. False when it is only a variable.
    pub fn set_doc(&mut self, s: &str, v: Val) -> Run<bool> {
        if s == "pageNum" {
            let n = self.number_of(v)?;
            if n >= 0.0 && n < self.w.page_count as f64 {
                self.w.page = n as usize;
                self.w.ask(Request::Page(n as usize));
            }
            return Ok(true);
        }
        Ok(matches!(s, "dirty" | "calculate" | "zoom" | "layout" | "numPages" | "numFields"))
    }

    pub fn set_event(&mut self, s: &str, v: Val) -> Run<bool> {
        match s {
            "value" => self.w.event.value = if matches!(v, Val::Undef | Val::Null) { String::new() } else { self.text_of(v)?.to_string() },
            "change" => self.w.event.change = self.text_of(v)?.to_string(),
            "rc" => self.w.event.ok = self.truthy(v),
            "selStart" => self.w.event.from = self.number_of(v)?.max(0.0) as usize,
            "selEnd" => self.w.event.to = self.number_of(v)?.max(0.0) as usize,
            "name" | "type" | "target" | "source" | "willCommit" => {}
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn item_object(&mut self, i: Option<usize>) -> Run<Val> {
        match i.and_then(|i| self.w.items.get(i)) {
            Some(it) => self.field_object(&it.name.clone()),
            None => Ok(Val::Obj(self.doc)),
        }
    }

    /// The property `s` that a host object brings.
    pub fn host_value(&mut self, o: u32, s: &str) -> Run<Option<Val>> {
        let name = self.objs[o as usize].code;
        match self.objs[o as usize].class {
            Class::Doc => {
                if let Some(v) = self.doc_value(s)? {
                    return Ok(Some(v));
                }
                let name = self.atom(s);
                let var = self.find_var(0, name).map(|(s, i)| self.scopes[s].vars[i].1);
                Ok(var.or_else(|| self.globals.get(&name).copied()))
            }
            Class::App => Ok(Some(match s {
                "viewerType" | "viewerVariation" => self.new_str("Reader")?,
                "viewerVersion" | "formsVersion" => Val::Num(21.0),
                "platform" => self.new_str("MAC")?,
                "language" => self.new_str("ENU")?,
                "calculate" | "runtimeHighlight" => Val::Bool(true),
                "doc" => Val::Obj(self.doc),
                "activeDocs" => self.new_array(vec![Val::Obj(self.doc)])?,
                _ => return Ok(None),
            })),
            Class::Event => self.event_value(s),
            _ => self.field_value(name, s),
        }
    }

    fn event_value(&mut self, s: &str) -> Run<Option<Val>> {
        let e = &self.w.event;
        Ok(Some(match s {
            "value" if e.name == "Calculate" => self.typed_value(&e.value.clone())?,
            "value" => self.new_str(e.value.clone())?,
            "change" => self.new_str(e.change.clone())?,
            "rc" => Val::Bool(e.ok),
            "willCommit" => Val::Bool(e.commit),
            "shift" | "modifier" | "keyDown" | "fieldFull" => Val::Bool(false),
            "selStart" => Val::Num(e.from as f64),
            "selEnd" => Val::Num(e.to as f64),
            "commitKey" => Val::Num(if e.commit { 2.0 } else { 0.0 }),
            "name" => self.new_str(e.name)?,
            "type" => self.new_str(if e.target.is_some() { "Field" } else { "Doc" })?,
            "targetName" => self.new_str(self.w.target_name().to_owned())?,
            "target" => self.item_object(e.target)?,
            "source" => self.item_object(e.source)?,
            _ => return Ok(None),
        }))
    }

    fn field_value(&mut self, name: u32, s: &str) -> Run<Option<Val>> {
        let name = self.name(name);
        let Some(&i) = self.under(&name)?.first() else { return Ok(None) };
        let it = &self.w.items[i];
        let whole = *it.name == *name;
        let list = matches!(it.kind, FieldKind::List | FieldKind::Combo);
        Ok(Some(match s {
            "name" => self.new_str(name)?,
            "value" if whole => self.typed_value(&it.value.clone())?,
            "value" => Val::Undef,
            "valueAsString" => self.new_str(if whole { it.value.clone() } else { String::new() })?,
            "defaultValue" => self.new_str(it.initial.clone())?,
            "type" => self.new_str(match it.kind {
                FieldKind::Text => "text",
                FieldKind::Check => "checkbox",
                FieldKind::Radio => "radiobutton",
                FieldKind::Button => "button",
                FieldKind::List => "listbox",
                FieldKind::Combo => "combobox",
                FieldKind::Signature => "signature",
            })?,
            "hidden" => Val::Bool(it.display == 1),
            "display" => Val::Num(it.display.into()),
            "readonly" => Val::Bool(it.read_only),
            "required" => Val::Bool(it.required),
            "multiline" => Val::Bool(it.multiline),
            "charLimit" => Val::Num(it.limit as f64),
            "page" => Val::Num(it.page as f64),
            "userName" => self.new_str(it.label.clone())?,
            "numItems" if list => Val::Num(it.options.len() as f64),
            "exportValues" => {
                let mut out = vec![];
                for v in it.states.clone() {
                    out.push(self.new_str(v)?);
                }
                self.new_array(out)?
            }
            "currentValueIndices" => {
                let row = it.options.iter().position(|o| o.0 == it.value);
                self.tick(self.w.items[i].options.len() / 8)?;
                Val::Num(row.map_or(-1.0, |r| r as f64))
            }
            "doc" => Val::Obj(self.doc),
            "fillColor" | "bgColor" => self.color_list(&it.paint.fill.clone().unwrap_or_default())?,
            "strokeColor" | "borderColor" => self.color_list(&it.paint.line.clone().unwrap_or_default())?,
            "textColor" | "fgColor" => self.color_list(&it.paint.ink.clone().unwrap_or(vec![0.0]))?,
            _ => return Ok(None),
        }))
    }

    /// A color as scripts write it, such as `["RGB", 1, 0, 0]`, as its components; none for a clear one.
    fn color_parts(&mut self, v: Val) -> Run<Option<Vec<f64>>> {
        let Some(items) = self.list(v).cloned().filter(|l| !l.is_empty()) else { return Ok(None) };
        let n = match &*self.text_of(items[0])? {
            "T" => 0,
            "G" => 1,
            "RGB" => 3,
            "CMYK" => 4,
            _ => return Ok(None),
        };
        let Some(parts) = items.get(1..=n) else { return Ok(None) };
        parts
            .iter()
            .map(|&c| Ok(self.number_of(c)?.clamp(0.0, 1.0)))
            .map(|c| c.map(|c| if c.is_nan() { 0.0 } else { c }))
            .collect::<Run<_>>()
            .map(Some)
    }

    pub fn color_list(&mut self, c: &[f64]) -> Run<Val> {
        let space = match c.len() {
            0 => "T",
            1 => "G",
            3 => "RGB",
            _ => "CMYK",
        };
        let mut out = vec![self.new_str(space)?];
        out.extend(c.iter().map(|&x| Val::Num(x)));
        self.new_array(out)
    }

    /// Sets `s` of a field, or of all fields below its name. False when scripts only keep a note there.
    pub fn set_field_value(&mut self, o: u32, s: &str, v: Val) -> Run<bool> {
        let name = self.name(self.objs[o as usize].code);
        let all = self.under(&name)?;
        self.tick(4 + all.len())?;
        match s {
            "value" => {
                let v = self.list(v).map_or(v, |l| arg(l, 0));
                let t = if matches!(v, Val::Undef | Val::Null) { "".into() } else { self.text_of(v)? };
                for i in all {
                    if self.w.items[i].holds() {
                        self.charge(t.len())?;
                        self.w.put(i, &t);
                    }
                }
            }
            "defaultValue" => {
                let t = self.text_of(v)?;
                for i in all {
                    self.charge(t.len())?;
                    self.w.items[i].initial = t.to_string();
                }
            }
            "hidden" | "display" => {
                let d = if s == "hidden" { u8::from(self.truthy(v)) } else { self.number_of(v)?.clamp(0.0, 3.0) as u8 };
                for i in all {
                    let it = &mut self.w.items[i];
                    it.redrawn |= it.display != d;
                    it.display = d;
                }
            }
            "readonly" => {
                let b = self.truthy(v);
                for i in all {
                    let it = &mut self.w.items[i];
                    it.locked |= it.read_only != b;
                    it.read_only = b;
                }
            }
            "required" => {
                let b = self.truthy(v);
                all.iter().for_each(|&i| self.w.items[i].required = b);
            }
            "currentValueIndices" => {
                let n = self.number_of(v)?;
                for i in all {
                    if let Some(t) = self.w.items[i].options.get(n as usize).filter(|_| n >= 0.0).map(|o| o.0.clone()) {
                        self.w.put(i, &t);
                    }
                }
            }
            "fillColor" | "bgColor" | "textColor" | "fgColor" | "strokeColor" | "borderColor" => {
                let c = self.color_parts(v)?;
                for i in all.into_iter().filter(|_| c.is_some()) {
                    let it = &mut self.w.items[i];
                    let part = match s {
                        "fillColor" | "bgColor" => &mut it.paint.fill,
                        "textColor" | "fgColor" => &mut it.paint.ink,
                        _ => &mut it.paint.line,
                    };
                    part.clone_from(&c);
                    it.painted = true;
                }
            }
            "name" | "type" | "page" | "numItems" => {}
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// The arguments of a function that takes either a list or one object with names.
    fn named_arg(&self, args: &[Val], i: usize, name: &str) -> Val {
        match args {
            &[Val::Obj(o)] if self.objs[o as usize].class == Class::Plain => self.prop(&self.objs[o as usize], name),
            _ => arg(args, i),
        }
    }

    fn name_list(&mut self, v: Val) -> Run<Vec<String>> {
        if matches!(v, Val::Undef | Val::Null) {
            return Ok(vec![]);
        }
        let all = self.list(v).cloned().unwrap_or(vec![v]);
        all.into_iter().map(|v| Ok(self.text_of(v)?.to_string())).collect()
    }

    pub fn host_method(&mut self, k: char, s: &str, this: Val, args: &[Val]) -> Run<Val> {
        match k {
            'C' => {
                if s == "println" || s == "log" {
                    let t = self.str_arg(args, 0)?;
                    self.w.say(&t);
                }
                return Ok(Val::Undef);
            }
            'U' => return self.util(s, args),
            'F' => return self.field_method(s, this, args),
            _ => {}
        }
        match s {
            "getField" => {
                let name = self.text_of(self.named_arg(args, 0, "cName"))?;
                return self.field_object(&name);
            }
            "getNthFieldName" => {
                let i = self.num_arg(args, 0, 0.0)?;
                let name = self.w.items.get(i as usize).filter(|_| i >= 0.0).map_or(String::new(), |it| it.name.clone());
                return self.new_str(name);
            }
            "resetForm" => {
                let names = self.name_list(self.named_arg(args, 0, "aFields"))?;
                let each: usize = names.iter().map(|n| 1 + n.len() / 32).sum();
                self.tick(self.w.items.len() * (each + 1) / 8)?;
                let below = |name: &str| names.iter().any(|n| name.strip_prefix(&n[..]).is_some_and(|rest| rest.is_empty() || rest.starts_with('.')));
                // What follows in the script sees the fields as they are then.
                for i in 0..self.w.items.len() {
                    let it = &self.w.items[i];
                    if it.holds() && (names.is_empty() || below(&it.name)) {
                        let off = it.initial.is_empty() && matches!(it.kind, FieldKind::Check | FieldKind::Radio);
                        let t = if off { "Off".to_owned() } else { it.initial.clone() };
                        self.tick(1 + t.len() / 32)?;
                        self.w.put(i, &t);
                    }
                }
            }
            "submitForm" | "mailForm" => {
                let mail = s == "mailForm";
                let url = if mail { "mailto:".to_owned() } else { self.text_of(self.named_arg(args, 0, "cURL"))?.to_string() };
                let mut fields = if mail { vec![] } else { self.name_list(self.named_arg(args, 3, "aFields"))? };
                if fields.is_empty() {
                    self.charge(self.w.items.iter().map(|it| it.name.len()).sum())?;
                    fields = self.w.items.iter().filter(|it| it.holds()).map(|it| it.name.clone()).collect();
                }
                let format = match &self.to_text(self.named_arg(args, 99, "cSubmitAs"))[..] {
                    "HTML" => SubmitFormat::Html,
                    "XFDF" => SubmitFormat::Xfdf,
                    "PDF" => SubmitFormat::Pdf,
                    "undefined" if matches!(arg(args, 1), Val::Bool(false)) => SubmitFormat::Html,
                    _ => SubmitFormat::Fdf,
                };
                self.w.ask(Request::Submit(Submit { url, format, fields, empty: false }));
            }
            "print" => self.w.ask(Request::Print),
            "getAnnots" => return self.new_array(vec![]),
            "alert" => {
                let t = self.text_of(self.named_arg(args, 0, "cMsg"))?;
                self.w.ask(Request::Alert(t.to_string()));
                return Ok(Val::Num(1.0));
            }
            "beep" => self.w.ask(Request::Beep),
            "launchURL" | "getURL" => {
                let t = self.text_of(self.named_arg(args, 0, "cURL"))?;
                self.w.ask(Request::Open(t.to_string()));
            }
            "response" | "popUpMenu" | "popUpMenuEx" => return Ok(Val::Null),
            "execMenuItem" => match &*self.str_arg(args, 0)? {
                "Print" => self.w.ask(Request::Print),
                "FirstPage" => self.w.ask(Request::Page(0)),
                "LastPage" => self.w.ask(Request::Page(self.w.page_count.saturating_sub(1))),
                _ => {}
            },
            // Nothing here runs later, so what asks for a moment's delay runs at once, and what would repeat does not run.
            "setTimeOut" if matches!(arg(args, 0), Val::Str(_)) => {
                self.call_global("eval", &args[..1])?;
            }
            _ => {}
        }
        Ok(Val::Undef)
    }

    fn field_method(&mut self, s: &str, this: Val, args: &[Val]) -> Run<Val> {
        let Val::Obj(o) = this else { return Ok(Val::Undef) };
        if self.objs[o as usize].class != Class::Field {
            return Ok(Val::Undef);
        }
        let name = self.name(self.objs[o as usize].code);
        let all = self.under(&name)?;
        if s == "getArray" {
            let mut out = vec![];
            for i in all {
                out.push(self.field_object(&self.w.items[i].name.clone())?);
            }
            return self.new_array(out);
        }
        let Some(&i) = all.first() else { return Ok(Val::Undef) };
        let n = self.num_arg(args, 0, 0.0)?;
        let it = &self.w.items[i];
        match s {
            "setFocus" => self.w.ask(Request::Focus(name.to_string())),
            "getItemAt" => {
                let last = it.options.last();
                let Some(row) = it.options.get(n as usize).filter(|_| n >= 0.0).or(last) else { return Ok(Val::Undef) };
                return self.new_str(if matches!(arg(args, 1), Val::Bool(false)) { row.1.clone() } else { row.0.clone() });
            }
            "isBoxChecked" | "defaultIsChecked" => {
                let v = if s == "isBoxChecked" { &it.value } else { &it.initial };
                return Ok(Val::Bool(it.states.get(n as usize) == Some(v)));
            }
            "checkThisBox" => {
                if let Some(on) = it.states.get(n as usize) {
                    let t = if matches!(arg(args, 1), Val::Bool(false)) { "Off".to_owned() } else { on.clone() };
                    self.w.put(i, &t);
                }
            }
            "buttonGetCaption" => return self.new_str(""),
            _ => {}
        }
        Ok(Val::Undef)
    }

    pub fn call_helper(&mut self, name: &str, args: &[Val]) -> Run<Val> {
        let mut given = vec![];
        for &a in args {
            given.push(match a {
                Val::Undef | Val::Null => Arg::Nothing,
                Val::Bool(b) => Arg::Flag(b),
                Val::Num(n) => Arg::Num(n),
                Val::Str(s) => Arg::Text(self.strs[s as usize].to_string()),
                Val::Obj(_) => Arg::List(self.name_list(a)?),
            });
        }
        let size: usize = given.iter().map(|a| if let Arg::List(l) = a { l.len() } else { 1 }).sum();
        self.tick(self.w.items.len() * size.max(1) / 8 + 1)?;
        // What it has to read: its arguments, the event's value, and for a sum each field it adds.
        let read = |a: &Arg| match a {
            Arg::Text(s) => s.len(),
            Arg::List(l) => l.iter().map(String::len).sum(),
            _ => 0,
        };
        self.tick((self.w.event.value.len() + given.iter().map(read).sum::<usize>()) / 4)?;
        if name == "AFSimple_Calculate" {
            for name in summed_names(&given) {
                for i in self.under(&name)? {
                    self.tick(1 + self.w.items[i].value.len() / 16)?;
                }
            }
        }
        let Some(out) = call(&mut self.w, name, &given) else {
            return self.raise("ReferenceError", &format!("{name} is not defined"));
        };
        match out {
            Arg::Nothing if matches!(name, "AFMakeNumber" | "AFExtractNums" | "AFParseDateEx") => Ok(Val::Null),
            Arg::Nothing => Ok(Val::Undef),
            Arg::Flag(b) => Ok(Val::Bool(b)),
            Arg::Num(t) if name == "AFParseDateEx" => self.new_date(t),
            Arg::Num(n) => Ok(Val::Num(n)),
            Arg::Text(s) => self.new_str(s),
            Arg::List(l) => {
                let all = l.into_iter().map(|s| self.new_str(s)).collect::<Run<_>>()?;
                self.new_array(all)
            }
        }
    }

    fn util(&mut self, s: &str, args: &[Val]) -> Run<Val> {
        match s {
            "printd" => {
                let v = arg(args, 1);
                let t = self.number_of(v)?;
                if !matches!(v, Val::Obj(_)) || t.is_nan() {
                    return self.raise("TypeError", "printd needs a date");
                }
                let pattern = match arg(args, 0) {
                    Val::Num(0.0) => "D:yyyymmddHHMMss".into(),
                    Val::Num(1.0) => "yyyy.mm.dd HH:MM:ss".into(),
                    Val::Num(_) => "m/d/yy h:MM:ss tt".into(),
                    _ => self.str_arg(args, 0)?,
                };
                self.new_str(date_text(&pattern, t))
            }
            "scand" => {
                let (pattern, text) = (self.str_arg(args, 0)?, self.str_arg(args, 1)?);
                self.tick((pattern.len() + text.len()) / 4)?;
                date_in(&pattern, &text, self.w.now).map_or(Ok(Val::Null), |t| self.new_date(t))
            }
            "printx" => {
                let (pattern, text) = (self.str_arg(args, 0)?, self.str_arg(args, 1)?);
                self.new_str(print_mask(&pattern, &text))
            }
            _ => self.print_format(args),
        }
    }

    /// `printf` with the `%,` styles for thousands and decimals.
    fn print_format(&mut self, args: &[Val]) -> Run<Val> {
        let f = self.str_arg(args, 0)?;
        let (mut out, mut rest, mut next) = (String::new(), &*f, 1);
        while let Some((before, spec)) = rest.split_once('%') {
            out += before;
            rest = spec;
            if let Some(after) = rest.strip_prefix('%') {
                out.push('%');
                rest = after;
                continue;
            }
            let mut style = 1;
            if let [b',', c @ b'0'..=b'9', ..] = rest.as_bytes() {
                style = usize::from(c - b'0');
                rest = &rest[2..];
            }
            let marks = &rest[..rest.find(|c| !"+ 0-#".contains(c)).unwrap_or(rest.len())];
            rest = &rest[marks.len()..];
            let mut count = |most: usize| {
                let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
                let v = rest[..digits].bytes().fold(0, |v, c| (v * 10 + usize::from(c - b'0')).min(most));
                rest = &rest[digits..];
                v
            };
            let width = count(1000);
            let mut places = None;
            if let Some(after) = rest.strip_prefix('.') {
                rest = after;
                let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
                places = Some(rest[..digits].parse::<usize>().unwrap_or(0).min(100));
                rest = &rest[digits..];
            }
            let mut left = rest.chars();
            let kind = left.next().unwrap_or('s');
            rest = left.as_str();
            let v = arg(args, next);
            next += 1;
            let body = match kind {
                'd' | 'f' => {
                    let n = self.number_of(v)?;
                    let n = if n.is_nan() {
                        0.0
                    } else if kind == 'd' {
                        n.trunc()
                    } else { n };
                    let body = grouped_text(n, if kind == 'd' { 0 } else { places.unwrap_or(6) }, style);
                    let sign = if n < 0.0 {
                        "-"
                    } else if marks.contains('+') {
                        "+"
                    } else if marks.contains(' ') {
                        " "
                    } else { "" };
                    let zeros = if marks.contains('0') && !marks.contains('-') { width.saturating_sub(body.len() + sign.len()) } else { 0 };
                    format!("{sign}{}{body}", "0".repeat(zeros))
                }
                'x' => {
                    let n = self.number_of(v)?;
                    let hex = self.number_method("toString", Val::Num(n), &[Val::Num(16.0)])?;
                    self.to_text(hex)
                }
                _ => self.text_of(v)?.chars().take(places.unwrap_or(usize::MAX)).collect(),
            };
            out += &if marks.contains('-') { format!("{body:<width$}") } else { format!("{body:>width$}") };
            self.tick(1 + body.len() / 16 + width / 16)?;
            if out.len() > MAX_TEXT {
                return Err(Stop::Limit);
            }
        }
        self.new_str(out + rest)
    }
}

/// Lays `text` into a pattern: `9` takes the next digit, `A` letter, `X` letter or digit, `?` anything, `*` the rest; `>` and `<` change
/// case, `=` ends that.
fn print_mask(pattern: &str, text: &str) -> String {
    let (mut out, mut how) = (String::new(), '=');
    let (mut pattern, mut text) = (pattern.chars(), text.chars());
    while let Some(c) = pattern.next() {
        match c {
            '\\' => out.extend(pattern.next()),
            '>' | '<' | '=' => how = c,
            '9' | 'A' | 'X' | '?' | '*' => {
                let takes = |d: &char| matches!(c, '?' | '*') || mask_takes(if c == 'X' { 'O' } else { c }, *d);
                let most = if c == '*' { usize::MAX } else { 1 };
                for d in text.by_ref().filter(takes).take(most) {
                    match how {
                        '>' => out.extend(d.to_uppercase()),
                        '<' => out.extend(d.to_lowercase()),
                        _ => out.push(d),
                    }
                }
            }
            _ => out.push(c),
        }
    }
    out
}
