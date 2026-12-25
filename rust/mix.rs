//! Puts one static library together from two builds of the engine: one for speed, and one for size, of which only the functions named in
//! `cold.txt` are taken. In each build the functions that the other one provides are made undefined, so that the linker finds
//! them there and drops the bodies left over. On the way each jump table gets a section of its own. For 64-bit ELF; the functions of both builds have the same names.
#[path = "mix_mac.rs"]
mod mac;

use std::collections::HashSet;

const SYMTAB: u32 = 2;
const RELA: u32 = 4;
const GROUP: u32 = 17;
const ADDRESSES: u32 = 0x6fff4c03;

struct Member { name: String, data: Vec<u8> }

fn u16_at(b: &[u8], at: usize) -> usize { u16::from_le_bytes(b[at..at + 2].try_into().unwrap()) as usize }
fn u32_at(b: &[u8], at: usize) -> usize { u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize }
fn u64_at(b: &[u8], at: usize) -> usize { u64::from_le_bytes(b[at..at + 8].try_into().unwrap()) as usize }

/// The object files in an archive. Its index and table of long names are left out.
fn members(archive: &[u8]) -> Option<Vec<Member>> {
    let mut at = archive.strip_prefix(b"!<arch>\n").map(|_| 8)?;
    let (mut long, mut out) = (&archive[..0], Vec::new());
    while at + 60 <= archive.len() {
        let field = |from: usize, to: usize| std::str::from_utf8(&archive[at + from..at + to]).ok().map(str::trim_end);
        let (name, size) = (field(0, 16)?, field(48, 58)?.parse::<usize>().ok()?);
        let data = archive.get(at + 60..at + 60 + size)?;
        at += 60 + size + size % 2;
        match name {
            "/" | "/SYM64/" => {}
            "//" => long = data,
            _ => {
                // Apple's archives have a long name in front of the data.
                if let Some(length) = name.strip_prefix("#1/") {
                    let (name, data) = data.split_at_checked(length.parse().ok()?)?;
                    let name = std::str::from_utf8(name).ok()?.trim_end_matches('\0');
                    if !name.starts_with("__.SYMDEF") { out.push(Member { name: name.to_owned(), data: data.to_vec() }) }
                    continue;
                }
                let name = match name.strip_prefix('/') {
                    Some(from) => { let rest = &long[from.parse::<usize>().ok()?..]; std::str::from_utf8(&rest[..rest.iter().position(|c| *c == b'\n')?]).ok()? }
                    None => name,
                };
                out.push(Member { name: name.trim_end_matches('/').to_owned(), data: data.to_vec() });
            }
        }
    }
    Some(out)
}

struct Section { kind: u32, at: usize, size: usize, link: usize, info: usize }

fn sections(b: &[u8]) -> Option<Vec<Section>> {
    if b.len() < 64 || b[..6] != *b"\x7fELF\x02\x01" { return None }
    let (at, count) = (u64_at(b, 40), u16_at(b, 60));
    (0..count).map(|i| {
        let h = b.get(at + i * 64..at + i * 64 + 64)?;
        Some(Section { kind: u32_at(h, 4) as u32, at: u64_at(h, 24), size: u64_at(h, 32), link: u32_at(h, 40), info: u32_at(h, 44) })
    }).collect()
}

/// Calls `each` with the place and name of every symbol that an object defines for others to use, also those that may give way to another
/// object's when `weak`.
fn symbols(b: &[u8], weak: bool, mut each: impl FnMut(usize, &str)) -> Option<()> {
    let all = sections(b)?;
    for table in all.iter().filter(|s| s.kind == SYMTAB) {
        let names = all[table.link].at;
        for at in (table.at..table.at + table.size).step_by(24) {
            let (bind, section) = (b[at + 4] >> 4, u16_at(b, at + 6));
            let wanted = if weak { matches!(bind, 1 | 2) && section != 0 } else { bind == 1 && section != 0 && section < 0xff00 };
            if !wanted { continue }
            let name = &b[names + u32_at(b, at)..];
            each(at, std::str::from_utf8(&name[..name.iter().position(|c| *c == 0)?]).ok()?);
        }
    }
    Some(())
}

fn defined(b: &[u8], each: impl FnMut(usize, &str)) -> Option<()> { symbols(b, false, each) }

/// Makes the symbols that `gone` picks undefined.
fn undefine(b: &mut [u8], gone: impl Fn(&str) -> bool) -> Option<()> {
    let mut places = Vec::new();
    defined(b, |at, name| if gone(name) { places.push(at) })?;
    for at in places {
        // Type, section, value and size; who can see it stays.
        b[at + 4] = 1 << 4;
        b[at + 6..at + 24].fill(0);
    }
    Some(())
}

/// A jump table: its place in the section of constants, and its relocations' places in theirs.
struct Table { from: usize, to: usize, relocations: std::ops::Range<usize> }

