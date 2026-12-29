//! Runs the nodes of a script.
use super::lex::BadScript;
use super::library::is_global_function;
use super::parse::{List, Node, Op, declares, parse};
use super::value::*;

/// How a statement ended.
#[derive(Clone, Copy)]
enum Flow {
    On,
    Break(u32),
    Continue(u32),
    Return(Val),
}

/// Whether a loop called `label` goes on after `f`, and what it answers when not.
fn loop_on(f: Flow, label: u32) -> Option<Flow> {
    match f {
        Flow::On => None,
        Flow::Continue(l) if l == 0 || l == label => None,
        Flow::Break(l) if l == 0 || l == label => Some(Flow::On),
        _ => Some(f),
    }
}

/// `v` as 32 bits with a sign.
fn whole32(v: f64) -> i32 { if v.is_finite() { (v.trunc() % 4_294_967_296.0) as i64 as i32 } else { 0 } }

impl Vm {
    pub fn run_source(&mut self, source: &str) -> Ran {
        (self.steps, self.bytes, self.depth) = (0, 0, 0);
        let code = match self.known.get(source) {
            Some(&code) => code,
            None => match parse(self, source) {
                Ok(code) => {
                    self.known.insert(source.to_owned(), code);
                    self.total += source.len() * 40;
                    code
                }
                Err(BadScript { why, at }) => {
                    self.w.say(&format!("SyntaxError: {why} at {at}"));
                    return Ran::Unread;
                }
            },
        };
        match self.run_global(code, Val::Obj(self.doc)) {
            Ok(_) => Ran::Through,
            Err(Stop::Limit) => {
                self.w.say("The script was stopped: it took too long or too much memory.");
                Ran::Stopped
            }
            Err(Stop::Thrown) => {
                let s = self.to_text(self.thrown);
                self.w.say(&s);
                Ran::Through
            }
        }
    }

    /// Runs code whose variables are the global ones, and answers its last expression, as `eval` does.
    pub fn run_global(&mut self, code: u32, this: Val) -> Run<Val> {
        self.declare_vars(code, 0)?;
        self.declare_inner(code, 0, this)?;
        let mut last = Val::Undef;
        for i in 0..self.codes[code as usize].body.len {
            let n = self.kid(self.codes[code as usize].body, i);
            use Node::*;
            match self.nodes[n as usize] {
                Nothing | Declare(..) | Several(_) | Block(..) | If(..) | For(..) | Each(..) | While(..) | Until(..) | Return(_) | Throw(_)
                | Try(..) | Switch(..) | Label(..) | Break(_) | Continue(_) => {
                    if let Flow::Return(v) = self.exec(n, 0, this)? {
                        return Ok(v);
                    }
                }
                _ => last = self.eval(n, 0, this)?,
            }
        }
        Ok(last)
    }

    fn declare_vars(&mut self, code: u32, scope: u32) -> Run<()> {
        let (had, more) = (self.scopes[scope as usize].vars.len(), self.codes[code as usize].vars.len());
        self.tick((had + more) * more / 64)?;
        let vars = &mut self.scopes[scope as usize].vars;
        for &n in &self.codes[code as usize].vars {
            if !vars.iter().any(|v| v.0 == n) {
                vars.push((n, Val::Undef));
            }
        }
        Ok(())
    }

    /// Makes the functions that `code` declares.
    fn declare_inner(&mut self, code: u32, scope: u32, this: Val) -> Run<()> {
        for i in 0..self.codes[code as usize].inner.len() {
            let (name, inner) = self.codes[code as usize].inner[i];
            let f = self.closure(inner, scope, this)?;
            self.set_own(scope, name, f);
            self.tick(0)?;
        }
        Ok(())
    }

    fn closure(&mut self, code: u32, scope: u32, this: Val) -> Run<Val> {
        self.add_obj(Obj { code, scope, held: this, ..Obj::new(Class::Func, Proto::Function as u32) }).map(Val::Obj)
    }

    /// Gives a variable of `scope` itself a value.
    fn set_own(&mut self, scope: u32, name: u32, v: Val) {
        let vars = &mut self.scopes[scope as usize].vars;
        self.steps += vars.len() as u64 / 64;
        match vars.iter_mut().find(|var| var.0 == name) {
            Some(var) => var.1 = v,
            None => vars.push((name, v)),
        }
    }

