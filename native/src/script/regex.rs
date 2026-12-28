//! Regular expressions, by trying one way after another, as the language asks for. Each try counts as a step.
use super::lex::hex_value;

#[derive(Clone, Copy)]
enum Inst {
    Char(u32),
    /// Any character but a line's end.
    Any,
    /// One of `Pattern::sets`.
    Set(usize),
    /// Goes on at the first, and at the second when that fails. Counted from here.
    Split(isize, isize),
    Jump(isize),
    Save(usize),
    /// Notes the place where a round of a loop starts, and goes on only if it moved since, so that empty rounds end.
    Mark(usize),
    Moved(usize),
    Start,
    End,
    Edge(bool),
    Back(usize),
    /// Looks ahead with the instructions that follow, as many as given. `true` when they must not match.
    Look(bool, isize),
    Match,
}

type Range = (u32, u32);

struct CharSet {
    ranges: Vec<Range>,
    except: bool,
}

pub struct Pattern {
    code: Vec<Inst>,
    sets: Vec<CharSet>,
    /// How many groups there are, with the whole match, and how many marks of loops.
    groups: usize,
    marks: usize,
    fold: bool,
    many: bool,
    pub global: bool,
}

/// Where each group starts and ends; `None` for one that took no part.
pub type Groups = Vec<Option<(usize, usize)>>;

struct Reader {
    s: Vec<u32>,
    at: usize,
    depth: u32,
    out: Pattern,
}

const MAX_CODE: usize = 20_000;
const DIGIT: [Range; 1] = [(48, 57)];
const WORD: [Range; 4] = [(48, 57), (65, 90), (95, 95), (97, 122)];
const SPACE: [Range; 8] = [(9, 13), (32, 32), (160, 160), (0x1680, 0x1680), (0x2000, 0x200a), (0x2028, 0x2029), (0x202f, 0x202f), (0xfeff, 0xfeff)];

fn folded(c: u32, by: impl Iterator<Item = char>) -> u32 {
    let mut by = by;
    match (by.next(), by.next()) {
        (Some(one), None) => one.into(),
        _ => c,
    }
}

fn low(c: u32) -> u32 { char::from_u32(c).map_or(c, |ch| folded(c, ch.to_lowercase())) }
fn high(c: u32) -> u32 { char::from_u32(c).map_or(c, |ch| folded(c, ch.to_uppercase())) }

impl Pattern {
    /// Reads `source` with `flags`; `None` when it is not a pattern this knows.
    pub fn new(source: &str, flags: &str) -> Option<Self> {
        let has = |c| flags.contains(c);
        let out = Self { code: vec![], sets: vec![], groups: 1, marks: 0, fold: has('i'), many: has('m'), global: has('g') };
        let mut r = Reader { s: source.chars().map(u32::from).collect(), at: 0, depth: 0, out };
        let mut code = vec![Inst::Save(0)];
        code.extend(r.choices()?);
        code.extend([Inst::Save(1), Inst::Match]);
        (r.at == r.s.len()).then_some(Self { code, ..r.out })
    }

    /// About how much memory it takes.
    pub fn size(&self) -> usize { self.code.len() * size_of::<Inst>() }
}

impl Reader {
    fn next_is(&self, c: char) -> bool { self.s.get(self.at) == Some(&u32::from(c)) }

    fn takes(&mut self, c: char) -> bool {
        let yes = self.next_is(c);
        self.at += usize::from(yes);
        yes
    }

    fn choices(&mut self) -> Option<Vec<Inst>> {
        self.depth += 1;
        if self.depth > 100 {
            return None;
        }
        let mut left = self.sequence()?;
        while self.takes('|') {
            let right = self.sequence()?;
            let mut all = vec![Inst::Split(1, left.len() as isize + 2)];
            all.extend(left);
            all.push(Inst::Jump(right.len() as isize + 1));
            all.extend(right);
            if all.len() > MAX_CODE {
                return None;
            }
            left = all;
        }
        self.depth -= 1;
        Some(left)
    }

    fn sequence(&mut self) -> Option<Vec<Inst>> {
        let mut out = vec![];
        while self.at < self.s.len() && !self.next_is('|') && !self.next_is(')') {
            let one = self.piece()?;
            out.extend(self.repeated(one)?);
            if out.len() > MAX_CODE {
                return None;
            }
        }
        Some(out)
    }

    fn count(&mut self) -> Option<usize> {
        let digits = self.s[self.at..].iter().map_while(|&c| char::from_u32(c)?.to_digit(10));
        let (n, v) = digits.fold((0, 0), |(n, v), d| (n + 1, (v * 10 + d as usize).min(100_000)));
        self.at += n;
        (n > 0).then_some(v)
    }

