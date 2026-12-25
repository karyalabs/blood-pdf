//! The parts of `mix.rs` that differ for Mach-O, the object files of a Mac. Its linker drops functions one by one, each from its symbol to
//! the next, so jump tables need no care, but a function that is taken from elsewhere must keep a symbol of its own to be told apart.
use super::{header, u16_at, u32_at, Member};

/// 64-bit, little-endian.
pub const MAGIC: &[u8] = b"\xcf\xfa\xed\xfe";

const SEGMENT: usize = 0x19;
const SYMBOLS: usize = 2;
const SYMBOL_GROUPS: usize = 11;

// Bits of a symbol's type and description.
const EXTERNAL: u8 = 1;
const KIND: u8 = 0x0e;
const IN_SECTION: u8 = 0x0e;
const WEAK: usize = 0x80;

/// Where the load command `kind` is.
fn command(b: &[u8], kind: usize) -> Option<usize> {
    if b.len() < 32 || !b.starts_with(MAGIC) { return None }
    let mut at = 32;
    for _ in 0..u32_at(b, 16) {
        if u32_at(b, at) == kind { return Some(at) }
        at += u32_at(b, at + 4);
    }
    None
}

/// Where the symbols are, at 16 bytes each, and where their names start.
fn symbols(b: &[u8]) -> Option<(std::ops::Range<usize>, usize)> {
    let c = command(b, SYMBOLS)?;
    let from = u32_at(b, c + 8);
    Some((from..from + u32_at(b, c + 12) * 16, u32_at(b, c + 16)))
}

fn name(b: &[u8], names: usize, at: usize) -> Option<&str> {
    let name = &b[names + u32_at(b, at)..];
    std::str::from_utf8(&name[..name.iter().position(|c| *c == 0)?]).ok()
}

fn is_defined(b: &[u8], at: usize, weak: bool) -> bool {
    b[at + 4] & EXTERNAL != 0 && b[at + 4] & KIND == IN_SECTION && (weak || u16_at(b, at + 6) & WEAK == 0)
}

/// Calls `each` with the name of every symbol that an object defines for others to use, also those that may give way when `weak`.
pub fn defined(b: &[u8], weak: bool, each: &mut dyn FnMut(&str)) -> Option<()> {
    let (places, names) = symbols(b)?;
    for at in places.step_by(16) { if is_defined(b, at, weak) { each(name(b, names, at)?) } }
    Some(())
}

/// Makes the symbols that `gone` picks undefined, and gives what they stood for a local symbol that nothing refers to.
pub fn undefine(b: &mut Vec<u8>, gone: &dyn Fn(&str) -> bool) -> Option<()> {
    // Relocations that name a symbol, all but the kind that carries a number to add in its place.
    const BY_SYMBOL: usize = 1 << 27;
    const NUMBER_TO_ADD: usize = 10;

    let table = command(b, SYMBOLS)?;
    let groups = command(b, SYMBOL_GROUPS)?;
    let (places, names) = symbols(b)?;
    let (start, count) = (places.start, places.len() / 16);
    // Symbols and then names must end the file, as they do in what LLVM writes, so that the table can grow.
    let names_end = names + u32_at(b, table + 20);
    if places.end > names || b.len() - names_end >= 16 || u32_at(b, groups + 60) != 0 { return None }

    // The table holds the local symbols, then the defined and then the undefined ones.
    let mut lists: [Vec<u8>; 3] = Default::default();
    let mut new = Vec::with_capacity(count);
    for (i, at) in places.step_by(16).enumerate() {
        let mut entry = b[at..at + 16].to_vec();
        let list = if is_defined(b, at, false) && gone(name(b, names, at)?) {
            let mut local = entry.clone();
            local[4] = IN_SECTION;
            lists[0].extend_from_slice(&local);
            entry[4] = EXTERNAL;
            entry[5..].fill(0);
            2
        } else {
            let (defined, undefined) = (u32_at(b, groups + 16), u32_at(b, groups + 24));
            usize::from(i >= defined) + usize::from(i >= undefined)
        };
        new.push((list, lists[list].len() / 16));
        lists[list].extend_from_slice(&entry);
    }
    let sizes = lists.each_ref().map(|l| l.len() / 16);
    let starts = [0, sizes[0], sizes[0] + sizes[1]];

    let put = |b: &mut Vec<u8>, at: usize, value: usize| b[at..at + 4].copy_from_slice(&(value as u32).to_le_bytes());
    let segment = command(b, SEGMENT)?;
    for section in 0..u32_at(b, segment + 64) {
        let section = segment + 72 + section * 80;
        for i in 0..u32_at(b, section + 60) {
            let at = u32_at(b, section + 56) + i * 8 + 4;
            let word = u32_at(b, at);
            if word & BY_SYMBOL == 0 || word >> 28 == NUMBER_TO_ADD { continue }
            let (list, place) = *new.get(word & 0xff_ffff)?;
            put(b, at, word & !0xff_ffff | (starts[list] + place));
        }
    }
    let text = b[names..names_end].to_vec();
    b.truncate(start);
    b.extend_from_slice(&lists.concat());
    let names = b.len();
    b.extend_from_slice(&text);
    b.resize(b.len().next_multiple_of(8), 0);
    put(b, table + 12, sizes.iter().sum());
    put(b, table + 16, names);
    for i in 0..3 {
        put(b, groups + 8 + i * 8, starts[i]);
        put(b, groups + 12 + i * 8, sizes[i]);
    }
    Some(())
}

/// An archive as Apple's linker reads it, with its index.
pub fn archive<'a>(all: impl Iterator<Item = (&'static str, &'a Member)>) -> Option<Vec<u8>> {
    let (mut places, mut names, mut body) = (Vec::new(), Vec::new(), Vec::new());
    // Objects start at multiples of 8; the header takes 60 bytes, and the name in front of the data makes up the rest.
    let member = |out: &mut Vec<u8>, name: &str, data: &[u8]| {
        let length = (name.len() + 60 + 1).next_multiple_of(8) - 60;
        out.extend_from_slice(header(&format!("#1/{length}"), length + data.len()).as_bytes());
        out.extend_from_slice(name.as_bytes());
        out.resize(out.len() + length - name.len(), 0);
        out.extend_from_slice(data);
    };
    for (tag, m) in all {
        defined(&m.data, true, &mut |name| {
            places.push((names.len(), body.len()));
            names.extend_from_slice(name.as_bytes());
            names.push(0);
        })?;
        let data = [&m.data[..], &vec![0; m.data.len().next_multiple_of(8) - m.data.len()]].concat();
        member(&mut body, &format!("{tag}{}", m.name), &data);
    }
    names.resize(names.len().next_multiple_of(8), 0);
    // The index: how many bytes of places, for each symbol where its name and its member start, how many bytes of names, the names.
    let index = |start: usize| {
        let mut out = ((places.len() * 8) as u32).to_le_bytes().to_vec();
        for (name, member) in &places {
            out.extend_from_slice(&u32::try_from(*name).ok()?.to_le_bytes());
            out.extend_from_slice(&u32::try_from(start + member).ok()?.to_le_bytes());
        }
        out.extend_from_slice(&(names.len() as u32).to_le_bytes());
        out.extend_from_slice(&names);
        let mut whole = b"!<arch>\n".to_vec();
        member(&mut whole, "__.SYMDEF", &out);
        Some(whole)
    };
    let start = index(0)?.len();
    Some([index(start)?, body].concat())
}