    pub fn deeper_call(&mut self) -> Run<()> {
        self.depth += 1;
        if self.depth > MAX_DEPTH { self.raise("RangeError", "too much recursion") } else { Ok(()) }
    }

    fn kid(&self, l: List, i: u32) -> u32 { self.kids[(l.from + i) as usize] }

    fn exec(&mut self, n: u32, scope: u32, this: Val) -> Run<Flow> {
        self.tick(1)?;
        match self.nodes[n as usize] {
            Node::Nothing => {}
            Node::Declare(own, name, v) => {
                if v == 0 && !own {
                    return Ok(Flow::On);
                }
                let value = if v == 0 { Val::Undef } else { self.eval(v, scope, this)? };
                if own { self.set_own(scope, name, value) } else { self.assign_name(scope, name, value)? }
            }
            Node::Several(l) => {
                for i in 0..l.len {
                    self.exec(self.kid(l, i), scope, this)?;
                }
            }
            Node::Block(l, own) => {
                let depth = self.depth;
                self.deeper_call()?;
                let inner = if own { self.new_scope(scope)? } else { scope };
                let out = self.exec_all(l, inner, this)?;
                self.depth = depth;
                return Ok(out);
            }
            Node::If(..) => {
                let mut k = n;
                while let Node::If(cond, yes, no) = self.nodes[k as usize] {
                    let t = self.eval(cond, scope, this)?;
                    k = no;
                    if self.truthy(t) {
                        k = yes;
                        break;
                    }
                }
                if k != 0 {
                    return self.exec(k, scope, this);
                }
            }
            Node::Return(v) => {
                return Ok(Flow::Return(if v == 0 { Val::Undef } else { self.eval(v, scope, this)? }));
            }
            Node::Break(l) => return Ok(Flow::Break(l)),
            Node::Continue(l) => return Ok(Flow::Continue(l)),
            Node::Throw(v) => {
                self.thrown = self.eval(v, scope, this)?;
                return Err(Stop::Thrown);
            }
            Node::While(..) | Node::Until(..) | Node::For(..) | Node::Each(..) => {
                return self.run_loop(n, scope, this, 0);
            }
            Node::Label(name, body) => {
                let looping = matches!(self.nodes[body as usize], Node::While(..) | Node::Until(..) | Node::For(..) | Node::Each(..));
                let f = if looping { self.run_loop(body, scope, this, name)? } else { self.exec(body, scope, this)? };
                return Ok(if matches!(f, Flow::Break(l) if l == name) { Flow::On } else { f });
            }
            Node::Try(body, name, caught, last) => {
                return self.attempt([body, name, caught, last], scope, this);
            }
            Node::Switch(on, l) => return self.switch(on, l, scope, this),
            _ => {
                self.eval(n, scope, this)?;
            }
        }
        Ok(Flow::On)
    }

    fn exec_all(&mut self, l: List, scope: u32, this: Val) -> Run<Flow> {
        for i in 0..l.len {
            let f = self.exec(self.kid(l, i), scope, this)?;
            if !matches!(f, Flow::On) {
                return Ok(f);
            }
        }
        Ok(Flow::On)
    }

    fn attempt(&mut self, [body, name, caught, last]: [u32; 4], scope: u32, this: Val) -> Run<Flow> {
        let depth = self.depth;
        let mut out = self.exec(body, scope, this);
        self.depth = depth;
        if matches!(out, Err(Stop::Thrown)) && caught != 0 {
            let inner = self.new_scope(scope)?;
            if name != 0 {
                self.set_own(inner, name, self.thrown);
            }
            out = self.exec(caught, inner, this);
            self.depth = depth;
        }
        if last != 0 && !matches!(out, Err(Stop::Limit)) {
            let thrown = self.thrown;
            let f = self.exec(last, scope, this)?;
            if !matches!(f, Flow::On) {
                return Ok(f);
            }
            self.thrown = thrown;
        }
        out
    }

