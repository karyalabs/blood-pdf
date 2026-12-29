//! Takes content out of pages for good: the letters, the pixels and the pieces of drawings that lie under given areas, whether they show
//! or not. This is `render/redact.blood` and `redact_snap.blood` in Rust. This half goes through a page's content as if to draw it and
//! writes it anew, operator by operator, without what has to go; `redact_file.rs` puts that into a new file.
//!
//! What cannot be looked into, such as a picture in a broken format, is taken for something to hide and goes as a whole, and so does
//! whatever is no operator.
use crate::draw::{Canvas, Draw, Shared};
use crate::file::{EditError, name, number, numbers, put_name, put_value};
use crate::redact_image::{NewImage, Taker, is_stencil, wiped};
use crate::redact_shapes::{Shard, around, cut_fill, cut_stroke, join, meets, put_fine, put_shards, reaches, shards_of, undone};
use hayro_font::{Font, FontCache, FontGlyph};
use hayro_interpret::font::GlyphRun;
use hayro_interpret::hayro_cmap::BfString;
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::content::UntypedIter;
use hayro_interpret::hayro_syntax::object::{Array, Dict, MaybeRef, Name, Object, ObjectIdentifier, Stream};
use hayro_interpret::hayro_syntax::page::{Page, Resources};
use hayro_interpret::kurbo::{Affine, BezPath, Point, Rect, Shape, Vec2};
use hayro_interpret::pattern::Pattern;
use hayro_interpret::{
    BlendMode, CacheKey, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, InterpreterCache, InterpreterSettings, Paint as Painted, RenderContent,
    SoftMask, TransformExt, draw_content,
};
use rustc_hash::FxHashSet;
use std::ops::Range;
use std::rc::Rc;

type Id = ObjectIdentifier;
type Res<'a> = Rc<Resources<'a>>;

/// Something new that the changed content refers to by `name`.
pub struct Made<'a> {
    pub name: String,
    pub what: New<'a>,
}

pub enum New<'a> {
    /// A form, by its number among the cuts.
    Form(usize),
    /// This graphics state, with another form for its mask.
    State(Dict<'a>, usize),
    /// A picture, and the layer it is on. Without one nothing is drawn.
    Image(Option<NewImage>, Option<MaybeRef<Object<'a>>>),
}

/// A stream of content that was gone through, and what became of it.
pub struct Cut<'a> {
    /// The form it is; `None` for the page.
    pub source: Option<Stream<'a>>,
    pub resources: Res<'a>,
    /// How many things were taken out.
    pub hits: usize,
    pub made: Vec<Made<'a>>,
    /// Patterns that must not stay.
    pub dropped: FxHashSet<Vec<u8>>,
    pub body: Vec<u8>,
    /// Where the operators that built the path so far are in `body`.
    shapes: Vec<Range<usize>>,
}

/// What becomes of a page.
pub struct Erased<'a> {
    /// The page's own content is the first.
    pub cuts: Vec<Cut<'a>>,
    /// Pictures that lost a part.
    pub wiped: Vec<Id>,
    /// The letters taken out, with blanks between words.
    pub words: String,
}

/// A color or a pattern, and the operators that set it.
#[derive(Clone)]
struct Paint<'a> {
    space: Vec<u8>,
    color: Vec<u8>,
    res: Res<'a>,
    /// Its number in `Eraser::patterns`.
    pattern: Option<usize>,
}

/// A pattern in use.
struct UsedPattern<'a> {
    cut: usize,
    name: Vec<u8>,
    key: Option<u128>,
    /// The transform it goes by.
    base: Affine,
    /// It holds content of its own, or a picture made of patches.
    full: bool,
    tiles: Option<Cells<'a>>,
}

/// A pattern of tiles.
#[derive(Clone)]
struct Cells<'a> {
    stream: Stream<'a>,
    /// From the pattern to the page.
    place: Affine,
    step: Vec2,
    at: Rect,
    /// What the pattern says of its place itself, undone.
    own: Affine,
    /// What it is painted with when it has no colors of its own.
    color: [f64; 3],
}

#[derive(Clone)]
struct Letters<'a> {
    font: Font<'a>,
    name: Vec<u8>,
    res: Res<'a>,
}

#[derive(Clone)]
struct Gs<'a> {
    ctm: Affine,
    fill: Paint<'a>,
    stroke: Paint<'a>,
    alpha: (f64, f64),
    width: f64,
    cap: f64,
    join: f64,
    miter: f64,
    dash: Vec<u8>,
    font: Option<Letters<'a>>,
    size: f64,
    char_gap: f64,
    word_gap: f64,
    stretch: f64,
    leading: f64,
    rise: f64,
    mode: i64,
}

impl<'a> Gs<'a> {
    fn new(ctm: Affine, res: &Res<'a>) -> Self {
        let black = Paint { space: vec![], color: vec![], res: res.clone(), pattern: None };
        Gs {
            ctm,
            fill: black.clone(),
            stroke: black,
            alpha: (1.0, 1.0),
            width: 1.0,
            cap: 0.0,
            join: 0.0,
            miter: 10.0,
            dash: b"[] 0 ".to_vec(),
            font: None,
            size: 1.0,
            char_gap: 0.0,
            word_gap: 0.0,
            stretch: 1.0,
            leading: 0.0,
            rise: 0.0,
            mode: 0,
        }
    }

    /// How much longer `ctm` makes a line at most.
    fn scale(&self) -> f64 {
        let [a, b, c, d, ..] = self.ctm.as_coeffs();
        a.hypot(b).max(c.hypot(d))
    }
}

/// Where content runs.
#[derive(Clone)]
struct Frame<'a> {
    cut: usize,
    res: Res<'a>,
    depth: usize,
    /// The transform that patterns go by.
    base: Affine,
}

/// Something to draw on its own, once the page has been gone through.
struct Snap<'a> {
    ctm: Affine,
    base: Affine,
    res: Res<'a>,
    /// The content that draws it.
    body: Vec<u8>,
    /// Where it is on the page.
    at: Rect,
    /// The picture it becomes: the cut that names it, and its number there.
    cut: usize,
    made: usize,
}

struct Eraser<'a, 's> {
    page: &'s Page<'a>,
    settings: InterpreterSettings,
    fonts: FontCache<'a>,
    cache: InterpreterCache<'a>,
    areas: Vec<Rect>,
    /// What the page shows. Letters wholly out of it go too: when a page was split by cropping, each part still has all of the text.
    sight: Rect,
    /// Pictures that lost a part on another page. With them, nothing is marked on this one: the areas are all that lies out of sight, and
    /// count for these pictures only.
    known: Option<&'s FxHashSet<Id>>,
    wiped: Vec<Id>,
    cuts: Vec<Cut<'a>>,
    patterns: Vec<UsedPattern<'a>>,
    /// Patterns that lie under an area somewhere. Whatever they fill gets their cells one by one instead, or a picture of itself.
    doomed: FxHashSet<u128>,
    /// There are new ones, so what came before has to be gone through again.
    again: bool,
    snaps: Vec<Snap<'a>>,
    names: usize,
    words: String,
    /// Where the pen was after the last letter that went.
    last: Point,
    path: BezPath,
    /// A clip that waits for the end of the path, and whether by the even-odd rule.
    clip: Option<bool>,
    pen: Affine,
    line: Affine,
    /// Since the last `BT`, letters that would have become a clip were taken out, and others were left.
    clip_lost: bool,
    clip_left: bool,
    /// The forms that are being gone through.
    open: Vec<Id>,
    nested: usize,
    /// Something was too deep or too large to go through.
    lost: bool,
}