/// Gives each jump table of an x86-64 object a section of its own. The compiler puts all of an object's in one section, and since they name the
/// functions they belong to, a linker would keep all of those for the sake of one. `None` when the object has none, or is not as expected.
fn split_tables(b: &[u8]) -> Option<Vec<u8>> {
    const PC32: usize = 2;
    let all = sections(b)?;
    if u16_at(b, 18) != 62 { return None }
    let headers = u64_at(b, 40);
    let names = &all[u16_at(b, 62)];
    let named = |section: usize, name: &[u8]| b[names.at + u32_at(b, headers + section * 64)..].starts_with(name);
    let one = |wanted: &dyn Fn(usize, &Section) -> bool| {
        let mut found = (0..all.len()).filter(|&i| wanted(i, &all[i]));
        found.next().filter(|_| found.next().is_none())
    };
    let constants = one(&|i, s| s.kind == 1 && named(i, b".rodata\0"))?;
    let targets = one(&|_, s| s.kind == RELA && s.info == constants)?;
    let symbols = one(&|_, s| s.kind == SYMTAB)?;
    let symbol = |i: usize| all[symbols].at + i * 24;
    let entries = |s: &Section| (s.at..s.at + s.size).step_by(24);
    let is_constants = |i: usize| u16_at(b, symbol(i) + 6) == constants;

    // Where code points at a table. Anything else that points into the section must point beside them.
    let targets_at: Vec<usize> = entries(&all[targets]).map(|at| u64_at(b, at)).collect();
    if !targets_at.windows(2).all(|w| w[0] < w[1]) { return None }
    let mut starts = Vec::new();
    let mut uses = Vec::new();
    for (i, s) in all.iter().enumerate().filter(|(_, s)| s.kind == RELA) {
        for at in entries(s).filter(|&at| is_constants(u32_at(b, at + 12))) {
            let to = (u64_at(b, symbol(u32_at(b, at + 12)) + 8) as i64 + u64_at(b, at + 16) as i64 + 4) as usize;
            if i != targets && u32_at(b, at + 8) == PC32 && targets_at.binary_search(&to).is_ok() { starts.push(to); uses.push((at, to)) }
        }
    }
    starts.sort_unstable();
    starts.dedup();
    let mut tables: Vec<Table> = Vec::new();
    for (i, &at) in targets_at.iter().enumerate() {
        match tables.last_mut() {
            _ if starts.binary_search(&at).is_ok() => tables.push(Table { from: at, to: at + 4, relocations: i..i + 1 }),
            Some(t) if t.to == at => { t.to += 4; t.relocations.end += 1 }
            _ => return None,
        }
    }
    let table_of = |at: usize| tables.iter().position(|t| (t.from..t.to).contains(&at));
    for s in all.iter().filter(|s| s.kind == RELA) {
        for at in entries(s).filter(|&at| is_constants(u32_at(b, at + 12))) {
            if uses.iter().any(|u| u.0 == at) { continue }
            let to = u64_at(b, symbol(u32_at(b, at + 12)) + 8) as i64 + u64_at(b, at + 16) as i64;
            // The place is 4 bytes on, and as many more as the instruction has after it. The bytes stay in the old section, so only a pointer
            // that can't be meant for something beside the tables is trouble.
            if [4, 5, 6, 8].iter().all(|more| table_of((to + more) as usize).is_some()) { return None }
        }
    }

    // The new sections share the bytes of the old one, and each takes its part of the relocations. Their symbols go between the local
    // and the global ones, so the numbers of the latter move up.
    let first_global = all[symbols].info;
    let mut out = b.to_vec();
    let put = |out: &mut Vec<u8>, at: usize, bytes: &[u8]| out[at..at + bytes.len()].copy_from_slice(bytes);
    for (at, to) in uses {
        let t = table_of(to)?;
        put(&mut out, at + 12, &((first_global + t) as u32).to_le_bytes());
        put(&mut out, at + 16, &((to - tables[t].from) as i64 - 4).to_le_bytes());
    }
    for s in all.iter().filter(|s| s.kind == RELA) {
        for at in entries(s) {
            let i = u32_at(b, at + 12);
            if i >= first_global { put(&mut out, at + 12, &((i + tables.len()) as u32).to_le_bytes()) }
        }
    }
    for t in &tables {
        for i in t.relocations.clone() { put(&mut out, all[targets].at + i * 24, &((targets_at[i] - t.from) as u64).to_le_bytes()) }
    }
    out.resize(out.len().next_multiple_of(8), 0);
    let table_symbols = out.len();
    out.extend_from_slice(&b[symbol(0)..symbol(first_global)]);
    for t in 0..tables.len() {
        // A local symbol that stands for a section.
        out.extend_from_slice(&[0, 0, 0, 0, 3, 0]);
        out.extend_from_slice(&((all.len() + t * 2) as u16).to_le_bytes());
        out.extend_from_slice(&[0; 16]);
    }
    out.extend_from_slice(&b[symbol(first_global)..all[symbols].at + all[symbols].size]);

    let new_headers = out.len();
    out.extend_from_slice(&b[headers..headers + all.len() * 64]);
    let header = |i: usize| new_headers + i * 64;
    for (t, table) in tables.iter().enumerate() {
        for (like, at, size) in [(constants, all[constants].at + table.from, table.to - table.from), (targets, all[targets].at + table.relocations.start * 24, table.relocations.len() * 24)] {
            let from = out.len();
            out.extend_from_slice(&b[headers + like * 64..headers + like * 64 + 64]);
            put(&mut out, from + 24, &(at as u64).to_le_bytes());
            put(&mut out, from + 32, &(size as u64).to_le_bytes());
            if like == constants { put(&mut out, from + 48, &4u64.to_le_bytes()) } else { put(&mut out, from + 44, &((all.len() + t * 2) as u32).to_le_bytes()) }
        }
    }
    let count = u16::try_from(all.len() + tables.len() * 2).ok().filter(|&n| n < 0xff00)?;
    // The old section keeps its bytes, for what else is in it, and none of the relocations.
    put(&mut out, header(targets) + 32, &0u64.to_le_bytes());
    put(&mut out, header(symbols) + 24, &(table_symbols as u64).to_le_bytes());
    put(&mut out, header(symbols) + 32, &((all[symbols].size + tables.len() * 24) as u64).to_le_bytes());
    put(&mut out, header(symbols) + 44, &((first_global + tables.len()) as u32).to_le_bytes());
    for (i, s) in all.iter().enumerate() {
        // Groups name a symbol too. LLVM's list of functions whose address matters holds symbol numbers; without it none may be merged.
        if s.kind == GROUP && s.info >= first_global { put(&mut out, header(i) + 44, &((s.info + tables.len()) as u32).to_le_bytes()) }
        if s.kind == ADDRESSES { put(&mut out, header(i) + 4, &0u32.to_le_bytes()) }
    }
    put(&mut out, 40, &(new_headers as u64).to_le_bytes());
    put(&mut out, 60, &count.to_le_bytes());
    Some(out)
}