    fn switch(&mut self, on: u32, l: List, scope: u32, this: Val) -> Run<Flow> {
        let v = self.eval(on, scope, this)?;
        let count = l.len / 2;
        let mut from = None;
        for i in 0..count {
            let cond = self.kid(l, i * 2);
            if cond != 0 {
                let t = self.eval(cond, scope, this)?;
                if self.same(v, t) {
                    from = Some(i);
                    break;
                }
            }
        }
        let from = from.or_else(|| (0..count).find(|i| self.kid(l, i * 2) == 0)).unwrap_or(count);
        for i in from..count {
            match self.exec(self.kid(l, i * 2 + 1), scope, this)? {
                Flow::On => {}
                Flow::Break(0) => return Ok(Flow::On),
                f => return Ok(f),
            }
        }
        Ok(Flow::On)
    }

    fn run_loop(&mut self, n: u32, scope: u32, this: Val, label: u32) -> Run<Flow> {
        match self.nodes[n as usize] {
            Node::While(cond, body) => loop {
                let t = self.eval(cond, scope, this)?;
                if !self.truthy(t) {
                    return Ok(Flow::On);
                }
                if let Some(f) = loop_on(self.exec(body, scope, this)?, label) {
                    return Ok(f);
                }
            },
            Node::Until(cond, body) => loop {
                if let Some(f) = loop_on(self.exec(body, scope, this)?, label) {
                    return Ok(f);
                }
                let t = self.eval(cond, scope, this)?;
                if !self.truthy(t) {
                    return Ok(Flow::On);
                }
            },
            Node::For([first, cond, step], body) => {
                let own = declares(self, first);
                let mut inner = if own { self.new_scope(scope)? } else { scope };
                self.exec(first, inner, this)?;
                loop {
                    if cond != 0 {
                        let t = self.eval(cond, inner, this)?;
                        if !self.truthy(t) {
                            return Ok(Flow::On);
                        }
                    }
                    let objects = self.objs.len();
                    if let Some(f) = loop_on(self.exec(body, inner, this)?, label) {
                        return Ok(f);
                    }
                    // A function made in this round keeps the round's own variables.
                    if own && self.objs.len() > objects {
                        let vars = self.scopes[inner as usize].vars.clone();
                        inner = self.new_scope(scope)?;
                        self.scopes[inner as usize].vars = vars;
                    }
                    if step != 0 {
                        self.eval(step, inner, this)?;
                    }
                }
            }
            Node::Each(values, target, over, body) => {
                let o = self.eval(over, scope, this)?;
                let mut all = vec![];
                match o {
                    Val::Str(s) if values => {
                        for c in self.strs[s as usize].clone().chars() {
                            all.push(self.new_str(c.to_string())?);
                        }
                    }
                    Val::Obj(id) if values => all = self.objs[id as usize].items.clone(),
                    _ if values => return self.raise("TypeError", "that is not a list"),
                    _ => {
                        for k in self.keys_of(o)? {
                            all.push(self.new_str(k)?);
                        }
                    }
                }
                self.charge(all.len() * 16)?;
                for v in all {
                    let mut inner = scope;
                    match self.nodes[target as usize] {
                        Node::Declare(true, name, _) => {
                            inner = self.new_scope(scope)?;
                            self.set_own(inner, name, v);
                        }
                        Node::Declare(false, name, _) => self.assign_name(scope, name, v)?,
                        _ => self.store(target, scope, this, v)?,
                    }
                    if let Some(f) = loop_on(self.exec(body, inner, this)?, label) {
                        return Ok(f);
                    }
                }
                Ok(Flow::On)
            }
            _ => Ok(Flow::On),
        }
    }

    fn new_scope(&mut self, up: u32) -> Run<u32> {
        self.charge(64)?;
        self.scopes.push(Scope { vars: vec![], up });
        Ok(self.scopes.len() as u32 - 1)
    }

    /// Where a variable is: its scope and its place there.
    pub fn find_var(&mut self, scope: u32, name: u32) -> Option<(usize, usize)> {
        let mut s = scope as usize;
        loop {
            let vars = &self.scopes[s].vars;
            let at = vars.iter().position(|v| v.0 == name);
            self.steps += at.unwrap_or(vars.len()) as u64 / 8;
            if at.is_some() || s == 0 {
                return at.map(|i| (s, i));
            }
            s = self.scopes[s].up as usize;
        }
    }