/// Each round but the last finds a pattern within one that the round before found.
const MOST_ROUNDS: usize = 12;
const MOST_DEPTH: usize = 24;
const MOST_NESTED: usize = 512 << 20;
const FAR: f64 = 1.0e5;

/// The part of a letter's height, above the line it stands on, that tells whether an area covers it. Lines often stand so close that the
/// full height of one reaches into the next.
const TELLING: f64 = 0.65;
/// Letters whose outline is larger than this, in ems, are pictures.
const PICTURE_EMS: f64 = 2.5;

/// Cells of a pattern up to this size, in points, that repeat at least so often each way across what they paint are a texture, which tells
/// nothing of the place it is in.
const TEXTURE_CELL: f64 = 36.0;
const TEXTURE_CELLS: f64 = 3.0;
/// The most cells of a pattern that are drawn one by one.
const MOST_CELLS: f64 = 5000.0;

/// Pixels to a point in pictures of what cannot be cut, and the most of them in one.
const SNAP_SCALE: f64 = 3.0;
const SNAP_PIXELS: f64 = 8.0e6;

/// Goes through page `index` for what lies in `areas`, in points from the top left corner of the page as shown. With `known` it is a page
/// without marks, and those are the pictures that lost a part on another.
pub fn erase_page<'a>(pdf: &'a Pdf, index: usize, settings: &InterpreterSettings, areas: &[Rect], known: Option<&FxHashSet<Id>>) -> Result<Erased<'a>, EditError> {
    let page = pdf.pages().get(index).ok_or(EditError::Refused)?;
    let (w, h) = page.render_dimensions();
    let sight = Rect::new(0.0, 0.0, w.into(), h.into());
    let outside = [Rect::new(-FAR, -FAR, FAR, 0.0), Rect::new(-FAR, sight.y1, FAR, FAR), Rect::new(-FAR, 0.0, 0.0, sight.y1), Rect::new(sight.x1, 0.0, FAR, sight.y1)];
    let mut settings = settings.clone();
    settings.render_content.remove(RenderContent::ANNOTATIONS);
    let mut e = Eraser {
        page,
        settings,
        fonts: FontCache::new(),
        cache: InterpreterCache::new(),
        areas: if known.is_some() { outside.to_vec() } else { areas.to_vec() },
        sight,
        known,
        wiped: vec![],
        cuts: vec![],
        patterns: vec![],
        doomed: FxHashSet::default(),
        again: false,
        snaps: vec![],
        names: 0,
        words: String::new(),
        last: Point::ZERO,
        path: BezPath::new(),
        clip: None,
        pen: Affine::IDENTITY,
        line: Affine::IDENTITY,
        clip_lost: false,
        clip_left: false,
        open: vec![],
        nested: 0,
        lost: false,
    };
    let res = Rc::new(page.resources().clone());
    let view = page.initial_transform(true).to_kurbo();
    for _ in 0..MOST_ROUNDS {
        (e.again, e.names, e.nested, e.last, e.clip) = (false, 0, 0, Point::ZERO, None);
        (e.pen, e.line) = (Affine::IDENTITY, Affine::IDENTITY);
        e.wiped.clear();
        e.cuts.clear();
        e.patterns.clear();
        e.snaps.clear();
        e.words.clear();
        e.path.truncate(0);
        let f = Frame { cut: e.cut(None, res.clone()), res: res.clone(), depth: 0, base: view };
        e.run(page.page_stream().unwrap_or_default(), Gs::new(view, &res), &f);
        if !e.again || e.lost {
            break;
        }
    }
    if e.lost || e.again {
        return Err(EditError::TooLarge);
    }
    e.take_snaps();
    Ok(Erased { cuts: e.cuts, wiped: e.wiped, words: e.words })
}

/// How many numbers an operator has that takes nothing else, for those that stay when nothing about them is special.
fn takes(op: &[u8]) -> Option<usize> {
    Some(match op {
        b"i" | b"J" | b"j" | b"w" | b"M" | b"g" | b"G" | b"Tc" | b"Tw" | b"Tz" | b"TL" | b"Ts" | b"Tr" => 1,
        b"m" | b"l" | b"Td" | b"TD" => 2,
        b"rg" | b"RG" => 3,
        b"k" | b"K" | b"re" | b"v" | b"y" => 4,
        b"cm" | b"c" | b"Tm" => 6,
        b"q" | b"Q" | b"h" | b"W" | b"W*" | b"BT" | b"ET" | b"T*" | b"EMC" => 0,
        b"n" | b"f" | b"F" | b"f*" | b"S" | b"s" | b"B" | b"B*" | b"b" | b"b*" => 0,
        _ => return None,
    })
}

/// The entries of a picture within the content that say how to read it. Any other could say anything.
const INLINE: [&str; 20] = [
    "W", "H", "BPC", "CS", "D", "DP", "F", "I", "IM", "Width", "Height", "BitsPerComponent", "ColorSpace", "Decode", "DecodeParms", "Filter", "Interpolate", "ImageMask", "Mask",
    "Intent",
];

fn inline_image(s: &Stream<'_>) -> Vec<u8> {
    let mut out = b"BI".to_vec();
    for (key, v) in s.dict().entries().filter(|(k, _)| INLINE.iter().any(|i| i.as_bytes() == &k[..])) {
        put_name(&mut out, &key);
        out.push(b' ');
        put_value(&mut out, &v, 0);
    }
    out.extend(b" ID ");
    out.extend(&s.raw_data()[..]);
    out.extend(b"\nEI ");
    out
}

/// The resources that all of `all` are, if they are the same.
fn common<'a>(all: &[&Res<'a>]) -> Option<Res<'a>> { all.iter().all(|r| Rc::ptr_eq(r, all[0])).then(|| all[0].clone()) }

/// Whether a shading is one that runs evenly from color to color.
fn is_smooth(shading: &Dict<'_>) -> bool {
    match number(shading, "ShadingType") {
        // One that calculates its colors, and has no table of samples for them.
        Some(1.0) => {
            let f = shading.get::<Stream<'_>>("Function").map(|s| s.dict().clone()).or_else(|| shading.get("Function"));
            f.is_some_and(|f: Dict<'_>| number(&f, "FunctionType") == Some(4.0))
        }
        Some(v) => v == 2.0 || v == 3.0,
        None => false,
    }
}

fn dict_of<'a>(o: &Object<'a>) -> Option<Dict<'a>> {
    match o {
        Object::Dict(d) => Some(d.clone()),
        Object::Stream(s) => Some(s.dict().clone()),
        _ => None,
    }
}

