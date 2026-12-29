//! Setting text in a box, for the form fields and comments whose drawing is written here. This is `render/typeset.blood` in Rust. That one
//! asks the system for a font with letters the field's own lacks; here Helvetica steps in, and a blank for what that lacks too.
use crate::file::put_name;
use crate::ops::Ops;
use hayro_font::{CharCode, Font, FontCache, FontGlyph};
use hayro_interpret::{CacheKey, InterpreterSettings};
use hayro_interpret::hayro_cmap::BfString;
use hayro_interpret::hayro_syntax::object::{Dict, FromBytes};
use rustc_hash::FxHashMap;
use std::cell::RefCell;
use std::rc::Rc;

/// Fonts for text whose own cannot be found or lacks a character, under the names forms use for them.
const FORM_FONTS: &[u8] = b"<</Font<</Helv<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>/HeBo<</Type/Font/Subtype/Type1/BaseFont/Helvetica-Bold/Encoding/WinAnsiEncoding>>/TiRo<</Type/Font/Subtype/Type1/BaseFont/Times-Roman/Encoding/WinAnsiEncoding>>/Cour<</Type/Font/Subtype/Type1/BaseFont/Courier/Encoding/WinAnsiEncoding>>/ZaDb<</Type/Font/Subtype/Type1/BaseFont/ZapfDingbats>>>>>>";

/// The distance between lines of a font of size 1.
pub const LEADING: f64 = 1.15;
/// How far the first baseline is below the top of the text.
pub const RISE: f64 = 0.93;

/// The code of each character a font has.
type Codes = Rc<FxHashMap<char, CharCode>>;

/// Fonts that were read, and their codes. A clone shares them.
#[derive(Clone, Default)]
pub struct FormFonts<'a> {
    fonts: FontCache<'a>,
    codes: Rc<RefCell<FxHashMap<u128, Codes>>>,
}

/// Where text finds its fonts.
pub struct Fonts<'a> {
    cache: FormFonts<'a>,
    settings: InterpreterSettings,
    /// The resources of the form, and `FORM_FONTS`.
    form: Option<Dict<'a>>,
    own: Dict<'a>,
}

/// A font to set text in, and the operators that name it.
pub struct Face<'a> {
    pub font: Font<'a>,
    /// Its name in `resources`.
    pub name: Vec<u8>,
    pub resources: Dict<'a>,
    /// 0 asks for the size that fits.
    pub size: f64,
    /// Operators that set the color of the text, and of lines in the same color.
    pub color: String,
    pub stroke: String,
    /// Whether some letter could not be shown.
    pub lacks: bool,
}

/// One character, its code in the font, and its width in ems.
#[derive(Clone, Copy)]
pub struct Typed {
    c: char,
    code: CharCode,
    pub width: f64,
}

/// A range of letters on one line, and its width in ems without the spaces at its end.
pub struct Line {
    pub from: usize,
    pub to: usize,
    pub width: f64,
}

impl<'a> Fonts<'a> {
    pub fn new(form: Option<Dict<'a>>, cache: FormFonts<'a>, settings: InterpreterSettings) -> Self {
        Self { cache, settings, form, own: Dict::from_bytes(FORM_FONTS).unwrap_or_default() }
    }