    pub fn assign_name(&mut self, scope: u32, name: u32, v: Val) -> Run<()> {
        if let Some((s, i)) = self.find_var(scope, name) {
            self.scopes[s].vars[i].1 = v;
            return Ok(());
        }
        self.charge(32)?;
        self.scopes[0].vars.push((name, v));
        Ok(())
    }

    fn name_value(&mut self, scope: u32, name: u32) -> Run<Option<Val>> {
        if let Some((s, i)) = self.find_var(scope, name) {
            return Ok(Some(self.scopes[s].vars[i].1));
        }
        if let Some(&v) = self.globals.get(&name) {
            return Ok(Some(v));
        }
        let s = self.name(name);
        // The document is the global object.
        if let Some(v) = self.doc_value(&s)? {
            return Ok(Some(v));
        }
        if s.starts_with("AF") || is_global_function(&s) {
            let f = self.native('\0', &s)?;
            self.globals.insert(name, f);
            return Ok(Some(f));
        }
        Ok(None)
    }

    /// Gives what node `n` names the value `v`.
    fn store(&mut self, n: u32, scope: u32, this: Val, v: Val) -> Run<()> {
        match self.nodes[n as usize] {
            Node::Name(name) => {
                if self.find_var(scope, name).is_none() && self.set_doc(&self.name(name), v)? {
                    return Ok(());
                }
                self.assign_name(scope, name, v)
            }
            Node::Member(o, name) => {
                let on = self.eval(o, scope, this)?;
                self.set_member(on, name, v)
            }
            Node::Index(o, i) => {
                let on = self.eval(o, scope, this)?;
                let k = self.eval(i, scope, this)?;
                self.set_at(on, k, v)
            }
            _ => Ok(()),
        }
    }

    pub fn eval(&mut self, n: u32, scope: u32, this: Val) -> Run<Val> {
        self.tick(1)?;
        if let Node::Num(v) = self.nodes[n as usize] {
            return Ok(Val::Num(v));
        }
        self.deeper_call()?;
        let v = self.eval_node(n, scope, this)?;
        self.depth -= 1;
        Ok(v)
    }

    fn eval_node(&mut self, n: u32, scope: u32, this: Val) -> Run<Val> {
        match self.nodes[n as usize] {
            Node::Num(v) => Ok(Val::Num(v)),
            Node::Str(s) => self.new_str(self.name(s)),
            Node::Name(name) => match self.name_value(scope, name)? {
                Some(v) => Ok(v),
                None => self.raise("ReferenceError", &format!("{} is not defined", self.name(name))),
            },
            Node::This => Ok(this),
            Node::True => Ok(Val::Bool(true)),
            Node::False => Ok(Val::Bool(false)),
            Node::Null => Ok(Val::Null),
            Node::Func(code) => self.closure(code, scope, this),
            Node::Cond(cond, yes, no) => {
                let t = self.eval(cond, scope, this)?;
                self.eval(if self.truthy(t) { yes } else { no }, scope, this)
            }
            Node::And(a, b) => {
                let v = self.eval(a, scope, this)?;
                if self.truthy(v) { self.eval(b, scope, this) } else { Ok(v) }
            }
            Node::Or(a, b) => {
                let v = self.eval(a, scope, this)?;
                if self.truthy(v) { Ok(v) } else { self.eval(b, scope, this) }
            }
            Node::Nullish(a, b) => {
                let v = self.eval(a, scope, this)?;
                if matches!(v, Val::Undef | Val::Null) { self.eval(b, scope, this) } else { Ok(v) }
            }
            Node::Comma(a, b) => {
                self.eval(a, scope, this)?;
                self.eval(b, scope, this)
            }
            Node::Binary(..) => self.sum(n, scope, this),
            Node::Member(o, name) => {
                let on = self.eval(o, scope, this)?;
                self.get_member(on, name)
            }
            Node::Maybe(o, name) => {
                let on = self.eval(o, scope, this)?;
                if matches!(on, Val::Undef | Val::Null) { Ok(Val::Undef) } else { self.get_member(on, name) }
            }
            Node::Index(o, i) => {
                let on = self.eval(o, scope, this)?;
                let k = self.eval(i, scope, this)?;
                self.get_at(on, k)
            }
            Node::Unary(op, a) => self.unary(op, a, scope, this),
            Node::Step(before, by, a) => {
                let had = self.eval(a, scope, this)?;
                let v = self.number_of(had)?;
                self.store(a, scope, this, Val::Num(v + by))?;
                Ok(Val::Num(if before { v + by } else { v }))
            }
            Node::Assign(op, a, b) => {
                let v = if op == Op::Assign {
                    self.eval(b, scope, this)?
                } else {
                    let had = self.eval(a, scope, this)?;
                    let by = self.eval(b, scope, this)?;
                    self.operate(op, had, by)?
                };
                self.store(a, scope, this, v)?;
                Ok(v)
            }
            Node::Array(l) => {
                let mut items = vec![];
                for i in 0..l.len {
                    let k = self.kid(l, i);
                    items.push(if k == 0 { Val::Undef } else { self.eval(k, scope, this)? });
                }
                self.new_array(items)
            }
            Node::Object(l) => {
                let o = Val::Obj(self.new_plain()?);
                for i in 0..l.len / 2 {
                    let key = self.eval(self.kid(l, i * 2), scope, this)?;
                    let v = self.eval(self.kid(l, i * 2 + 1), scope, this)?;
                    self.set_at(o, key, v)?;
                }
                Ok(o)
            }
            Node::Regex(source, flags) => self.new_regex(&self.name(source), &self.name(flags)),
            Node::Call(f, l) => self.call(f, l, scope, this),
            Node::New(f, l) => {
                let on = self.eval(f, scope, this)?;
                let args = self.arguments(l, scope, this)?;
                self.construct(on, &args)
            }
            _ => Ok(Val::Undef),
        }
    }

