//! Reads a script into nodes.
use super::lex::{BadScript, Sort, Tok, lex};
use super::number::number_text;
use super::value::Vm;

/// Code of a function.
#[derive(Default)]
pub struct Code {
    pub name: u32,
    /// Names, and what each stands for when it is not given.
    pub params: Vec<(u32, u32)>,
    pub vars: Vec<u32>,
    /// Functions declared inside, which exist from the start.
    pub inner: Vec<(u32, u32)>,
    pub body: List,
    pub arrow: bool,
    pub uses_arguments: bool,
}

/// A stretch of `Vm::kids`.
#[derive(Clone, Copy, Default)]
pub struct List {
    pub from: u32,
    pub len: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Pow,
    Shl,
    Shr,
    Ushr,
    And,
    Or,
    Xor,
    Eq,
    Ne,
    Same,
    NotSame,
    Lt,
    Gt,
    Le,
    Ge,
    In,
    Instance,
    Assign,
    Not,
    Flip,
    Plus,
    Minus,
    Typeof,
    Void,
    Delete,
}

/// An expression or a statement. Numbers name other nodes, 0 for none.
#[derive(Clone, Copy)]
pub enum Node {
    Nothing,
    Num(f64),
    Str(u32),
    Name(u32),
    This,
    True,
    False,
    Null,
    Array(List),
    /// Keys, each followed by its value.
    Object(List),
    Func(u32),
    Regex(u32, u32),
    Unary(Op, u32),
    /// Before the value or after it, up or down.
    Step(bool, f64, u32),
    Binary(Op, u32, u32),
    And(u32, u32),
    Or(u32, u32),
    Nullish(u32, u32),
    Assign(Op, u32, u32),
    Cond(u32, u32, u32),
    Call(u32, List),
    New(u32, List),
    Member(u32, u32),
    /// `?.`
    Maybe(u32, u32),
    Index(u32, u32),
    Comma(u32, u32),
    /// `true` for `let` and `const`, which belong to their block.
    Declare(bool, u32, u32),
    /// `true` when something in it belongs to it.
    Block(List, bool),
    /// Several declarations.
    Several(List),
    If(u32, u32, u32),
    For([u32; 3], u32),
    /// Walks keys, or values when `true`. The target is a declaration or an expression.
    Each(bool, u32, u32, u32),
    While(u32, u32),
    Until(u32, u32),
    Return(u32),
    Break(u32),
    Continue(u32),
    Throw(u32),
    /// Block, the name for what was thrown, catch, finally.
    Try(u32, u32, u32, u32),
    /// Cases are a test, 0 for `default`, and a block.
    Switch(u32, List),
    Label(u32, u32),
}

struct Parser<'v> {
    vm: &'v mut Vm,
    toks: Vec<Tok>,
    templates: Vec<Vec<String>>,
    at: usize,
    depth: u32,
    /// What the functions around this point declare, the innermost last.
    open: Vec<Code>,
    /// `in` ends an expression, in the head of a loop.
    no_in: bool,
}

/// How deep a script may nest.
const MAX_NESTED: u32 = 100;

type Read<T> = Result<T, BadScript>;

/// Reads `source`, and answers the number of its code.
pub fn parse(vm: &mut Vm, source: &str) -> Read<u32> {
    let l = lex(vm, source)?;
    let mut p = Parser { vm, toks: l.toks, templates: l.templates, at: 0, depth: 0, open: vec![Code::default()], no_in: false };
    let mut body = vec![];
    while p.peek().kind != Sort::End {
        body.push(p.statement()?);
    }
    Ok(p.close(&body))
}

fn is_reserved(s: &str) -> bool {
    matches!(
        s,
        "var"
            | "function"
            | "if"
            | "else"
            | "for"
            | "while"
            | "do"
            | "return"
            | "break"
            | "continue"
            | "new"
            | "delete"
            | "typeof"
            | "void"
            | "in"
            | "instanceof"
            | "this"
            | "null"
            | "true"
            | "false"
            | "switch"
            | "case"
            | "default"
            | "throw"
            | "try"
            | "catch"
            | "finally"
            | "class"
            | "const"
            | "with"
    )
}