    fn repeated(&mut self, x: Vec<Inst>) -> Option<Vec<Inst>> {
        let from = self.at;
        let (least, most) = if self.takes('*') {
            (0, None)
        } else if self.takes('+') {
            (1, None)
        } else if self.takes('?') {
            (0, Some(1))
        } else if self.takes('{') {
            let least = self.count();
            let most = if self.takes(',') { self.count() } else { least };
            match least {
                Some(least) if self.takes('}') => (least, most),
                _ => {
                    self.at = from;
                    // A brace that counts nothing stands for itself; `piece` takes it next.
                    return Some(x);
                }
            }
        } else { return Some(x) };
        let lazy = self.takes('?');
        let split = |past| {
            if lazy { Inst::Split(past, 1) } else { Inst::Split(1, past) }
        };
        let n = x.len();
        if most.is_some_and(|most| most < least) || (n + 3) * most.unwrap_or(least + 1) > MAX_CODE {
            return None;
        }
        let mut out = x.repeat(least);
        if let Some(most) = most {
            for k in least..most {
                out.push(split(((n + 1) * (most - k)) as isize));
                out.extend(&x);
            }
        } else {
            let mark = self.out.marks;
            self.out.marks += 1;
            out.extend([split(n as isize + 4), Inst::Mark(mark)]);
            out.extend(x);
            out.extend([Inst::Moved(mark), Inst::Jump(-(n as isize + 3))]);
        }
        Some(out)
    }

    fn set(&mut self, ranges: Vec<Range>, except: bool) -> Vec<Inst> {
        self.out.sets.push(CharSet { ranges, except });
        vec![Inst::Set(self.out.sets.len() - 1)]
    }

    /// The character after a backslash, or the class that it names: its ranges, and whether it means all others.
    fn escaped(&mut self) -> Option<Result<u32, (&'static [Range], bool)>> {
        let c = *self.s.get(self.at)?;
        self.at += 1;
        Some(Ok(match char::from_u32(c)? {
            'd' => return Some(Err((&DIGIT, false))),
            'D' => return Some(Err((&DIGIT, true))),
            'w' => return Some(Err((&WORD, false))),
            'W' => return Some(Err((&WORD, true))),
            's' => return Some(Err((&SPACE, false))),
            'S' => return Some(Err((&SPACE, true))),
            kind @ ('x' | 'u') => {
                let wide = if kind == 'x' { 2 } else { 4 };
                let digits = self.s[self.at..].iter().take(wide).map_while(|&d| hex_value(u8::try_from(d).ok()?));
                let (n, v) = digits.fold((0, 0), |(n, v), d| (n + 1, v * 16 + d));
                if n < wide {
                    return Some(Ok(c));
                }
                self.at += wide;
                v
            }
            'c' if self.at < self.s.len() => {
                self.at += 1;
                self.s[self.at - 1] % 32
            }
            'n' => 10,
            'r' => 13,
            't' => 9,
            'v' => 11,
            'f' => 12,
            '0' => 0,
            _ => c,
        }))
    }

    fn char(&self, c: u32) -> Inst { Inst::Char(if self.out.fold { low(c) } else { c }) }

    fn piece(&mut self) -> Option<Vec<Inst>> {
        let c = self.s[self.at];
        self.at += 1;
        Some(match char::from_u32(c)? {
            '^' => vec![Inst::Start],
            '$' => vec![Inst::End],
            '.' => vec![Inst::Any],
            '*' | '+' | '?' => return None,
            '(' if self.takes('?') => {
                let kind = char::from_u32(*self.s.get(self.at)?).filter(|c| matches!(c, ':' | '=' | '!'))?;
                self.at += 1;
                let body = self.choices()?;
                if !self.takes(')') {
                    return None;
                }
                if kind == ':' {
                    return Some(body);
                }
                let mut out = vec![Inst::Look(kind == '!', body.len() as isize + 2)];
                out.extend(body);
                out.push(Inst::Match);
                out
            }
            '(' => {
                let n = self.out.groups;
                self.out.groups += 1;
                let mut out = vec![Inst::Save(n * 2)];
                out.extend(self.choices()?);
                out.push(Inst::Save(n * 2 + 1));
                if n > 200 || !self.takes(')') {
                    return None;
                }
                out
            }
            '[' => {
                let except = self.takes('^');
                let mut ranges = vec![];
                while !self.takes(']') {
                    let from = match self.member(&mut ranges)? {
                        Some(c) => c,
                        None => continue,
                    };
                    let mut to = from;
                    if self.next_is('-') && self.s.get(self.at + 1).is_some_and(|&c| c != u32::from(']')) {
                        self.at += 1;
                        to = self.member(&mut ranges)?.unwrap_or_else(|| {
                            ranges.push((45, 45));
                            from
                        });
                    }
                    if to < from {
                        return None;
                    }
                    ranges.push((from, to));
                }
                self.set(ranges, except)
            }
            '\\' => {
                let d = char::from_u32(*self.s.get(self.at)?)?;
                if d == 'b' || d == 'B' {
                    self.at += 1;
                    return Some(vec![Inst::Edge(d == 'b')]);
                }
                if ('1'..='9').contains(&d) {
                    return self.count().map(|n| vec![Inst::Back(n)]);
                }
                match self.escaped()? {
                    Ok(c) => vec![self.char(c)],
                    Err((ranges, except)) => self.set(ranges.to_vec(), except),
                }
            }
            _ => vec![self.char(c)],
        })
    }