    /// A chain of operators. A long sum leans to the left; it is walked, so that its length does not count as depth.
    fn sum(&mut self, n: u32, scope: u32, this: Val) -> Run<Val> {
        let (mut rest, mut first) = (vec![], n);
        while let Node::Binary(op, l, r) = self.nodes[first as usize] {
            rest.push((op, r));
            first = l;
        }
        let mut x = self.eval(first, scope, this)?;
        for (op, r) in rest.into_iter().rev() {
            let y = self.eval(r, scope, this)?;
            x = self.operate(op, x, y)?;
        }
        Ok(x)
    }

    fn arguments(&mut self, l: List, scope: u32, this: Val) -> Run<Vec<Val>> {
        let mut out = Vec::with_capacity(l.len as usize);
        for i in 0..l.len {
            out.push(self.eval(self.kid(l, i), scope, this)?);
        }
        Ok(out)
    }

    fn call(&mut self, f: u32, l: List, scope: u32, this: Val) -> Run<Val> {
        self.deeper_call()?;
        let depth = self.depth;
        let out = match self.nodes[f as usize] {
            Node::Member(o, name) | Node::Maybe(o, name) => {
                let on = self.eval(o, scope, this)?;
                if matches!((on, self.nodes[f as usize]), (Val::Undef | Val::Null, Node::Maybe(..))) {
                    Val::Undef
                } else {
                    let args = self.arguments(l, scope, this)?;
                    self.call_member(on, name, &args)?
                }
            }
            Node::Index(o, i) => {
                let on = self.eval(o, scope, this)?;
                let k = self.eval(i, scope, this)?;
                let args = self.arguments(l, scope, this)?;
                let g = self.get_at(on, k)?;
                self.call_value(g, on, &args)?
            }
            _ => {
                let g = self.eval(f, scope, this)?;
                let args = self.arguments(l, scope, this)?;
                self.call_value(g, Val::Obj(self.doc), &args)?
            }
        };
        self.depth = depth - 1;
        Ok(out)
    }

