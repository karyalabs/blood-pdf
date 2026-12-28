//! Splits a script into words.
use super::value::{Vm, js_number};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    End,
    Num,
    Str,
    Word,
    Sign,
    Regex,
    Template,
}

#[derive(Clone, Copy)]
pub struct Tok {
    pub kind: Sort,
    pub num: f64,
    /// The text; for a regular expression its pattern, for a template its number.
    pub text: u32,
    pub flags: u32,
    /// Whether a line ends before it.
    pub fresh: bool,
    pub at: usize,
}

/// Why a script cannot be read, and where.
pub struct BadScript {
    pub why: String,
    pub at: usize,
}

fn bad<T>(why: &str, at: usize) -> Result<T, BadScript> { Err(BadScript { why: why.to_owned(), at }) }

#[derive(Default)]
pub struct Lexed {
    pub toks: Vec<Tok>,
    /// Text and expressions of templates in turn, starting and ending with text.
    pub templates: Vec<Vec<String>>,
}

/// Bytes a script may have.
const MAX_SOURCE: usize = 2 * 1024 * 1024;

const SIGNS: [&str; 57] = [
    ">>>=", "...", "===", "!==", "**=", "<<=", ">>=", ">>>", "&&=", "||=", "??=", "=>", "==", "!=", "<=", ">=", "&&", "||", "??", "?.", "++", "--",
    "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<", ">>", "**", "{", "}", "(", ")", "[", "]", ";", ",", "<", ">", "+", "-", "*", "/", "%", "&",
    "|", "^", "!", "~", "?", ":", "=", ".",
];

fn starts_name(c: u8) -> bool { c.is_ascii_alphabetic() || c == b'_' || c == b'$' || c >= 128 }

pub fn hex_value(c: u8) -> Option<u32> { char::from(c).to_digit(16) }

/// The value of `017`, as old scripts write octal numbers.
fn octal_number(s: &str) -> Option<f64> { s.chars().try_fold(0.0, |v, c| Some(v * 8.0 + f64::from(c.to_digit(8)?))) }

/// Reads the escape after the backslash at `i`, and answers where it ends.
fn read_escape(s: &str, i: usize, out: &mut String) -> usize {
    let b = s.as_bytes();
    let Some(c) = s[i + 1..].chars().next() else { return s.len() };
    let from = i + 1 + c.len_utf8();
    let wide = match c {
        'x' => 2,
        'u' => 4,
        _ => 0,
    };
    if wide > 0 {
        let braced = c == 'u' && b.get(from) == Some(&b'{');
        let start = if braced { from + 1 } else { from };
        let digits: Vec<u32> = b[start..].iter().take(if braced { 8 } else { wide }).map_while(|&c| hex_value(c)).collect();
        if !braced && digits.len() < wide {
            return from;
        }
        let v = digits.iter().fold(0u32, |v, d| v.wrapping_mul(16).wrapping_add(*d));
        out.push(char::from_u32(v).unwrap_or(char::REPLACEMENT_CHARACTER));
        let end = start + digits.len();
        return if b.get(end) == Some(&b'}') && braced { end + 1 } else { end };
    }
    if c.is_digit(8) {
        let digits: Vec<u32> = b[i + 1..].iter().take(3).map_while(|&c| char::from(c).to_digit(8)).collect();
        out.extend(char::from_u32(digits.iter().fold(0, |v, d| v * 8 + d)));
        return i + 1 + digits.len();
    }
    match c {
        'n' => out.push('\n'),
        't' => out.push('\t'),
        'r' => out.push('\r'),
        'b' => out.push('\u{8}'),
        'f' => out.push('\u{c}'),
        'v' => out.push('\u{b}'),
        '\n' => {}
        '\r' => {
            return if b.get(from) == Some(&b'\n') { from + 1 } else { from };
        }
        _ => out.push(c),
    }
    from
}

/// The end of the template's expression that starts at `from`.
fn expression_end(s: &[u8], from: usize) -> usize {
    let (mut deep, mut i) = (0, from);
    while i < s.len() {
        match s[i] {
            b'{' => deep += 1,
            b'}' if deep == 0 => return i,
            b'}' => deep -= 1,
            quote @ (b'"' | b'\'') => {
                i += 1;
                while i < s.len() && s[i] != quote {
                    i += if s[i] == b'\\' { 2 } else { 1 };
                }
            }
            _ => {}
        }
        i += 1;
    }
    s.len()
}