    fn font(&self, resources: &Dict<'a>, name: &[u8]) -> Option<Font<'a>> {
        let dict = resources.get::<Dict<'a>>("Font")?.get::<Dict<'a>>(name)?;
        self.cache.fonts.font(&dict, &self.settings.font_resolver, &self.settings.cmap_resolver)
    }

    /// Reads the operators `da` that a field sets its text with. The font is looked for in `places` in turn, then in the form's resources.
    pub fn face(&self, da: &str, places: &[Option<Dict<'a>>]) -> Option<Face<'a>> {
        let (mut name, mut size, mut color) = (b"Helv".to_vec(), 0.0f64, "0 g\n".to_owned());
        let (mut given, mut last) = (vec![], vec![]);
        for word in da.replace('/', " /").split_ascii_whitespace() {
            if let Some(n) = word.strip_prefix('/') {
                last = n.as_bytes().to_vec();
            } else if let Ok(v) = word.parse::<f64>() {
                given.push(v);
            } else {
                let parts = match word {
                    "g" => 1,
                    "rg" => 3,
                    "k" => 4,
                    _ => 0,
                };
                if let (true, Some(v)) = (word == "Tf", given.last()) {
                    size = v.abs();
                    name.clone_from(&last);
                }
                if parts > 0 && given.len() >= parts {
                    let mut o = Ops::default();
                    o.put(&given[given.len() - parts..], word);
                    color = String::from_utf8(o.0).unwrap_or_default();
                }
                given.clear();
            }
        }
        let stroke = color.to_uppercase();
        let found = places.iter().flatten().chain(&self.form).chain([&self.own]).find_map(|r| Some((self.font(r, &name)?, r.clone())));
        let (font, resources) = found.or_else(|| {
            let known = String::from_utf8_lossy(&name).to_lowercase();
            let has = |part: &[&str]| part.iter().any(|p| known.contains(p));
            let standin: &[u8] = if has(&["dingbat", "zadb"]) {
                b"ZaDb"
            } else if has(&["cour", "mono"]) {
                b"Cour"
            } else if has(&["times", "tiro", "serif", "roman"]) && !has(&["sans"]) {
                b"TiRo"
            } else if has(&["bold", "hebo"]) {
                b"HeBo"
            } else {
                b"Helv"
            };
            name = standin.to_vec();
            Some((self.font(&self.own, standin)?, self.own.clone()))
        })?;
        Some(Face { font, name, resources, size, color, stroke, lacks: false })
    }

    /// The codes and widths of `text` in `f`, which changes to Helvetica when its font lacks a character.
    pub fn letters(&self, f: &mut Face<'a>, text: &str) -> Vec<Typed> {
        let text = crate::file::even_lines(text);
        let mut codes = self.codes(f, &text);
        let missing = |codes: &FxHashMap<char, Option<CharCode>>| codes.values().any(Option::is_none);
        if missing(&codes) && let Some(font) = self.font(&self.own, b"Helv") {
            (f.font, f.name, f.resources) = (font, b"Helv".to_vec(), self.own.clone());
            codes = self.codes(f, &text);
            f.lacks = missing(&codes);
        }
        let unknown = CharCode { value: b' '.into(), len: 1 };
        let mut out = vec![];
        for c in text.chars() {
            let code = if c == '\n' { CharCode::default() } else { codes.get(&c).copied().flatten().unwrap_or(unknown) };
            let width = if c == '\n' { 0.0 } else { f.font.code_advance(code).x / 1000.0 };
            out.push(Typed { c, code, width });
        }
        out
    }

    /// The code of each character of `text` in the font of `f`, `None` for one it lacks.
    fn codes(&self, f: &Face<'a>, text: &str) -> FxHashMap<char, Option<CharCode>> {
        let dict = f.resources.get::<Dict<'a>>("Font").and_then(|d| d.get::<Dict<'a>>(&f.name[..])).unwrap_or_default();
        let two = crate::file::name(&dict, "Subtype") == b"Type0";
        let known = !two || crate::file::name(&dict, "Encoding") == b"Identity-H";
        let all = known.then(|| self.cache.codes.borrow_mut().entry(dict.cache_key()).or_insert_with(|| Rc::new(codes_of(&f.font, two))).clone());
        let find = |c: char| {
            let code = all.as_ref().and_then(|a| a.get(&c)).copied();
            // A font made for one file may have dropped the glyph.
            let has = |code: &CharCode| match f.font.glyph(f.font.map_code(*code), *code) {
                FontGlyph::Outline(g) => c.is_whitespace() || !g.outline().is_empty(),
                FontGlyph::Type3(_) => false,
            };
            // Any font can do without a tab or a hard space.
            let blank = (c < ' ' || c.is_whitespace()).then_some(CharCode { value: b' '.into(), len: if two { 2 } else { 1 } });
            code.filter(has).or(blank)
        };
        text.chars().filter(|&c| c != '\n').map(|c| (c, find(c))).collect()
    }

    /// Letter `code` of Zapf Dingbats, in the color and size of `f`.
    pub fn dingbat(&self, f: &mut Face<'a>, code: u8) -> Vec<Typed> {
        if let Some(font) = self.font(&self.own, b"ZaDb") {
            (f.font, f.name, f.resources) = (font, b"ZaDb".to_vec(), self.own.clone());
        }
        let code = CharCode { value: code.into(), len: 1 };
        vec![Typed { c: '✔', code, width: f.font.code_advance(code).x / 1000.0 }]
    }
}

/// The code of each character that `font` says it has, the first where there are more.
fn codes_of(font: &Font<'_>, two: bool) -> FxHashMap<char, CharCode> {
    let (codes, len) = if two { (1..0x10000, 2) } else { (0x20..0x100, 1) };
    let mut out = FxHashMap::default();
    for value in codes {
        let code = CharCode { value, len };
        let FontGlyph::Outline(glyph) = font.glyph(font.map_code(code), code) else { break };
        if let Some(BfString::Char(c)) = glyph.as_unicode() {
            out.entry(c).or_insert(code);
        }
    }
    out
}

pub fn width(s: &[Typed]) -> f64 { s.iter().map(|l| l.width).sum() }

/// Breaks text into lines no wider than `room` ems: at its line ends, then at spaces, then anywhere.
pub fn broken(s: &[Typed], room: f64) -> Vec<Line> {
    let mut out = vec![];
    let (mut from, mut i, mut wide) = (0, 0, 0.0);
    // Where the last space ended, and the width before it.
    let (mut after, mut before) = (0, 0.0);
    while i < s.len() {
        let l = s[i];
        if l.c == '\n' {
            out.push(Line { from, to: i, width: wide });
            i += 1;
            (from, after, wide) = (i, i, 0.0);
            continue;
        }
        if l.c != ' ' && wide + l.width > room && i > from {
            if after > from {
                out.push(Line { from, to: after, width: before });
                i = after;
            } else {
                out.push(Line { from, to: i, width: wide });
            }
            (from, after, wide) = (i, i, 0.0);
            continue;
        }
        if l.c == ' ' && (i == from || s[i - 1].c != ' ') {
            before = wide;
        }
        wide += l.width;
        i += 1;
        if l.c == ' ' {
            after = i;
        }
    }
    out.push(Line { from, to: s.len(), width: wide });
    out
}

impl Face<'_> {
    /// Shows `s` with its baseline starting at `x`, `y`.
    pub fn show(&self, o: &mut Ops, s: &[Typed], x: f64, y: f64) {
        if s.is_empty() {
            return;
        }
        o.put(&[], "BT");
        o.say(&self.color);
        put_name(&mut o.0, &self.name);
        o.say(" ");
        o.put(&[self.size], "Tf");
        o.put(&[x, y], "Td");
        o.say("<");
        for l in s {
            crate::file::put_hex(&mut o.0, &l.code.value.to_be_bytes()[4 - usize::from(l.code.len)..]);
        }
        o.say("> Tj\n");
        o.put(&[], "ET");
    }

    /// Shows `lines` from `top` down between `left` and `right`. `quad` 0 sets them left, 1 centered, 2 right.
    pub fn show_lines(&self, o: &mut Ops, s: &[Typed], lines: &[Line], quad: u8, left: f64, top: f64, right: f64) {
        let mut y = top - self.size * RISE;
        for l in lines {
            let spare = right - left - l.width * self.size;
            self.show(o, &s[l.from..l.to], left + spare * f64::from(quad) / 2.0, y);
            y -= self.size * LEADING;
        }
    }
}