    /// Calls method `name` of `on`.
    fn call_member(&mut self, on: Val, name: u32, args: &[Val]) -> Run<Val> {
        // What a script put there comes first.
        if let Some(f) = self.own_value(on, name) {
            return self.call_value(f, on, args);
        }
        let (s, k) = (self.name(name), self.kind(on));
        if super::library::has_method(k, &s) {
            return self.method(k, &s, on, args);
        }
        let f = self.get_member(on, name)?;
        if matches!(f, Val::Undef) {
            if matches!(k, 'F' | 'D' | 'A' | 'U' | 'C' | 'E') {
                self.w.say(&format!("{s}() does nothing here"));
                return Ok(Val::Undef);
            }
            return self.raise("TypeError", &format!("{s} is not a function"));
        }
        self.call_value(f, on, args)
    }

    pub fn call_value(&mut self, f: Val, this: Val, args: &[Val]) -> Run<Val> {
        match (f, self.class(f)) {
            (Val::Obj(id), Some(Class::Func)) => self.invoke(id, this, args),
            (Val::Obj(id), Some(Class::Native)) => {
                let o = &self.objs[id as usize];
                let (name, k) = (self.name(o.code), char::from_u32(o.scope).unwrap_or('\0'));
                // The library takes more of the stack than a step of the script.
                self.depth += 3;
                self.deeper_call()?;
                let v = if k == '\0' { self.call_global(&name, args)? } else { self.method(k, &name, this, args)? };
                self.depth -= 4;
                Ok(v)
            }
            _ => self.raise("TypeError", "that is not a function"),
        }
    }

    fn invoke(&mut self, f: u32, this: Val, args: &[Val]) -> Run<Val> {
        self.deeper_call()?;
        let depth = self.depth;
        let Obj { code, scope: up, held, .. } = self.objs[f as usize];
        let c = code as usize;
        let (arrow, own) = (self.codes[c].arrow, self.codes[c].name);
        let this = if arrow { held } else { this };
        let objects = self.objs.len();
        let scope = self.new_scope(up)?;
        if own != 0 && !arrow && self.find_var(up, own).is_none() {
            // A function can call itself by its name.
            self.set_own(scope, own, Val::Obj(f));
        }
        for i in 0..self.codes[c].params.len() {
            let (name, other) = self.codes[c].params[i];
            let mut v = args.get(i).copied().unwrap_or(Val::Undef);
            if matches!(v, Val::Undef) && other != 0 {
                v = self.eval(other, scope, this)?;
            }
            self.set_own(scope, name, v);
        }
        if self.codes[c].uses_arguments {
            let all = self.new_array(args.to_vec())?;
            let name = self.atom("arguments");
            self.set_own(scope, name, all);
        }
        self.declare_vars(code, scope)?;
        self.declare_inner(code, scope, this)?;
        let out = match self.exec_all(self.codes[c].body, scope, this)? {
            Flow::Return(v) => v,
            _ => Val::Undef,
        };
        self.depth = depth - 1;
        // Nothing can refer to the scope of a call that made no object.
        if self.objs.len() == objects && self.scopes.len() == scope as usize + 1 {
            self.scopes.pop();
            self.bytes = self.bytes.saturating_sub(64);
            self.total = self.total.saturating_sub(64);
        }
        Ok(out)
    }

    fn construct(&mut self, f: Val, args: &[Val]) -> Run<Val> {
        match (f, self.class(f)) {
            (Val::Obj(id), Some(Class::Func)) => {
                let key = self.atom("prototype");
                let proto = if let Val::Obj(p) = self.get_member(f, key)? { p } else { Proto::Object as u32 };
                let made = Val::Obj(self.add_obj(Obj::new(Class::Plain, proto))?);
                let out = self.invoke(id, made, args)?;
                Ok(if matches!(out, Val::Obj(_)) { out } else { made })
            }
            (Val::Obj(id), Some(Class::Native)) => {
                let name = self.name(self.objs[id as usize].code);
                self.construct_native(&name, args)
            }
            _ => self.raise("TypeError", "that is not a constructor"),
        }
    }