    /// A character in brackets. A class goes to `ranges` instead, and gives none.
    fn member(&mut self, ranges: &mut Vec<Range>) -> Option<Option<u32>> {
        let c = *self.s.get(self.at)?;
        self.at += 1;
        if c != u32::from('\\') {
            return Some(Some(c));
        }
        if self.takes('b') {
            return Some(Some(8));
        }
        let (class, except) = match self.escaped()? {
            Ok(c) => return Some(Some(c)),
            Err(class) => class,
        };
        if !except {
            ranges.extend(class);
            return Some(None);
        }
        let mut from = 0;
        for k in class {
            if k.0 > from {
                ranges.push((from, k.0 - 1));
            }
            from = k.1 + 1;
        }
        ranges.push((from, 0x10ffff));
        Some(None)
    }
}

fn is_word_at(s: &[char], i: usize) -> bool { s.get(i).is_some_and(|&c| c.is_ascii_alphanumeric() || c == '_') }

fn is_line_end(c: char) -> bool { matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}') }

impl CharSet {
    fn has(&self, c: u32, fold: bool) -> bool {
        let within = |c: u32| self.ranges.iter().any(|k| (k.0..=k.1).contains(&c));
        (within(c) || (fold && (within(low(c)) || within(high(c))))) != self.except
    }
}

/// What a way tried so far has found: ends of groups, then marks of loops.
type Regs = Vec<Option<usize>>;

impl Pattern {
    /// The first match in `s` from `start` on. `steps` counts down, and at 0 there is no answer.
    pub fn find(&self, s: &[char], start: usize, steps: &mut u64) -> Option<Groups> {
        for at in start..=s.len() {
            let mut regs = vec![None; self.groups * 2 + self.marks];
            *steps = steps.saturating_sub(regs.len() as u64 / 16);
            if self.matches(s, 0, at, &mut regs, steps, 0) {
                // A group in a later round can have started and not ended.
                return Some((0..self.groups).map(|g| regs[g * 2].zip(regs[g * 2 + 1]).filter(|(a, b)| a <= b)).collect());
            }
            if *steps == 0 {
                return None;
            }
        }
        None
    }