/// The name of a function without what Blood adds to tell instances and versions apart.
fn plain(symbol: &str) -> Option<&str> {
    let name = symbol.strip_prefix("blood$").or(symbol.strip_prefix("_blood$"))?.rsplit_once('$')?.0;
    Some(match name.rsplit_once('_') { Some((n, hash)) if hash.len() >= 12 && hash.bytes().all(|c| c.is_ascii_hexdigit()) => n, _ => name })
}

/// `None` when the archives are not what this knows how to read.
pub fn mix(fast: &[u8], small: &[u8], cold: &str) -> Option<Vec<u8>> {
    let cold: HashSet<&str> = cold.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    let (mut fast, mut small) = (members(fast)?, members(small)?);
    let mac = fast.first()?.data.starts_with(mac::MAGIC);
    let defined = |b: &[u8], each: &mut dyn FnMut(&str)| if mac { mac::defined(b, false, each) } else { defined(b, |_, name| each(name)) };
    let undefine = |b: &mut Vec<u8>, gone: &dyn Fn(&str) -> bool| if mac { mac::undefine(b, gone) } else { undefine(b, gone) };
    for m in fast.iter_mut().chain(&mut small) { if let Some(split) = split_tables(&m.data) { m.data = split } }
    let names = |all: &[Member]| -> Option<HashSet<String>> {
        let mut out = HashSet::new();
        for m in all { defined(&m.data, &mut |name| { out.insert(name.to_owned()); })? }
        Some(out)
    };
    let (in_fast, in_small) = (names(&fast)?, names(&small)?);
    let from_small = |name: &str| in_small.contains(name) && plain(name).is_some_and(|n| cold.contains(n));
    for m in &mut fast { undefine(&mut m.data, &from_small)? }
    for m in &mut small { undefine(&mut m.data, &|name| in_fast.contains(name) && !from_small(name))? }

    let all = fast.iter().map(|m| ("f", m)).chain(small.iter().map(|m| ("s", m)));
    if mac { return mac::archive(all) }
    let (mut long, mut body) = (Vec::new(), Vec::new());
    // The index of which member has which symbol. GNU ld refuses an archive without one.
    let (mut places, mut index) = (Vec::new(), Vec::new());
    for (tag, m) in all {
        symbols(&m.data, true, |_, name| {
            places.push(body.len());
            index.extend_from_slice(name.as_bytes());
            index.push(0);
        })?;
        body.extend_from_slice(header(&format!("/{}", long.len()), m.data.len()).as_bytes());
        body.extend_from_slice(&m.data);
        if m.data.len() % 2 == 1 { body.push(b'\n') }
        long.extend_from_slice(format!("{tag}{}/\n", m.name).as_bytes());
    }
    if long.len() % 2 == 1 { long.push(b'\n') }
    if index.len() % 2 == 1 { index.push(0) }
    let size = 4 + places.len() * 4 + index.len();
    let start = 8 + 60 + size + 60 + long.len();
    let mut table = u32::try_from(places.len()).ok()?.to_be_bytes().to_vec();
    for place in places { table.extend_from_slice(&u32::try_from(start + place).ok()?.to_be_bytes()) }
    Some([b"!<arch>\n", header("/", size).as_bytes(), &table, &index, header("//", long.len()).as_bytes(), &long, &body].concat())
}

fn header(name: &str, size: usize) -> String { format!("{name:<16}{:<12}{:<6}{:<6}{:<8}{size:<10}`\n", 0, 0, 0, 644) }
