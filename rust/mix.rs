//! Puts one static library together from two builds of the engine: one for speed, and one for size, of which only the functions named in
//! `cold.txt` are taken. In each build the functions that the other one provides are made undefined, so that the linker finds
//! them there and drops the bodies left over. For 64-bit ELF; the functions of both builds have the same names.
use std::collections::HashSet;

const SYMTAB: u32 = 2;
const RELA: u32 = 4;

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

/// Makes the symbols that `gone` picks undefined. The jump tables of an object's functions lie together in one section, which would keep
/// every one of them, so those of the functions that go are cut loose.
fn undefine(b: &mut [u8], gone: impl Fn(&str) -> bool) -> Option<()> {
    let (mut places, mut bodies) = (Vec::new(), HashSet::new());
    defined(b, |at, name| if gone(name) { places.push(at) })?;
    let all = sections(b)?;
    for at in places {
        bodies.insert(u16_at(b, at + 6));
        // Type, section, value and size; who can see it stays.
        b[at + 4] = 1 << 4;
        b[at + 6..at + 24].fill(0);
    }
    // A section that something else still lives in is not a body.
    defined(b, |at, _| { bodies.remove(&u16_at(b, at + 6)); })?;
    let kept = |section: usize| !bodies.contains(&section);
    for table in all.iter().filter(|s| s.kind == RELA && kept(s.info)) {
        let symbols = all[table.link].at;
        for at in (table.at..table.at + table.size).step_by(24) {
            let symbol = symbols + u32_at(b, at + 12) * 24;
            // Unwinding tables name functions too, but the linker knows not to keep them for that.
            let local = b[symbol + 4] >> 4 == 0;
            if local && !kept(u16_at(b, symbol + 6)) && !is_unwind(b, &all, table.info) { b[at + 8..at + 16].fill(0) }
        }
    }
    Some(())
}

fn is_unwind(b: &[u8], all: &[Section], section: usize) -> bool {
    let headers = u64_at(b, 40);
    let names = &all[u16_at(b, 62)];
    b[names.at + u32_at(b, headers + section * 64)..].starts_with(b".eh_frame\0")
}

/// The name of a function without what Blood adds to tell instances and versions apart.
fn plain(symbol: &str) -> Option<&str> {
    let name = symbol.strip_prefix("blood$")?.rsplit_once('$')?.0;
    Some(match name.rsplit_once('_') { Some((n, hash)) if hash.len() >= 12 && hash.bytes().all(|c| c.is_ascii_hexdigit()) => n, _ => name })
}

/// `None` when the archives are not what this knows how to read.
pub fn mix(fast: &[u8], small: &[u8], cold: &str) -> Option<Vec<u8>> {
    let cold: HashSet<&str> = cold.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    let (mut fast, mut small) = (members(fast)?, members(small)?);
    let names = |all: &[Member]| -> Option<HashSet<String>> {
        let mut out = HashSet::new();
        for m in all { defined(&m.data, |_, name| { out.insert(name.to_owned()); })? }
        Some(out)
    };
    let (in_fast, in_small) = (names(&fast)?, names(&small)?);
    let from_small = |name: &str| in_small.contains(name) && plain(name).is_some_and(|n| cold.contains(n));
    for m in &mut fast { undefine(&mut m.data, |name| from_small(name))? }
    for m in &mut small { undefine(&mut m.data, |name| in_fast.contains(name) && !from_small(name))? }

    let (mut long, mut body) = (Vec::new(), Vec::new());
    // The index of which member has which symbol. GNU ld refuses an archive without one.
    let (mut places, mut index) = (Vec::new(), Vec::new());
    for (tag, m) in fast.iter().map(|m| ("f", m)).chain(small.iter().map(|m| ("s", m))) {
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