    fn matches(&self, s: &[char], from: usize, start: usize, regs: &mut Regs, steps: &mut u64, depth: u32) -> bool {
        // Where to go on when a way fails: the instruction, the place, and how many changes to `regs` to keep.
        let mut ways: Vec<(usize, usize, usize)> = vec![];
        let mut old: Vec<(usize, Option<usize>)> = vec![];
        let (mut pc, mut at) = (from, start);
        let marks = self.groups * 2;
        loop {
            if *steps == 0 {
                return false;
            }
            *steps -= 1;
            let mut next = pc + 1;
            let here = s.get(at).copied();
            let one = |good: bool| if good { Some(at + 1) } else { None };
            let to = match self.code[pc] {
                Inst::Char(c) => one(here.is_some_and(|h| u32::from(h) == c || (self.fold && low(h.into()) == c))),
                Inst::Any => one(here.is_some_and(|h| !is_line_end(h))),
                Inst::Set(n) => {
                    *steps = steps.saturating_sub(self.sets[n].ranges.len() as u64 / 16);
                    one(here.is_some_and(|h| self.sets[n].has(h.into(), self.fold)))
                }
                Inst::Split(a, b) => {
                    if ways.len() > 1_000_000 {
                        *steps = 0;
                        return false;
                    }
                    ways.push((pc.wrapping_add_signed(b), at, old.len()));
                    next = pc.wrapping_add_signed(a);
                    Some(at)
                }
                Inst::Jump(a) => {
                    next = pc.wrapping_add_signed(a);
                    Some(at)
                }
                Inst::Save(_) | Inst::Mark(_) => {
                    let k = if let Inst::Mark(n) = self.code[pc] {
                        marks + n
                    } else if let Inst::Save(n) = self.code[pc] {
                        n
                    } else { 0 };
                    old.push((k, regs[k]));
                    regs[k] = Some(at);
                    Some(at)
                }
                Inst::Moved(n) => (regs[marks + n] != Some(at)).then_some(at),
                Inst::Start => (at == 0 || (self.many && is_line_end(s[at - 1]))).then_some(at),
                Inst::End => (at == s.len() || (self.many && here.is_some_and(is_line_end))).then_some(at),
                Inst::Edge(want) => (((at > 0 && is_word_at(s, at - 1)) != is_word_at(s, at)) == want).then_some(at),
                Inst::Back(n) => {
                    let group = if n < self.groups { regs[n * 2].zip(regs[n * 2 + 1]).filter(|(a, b)| a <= b) } else { None };
                    group.map_or(Some(at), |(a, b)| {
                        let alike = |x: char, y: char| x == y || (self.fold && low(x.into()) == low(y.into()));
                        *steps = steps.saturating_sub((b - a) as u64 / 8);
                        let good = s.get(at..at + (b - a)).is_some_and(|t| t.iter().zip(&s[a..b]).all(|(&x, &y)| alike(x, y)));
                        good.then_some(at + (b - a))
                    })
                }
                Inst::Look(except, past) => {
                    if depth > 20 {
                        return false;
                    }
                    *steps = steps.saturating_sub(regs.len() as u64 / 8);
                    let mut inner = regs.clone();
                    let found = self.matches(s, pc + 1, at, &mut inner, steps, depth + 1);
                    if found && !except {
                        for k in 0..regs.len() {
                            if regs[k] != inner[k] {
                                old.push((k, regs[k]));
                                regs[k] = inner[k];
                            }
                        }
                    }
                    next = pc.wrapping_add_signed(past);
                    (found != except).then_some(at)
                }
                Inst::Match => return true,
            };
            if let Some(to) = to {
                (pc, at) = (next, to);
                continue;
            }
            let Some(way) = ways.pop() else { return false };
            (pc, at) = (way.0, way.1);
            while old.len() > way.2 {
                if let Some((k, v)) = old.pop() {
                    regs[k] = v;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(source: &str, flags: &str, text: &str) -> String {
        let Some(p) = Pattern::new(source, flags) else { return "bad pattern".into() };
        let s: Vec<char> = text.chars().collect();
        let mut steps = 200_000;
        let Some(m) = p.find(&s, 0, &mut steps) else {
            return if steps == 0 { "too long" } else { "no" }.into();
        };
        m.iter().map(|g| g.map_or("-".into(), |(a, b)| s[a..b].iter().collect())).collect::<Vec<String>>().join("|")
    }

    #[test]
    fn patterns_match_as_javascript_has_them() {
        let all = [
            ("a|ab", "", "ab", "a"),
            ("(\\d{3})-(\\d+)", "", "x 555-1234", "555-1234|555|1234"),
            ("^[a-z\\s-]+$", "i", "Ab c-D", "Ab c-D"),
            ("^\\d*\\.?\\d*$", "", "12.5", "12.5"),
            ("a+?b*", "", "aaab", "a"),
            ("(a*)*b", "", "aab", "aab|aa"),
            ("(a*)*$", "", "b", "|-"),
            ("(.)\\1", "", "abccd", "cc|c"),
            ("foo(?=bar)", "", "food foobar", "foo"),
            ("x(?!y)", "", "xyxz", "x"),
            ("\\bcat\\b", "", "concat cat", "cat"),
            ("[^0-9,.]", "", "1,2.x", "x"),
            ("a{2,3}", "", "aaaa", "aaa"),
            ("a{2}?", "", "aaaa", "aa"),
            ("(?:ab)+", "", "xababa", "abab"),
            ("^b", "m", "a\nb", "b"),
            ("\\u00e9", "i", "É", "É"),
            ("(z)?a", "", "a", "a|-"),
            ("[", "", "", "bad pattern"),
            ("[\\w.]+@[\\w.]+", "", "to a.b@c.org!", "a.b@c.org"),
            ("{", "", "{", "{"),
            ("a{x", "", "a{x", "a{x"),
            ("[\\D]+", "", "12ab3", "ab"),
            ("(a+)+$", "", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaab", "too long"),
        ];
        for (source, flags, text, want) in all {
            assert_eq!(found(source, flags, text), want, "{source}");
        }
    }
}