    fn unary(&mut self, op: Op, a: u32, scope: u32, this: Val) -> Run<Val> {
        if op == Op::Delete {
            match self.nodes[a as usize] {
                Node::Member(o, name) => {
                    let on = self.eval(o, scope, this)?;
                    self.remove_own(on, name);
                }
                Node::Index(o, i) => {
                    let on = self.eval(o, scope, this)?;
                    let k = self.eval(i, scope, this)?;
                    let name = self.key(k)?;
                    self.remove_own(on, name);
                }
                _ => {}
            }
            return Ok(Val::Bool(true));
        }
        if let (Op::Typeof, Node::Name(name)) = (op, self.nodes[a as usize])
            && self.name_value(scope, name)?.is_none()
        {
            return self.new_str("undefined");
        }
        let v = self.eval(a, scope, this)?;
        Ok(match op {
            Op::Typeof => {
                let s = match v {
                    Val::Undef => "undefined",
                    Val::Null => "object",
                    Val::Bool(_) => "boolean",
                    Val::Num(_) => "number",
                    Val::Str(_) => "string",
                    Val::Obj(_) if matches!(self.class(v), Some(Class::Func | Class::Native)) => "function",
                    Val::Obj(_) => "object",
                };
                self.new_str(s)?
            }
            Op::Not => Val::Bool(!self.truthy(v)),
            Op::Minus => Val::Num(-self.number_of(v)?),
            Op::Plus => Val::Num(self.number_of(v)?),
            Op::Flip => Val::Num((!whole32(self.number_of(v)?)).into()),
            _ => Val::Undef,
        })
    }

    fn operate(&mut self, op: Op, x: Val, y: Val) -> Run<Val> {
        match op {
            Op::Add => {
                let (a, b) = (self.primitive(x)?, self.primitive(y)?);
                if matches!(a, Val::Str(_)) || matches!(b, Val::Str(_)) {
                    let s = self.to_text(a) + &self.to_text(b);
                    self.tick(s.len() / 64)?;
                    return self.new_str(s);
                }
                return Ok(Val::Num(self.number_of(a)? + self.number_of(b)?));
            }
            Op::Same => return Ok(Val::Bool(self.same(x, y))),
            Op::NotSame => return Ok(Val::Bool(!self.same(x, y))),
            Op::Eq => return self.loose(x, y).map(Val::Bool),
            Op::Ne => return self.loose(x, y).map(|b| Val::Bool(!b)),
            Op::Lt | Op::Gt | Op::Le | Op::Ge => {
                let (a, b) = (self.primitive(x)?, self.primitive(y)?);
                let order = if let (Val::Str(s), Val::Str(t)) = (a, b) {
                    let (s, t) = (self.strs[s as usize].clone(), self.strs[t as usize].clone());
                    self.tick(s.len().min(t.len()) / 64)?;
                    Some(s.cmp(&t))
                } else { self.number_of(a)?.partial_cmp(&self.number_of(b)?) };
                return Ok(Val::Bool(order.is_some_and(|o| match op {
                    Op::Lt => o.is_lt(),
                    Op::Gt => o.is_gt(),
                    Op::Le => o.is_le(),
                    _ => o.is_ge(),
                })));
            }
            Op::In => {
                let s = self.text_of(x)?;
                let own = self.keys_of(y)?.contains(&s);
                return Ok(Val::Bool(own || (matches!(y, Val::Obj(_)) && super::library::has_method(self.kind(y), &s))));
            }
            Op::Instance => return self.is_instance(x, y).map(Val::Bool),
            _ => {}
        }
        let (a, b) = (self.number_of(x)?, self.number_of(y)?);
        let by = whole32(b) as u32 & 31;
        Ok(Val::Num(match op {
            Op::Sub => a - b,
            Op::Mul => a * b,
            Op::Div => a / b,
            Op::Mod => a % b,
            Op::Pow => power(a, b),
            Op::And => (whole32(a) & whole32(b)).into(),
            Op::Or => (whole32(a) | whole32(b)).into(),
            Op::Xor => (whole32(a) ^ whole32(b)).into(),
            Op::Shl => (whole32(a) << by).into(),
            Op::Shr => (whole32(a) >> by).into(),
            Op::Ushr => (whole32(a) as u32 >> by).into(),
            _ => f64::NAN,
        }))
    }
}

/// `a` to the power of `b`, which JavaScript leaves open where 1 is raised to no certain number.
pub fn power(a: f64, b: f64) -> f64 { if b.is_nan() || (a.abs() == 1.0 && b.is_infinite()) { f64::NAN } else { a.powf(b) } }
