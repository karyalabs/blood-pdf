//! Which letters of which fonts the pages of a new file show, and fonts cut down to those, as `render/used_letters.blood` does. Every
//! content stream that the pages can reach is read, whether it shows now or not: hidden layers, all faces of a button, patterns and letters
//! that are drawings themselves.
use crate::copier::{Copier, root};
use crate::cut::subset;
use crate::file::{deflated, name};
use crate::look::annotations;
use crate::shrink::Repacked;
use hayro_font::{CharCode, Font, FontCache};
use hayro_interpret::InterpreterSettings;
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::content::UntypedIter;
use hayro_interpret::hayro_syntax::crypto::md5;
use hayro_interpret::hayro_syntax::object::{Array, Dict, Object, ObjectIdentifier, Stream};
use std::collections::{HashMap, HashSet};

/// Streams within streams that are followed.
const MAX_DEPTH: usize = 24;

/// What tells one dictionary from another.
type Id = *const u8;

pub fn id(d: &Dict<'_>) -> Id { d.data().as_ptr() }

/// Streams that were made smaller for the new file.
#[derive(Default)]
pub struct Fewer {
    /// Font programs cut down to the letters used and pictures with fewer pixels, by the old ones' numbers.
    pub streams: HashMap<ObjectIdentifier, Repacked>,
    /// Dictionaries that say something of the fonts that were cut, and the six letters that go before their names.
    pub tags: HashMap<Id, String>,
}

/// A font dictionary with a font program, and the codes shown with it.
struct Lettered<'a> {
    dict: Dict<'a>,
    /// The dictionary that has the descriptor: the font's own or, for a composite font, that of its descendant.
    holder: Dict<'a>,
    descriptor: Dict<'a>,
    program: Stream<'a>,
    font: Font<'a>,
    codes: HashSet<CharCode>,
    /// To be left as it is.
    whole: bool,
}

struct Reader<'a> {
    fonts: Vec<Lettered<'a>>,
    /// The place of each font dictionary in `fonts`. `None` for those that are left alone.
    by_id: HashMap<Id, Option<usize>>,
    /// Content that was read, with the resources it was read with.
    seen: HashSet<(Id, Id)>,
    walked: HashSet<Id>,
    cache: FontCache<'a>,
    settings: InterpreterSettings,
}

/// Some text shows with a font that is not known, so none can be cut.
struct Lost;

type Read<T = ()> = Result<T, Lost>;

/// The fonts of `pdf` cut down to the letters that `pages` show.
pub fn fewer(pdf: &Pdf, pages: &[usize], level: u8) -> Fewer {
    let mut r = Reader {
        fonts: vec![],
        by_id: HashMap::new(),
        seen: HashSet::new(),
        walked: HashSet::new(),
        cache: FontCache::new(),
        settings: InterpreterSettings::default(),
    };
    if r.document(pdf, pages).is_err() { Fewer::default() } else { r.cut(level) }
}