/// How tightly an operator binds, and which it is.
fn strength(s: &str) -> Option<(u32, Op)> {
    Some(match s {
        "|" => (4, Op::Or),
        "^" => (5, Op::Xor),
        "&" => (6, Op::And),
        "==" => (7, Op::Eq),
        "!=" => (7, Op::Ne),
        "===" => (7, Op::Same),
        "!==" => (7, Op::NotSame),
        "<" => (8, Op::Lt),
        ">" => (8, Op::Gt),
        "<=" => (8, Op::Le),
        ">=" => (8, Op::Ge),
        "in" => (8, Op::In),
        "instanceof" => (8, Op::Instance),
        "<<" => (9, Op::Shl),
        ">>" => (9, Op::Shr),
        ">>>" => (9, Op::Ushr),
        "+" => (10, Op::Add),
        "-" => (10, Op::Sub),
        "*" => (11, Op::Mul),
        "/" => (11, Op::Div),
        "%" => (11, Op::Mod),
        "**" => (12, Op::Pow),
        // These three have nodes of their own.
        "??" => (1, Op::Void),
        "||" => (2, Op::Void),
        "&&" => (3, Op::Void),
        _ => return None,
    })
}

/// Whether statement `n` declares something of its block.
pub fn declares(vm: &Vm, n: u32) -> bool {
    match vm.nodes[n as usize] {
        Node::Declare(own, ..) => own,
        Node::Several(l) => l.len > 0 && declares(vm, vm.kids[l.from as usize]),
        _ => false,
    }
}