impl<'a> Eraser<'a, '_> {
    fn cut(&mut self, source: Option<Stream<'a>>, resources: Res<'a>) -> usize {
        self.cuts.push(Cut { source, resources, hits: 0, made: vec![], dropped: FxHashSet::default(), body: vec![], shapes: vec![] });
        self.cuts.len() - 1
    }

    fn say(&mut self, f: &Frame<'a>, text: &[u8]) { self.cuts[f.cut].body.extend(text); }

    /// Writes `text` in place of what stood there.
    fn swap(&mut self, f: &Frame<'a>, text: &[u8]) {
        self.say(f, text);
        self.say(f, b"\n");
        self.cuts[f.cut].hits += 1;
    }

    /// Whether box `b` reaches into an area.
    fn marked(&self, b: Rect) -> bool {
        // What has no place on the page might be anywhere.
        !b.is_finite() || self.areas.iter().any(|a| meets(b, *a))
    }

    /// The same for a shape with four corners that need not stand upright.
    fn quad_marked(&self, pts: &[Point; 4]) -> bool {
        let b = around(pts);
        self.marked(b) && (!b.is_finite() || self.areas.iter().any(|a| reaches(pts, *a)))
    }

    fn doomed(&self, p: &Paint<'a>) -> bool { p.pattern.map(|i| &self.patterns[i]).is_some_and(|p| p.full && p.key.is_some_and(|k| self.doomed.contains(&k))) }

    /// Something under an area is painted with `p`. `b` is around it, when that is known.
    fn drop_pattern(&mut self, p: &Paint<'a>, b: Option<Rect>) {
        let Some(used) = p.pattern.map(|i| &self.patterns[i]).filter(|p| p.full) else { return };
        if let (Some(t), Some(b)) = (&used.tiles, b) {
            // Tiles that are a texture may stay.
            let c = t.place.transform_rect_bbox(Rect::new(0.0, 0.0, t.step.x, t.step.y));
            let small = |cell: f64, all: f64| cell <= TEXTURE_CELL && all >= cell * TEXTURE_CELLS;
            if small(c.width(), b.width()) && small(c.height(), b.height()) {
                return;
            }
        }
        let cut = &mut self.cuts[used.cut];
        cut.dropped.insert(used.name.clone());
        cut.hits += 1;
        if let Some(key) = used.key {
            self.again |= self.doomed.insert(key);
        }
    }

    /// A name for something new that the resources in force do not have.
    fn make(&mut self, f: &Frame<'a>, what: New<'a>) -> String {
        loop {
            self.names += 1;
            let name = format!("Cut{}", self.names);
            if !f.res.x_objects.contains_key(&name) && !f.res.ext_g_states.contains_key(&name) {
                self.cuts[f.cut].made.push(Made { name: name.clone(), what });
                return name;
            }
        }
    }

    /// Goes through `content` and writes what is left of it.
    fn run(&mut self, content: &[u8], mut gs: Gs<'a>, f: &Frame<'a>) {
        let mut stack: Vec<Gs<'a>> = vec![];
        let mut ops = UntypedIter::new(content);
        while let Some(ins) = ops.next() {
            if self.lost {
                return;
            }
            let op: &[u8] = ins.operator;
            let items: Vec<&Object<'_>> = ins.operands().collect();
            let mut text = vec![];
            let v: Vec<f64> = items.iter().map_while(|o| if let Object::Number(n) = o { Some(n.as_f64()) } else { None }).collect();
            let word = |i: usize| items.get(i).and_then(|o| if let Object::Name(n) = o { Some(n.to_vec()) } else { None });
            if let Some(n) = takes(op) {
                if v.len() < n {
                    continue;
                }
                v[..n].iter().for_each(|v| text.extend(format!("{v} ").as_bytes()));
                text.extend(op);
                text.push(b'\n');
            }
            match op {
                b"q" => stack.push(gs.clone()),
                // One that has nothing to restore could end what is put around the content.
                b"Q" => match stack.pop() {
                    Some(was) => gs = was,
                    None => continue,
                },
                b"cm" => gs.ctm *= Affine::new([v[0], v[1], v[2], v[3], v[4], v[5]]),
                b"w" => gs.width = v[0],
                b"J" => gs.cap = v[0],
                b"j" => gs.join = v[0],
                b"M" => gs.miter = v[0],
                b"d" => {
                    let (Some(Object::Array(a)), Some(Object::Number(by))) = (items.first(), items.get(1)) else { continue };
                    gs.dash = b"[".to_vec();
                    crate::file::numbers_in(a, 1000).iter().for_each(|v| gs.dash.extend(format!("{v} ").as_bytes()));
                    gs.dash.extend(format!("]{} ", by.as_f64()).as_bytes());
                    text = [&gs.dash[..], b"d\n"].concat();
                }
                b"ri" => {
                    let Some(n) = word(0).filter(|n| [&b"RelativeColorimetric"[..], b"AbsoluteColorimetric", b"Perceptual", b"Saturation"].contains(&&n[..])) else { continue };
                    put_name(&mut text, &n);
                    text.extend(b" ri\n");
                }
                b"gs" => {
                    let Some(n) = word(0) else { continue };
                    self.state(&n, &mut gs, f);
                    continue;
                }

                b"g" | b"rg" | b"k" => gs.fill = Paint { space: vec![], color: text.clone(), res: f.res.clone(), pattern: None },
                b"G" | b"RG" | b"K" => gs.stroke = Paint { space: vec![], color: text.clone(), res: f.res.clone(), pattern: None },
                b"cs" | b"CS" => {
                    let Some(n) = word(0) else { continue };
                    put_name(&mut text, &n);
                    text.push(b' ');
                    text.extend(op);
                    text.push(b'\n');
                    let p = Paint { space: text.clone(), color: vec![], res: f.res.clone(), pattern: None };
                    if op == b"cs" { gs.fill = p } else { gs.stroke = p }
                }
                b"sc" | b"scn" | b"SC" | b"SCN" => {
                    v.iter().for_each(|v| text.extend(format!("{v} ").as_bytes()));
                    let pattern = if op.len() == 3 { word(v.len()) } else { None };
                    if let Some(n) = &pattern {
                        put_name(&mut text, n);
                        text.push(b' ');
                    }
                    text.extend(op);
                    text.push(b'\n');
                    let fill = op[0] == b's';
                    let now = if fill { &gs.fill } else { &gs.stroke };
                    let mut p = Paint { space: now.space.clone(), color: text.clone(), res: f.res.clone(), pattern: None };
                    if let Some(n) = pattern {
                        p.pattern = Some(self.pattern(n, &p, fill, f));
                    }
                    if fill { gs.fill = p } else { gs.stroke = p }
                }

                b"m" | b"l" | b"c" | b"v" | b"y" | b"re" | b"h" => {
                    self.build(op, &v);
                    self.shape(f, &text);
                    continue;
                }
                b"W" | b"W*" => {
                    self.clip = Some(op.len() == 2);
                    self.shape(f, &text);
                    continue;
                }
                b"n" | b"f" | b"F" | b"f*" | b"S" | b"s" | b"B" | b"B*" | b"b" | b"b*" => {
                    let (fill, stroke) = (matches!(op[0], b'f' | b'F' | b'B' | b'b'), matches!(op[0], b'S' | b's' | b'B' | b'b'));
                    if let Some(out) = self.paint(op, fill, stroke, &gs, f) {
                        self.swap(f, &out);
                        continue;
                    }
                }
                b"sh" => {
                    if let Some(n) = word(0) {
                        self.shading(&n, &gs, f);
                    }
                    continue;
                }

                b"BT" => {
                    (self.pen, self.line) = (Affine::IDENTITY, Affine::IDENTITY);
                    (self.clip_lost, self.clip_left) = (false, false);
                }
                b"ET" => {
                    // With no letter left, nothing may show through them.
                    if self.clip_lost && !self.clip_left {
                        self.swap(f, b"ET 0 0 0 0 re W n");
                        self.clip_lost = false;
                        continue;
                    }
                }
                b"Tc" => gs.char_gap = v[0],
                b"Tw" => gs.word_gap = v[0],
                b"Tz" => gs.stretch = v[0] / 100.0,
                b"TL" => gs.leading = v[0],
                b"Ts" => gs.rise = v[0],
                b"Tr" => gs.mode = if (0.0..8.0).contains(&v[0]) { v[0] as i64 } else { 0 },
                b"Tm" => {
                    self.line = Affine::new([v[0], v[1], v[2], v[3], v[4], v[5]]);
                    self.pen = self.line;
                }
                b"Td" | b"TD" => {
                    if op == b"TD" {
                        gs.leading = -v[1];
                    }
                    self.next_line(v[0], v[1]);
                }
                b"T*" => self.next_line(0.0, -gs.leading),
                b"Tf" => {
                    let (Some(n), Some(Object::Number(size))) = (word(0), items.get(1)) else { continue };
                    gs.size = size.as_f64();
                    gs.font = f.res.fonts.get::<Dict<'a>>(&n[..]).and_then(|d| self.font(&d)).map(|font| Letters { font, name: n.clone(), res: f.res.clone() });
                    put_name(&mut text, &n);
                    text.extend(format!(" {} Tf\n", gs.size).as_bytes());
                }
                b"Tj" | b"'" | b"TJ" | b"\"" => {
                    self.text(op, &items, &mut gs, f);
                    continue;
                }

                b"BI" => {
                    if let Some(Object::Stream(s)) = items.last() {
                        self.inline(s, &gs, f);
                    }
                    continue;
                }
                b"Do" => {
                    if let Some(n) = word(0) {
                        self.object(&n, &gs, f);
                    }
                    continue;
                }
                // The entries of marked content may say again what the content shows. The name of a layer is all that matters.
                b"BDC" | b"BMC" => match (word(0), word(1)) {
                    (Some(tag), Some(layer)) if tag == b"OC" => {
                        text.extend(b"/OC ");
                        put_name(&mut text, &layer);
                        text.extend(b" BDC\n");
                    }
                    _ => text.extend(b"/Span BMC\n"),
                },
                b"EMC" => {}
                _ if takes(op).is_none() => continue,
                _ => {}
            }
            self.say(f, &text);
        }
        for _ in stack {
            self.say(f, b"\nQ");
        }
    }

    fn font(&self, d: &Dict<'a>) -> Option<Font<'a>> { self.fonts.font(d, &self.settings.font_resolver, &self.settings.cmap_resolver) }

    fn next_line(&mut self, x: f64, y: f64) {
        self.line *= Affine::translate((x, y));
        self.pen = self.line;
    }

    // ------------------------------------------------------------------ paths

    /// Writes an operator that builds a path, and keeps in mind where.
    fn shape(&mut self, f: &Frame<'a>, text: &[u8]) {
        let c = &mut self.cuts[f.cut];
        let from = c.body.len();
        c.body.extend(text);
        c.shapes.push(from..c.body.len());
    }

    fn build(&mut self, op: &[u8], v: &[f64]) {
        let p = |i: usize| Point::new(v[i], v[i + 1]);
        let path = &mut self.path;
        match op {
            b"m" => path.move_to(p(0)),
            b"re" => {
                let (a, w, h) = (p(0), v[2], v[3]);
                path.move_to(a);
                [Point::new(a.x + w, a.y), Point::new(a.x + w, a.y + h), Point::new(a.x, a.y + h)].iter().for_each(|p| path.line_to(*p));
                path.close_path();
            }
            _ if path.elements().is_empty() => {}
            b"l" => path.line_to(p(0)),
            b"c" => path.curve_to(p(0), p(2), p(4)),
            b"v" => {
                let from = path.current_position().unwrap_or_default();
                path.curve_to(from, p(0), p(2));
            }
            b"y" => path.curve_to(p(0), p(2), p(2)),
            _ => path.close_path(),
        }
    }

    /// Looks at an operator that ends a path, and returns what paints and clips only what lies outside the areas in its place. `None` when
    /// it can stay.
    fn paint(&mut self, op: &[u8], fill: bool, stroke: bool, gs: &Gs<'a>, f: &Frame<'a>) -> Option<Vec<u8>> {
        let path = std::mem::take(&mut self.path);
        let shapes = std::mem::take(&mut self.cuts[f.cut].shapes);
        let clip = self.clip.take();
        if path.elements().is_empty() || self.known.is_some() {
            return None;
        }
        let (close, even) = (matches!(op[0], b's' | b'b'), op.last() == Some(&b'*'));
        let reach = (gs.width * gs.scale() / 2.0).max(0.5);
        let b = gs.ctm.transform_rect_bbox(path.control_box());
        let marked = self.marked(if stroke { b.inflate(reach, reach) } else { b });
        let (gone_fill, gone_stroke) = (fill && self.doomed(&gs.fill), stroke && self.doomed(&gs.stroke));
        if !marked && !gone_fill && !gone_stroke {
            return None;
        }
        let out = if !fill && !stroke && clip.is_none() {
            vec![]
        } else {
            let mut filled = shards_of(&path, gs.ctm, close);
            let mut lines = if stroke { filled.clone() } else { vec![] };
            let cut_filled = (fill || clip.is_some()) && cut_fill(&mut filled, &self.areas);
            let cut_lines = stroke && cut_stroke(&mut lines, &self.areas, reach);
            // Even where the path is all there, the pattern in it was seen through the area.
            if marked && fill {
                self.drop_pattern(&gs.fill, Some(b));
            }
            if cut_lines {
                self.drop_pattern(&gs.stroke, Some(b));
            }
            if !cut_filled && !cut_lines && !gone_fill && !gone_stroke {
                return None;
            }
            let mut out = vec![];
            if let Some(back) = undone(gs.ctm) {
                if fill && !filled.is_empty() {
                    let op = if even { "f*" } else { "f" };
                    let cells = if gone_fill && gs.alpha.0 == gs.alpha.1 { self.cells(gs, f, &filled, even) } else { None };
                    if let Some(cells) = cells {
                        out.extend(cells);
                    } else if gone_fill {
                        out.extend(self.snap_shape(gs, &gs.fill, f, &filled, back, op, 0.0));
                    } else {
                        put_shards(&mut out, &filled, back);
                        out.extend([op.as_bytes(), b" "].concat());
                    }
                }
                if stroke && !lines.is_empty() {
                    if gone_stroke {
                        out.extend(self.snap_shape(gs, &gs.stroke, f, &lines, back, "S", reach * gs.miter.max(2.0)));
                    } else {
                        put_shards(&mut out, &lines, back);
                        out.extend(b"S ");
                    }
                }
                if let Some(even) = clip {
                    if filled.is_empty() {
                        out.extend(b"0 0 0 0 re ");
                    } else {
                        put_shards(&mut out, &filled, back);
                    }
                    out.extend(if even { &b"W* n"[..] } else { b"W n" });
                }
            }
            out
        };
        shapes.into_iter().for_each(|r| self.cuts[f.cut].body[r].fill(b' '));
        Some(out)
    }

    /// Shows a picture of `shape` painted by `op`, which reaches `more` past it.
    #[allow(clippy::too_many_arguments)]
    fn snap_shape(&mut self, gs: &Gs<'a>, p: &Paint<'a>, f: &Frame<'a>, shape: &[Shard], back: Affine, op: &str, more: f64) -> Vec<u8> {
        let b = shape.iter().fold(around(&[]), |b, s| join(b, s.at)).inflate(more, more);
        let mut body = [&p.space[..], &p.color].concat();
        put_shards(&mut body, shape, back);
        body.extend(op.as_bytes());
        self.picture(gs, f, Some(p.res.clone()), self.base_of(p, f), b, &body)
    }

    fn base_of(&self, p: &Paint<'a>, f: &Frame<'a>) -> Affine { p.pattern.map_or(f.base, |i| self.patterns[i].base) }

    /// `sh`: patches can make up a picture, so an image takes their place when any is under an area. Colors that run evenly tell nothing,
    /// but the clip around them may, so they are kept off the areas.
    fn shading(&mut self, n: &[u8], gs: &Gs<'a>, f: &Frame<'a>) {
        let Some(d) = f.res.shadings.get::<Object<'a>>(n).as_ref().and_then(dict_of) else { return };
        let mut call = vec![];
        put_name(&mut call, n);
        call.extend(b" sh\n");
        if self.known.is_some() {
            return self.say(f, &call);
        }
        if !is_smooth(&d) {
            let b = if number(&d, "ShadingType") == Some(1.0) {
                let v = numbers(&d, "Domain", 4).filter(|v| v.len() == 4).unwrap_or_else(|| vec![0.0, 1.0, 0.0, 1.0]);
                let own = numbers(&d, "Matrix", 6).and_then(|m| <[f64; 6]>::try_from(m).ok()).map_or(Affine::IDENTITY, Affine::new);
                (gs.ctm * own).transform_rect_bbox(Rect::new(v[0], v[2], v[1], v[3]))
            } else {
                let mut seen = Extent(around(&[]), None);
                self.show(&call, gs.ctm, gs.ctm, &f.res, Rect::new(-FAR, -FAR, FAR, FAR), &mut seen);
                seen.0
            };
            if !self.marked(b) {
                return self.say(f, &call);
            }
            let shown = self.picture(gs, f, Some(f.res.clone()), f.base, b, &call);
            return self.swap(f, &shown);
        }
        let Some(back) = undone(gs.ctm) else { return self.swap(f, b"") };
        let mut out = b"q ".to_vec();
        for a in self.areas.clone() {
            for b in [Rect::new(-FAR, -FAR, FAR, FAR), a] {
                put_shards(&mut out, &shards_of(&b.to_path(0.1), Affine::IDENTITY, false), back);
            }
            out.extend(b"W* n ");
        }
        out.extend(call);
        out.extend(b"Q");
        self.swap(f, &out);
    }

    // --------------------------------------------------------------- patterns

    /// The pattern that `n` names, painted as `p` says.
    fn pattern(&mut self, n: Vec<u8>, p: &Paint<'a>, fill: bool, f: &Frame<'a>) -> usize {
        let found = f.res.patterns.get::<Object<'a>>(&n[..]);
        let (mut full, mut key, mut tiles) = (true, None, None);
        match &found {
            Some(Object::Dict(d)) => {
                key = Some(d.cache_key());
                full = !d.get::<Object<'_>>("Shading").as_ref().and_then(dict_of).is_some_and(|s| is_smooth(&s));
            }
            Some(Object::Stream(s)) => {
                key = Some(s.cache_key());
                // hayro reads the rest of it.
                let mut seen = Extent(around(&[]), None);
                let body = [&p.space[..], &p.color, if fill { b"0 0 1 1 re f" } else { b"0 0 1 1 re S" }].concat();
                self.show(&body, f.base, f.base, &f.res, Rect::new(-FAR, -FAR, FAR, FAR), &mut seen);
                if let Some(Painted::Pattern(p)) = seen.1
                    && let Pattern::Tiling(t) = *p
                    && let Some(own) = undone(f.base).and_then(|b| undone(b * t.matrix))
                {
                    let mut ink = Extent(around(&[]), None);
                    if number(s.dict(), "PaintType") == Some(2.0) {
                        t.interpret(&mut ink, Affine::IDENTITY);
                    }
                    let color = if let Some(Painted::Color(c)) = ink.1 { c.to_rgba().to_rgba8() } else { [0; 4] };
                    tiles = Some(Cells {
                        stream: s.clone(),
                        place: t.matrix,
                        step: Vec2::new(t.x_step.abs().into(), t.y_step.abs().into()),
                        at: t.bbox,
                        own,
                        color: [color[0], color[1], color[2]].map(|c| f64::from(c) / 255.0),
                    });
                }
            }
            _ => {}
        }
        if full && key.is_some_and(|k| self.doomed.contains(&k)) {
            let c = &mut self.cuts[f.cut];
            c.dropped.insert(n.clone());
            c.hits += 1;
        }
        self.patterns.push(UsedPattern { cut: f.cut, name: n, key, base: f.base, full, tiles });
        self.patterns.len() - 1
    }

    /// Content that fills `shape` with the tiles in use one after the other, each without what lies under the areas. `None` when that is
    /// not possible.
    fn cells(&mut self, gs: &Gs<'a>, f: &Frame<'a>, shape: &[Shard], even: bool) -> Option<Vec<u8>> {
        let t = self.patterns[gs.fill.pattern?].tiles.clone()?;
        let (back, home) = (undone(gs.ctm)?, undone(t.place)?);
        let whole = shape.iter().fold(around(&[]), |b, s| join(b, s.at));
        let b = home.transform_rect_bbox(whole);
        let (i0, i1) = (((b.x0 - t.at.x1) / t.step.x).floor(), ((b.x1 - t.at.x0) / t.step.x).ceil());
        let (j0, j1) = (((b.y0 - t.at.y1) / t.step.y).floor(), ((b.y1 - t.at.y0) / t.step.y).ceil());
        let count = (i1 - i0 + 1.0) * (j1 - j0 + 1.0);
        if !(count.is_finite() && count <= MOST_CELLS) {
            return None;
        }
        let mut out = b"q ".to_vec();
        put_shards(&mut out, shape, back);
        // A cell starts out in the state of a new page.
        out.extend(if even { &b"W* n "[..] } else { b"W n " });
        out.extend(b"1 w 0 J 0 j 10 M [] 0 d ");
        for op in ["rg ", "RG "] {
            put_fine(&mut out, &t.color);
            out.extend(op.as_bytes());
        }
        let size = t.stream.decoded_data().map_or(0, |d| d.len());
        let mut clear_one: Option<String> = None;
        for j in j0 as i64..=j1 as i64 {
            for i in i0 as i64..=i1 as i64 {
                let to = t.place * Affine::translate((i as f64 * t.step.x, j as f64 * t.step.y));
                let at = to.transform_rect_bbox(t.at);
                if !meets(at, whole) {
                    continue;
                }
                let clear = !self.marked(at);
                let name = match clear_one.clone().filter(|_| clear) {
                    Some(name) => name,
                    None => {
                        // Going through many large cells could reach the limit for all of the page.
                        if self.nested + size > MOST_NESTED / 2 {
                            return None;
                        }
                        let kept = (self.pen, self.line, self.clip_lost, self.clip_left);
                        let c = self.form(&t.stream, Gs::new(to * t.own, &f.res), f);
                        (self.pen, self.line, self.clip_lost, self.clip_left) = kept;
                        let name = self.make(f, New::Form(c?));
                        if clear {
                            clear_one = Some(name.clone());
                        }
                        name
                    }
                };
                out.extend(b"q ");
                put_fine(&mut out, &(back * to).as_coeffs());
                out.extend(format!("cm /{name} Do Q ").as_bytes());
            }
        }
        out.extend(b"Q ");
        Some(out)
    }

    // ------------------------------------------------------ forms and pictures

    /// Goes through form `s`. Returns its number among the cuts, or `None` when it cannot be read.
    fn form(&mut self, s: &Stream<'a>, mut gs: Gs<'a>, f: &Frame<'a>) -> Option<usize> {
        let body = s.decoded_data().ok()?;
        let id = s.obj_id();
        if self.open.contains(&id) {
            return None;
        }
        self.nested += body.len();
        if f.depth >= MOST_DEPTH || self.nested > MOST_NESTED {
            self.lost = true;
            return None;
        }
        if let Some(m) = numbers(s.dict(), "Matrix", 6).and_then(|m| <[f64; 6]>::try_from(m).ok()) {
            gs.ctm *= Affine::new(m);
        }
        let res = s.dict().get::<Dict<'a>>("Resources").map_or_else(|| f.res.clone(), |r| Rc::new(Resources::new(r)));
        let cut = self.cut(Some(s.clone()), res.clone());
        let kept = (std::mem::take(&mut self.path), self.clip.take());
        self.open.push(id);
        let base = gs.ctm;
        self.run(&body, gs, &Frame { cut, res, depth: f.depth + 1, base });
        self.open.pop();
        (self.path, self.clip) = kept;
        Some(cut)
    }

    /// `Do`.
    fn object(&mut self, n: &[u8], gs: &Gs<'a>, f: &Frame<'a>) {
        let Some(s) = f.res.x_objects.get::<Stream<'a>>(n) else { return };
        let mut call = vec![];
        put_name(&mut call, n);
        call.extend(b" Do\n");
        if name(s.dict(), "Subtype") == b"Image" {
            return self.image(&s, call, false, gs, f);
        }
        match self.form(&s, gs.clone(), f) {
            None => self.swap(f, b""),
            Some(c) if self.cuts[c].hits == 0 => self.say(f, &call),
            Some(c) => {
                let name = self.make(f, New::Form(c));
                self.swap(f, format!("/{name} Do").as_bytes());
            }
        }
    }

    /// `gs`: a soft mask is content too.
    fn state(&mut self, n: &[u8], gs: &mut Gs<'a>, f: &Frame<'a>) {
        let Some(d) = f.res.ext_g_states.get::<Dict<'a>>(n) else { return };
        let set = |to: &mut f64, key: &str| *to = number(&d, key).unwrap_or(*to);
        set(&mut gs.width, "LW");
        set(&mut gs.cap, "LC");
        set(&mut gs.join, "LJ");
        set(&mut gs.miter, "ML");
        set(&mut gs.alpha.0, "ca");
        set(&mut gs.alpha.1, "CA");
        if let Some(a) = d.get::<Array<'a>>("Font") {
            let mut items = a.iter::<Object<'a>>();
            let font = items.next().and_then(Object::into_dict).and_then(|d| self.font(&d));
            // Its name is not known, so nothing can set text in it in a picture.
            gs.font = font.map(|font| Letters { font, name: vec![], res: f.res.clone() });
            gs.size = items.next().and_then(Object::into_number).map_or(gs.size, |n| n.as_f64());
        }
        let mut call = vec![];
        put_name(&mut call, n);
        call.extend(b" gs\n");
        let Some(group) = d.get::<Dict<'a>>("SMask").map(|m| m.get::<Stream<'a>>("G")) else { return self.say(f, &call) };
        let kept = (self.pen, self.line, self.clip_lost, self.clip_left);
        let cut = group.and_then(|g| self.form(&g, Gs::new(gs.ctm, &f.res), f));
        (self.pen, self.line, self.clip_lost, self.clip_left) = kept;
        match cut {
            None => self.swap(f, b""),
            Some(c) if self.cuts[c].hits == 0 => self.say(f, &call),
            Some(c) => {
                let name = self.make(f, New::State(d, c));
                self.swap(f, format!("/{name} gs").as_bytes());
            }
        }
    }

    /// A picture within the content. Its samples are only borrowed from there.
    fn inline(&mut self, s: &Stream<'_>, gs: &Gs<'a>, f: &Frame<'a>) {
        let call = inline_image(s);
        self.image(s, call, true, gs, f);
    }

    /// A picture that `call` draws.
    fn image(&mut self, s: &Stream<'_>, call: Vec<u8>, inline: bool, gs: &Gs<'a>, f: &Frame<'a>) {
        let b = gs.ctm.transform_rect_bbox(Rect::new(0.0, 0.0, 1.0, 1.0));
        let marked = self.marked(b);
        if self.known.is_none() && gs.fill.pattern.is_some() && is_stencil(s.dict()) {
            if marked {
                self.drop_pattern(&gs.fill, Some(b));
            }
            if self.doomed(&gs.fill) {
                let body = [&gs.fill.space[..], &gs.fill.color, &call].concat();
                let res = if inline { Some(gs.fill.res.clone()) } else { common(&[&gs.fill.res, &f.res]) };
                let shown = self.picture(gs, f, res, self.base_of(&gs.fill, f), b, &body);
                return self.swap(f, &shown);
            }
        }
        let id = s.obj_id();
        if !marked || self.known.is_some_and(|k| inline || !k.contains(&id)) {
            return self.say(f, &call);
        }
        if !inline {
            self.wiped.push(id);
        }
        // All of it under one area needs no look.
        let buried = !b.is_finite() || self.areas.iter().any(|a| b.x0 >= a.x0 && b.x1 <= a.x1 && b.y0 >= a.y0 && b.y1 <= a.y1);
        let made = if buried {
            None
        } else {
            let show = |to: &mut Taker| self.show(&call, Affine::IDENTITY, Affine::IDENTITY, &f.res, Rect::new(0.0, 0.0, 1.0, 1.0), to);
            wiped(&self.areas, s, gs.ctm, show)
        };
        if made.is_none() {
            return self.swap(f, b"");
        }
        let layer = if inline { None } else { f.res.x_objects.get::<Stream<'a>>(&call_name(&call)[..]).and_then(|s| s.dict().get_raw::<Object<'a>>("OC")) };
        let name = self.make(f, New::Image(made, layer));
        self.swap(f, format!("/{name} Do").as_bytes());
    }

    // ---------------------------------------------------------------- letters

    /// Whether the letter at the pen lies under an area. `at` takes ems from the pen to the page, and `far` is how far it moves the pen.
    fn letter_marked(&self, font: &Font<'a>, glyph: &FontGlyph<'a>, at: Affine, far: Vec2, from: Vec2, stretch: f64) -> bool {
        if !at.is_finite() {
            return true;
        }
        let vertical = !font.is_horizontal();
        // From where the letter starts, which for one of a column is up and to the left of the pen.
        let width = if vertical { from.x * -2.0 } else { far.x };
        let w = if width.abs() < 0.05 { 0.3 } else { width };
        let (y0, y1) = if vertical { (far.y * 0.92, far.y * 0.08) } else { (0.0, TELLING) };
        let quad = [(0.08, y0), (0.92, y0), (0.92, y1), (0.08, y1)].map(|(x, y)| at * Point::new(w * x + from.x, y));
        let (b, s) = (around(&quad), self.sight);
        if b.x1 < s.x0 || b.x0 > s.x1 || b.y1 < s.y0 || b.y0 > s.y1 {
            return true;
        }
        if self.known.is_some() {
            return false;
        }
        if self.quad_marked(&quad) {
            return true;
        }
        match glyph {
            FontGlyph::Type3(g) => {
                // The box a glyph gives for itself. One that gives none may reach anywhere, but most are letters.
                let Some(program) = g.program() else { return false };
                let Ok(body) = program.decoded_data() else { return true };
                let mut ops = UntypedIter::new(&body);
                let Some(first) = ops.next().filter(|i| &i.operator[..] == b"d1") else { return false };
                let v: Vec<f64> = first.operands().filter_map(|o| o.clone().into_number()).map(|n| n.as_f64()).collect();
                let [_, _, x0, y0, x1, y1] = v[..] else { return false };
                let own = (at * g.font().matrix()).transform_rect_bbox(Rect::from_points((x0, y0), (x1, y1)));
                let size = at.transform_rect_bbox(Rect::new(0.0, 0.0, PICTURE_EMS, PICTURE_EMS));
                own.width() + own.height() > size.width() + size.height() && self.marked(own)
            }
            FontGlyph::Outline(g) => {
                let path = g.outline();
                if path.elements().is_empty() {
                    return false;
                }
                let own = path.control_box().scale_from_origin(0.001);
                (own.width() >= PICTURE_EMS || own.height() >= PICTURE_EMS)
                    && self.marked((at * Affine::translate(from) * Affine::scale_non_uniform(stretch, 1.0)).transform_rect_bbox(own))
            }
        }
    }

    /// Shows text without the letters under an area. The pen moves as far as it did with them.
    fn text(&mut self, op: &[u8], items: &[&Object<'_>], gs: &mut Gs<'a>, f: &Frame<'a>) {
        let mut settings = vec![];
        if let (b"\"", [Object::Number(word), Object::Number(gap), ..]) = (op, items) {
            (gs.word_gap, gs.char_gap) = (word.as_f64(), gap.as_f64());
            settings = format!("{} Tw {} Tc ", gs.word_gap, gs.char_gap).into_bytes();
        }
        let list;
        let parts: Vec<&Object<'_>> = match (op, items) {
            (b"TJ", [Object::Array(a), ..]) => {
                list = a.iter::<Object<'_>>().collect::<Vec<_>>();
                list.iter().collect()
            }
            (b"\"", [_, _, s, ..]) | (b"Tj" | b"'", [s, ..]) => vec![s],
            _ => return,
        };
        let next = matches!(op, b"'" | b"\"");
        if next {
            self.next_line(0.0, -gs.leading);
        }
        // Text in no font shows nowhere and could be anything.
        let Some(letters) = gs.font.clone() else {
            settings.extend(if next { &b"T*"[..] } else { b"" });
            return self.swap(f, &settings);
        };
        let font = &letters.font;
        let vertical = !font.is_horizontal();
        let along = |by: f64| if vertical { Affine::translate((0.0, by)) } else { Affine::translate((by * gs.stretch, 0.0)) };
        let sized = Affine::new([gs.size * gs.stretch, 0.0, 0.0, gs.size, 0.0, gs.rise]);
        let (pen, line) = (self.pen, self.line);
        let (mut out, mut open, mut hits, mut shown) = (b"[".to_vec(), false, 0, around(&[]));
        // How far the letters taken out moved the pen, in thousandths of an em.
        let mut gap = 0.0;
        for part in parts {
            let s = match part {
                Object::Number(n) => {
                    self.pen *= along(-n.as_f64() / 1000.0 * gs.size);
                    gap += n.as_f64();
                    continue;
                }
                Object::String(s) => s,
                _ => continue,
            };
            let mut at = 0;
            while at < s.len() {
                let code = font.read_code(s, at);
                let bytes = at..(at + usize::from(code.len).max(1)).min(s.len());
                at = bytes.end;
                let id = font.map_code(code);
                let glyph = font.glyph(id, code);
                let (far, from) = (font.code_advance(code) / 1000.0, font.origin_displacement(code) / 1000.0);
                let place = gs.ctm * self.pen * sized;
                let marked = self.letter_marked(font, &glyph, place, far, from, font.glyph_stretch(id, code));
                let begin = gs.ctm * self.pen * Point::ZERO;
                let by = (if vertical { far.y } else { far.x }) * gs.size + gs.char_gap + if (code.len, code.value) == (1, 32) { gs.word_gap } else { 0.0 };
                self.pen *= along(by);
                if gs.mode >= 4 {
                    self.clip_lost |= marked;
                    self.clip_left |= !marked;
                }
                if marked {
                    hits += 1;
                    if gs.size != 0.0 {
                        gap -= by / gs.size * 1000.0;
                    }
                    let em = (gs.size.abs() * gs.scale()).max(0.1);
                    if begin.distance(self.last) > em * 0.18 {
                        self.words.push(' ');
                    }
                    let said = match &glyph {
                        FontGlyph::Outline(g) => g.as_unicode(),
                        FontGlyph::Type3(g) => g.as_unicode(),
                    };
                    match said {
                        Some(BfString::Char(c)) => self.words.push(c),
                        Some(BfString::String(s)) => self.words.push_str(&s),
                        None => {}
                    }
                    self.last = gs.ctm * self.pen * Point::ZERO;
                    self.drop_pattern(&gs.fill, None);
                    self.drop_pattern(&gs.stroke, None);
                    continue;
                }
                shown = join(shown, place.transform_rect_bbox(Rect::new(-1.0, if vertical { -2.0 } else { -1.0 }, far.x.max(0.0) + 1.0, 2.0)));
                if gap.abs() > 1e-9 {
                    if open {
                        out.push(b'>');
                    }
                    put_fine(&mut out, &[gap]);
                    (gap, open) = (0.0, false);
                }
                if !open {
                    out.push(b'<');
                    open = true;
                }
                crate::file::put_hex(&mut out, &s[bytes]);
            }
        }
        if open {
            out.push(b'>');
        }
        if gap.abs() > 1e-9 {
            put_fine(&mut out, &[gap]);
        }
        out.extend(b"]TJ");
        let fills = gs.mode % 4 != 1 && gs.mode % 4 != 3 && self.doomed(&gs.fill);
        let strokes = (gs.mode % 4 == 1 || gs.mode % 4 == 2) && self.doomed(&gs.stroke);
        let mut whole = settings;
        if shown.is_finite() && (fills || strokes) {
            // The letters stay where they are, but their pattern has nothing in it any more. This is what they looked like.
            let mut body = b"BT ".to_vec();
            put_name(&mut body, &letters.name);
            body.extend(format!(" {} Tf {} Tc {} Tw {} Tz {} Ts ", gs.size, gs.char_gap, gs.word_gap, gs.stretch * 100.0, gs.rise).as_bytes());
            put_fine(&mut body, &pen.as_coeffs());
            body.extend(b"Tm ");
            // Pictures have no place among text, but ending the text would put a clip made of its letters into force.
            let inside = gs.mode >= 4 || self.clip_lost || self.clip_left;
            if !inside {
                whole.extend(b"ET ");
            }
            for (wanted, p, mode) in [(fills, &gs.fill, "0 Tr "), (strokes, &gs.stroke, "1 Tr ")] {
                if wanted {
                    let res = if letters.name.is_empty() { None } else { common(&[&p.res, &letters.res]) };
                    let body = [&p.space[..], &p.color, &body, mode.as_bytes(), &out, b" ET"].concat();
                    whole.extend(self.picture(gs, f, res, self.base_of(p, f), shown, &body));
                }
            }
            if inside {
                whole.extend(if next { &b"T* "[..] } else { b"" });
            } else {
                whole.extend(b"BT ");
                put_fine(&mut whole, &line.as_coeffs());
                whole.extend(b"Tm ");
                // How far the pen was from the start of its line.
                let em = if vertical { gs.size } else { gs.size * gs.stretch };
                if let Some(home) = undone(line).filter(|_| em != 0.0) {
                    let by = (home * pen).translation();
                    whole.push(b'[');
                    put_fine(&mut whole, &[-(if vertical { by.y } else { by.x }) / em * 1000.0]);
                    whole.extend(b"]TJ ");
                }
            }
        } else if next {
            whole.extend(b"T* ");
        }
        whole.extend(out);
        if hits > 0 || fills || strokes {
            self.swap(f, &whole);
        } else {
            whole.push(b'\n');
            self.say(f, &whole);
        }
    }

    // --------------------------------------------------------------- pictures

    /// Has hayro run `content` in the space `ctm`, with patterns that go by `base`.
    fn show(&self, content: &[u8], base: Affine, ctm: Affine, res: &Resources<'a>, within: Rect, to: &mut impl Device<'a>) {
        let Some(back) = undone(base) else { return };
        let mut body = vec![];
        (back * ctm).as_coeffs().iter().for_each(|v| body.extend(format!("{v} ").as_bytes()));
        body.extend(b"cm ");
        body.extend(content);
        let mut context = Context::new(base, within, &self.cache, self.page.xref(), self.settings.clone());
        draw_content(&body, Affine::IDENTITY, res, &mut context, to);
    }

    /// Has `body` drawn on its own, with the names of `res`, and returns the content that shows the picture of it. Empty when none of it can
    /// be seen, or when no resources have all of the names.
    fn picture(&mut self, gs: &Gs<'a>, f: &Frame<'a>, res: Option<Res<'a>>, base: Affine, b: Rect, body: &[u8]) -> Vec<u8> {
        let (Some(back), Some(res)) = (undone(gs.ctm), res) else { return vec![] };
        let s = self.sight;
        let at = if b.is_finite() { b.inflate(0.5, 0.5).intersect(s) } else { s };
        if at.width() <= 0.0 || at.height() <= 0.0 {
            return vec![];
        }
        // On whole points, so that pictures of neighbors have their pixels in the same places.
        let at = at.expand();
        let name = self.make(f, New::Image(None, None));
        let state = format!("{} w {} J {} j {} M ", gs.width, gs.cap, gs.join, gs.miter).into_bytes();
        let body = [&state[..], &gs.dash, b"d ", body].concat();
        self.snaps.push(Snap { ctm: gs.ctm, base, res, body, at, cut: f.cut, made: self.cuts[f.cut].made.len() - 1 });
        let mut out = b"q ".to_vec();
        put_fine(&mut out, &(back * Affine::new([at.width(), 0.0, 0.0, -at.height(), at.x0, at.y1])).as_coeffs());
        out.extend(format!("cm /{name} Do Q ").as_bytes());
        out
    }

    /// Draws the pictures that were asked for.
    fn take_snaps(&mut self) {
        let mut shared = Shared::default();
        for s in std::mem::take(&mut self.snaps) {
            let (w, h) = (s.at.width(), s.at.height());
            let scale = SNAP_SCALE.min((SNAP_PIXELS / (w * h)).sqrt());
            let side = |v: f64| (v * scale).round().max(1.0) as usize;
            let (cols, rows) = (side(w), side(h));
            let (kx, ky) = (cols as f64 / w, rows as f64 / h);
            let to = Affine::new([kx, 0.0, 0.0, ky, -s.at.x0 * kx, -s.at.y0 * ky]);
            let area = crate::draw::Rect { x0: 0, y0: 0, x1: cols as i32, y1: rows as i32 };
            let mut draw = Draw::new(&mut shared, Canvas::new(area, 0), area);
            self.show(&s.body, to * s.base, to * s.ctm, &s.res, Rect::new(0.0, 0.0, cols as f64, rows as f64), &mut draw);
            let mut px = draw.finish();
            // Nothing of what an area covers may be in the picture, not even at its edge.
            for a in &self.areas {
                let r = to.transform_rect_bbox(*a);
                let cell = |v: f64, n: usize| (v.max(0.0) as usize).min(n);
                let (x0, x1) = (cell(r.x0.floor(), cols), cell(r.x1.ceil(), cols));
                for y in cell(r.y0.floor(), rows)..cell(r.y1.ceil(), rows) {
                    px[y * cols + x0..(y * cols + x1).max(y * cols + x0)].fill(0);
                }
            }
            let plain = |c: u32, a: u32| if a == 0 { 255 } else { ((c * 255 + a / 2) / a).min(255) as u8 };
            let body = px.iter().flat_map(|p| [p & 255, p >> 8 & 255, p >> 16 & 255].map(|c| plain(c, p >> 24))).collect();
            let mask = Some((cols, rows, px.iter().map(|p| (p >> 24) as u8).collect()));
            let image = NewImage { w: cols, h: rows, kind: "/ColorSpace/DeviceRGB/BitsPerComponent 8", body, jpeg: false, mask, smooth: false };
            self.cuts[s.cut].made[s.made].what = New::Image(Some(image), None);
        }
    }
}

/// The name that `call` starts with.
fn call_name(call: &[u8]) -> Vec<u8> {
    let end = call.iter().rposition(|c| *c == b' ').unwrap_or(call.len());
    Name::new(&call[1..end]).map_or(vec![], |n| n.to_vec())
}

/// Takes in where things are drawn, and the first paint.
struct Extent<'a>(Rect, Option<Painted<'a>>);

impl<'a> Extent<'a> {
    fn take(&mut self, b: Rect, tf: Affine, p: &Painted<'a>) {
        self.0 = join(self.0, tf.transform_rect_bbox(b));
        self.1.get_or_insert_with(|| p.clone());
    }
}

impl<'a> Device<'a> for Extent<'a> {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, _: &DrawMode) { self.take(path.bounding_box(), props.transform, &props.paint) }
    fn draw_image(&mut self, image: Image<'a, '_>, _: ImageDrawProps<'a>) {
        if let Image::Stencil(s) = image {
            // Its smallest size will do, since only the paint counts.
            s.with_stencil(|_, p| _ = self.1.get_or_insert_with(|| p.clone()), Some((1, 1)));
        }
    }
    fn draw_glyph_run(&mut self, _: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) { _ = self.1.get_or_insert(props.paint) }
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}