pub fn lex(vm: &mut Vm, s: &str) -> Result<Lexed, BadScript> {
    if s.len() > MAX_SOURCE {
        return bad("the script is too long", 0);
    }
    let b = s.as_bytes();
    let n = b.len();
    let mut out = Lexed::default();
    let (mut i, mut fresh) = (0, false);
    // Whether a slash divides here, and does not start a regular expression.
    let mut value = false;
    let run = |from: usize, good: &dyn Fn(u8) -> bool| from + b[from..].iter().take_while(|&&c| good(c)).count();
    while i < n {
        let c = b[i];
        if c <= b' ' {
            fresh |= c == b'\n' || c == b'\r';
            i += 1;
            continue;
        }
        let rest = &b[i..];
        if let Some(space) = ["\u{a0}", "\u{feff}"].iter().find(|w| rest.starts_with(w.as_bytes())) {
            i += space.len();
            continue;
        }
        if rest.starts_with(b"//") || rest.starts_with(b"<!--") {
            i = run(i, &|c| c != b'\n' && c != b'\r');
            continue;
        }
        if rest.starts_with(b"/*") {
            let end = s[i + 2..].find("*/").map_or(n, |k| i + 2 + k + 2);
            fresh |= s[i..end].contains(['\n', '\r']);
            i = end;
            continue;
        }
        let from = i;
        let mut t = Tok { kind: Sort::End, num: 0.0, text: 0, flags: 0, fresh, at: from };
        fresh = false;
        if c.is_ascii_digit() || (c == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit)) {
            t.kind = Sort::Num;
            if c == b'0' && b.get(i + 1).is_some_and(|c| c | 32 == b'x') {
                i = run(i + 2, &|c| c.is_ascii_hexdigit());
                t.num = b[from + 2..i].iter().filter_map(|&c| hex_value(c)).fold(0.0, |v, d| v * 16.0 + f64::from(d));
            } else {
                i = run(i, &|c| c.is_ascii_digit());
                let dot = b.get(i) == Some(&b'.');
                if dot {
                    i = run(i + 1, &|c| c.is_ascii_digit());
                }
                if b.get(i).is_some_and(|c| c | 32 == b'e') {
                    let k = i + 1 + usize::from(matches!(b.get(i + 1), Some(b'-' | b'+')));
                    let end = run(k.min(n), &|c| c.is_ascii_digit());
                    i = if end > k { end } else { i };
                }
                t.num = js_number(&s[from..i]);
                if c == b'0' && i > from + 1 && !dot {
                    t.num = octal_number(&s[from..i]).unwrap_or(t.num);
                }
            }
            value = true;
        } else if starts_name(c) {
            i = run(i, &|c| starts_name(c) || c.is_ascii_digit());
            let word = &s[from..i];
            t.kind = Sort::Word;
            t.text = vm.atom(word);
            value = !matches!(word, "return" | "typeof" | "case" | "in" | "of" | "new" | "delete" | "void" | "throw" | "else" | "do" | "instanceof");
        } else if matches!(c, b'"' | b'\'' | b'`') {
            let template = c == b'`';
            let (mut parts, mut text) = (vec![], String::new());
            i += 1;
            let mut start = i;
            loop {
                match b.get(i) {
                    None => return bad("text without an end", from),
                    Some(b'\n') if !template => return bad("text without an end", from),
                    Some(b'\\') => {
                        text.push_str(&s[start..i]);
                        i = read_escape(s, i, &mut text);
                        start = i;
                    }
                    Some(b'$') if template && b.get(i + 1) == Some(&b'{') => {
                        text.push_str(&s[start..i]);
                        parts.push(std::mem::take(&mut text));
                        let end = expression_end(b, i + 2);
                        if end >= n {
                            return bad("a template without an end", from);
                        }
                        parts.push(s[i + 2..end].to_owned());
                        i = end + 1;
                        start = i;
                    }
                    Some(&d) if d == c => break,
                    Some(_) => i += 1,
                }
            }
            text.push_str(&s[start..i]);
            i += 1;
            if template {
                parts.push(text);
                (t.kind, t.text) = (Sort::Template, out.templates.len() as u32);
                out.templates.push(parts);
            } else {
                (t.kind, t.text) = (Sort::Str, vm.atom(&text));
            }
            value = true;
        } else if c == b'/' && !value {
            i += 1;
            let mut within = false;
            loop {
                match b.get(i) {
                    None | Some(b'\n') => return bad("a pattern without an end", from),
                    Some(b'/') if !within => break,
                    Some(b'\\') => i += 1,
                    Some(b'[') => within = true,
                    Some(b']') => within = false,
                    _ => {}
                }
                i += 1;
            }
            t.kind = Sort::Regex;
            t.text = vm.atom(&s[from + 1..i]);
            let flags = i + 1;
            i = run(flags, &starts_name);
            t.flags = vm.atom(&s[flags..i]);
            value = true;
        } else {
            let Some(mut sign) = SIGNS.into_iter().find(|sign| rest.starts_with(sign.as_bytes())) else {
                return bad("a sign that means nothing here", i);
            };
            // `a?.5:1`
            if sign == "?." && b.get(i + 2).is_some_and(u8::is_ascii_digit) {
                sign = "?";
            }
            i += sign.len();
            t.kind = Sort::Sign;
            t.text = vm.atom(sign);
            value = sign == ")" || sign == "]";
        }
        out.toks.push(t);
    }
    out.toks.push(Tok { kind: Sort::End, num: 0.0, text: 0, flags: 0, fresh: true, at: n });
    Ok(out)
}