impl Parser<'_> {
    fn peek(&self) -> Tok { self.toks[self.at] }

    fn step(&mut self) -> Tok {
        let t = self.toks[self.at];
        self.at = (self.at + 1).min(self.toks.len() - 1);
        t
    }

    fn is(&self, at: usize, kind: Sort, s: &str) -> bool {
        self.toks.get(at).is_some_and(|t| t.kind == kind && &*self.vm.names[t.text as usize] == s)
    }

    fn is_sign(&self, s: &str) -> bool { self.is(self.at, Sort::Sign, s) }
    fn is_word(&self, s: &str) -> bool { self.is(self.at, Sort::Word, s) }

    fn take_sign(&mut self, s: &str) -> bool {
        let yes = self.is_sign(s);
        self.at += usize::from(yes);
        yes
    }

    fn take_word(&mut self, s: &str) -> bool {
        let yes = self.is_word(s);
        self.at += usize::from(yes);
        yes
    }

    fn bad<T>(&self, why: impl Into<String>) -> Read<T> { Err(BadScript { why: why.into(), at: self.peek().at }) }

    fn want(&mut self, s: &str) -> Read<()> { if self.take_sign(s) { Ok(()) } else { self.bad(format!("missing {s}")) } }

    fn ends_statement(&mut self) -> Read<()> {
        if self.take_sign(";") || self.is_sign("}") || self.peek().fresh { Ok(()) } else { self.bad("missing ;") }
    }

    fn a_name(&mut self) -> Read<u32> {
        let t = self.peek();
        if t.kind != Sort::Word || is_reserved(&self.vm.names[t.text as usize]) {
            return self.bad("missing a name");
        }
        self.at += 1;
        Ok(t.text)
    }

    fn put(&mut self, n: Node) -> u32 {
        self.vm.nodes.push(n);
        self.vm.nodes.len() as u32 - 1
    }

    fn keep(&mut self, all: &[u32]) -> List {
        let from = self.vm.kids.len() as u32;
        self.vm.kids.extend(all);
        List { from, len: all.len() as u32 }
    }

    fn innermost(&mut self) -> &mut Code { self.open.last_mut().expect("code is open until the script ends") }

    /// Ends the innermost function.
    fn close(&mut self, body: &[u32]) -> u32 {
        let body = self.keep(body);
        let code = self.open.pop().unwrap_or_default();
        self.vm.codes.push(Code { body, ..code });
        self.vm.codes.len() as u32 - 1
    }

    fn deeper<T>(&mut self, read: impl FnOnce(&mut Self) -> Read<T>) -> Read<T> {
        self.depth += 1;
        if self.depth > MAX_NESTED {
            return self.bad("nested too deep");
        }
        let out = read(self)?;
        self.depth -= 1;
        Ok(out)
    }

    /// Reads what stands in brackets of some kind, where `in` is an operator again.
    fn inside<T>(&mut self, read: impl FnOnce(&mut Self) -> Read<T>) -> Read<T> {
        let no_in = std::mem::replace(&mut self.no_in, false);
        let out = read(self)?;
        self.no_in = no_in;
        Ok(out)
    }

    fn statement(&mut self) -> Read<u32> { self.deeper(Self::one_statement) }

    fn one_statement(&mut self) -> Read<u32> {
        if self.is_sign("{") {
            return self.block();
        }
        if self.take_sign(";") {
            return Ok(0);
        }
        let t = self.peek();
        if t.kind == Sort::Word {
            let word = self.vm.names[t.text as usize].clone();
            let named = self.toks.get(self.at + 1).is_some_and(|t| t.kind == Sort::Word);
            if !is_reserved(&word) && self.is(self.at + 1, Sort::Sign, ":") {
                self.at += 2;
                let body = self.statement()?;
                return Ok(self.put(Node::Label(t.text, body)));
            }
            if let Some(n) = self.keyword(&word, named)? {
                return Ok(n);
            }
        }
        let n = self.expression()?;
        self.ends_statement()?;
        Ok(n)
    }

    /// The statement that starts with `word`, if that starts one. `named` says that a word follows it.
    fn keyword(&mut self, word: &str, named: bool) -> Read<Option<u32>> {
        let node = match word {
            "let" if !named => return Ok(None),
            "var" | "let" | "const" => {
                self.at += 1;
                let n = self.declarations(word != "var")?;
                self.ends_statement()?;
                return Ok(Some(n));
            }
            "function" => {
                self.at += 1;
                let name = self.a_name()?;
                let code = self.function(name)?;
                self.innermost().inner.push((name, code));
                return Ok(Some(0));
            }
            "if" => return self.chain().map(Some),
            "for" => {
                self.at += 1;
                return self.for_loop().map(Some);
            }
            "while" => {
                self.at += 1;
                let cond = self.in_parens()?;
                Node::While(cond, self.statement()?)
            }
            "do" => {
                self.at += 1;
                let body = self.statement()?;
                if !self.take_word("while") {
                    return self.bad("missing while");
                }
                let cond = self.in_parens()?;
                self.take_sign(";");
                Node::Until(cond, body)
            }
            "return" => {
                self.at += 1;
                let bare = self.is_sign(";") || self.is_sign("}") || self.peek().fresh;
                let v = if bare { 0 } else { self.expression()? };
                self.ends_statement()?;
                Node::Return(v)
            }
            "break" | "continue" => {
                self.at += 1;
                let label = if !self.peek().fresh && self.peek().kind == Sort::Word { self.a_name()? } else { 0 };
                self.ends_statement()?;
                if word == "break" { Node::Break(label) } else { Node::Continue(label) }
            }
            "throw" => {
                self.at += 1;
                let v = self.expression()?;
                self.ends_statement()?;
                Node::Throw(v)
            }
            "try" => {
                self.at += 1;
                let body = self.block()?;
                let (mut name, mut caught, mut last) = (0, 0, 0);
                if self.take_word("catch") {
                    if self.take_sign("(") {
                        name = self.a_name()?;
                        self.want(")")?;
                    }
                    caught = self.block()?;
                }
                if self.take_word("finally") {
                    last = self.block()?;
                }
                if caught == 0 && last == 0 {
                    return self.bad("missing catch");
                }
                Node::Try(body, name, caught, last)
            }
            "switch" => {
                self.at += 1;
                self.switch_on()?
            }
            _ => return Ok(None),
        };
        Ok(Some(self.put(node)))
    }

    /// `if`. An `else if` goes on here instead of deeper, since some forms have long chains of them.
    fn chain(&mut self) -> Read<u32> {
        let (mut tests, mut last) = (vec![], 0);
        while self.take_word("if") {
            let cond = self.in_parens()?;
            tests.push((cond, self.statement()?));
            if !self.take_word("else") {
                break;
            }
            if !self.is_word("if") {
                last = self.statement()?;
            }
        }
        for (cond, yes) in tests.into_iter().rev() {
            last = self.put(Node::If(cond, yes, last));
        }
        Ok(last)
    }

    /// Statements up to the brace that ends them.
    fn until_brace(&mut self) -> Read<Vec<u32>> {
        let mut all = vec![];
        while !self.take_sign("}") {
            if self.peek().kind == Sort::End {
                return self.bad("missing }");
            }
            all.push(self.statement()?);
        }
        Ok(all)
    }

    fn block(&mut self) -> Read<u32> {
        self.want("{")?;
        let all = self.until_brace()?;
        let own = all.iter().any(|&n| declares(self.vm, n));
        let list = self.keep(&all);
        Ok(self.put(Node::Block(list, own)))
    }

    fn declarations(&mut self, own: bool) -> Read<u32> {
        let mut all = vec![];
        loop {
            let name = self.a_name()?;
            if !own && !self.innermost().vars.contains(&name) {
                self.innermost().vars.push(name);
            }
            let v = if self.take_sign("=") { self.assignment()? } else { 0 };
            all.push(self.put(Node::Declare(own, name, v)));
            if !self.take_sign(",") {
                break;
            }
        }
        if let [one] = all[..] {
            return Ok(one);
        }
        let list = self.keep(&all);
        Ok(self.put(Node::Several(list)))
    }

    fn in_parens(&mut self) -> Read<u32> {
        self.want("(")?;
        let n = self.expression()?;
        self.want(")")?;
        Ok(n)
    }

    fn for_loop(&mut self) -> Read<u32> {
        self.want("(")?;
        let mut first = 0;
        self.no_in = true;
        if self.is_word("var") || self.is_word("let") || self.is_word("const") {
            let own = !self.is_word("var");
            self.at += 1;
            first = self.declarations(own)?;
        } else if !self.is_sign(";") {
            first = self.expression()?;
        }
        self.no_in = false;
        let values = self.is_word("of");
        if first != 0 && (values || self.is_word("in")) {
            self.at += 1;
            let over = self.expression()?;
            self.want(")")?;
            let body = self.statement()?;
            return Ok(self.put(Node::Each(values, first, over, body)));
        }
        self.want(";")?;
        let cond = if self.is_sign(";") { 0 } else { self.expression()? };
        self.want(";")?;
        let step = if self.is_sign(")") { 0 } else { self.expression()? };
        self.want(")")?;
        let body = self.statement()?;
        Ok(self.put(Node::For([first, cond, step], body)))
    }

    fn switch_on(&mut self) -> Read<Node> {
        let on = self.in_parens()?;
        self.want("{")?;
        let mut all = vec![];
        while !self.take_sign("}") {
            let cond = if self.take_word("case") {
                self.expression()?
            } else if self.take_word("default") {
                0
            } else { return self.bad("missing case") };
            self.want(":")?;
            let mut body = vec![];
            while !self.is_word("case") && !self.is_word("default") && !self.is_sign("}") {
                if self.peek().kind == Sort::End {
                    return self.bad("missing }");
                }
                body.push(self.statement()?);
            }
            let list = self.keep(&body);
            all.extend([cond, self.put(Node::Block(list, false))]);
        }
        Ok(Node::Switch(on, self.keep(&all)))
    }

    /// Reads the parameters and the body of a function, after its name.
    fn function(&mut self, name: u32) -> Read<u32> {
        self.open.push(Code { name, ..Code::default() });
        self.want("(")?;
        self.parameters()?;
        self.function_body()
    }

    fn parameters(&mut self) -> Read<()> {
        while !self.take_sign(")") {
            let name = self.a_name()?;
            let v = if self.take_sign("=") { self.assignment()? } else { 0 };
            self.innermost().params.push((name, v));
            if !self.is_sign(")") {
                self.want(",")?;
            }
        }
        Ok(())
    }

    fn function_body(&mut self) -> Read<u32> {
        self.want("{")?;
        let body = self.inside(Self::until_brace)?;
        Ok(self.close(&body))
    }

    fn expression(&mut self) -> Read<u32> {
        let mut n = self.assignment()?;
        while self.take_sign(",") {
            let next = self.assignment()?;
            n = self.put(Node::Comma(n, next));
        }
        Ok(n)
    }

    /// Whether an arrow's parameters start here.
    fn arrow_ahead(&self) -> bool {
        if self.peek().kind == Sort::Word {
            return self.is(self.at + 1, Sort::Sign, "=>");
        }
        if !self.is_sign("(") {
            return false;
        }
        let mut deep = 0;
        for (i, t) in self.toks.iter().enumerate().skip(self.at).filter(|(_, t)| t.kind == Sort::Sign) {
            match &*self.vm.names[t.text as usize] {
                "(" => deep += 1,
                ")" if deep == 1 => return self.is(i + 1, Sort::Sign, "=>"),
                ")" => deep -= 1,
                "{" | ";" => return false,
                _ => {}
            }
        }
        false
    }

    fn arrow(&mut self) -> Read<u32> {
        self.open.push(Code { arrow: true, ..Code::default() });
        if self.take_sign("(") {
            self.parameters()?;
        } else {
            let name = self.a_name()?;
            self.innermost().params.push((name, 0));
        }
        self.want("=>")?;
        let code = if self.is_sign("{") {
            self.function_body()?
        } else {
            let v = self.assignment()?;
            let back = self.put(Node::Return(v));
            self.close(&[back])
        };
        Ok(self.put(Node::Func(code)))
    }

    fn assignment(&mut self) -> Read<u32> {
        self.deeper(|p| {
            if p.arrow_ahead() {
                return p.arrow();
            }
            let left = p.conditional()?;
            let t = p.peek();
            if t.kind != Sort::Sign {
                return Ok(left);
            }
            let op = match &*p.vm.names[t.text as usize] {
                "=" => Op::Assign,
                "+=" => Op::Add,
                "-=" => Op::Sub,
                "*=" => Op::Mul,
                "/=" => Op::Div,
                "%=" => Op::Mod,
                "**=" => Op::Pow,
                "<<=" => Op::Shl,
                ">>=" => Op::Shr,
                ">>>=" => Op::Ushr,
                "&=" => Op::And,
                "|=" => Op::Or,
                "^=" => Op::Xor,
                _ => return Ok(left),
            };
            if !matches!(p.vm.nodes[left as usize], Node::Name(_) | Node::Member(..) | Node::Index(..)) {
                return p.bad("nothing to assign to");
            }
            p.at += 1;
            let right = p.assignment()?;
            Ok(p.put(Node::Assign(op, left, right)))
        })
    }

    fn conditional(&mut self) -> Read<u32> {
        let cond = self.binary(0)?;
        if !self.take_sign("?") {
            return Ok(cond);
        }
        let yes = self.inside(Self::assignment)?;
        self.want(":")?;
        let no = self.assignment()?;
        Ok(self.put(Node::Cond(cond, yes, no)))
    }

    fn binary(&mut self, least: u32) -> Read<u32> {
        let mut left = self.unary()?;
        loop {
            let t = self.peek();
            if !matches!(t.kind, Sort::Sign | Sort::Word) {
                return Ok(left);
            }
            let Some((k, op)) = strength(&self.vm.names[t.text as usize]) else { return Ok(left) };
            if k <= least || (op == Op::In && self.no_in) {
                return Ok(left);
            }
            self.at += 1;
            let right = self.deeper(|p| p.binary(if op == Op::Pow { k - 1 } else { k }))?;
            left = self.put(match k {
                1 => Node::Nullish(left, right),
                2 => Node::Or(left, right),
                3 => Node::And(left, right),
                _ => Node::Binary(op, left, right),
            });
        }
    }

    fn unary(&mut self) -> Read<u32> {
        let t = self.peek();
        if matches!(t.kind, Sort::Sign | Sort::Word) {
            let make: fn(u32) -> Node = match &*self.vm.names[t.text as usize] {
                "!" => |v| Node::Unary(Op::Not, v),
                "~" => |v| Node::Unary(Op::Flip, v),
                "+" => |v| Node::Unary(Op::Plus, v),
                "-" => |v| Node::Unary(Op::Minus, v),
                "typeof" => |v| Node::Unary(Op::Typeof, v),
                "void" => |v| Node::Unary(Op::Void, v),
                "delete" => |v| Node::Unary(Op::Delete, v),
                "++" => |v| Node::Step(true, 1.0, v),
                "--" => |v| Node::Step(true, -1.0, v),
                _ => return self.postfix(),
            };
            self.at += 1;
            let v = self.deeper(Self::unary)?;
            return Ok(self.put(make(v)));
        }
        self.postfix()
    }

    fn postfix(&mut self) -> Read<u32> {
        let n = self.member()?;
        if !self.peek().fresh {
            if self.take_sign("++") {
                return Ok(self.put(Node::Step(false, 1.0, n)));
            }
            if self.take_sign("--") {
                return Ok(self.put(Node::Step(false, -1.0, n)));
            }
        }
        Ok(n)
    }

    fn arguments(&mut self) -> Read<List> {
        let mut all = vec![];
        while !self.take_sign(")") {
            all.push(self.assignment()?);
            if !self.is_sign(")") {
                self.want(",")?;
            }
        }
        Ok(self.keep(&all))
    }

    /// `new a.b(c)`: the arguments go to `new`.
    fn made(&mut self) -> Read<u32> {
        let mut f = if self.is_word("new") { self.deeper(Self::member)? } else { self.primary()? };
        loop {
            if self.take_sign(".") {
                let t = self.step();
                f = self.put(Node::Member(f, t.text));
            } else if self.take_sign("[") {
                let i = self.inside(Self::expression)?;
                self.want("]")?;
                f = self.put(Node::Index(f, i));
            } else {
                break;
            }
        }
        let args = if self.take_sign("(") { self.inside(Self::arguments)? } else { List::default() };
        Ok(self.put(Node::New(f, args)))
    }

    fn member(&mut self) -> Read<u32> {
        let mut n = if self.take_word("new") { self.made()? } else { self.primary()? };
        loop {
            let maybe = self.is_sign("?.");
            if maybe || self.is_sign(".") {
                self.at += 1;
                let t = self.peek();
                if t.kind != Sort::Word {
                    return self.bad("missing a name");
                }
                self.at += 1;
                n = self.put(if maybe { Node::Maybe(n, t.text) } else { Node::Member(n, t.text) });
            } else if self.take_sign("[") {
                let i = self.inside(Self::expression)?;
                self.want("]")?;
                n = self.put(Node::Index(n, i));
            } else if self.take_sign("(") {
                let args = self.inside(Self::arguments)?;
                n = self.put(Node::Call(n, args));
            } else {
                return Ok(n);
            }
        }
    }

    fn primary(&mut self) -> Read<u32> {
        let t = self.peek();
        let word = self.vm.names[t.text as usize].clone();
        let node = match t.kind {
            Sort::Num => Node::Num(t.num),
            Sort::Str => Node::Str(t.text),
            Sort::Regex => Node::Regex(t.text, t.flags),
            Sort::Template => {
                self.at += 1;
                return self.template(t.text as usize);
            }
            Sort::Word => match &*word {
                "this" => Node::This,
                "true" => Node::True,
                "false" => Node::False,
                "null" => Node::Null,
                "function" => {
                    self.at += 1;
                    let name = if self.peek().kind == Sort::Word { self.a_name()? } else { 0 };
                    let code = self.function(name)?;
                    return Ok(self.put(Node::Func(code)));
                }
                s if is_reserved(s) => return self.bad(format!("{s} does not belong here")),
                s => {
                    self.innermost().uses_arguments |= s == "arguments";
                    Node::Name(t.text)
                }
            },
            Sort::Sign => {
                self.at += 1;
                match &*word {
                    "(" => {
                        let n = self.inside(Self::expression)?;
                        self.want(")")?;
                        return Ok(n);
                    }
                    "[" => return self.inside(Self::array),
                    "{" => return self.inside(Self::object),
                    s => {
                        self.at -= 1;
                        return self.bad(format!("{s} does not belong here"));
                    }
                }
            }
            Sort::End => return self.bad("the script ends too early"),
        };
        self.at += 1;
        Ok(self.put(node))
    }

    fn array(&mut self) -> Read<u32> {
        let mut all = vec![];
        while !self.take_sign("]") {
            if self.take_sign(",") {
                all.push(0);
                continue;
            }
            all.push(self.assignment()?);
            if !self.is_sign("]") {
                self.want(",")?;
            }
        }
        let list = self.keep(&all);
        Ok(self.put(Node::Array(list)))
    }

    fn object(&mut self) -> Read<u32> {
        let mut all = vec![];
        while !self.take_sign("}") {
            let t = self.peek();
            let key = match t.kind {
                Sort::Word | Sort::Str => {
                    self.at += 1;
                    self.put(Node::Str(t.text))
                }
                Sort::Num => {
                    self.at += 1;
                    let name = self.vm.atom(&number_text(t.num));
                    self.put(Node::Str(name))
                }
                _ => {
                    self.want("[")?;
                    let key = self.assignment()?;
                    self.want("]")?;
                    key
                }
            };
            let v = if self.take_sign(":") {
                self.assignment()?
            } else if self.is_sign("(") {
                let code = self.deeper(|p| p.function(t.text))?;
                self.put(Node::Func(code))
            } else if t.kind == Sort::Word {
                self.put(Node::Name(t.text))
            } else { return self.bad("missing :") };
            all.extend([key, v]);
            if !self.is_sign("}") {
                self.want(",")?;
            }
        }
        let list = self.keep(&all);
        Ok(self.put(Node::Object(list)))
    }

    /// A template is a sum that starts with text.
    fn template(&mut self, n: usize) -> Read<u32> {
        let parts = std::mem::take(&mut self.templates[n]);
        let mut sum = 0;
        for (i, part) in parts.iter().enumerate() {
            let next = if i % 2 == 0 {
                let text = self.vm.atom(part);
                self.put(Node::Str(text))
            } else {
                // The expression is read in place of what follows, with the functions around it as they are.
                let l = lex(self.vm, part)?;
                let around = (std::mem::replace(&mut self.toks, l.toks), std::mem::replace(&mut self.templates, l.templates), self.at);
                self.at = 0;
                let v = self.deeper(Self::expression)?;
                if self.peek().kind != Sort::End {
                    return self.bad("a template that does not end");
                }
                (self.toks, self.templates, self.at) = around;
                v
            };
            sum = if i == 0 { next } else { self.put(Node::Binary(Op::Add, sum, next)) };
        }
        Ok(sum)
    }
}