fn dicts<'a>(d: &Dict<'a>, key: &str) -> Vec<Object<'a>> {
    let all = d.get::<Dict<'a>>(key);
    all.iter().flat_map(|d| d.keys().filter_map(|k| d.get::<Object<'a>>(&k[..])).collect::<Vec<_>>()).collect()
}

impl<'a> Reader<'a> {
    fn document(&mut self, pdf: &'a Pdf, pages: &[usize]) -> Read {
        let root = root(pdf).ok_or(Lost)?;
        // Pages and appearances that programs can put in later show letters nobody sees now.
        if root.get::<Dict<'a>>("Names").is_some_and(|n| ["Templates", "Pages", "AP"].iter().any(|k| n.contains_key(*k))) {
            return Err(Lost);
        }
        // What is typed into a form may be any letter.
        root.get::<Dict<'a>>("AcroForm").iter().for_each(|f| self.spare(f));
        for &i in pages {
            let page = &pdf.pages()[i];
            let raw = page.raw();
            let mut ups = std::iter::successors(raw.get::<Dict<'a>>("Parent"), |d| d.get::<Dict<'a>>("Parent")).take(64);
            let up = ups.find_map(|d| d.get::<Dict<'a>>("Resources"));
            let own = raw.get::<Dict<'a>>("Resources");
            // Letters may then be from fonts that the page itself does not name.
            if own.is_some() && up.as_ref().is_some_and(|u| u.contains_key("Font")) {
                return Err(Lost);
            }
            let resources = own.or(up).unwrap_or_default();
            self.resources(&resources, 0)?;
            self.content(page.page_stream().unwrap_or_default(), &resources)?;
            for (_, a) in annotations(pdf, page) {
                self.spare(&a);
                for key in ["AP", "MK"] {
                    self.faces(dicts(&a, key), &resources, 0)?;
                }
            }
        }
        Ok(())
    }

    /// Leaves the fonts alone that `d` lists in its `DR`.
    fn spare(&mut self, d: &Dict<'a>) {
        for one in d.get::<Dict<'a>>("DR").iter().flat_map(|r| dicts(r, "Font")).filter_map(Object::into_dict) {
            if let Some(at) = self.font(&one) {
                let program = self.fonts[at].program.obj_id();
                self.fonts.iter_mut().filter(|f| f.program.obj_id() == program).for_each(|f| f.whole = true);
            }
        }
    }

    /// Reads appearances, some of which are in dictionaries by state.
    fn faces(&mut self, all: Vec<Object<'a>>, page: &Dict<'a>, depth: usize) -> Read {
        for one in all {
            match one {
                Object::Stream(s) => self.stream(&s, page, 0)?,
                Object::Dict(d) if depth < 3 => self.faces(d.keys().filter_map(|k| d.get(&k[..])).collect(), page, depth + 1)?,
                _ => {}
            }
        }
        Ok(())
    }

    /// Reads a form, a pattern or a letter that is a drawing. Without resources of its own it has those it is used with.
    fn stream(&mut self, s: &Stream<'a>, around: &Dict<'a>, depth: usize) -> Read {
        if depth > MAX_DEPTH {
            return Err(Lost);
        }
        let resources = s.dict().get::<Dict<'a>>("Resources").unwrap_or_else(|| around.clone());
        if !self.seen.insert((id(s.dict()), id(&resources))) {
            return Ok(());
        }
        let Ok(body) = s.decoded_data() else { return Ok(()) };
        self.resources(&resources, depth + 1)?;
        self.content(&body, &resources)
    }

    /// Reads all content that a resource dictionary offers.
    fn resources(&mut self, all: &Dict<'a>, depth: usize) -> Read {
        if !self.walked.insert(id(all)) {
            return Ok(());
        }
        for one in dicts(all, "XObject").into_iter().filter_map(Object::into_stream) {
            if name(one.dict(), "Subtype") != b"Image" {
                self.stream(&one, all, depth)?;
            }
        }
        for one in dicts(all, "Pattern").into_iter().filter_map(Object::into_stream) {
            self.stream(&one, all, depth)?;
        }
        for one in dicts(all, "ExtGState").into_iter().filter_map(Object::into_dict) {
            // A state can choose a font too, which happens next to never.
            if one.contains_key("Font") {
                return Err(Lost);
            }
            if let Some(g) = one.get::<Dict<'a>>("SMask").and_then(|m| m.get::<Stream<'a>>("G")) {
                self.stream(&g, all, depth)?;
            }
        }
        for one in dicts(all, "Font").into_iter().filter_map(Object::into_dict).filter(|f| name(f, "Subtype") == b"Type3") {
            let own = one.get::<Dict<'a>>("Resources").unwrap_or_else(|| all.clone());
            self.resources(&own, depth + 1)?;
            for letter in dicts(&one, "CharProcs").into_iter().filter_map(Object::into_stream) {
                self.stream(&letter, &own, depth + 1)?;
            }
        }
        Ok(())
    }

    /// The place in `fonts` of the font whose dictionary is `d`, when it has a program that can be read.
    fn font(&mut self, d: &Dict<'a>) -> Option<usize> {
        if let Some(&at) = self.by_id.get(&id(d)) {
            return at;
        }
        let at = self.load(d).map(|f| {
            self.fonts.push(f);
            self.fonts.len() - 1
        });
        self.by_id.insert(id(d), at);
        at
    }

    fn load(&self, dict: &Dict<'a>) -> Option<Lettered<'a>> {
        let holder = match dict.get::<Array<'a>>("DescendantFonts") {
            Some(list) => list.iter::<Dict<'a>>().next()?,
            None => dict.clone(),
        };
        let descriptor = holder.get::<Dict<'a>>("FontDescriptor")?;
        let mut programs = ["FontFile", "FontFile2", "FontFile3"].into_iter().filter_map(|k| descriptor.get::<Stream<'a>>(k));
        // With two of them, programs differ on which counts.
        let program = programs.next().filter(|_| programs.next().is_none())?;
        let font = self.cache.font(dict, &self.settings.font_resolver, &self.settings.cmap_resolver)?;
        Some(Lettered { dict: dict.clone(), holder, descriptor, program, font, codes: HashSet::new(), whole: false })
    }

    /// Notes the codes that content shows.
    fn content(&mut self, body: &[u8], resources: &Dict<'a>) -> Read {
        let fonts = resources.get::<Dict<'a>>("Font").unwrap_or_default();
        // Outside, none was chosen; inside, whether it is one to cut.
        let mut now: Option<Option<usize>> = None;
        let mut stack = vec![];
        let mut ops = UntypedIter::new(body);
        while let Some(ins) = ops.next() {
            match &ins.operator[..] {
                b"q" => stack.push(now),
                b"Q" => now = stack.pop().unwrap_or(now),
                b"Tf" => {
                    let chosen = ins.operands().filter_map(|o| o.clone().into_name()).last();
                    now = chosen.and_then(|n| fonts.get::<Dict<'a>>(&n[..])).map(|d| self.font(&d));
                }
                b"Tj" | b"TJ" | b"'" | b"\"" => {
                    for o in ins.operands() {
                        match o {
                            Object::String(s) => self.note(now, s.as_bytes())?,
                            Object::Array(a) => {
                                for s in a.iter::<Object<'_>>().filter_map(Object::into_string) {
                                    self.note(now, s.as_bytes())?;
                                }
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn note(&mut self, now: Option<Option<usize>>, text: &[u8]) -> Read {
        if text.is_empty() {
            return Ok(());
        }
        let Some(at) = now.ok_or(Lost)? else { return Ok(()) };
        let f = &mut self.fonts[at];
        let mut i = 0;
        while i < text.len() {
            let code = f.font.read_code(text, i);
            let len = usize::from(code.len).max(1);
            f.codes.insert(code);
            if len > 1 {
                // Bytes that are in no range of codes are read one by one elsewhere.
                f.codes.extend(text[i..(i + len).min(text.len())].iter().map(|&b| CharCode { value: b.into(), len: 1 }));
            }
            i += len;
        }
        Ok(())
    }

    fn cut(self, level: u8) -> Fewer {
        let mut out = Fewer::default();
        let mut by_program: HashMap<ObjectIdentifier, Vec<Lettered<'a>>> = HashMap::new();
        for f in self.fonts {
            by_program.entry(f.program.obj_id()).or_default().push(f);
        }
        for (num, all) in by_program {
            if all.iter().any(|f| f.whole) {
                continue;
            }
            let likely = |f: &Lettered<'a>| {
                let of = f.codes.iter().map(|c| f.font.likely_glyphs(&f.dict, *c)).collect::<Option<Vec<_>>>()?;
                Some(of.into_iter().flatten().map(|g| g.to_u32()).collect::<Vec<_>>())
            };
            let Some(keep) = all.iter().map(likely).collect::<Option<Vec<_>>>() else { continue };
            let mut keep = keep.concat();
            keep.sort_unstable();
            keep.dedup();
            // Without a table that tells the text, the program's own does.
            let mapped = all.iter().any(|f| !f.dict.contains_key("DescendantFonts") || f.dict.get::<Stream<'a>>("ToUnicode").is_none());
            let Some(made) = smaller_program(&all[0].program, &keep, mapped, level) else { continue };
            out.streams.insert(num, made);
            let sum = md5::calculate(&keep.iter().flat_map(|g| g.to_be_bytes()).collect::<Vec<_>>());
            let tag: String = sum[..6].iter().map(|b| char::from(b'A' + b % 26)).collect();
            for f in &all {
                out.tags.extend([&f.dict, &f.holder, &f.descriptor].map(|d| (id(d), tag.clone())));
            }
        }
        out
    }
}

/// The font program with only the glyphs `keep`, when that is worth it.
fn smaller_program(s: &Stream<'_>, keep: &[u32], mapped: bool, level: u8) -> Option<Repacked> {
    if s.dict().contains_key("F") {
        return None;
    }
    let made = subset(&s.decoded_data().ok()?, keep, mapped)?;
    let data = deflated(&made.bytes, level);
    if data.len() * 20 >= s.raw_data().len() * 19 {
        return None;
    }
    const DROP: &[&[u8]] = &[b"Length", b"Filter", b"DecodeParms", b"DP", b"Length1", b"Length2", b"Length3"];
    Some(Repacked { drop: DROP, entries: format!("/Filter/FlateDecode{}", made.lengths()).into_bytes(), data })
}

/// The name of a font that was cut down.
pub fn tagged(old: &[u8], tag: &str) -> Vec<u8> {
    // Six letters and a plus mean that some are missing already. Programs know the widths of the everyday fonts by their names, so those stay.
    let known = ["Courier", "Helvetica", "Times", "Symbol", "ZapfDingbats", "Arial"];
    if old.get(6) == Some(&b'+') || known.iter().any(|k| old.starts_with(k.as_bytes())) { old.to_vec() } else { [tag.as_bytes(), b"+", old].concat() }
}

impl Copier<'_> {
    /// Cuts the fonts down to the letters that `pages` show. Not when content is taken out: letters that only it had would stay and tell of it.
    pub fn cut_fonts(&mut self, pages: &[usize], level: u8) {
        if self.clean.is_none() {
            self.fewer = fewer(self.pdf, pages, level);
        }
    }
}
