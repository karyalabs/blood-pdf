//! What a document says about itself besides its content: its layers, how it asks to be opened, a page's fonts, scales and time in a
//! presentation. This is `render/layers.blood`, `look.blood`, `page_facts.blood` and `measure.blood` in Rust.
use crate::Places;
use crate::file::{line, name, number, plain, text};
use crate::form::shown;
use crate::navigate::Target;
use crate::Rect;
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::object::{Array, Dict, MaybeRef, Name, ObjRef, Object, ObjectIdentifier, Stream};
use hayro_interpret::hayro_syntax::page::Page;
use hayro_interpret::kurbo;
use std::collections::HashSet;

/// Layers that a document may list.
const MAX_LAYERS: usize = 4096;
/// Places looked at for fonts.
const MAX_FONT_PLACES: usize = 5000;

pub fn root(pdf: &Pdf) -> Dict<'_> { pdf.xref().get::<Dict<'_>>(pdf.xref().root_id()).unwrap_or_default() }

/// A part of the pages that can be switched off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    pub name: String,
    pub shown: bool,
    pub(crate) id: ObjectIdentifier,
}

fn refs(list: &Array<'_>) -> Vec<ObjRef> { list.raw_iter().filter_map(|v| if let MaybeRef::Ref(r) = v { Some(r) } else { None }).collect() }

/// The document's layers, each as its default configuration sets it for the screen.
pub fn layers(pdf: &Pdf) -> Vec<Layer> {
    let all = root(pdf).get::<Dict<'_>>("OCProperties").unwrap_or_default();
    let config = all.get::<Dict<'_>>("D").unwrap_or_default();
    let shown = name(&config, "BaseState") != b"OFF";
    let events = config.get::<Array<'_>>("AS");
    // What a layer says of itself for the screen.
    let view = |r: ObjRef| {
        let usage = pdf.xref().get::<Dict<'_>>(r.into())?.get::<Dict<'_>>("Usage")?;
        match &name(&usage.get::<Dict<'_>>("View")?, "ViewState")[..] {
            b"ON" => Some(true),
            b"OFF" => Some(false),
            _ => None,
        }
    };
    let mut out: Vec<Layer> = vec![];
    let mut places = std::collections::HashMap::new();
    for r in refs(&all.get::<Array<'_>>("OCGs").unwrap_or_default()).into_iter().take(MAX_LAYERS) {
        let id = ObjectIdentifier::from(r);
        if places.insert(id, out.len()).is_some() {
            places.insert(id, out.iter().position(|l| l.id == id).unwrap_or(0));
            continue;
        }
        // A layer that says it is not for the screen starts hidden, as in other viewers, unless the document has rules of its own about
        // when layers follow their use.
        let on = shown && (events.is_some() || view(r) != Some(false));
        let said = pdf.xref().get::<Dict<'_>>(id).and_then(|d| text(&d, "Name")).unwrap_or_default();
        out.push(Layer { name: said, shown: on, id });
    }
    for (key, on) in [("ON", true), ("OFF", false)] {
        for r in refs(&config.get::<Array<'_>>(key).unwrap_or_default()) {
            if let Some(&i) = places.get(&r.into()) {
                out[i].shown = on;
            }
        }
    }
    // Layers may ask to follow what they are used for: here, for looking at.
    for e in events.iter().flat_map(|e| e.iter::<Dict<'_>>()).filter(|e| name(e, "Event") == b"View") {
        for r in refs(&e.get::<Array<'_>>("OCGs").unwrap_or_default()) {
            if let (Some(&i), Some(on)) = (places.get(&r.into()), view(r)) {
                out[i].shown = on;
            }
        }
    }
    out
}

/// Those that are off, as the interpreter wants them.
pub fn hidden(layers: &[Layer]) -> HashSet<ObjectIdentifier> { layers.iter().filter(|l| !l.shown).map(|l| l.id).collect() }

/// The way a document asks to be opened. The first two are places in the lists of `rust/src/look.rs`.
#[derive(Debug, Clone, PartialEq)]
pub struct Opening {
    pub layout: u8,
    pub panel: u8,
    pub full_screen: bool,
    /// Show the title in the window, not the name of the file.
    pub show_title: bool,
    /// Pages of a pair run from right to left.
    pub right_to_left: bool,
    pub start: Target,
}

pub fn opening(pdf: &Pdf) -> Opening {
    let root = root(pdf);
    let place = |names: &[&str], said: Vec<u8>| names.iter().position(|n| n.as_bytes() == said).map_or(0, |i| i as u8 + 1);
    let layout = place(&["SinglePage", "OneColumn", "TwoColumnLeft", "TwoColumnRight", "TwoPageLeft", "TwoPageRight"], name(&root, "PageLayout"));
    let wish = root.get::<Dict<'_>>("ViewerPreferences").unwrap_or_default();
    let mode = name(&root, "PageMode");
    let full_screen = mode == b"FullScreen";
    // What to show once full screen is left.
    let mode = if full_screen { name(&wish, "NonFullScreenPageMode") } else { mode };
    Opening {
        layout,
        panel: place(&["UseNone", "UseOutlines", "UseThumbs", "UseOC", "UseAttachments"], mode),
        full_screen,
        show_title: wish.get::<bool>("DisplayDocTitle").unwrap_or(false),
        right_to_left: name(&wish, "Direction") == b"R2L",
        start: root.get::<Object<'_>>("OpenAction").map_or(Target::Nothing, |o| Places::new(pdf).target(o)),
    }
}

/// A font as the file names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontInfo {
    pub name: String,
    pub kind: String,
    pub embedded: bool,
    pub subset: bool,
}

fn font_info(f: &Dict<'_>) -> FontInfo {
    let low = f.get::<Array<'_>>("DescendantFonts").and_then(|l| l.iter::<Dict<'_>>().next()).filter(|_| name(f, "Subtype") == b"Type0");
    let holder = low.as_ref().unwrap_or(f);
    let kind = plain(name(holder, "Subtype"));
    let described = holder.get::<Dict<'_>>("FontDescriptor").unwrap_or_default();
    let has = ["FontFile", "FontFile2", "FontFile3"].iter().any(|k| described.contains_key(*k));
    let called = name(f, "BaseFont");
    // Six capitals and a plus go before the name of a font that is only partly there.
    let subset = called.len() > 7 && called[6] == b'+' && called[..6].iter().all(u8::is_ascii_uppercase);
    FontInfo {
        name: plain(if subset { called[7..].to_vec() } else { called }),
        embedded: kind == "Type3" || has,
        kind: match &kind[..] {
            "Type1" => "Type 1".into(),
            "MMType1" => "Multiple Master".into(),
            "Type3" => "Type 3".into(),
            "CIDFontType0" => "CID Type 1".into(),
            "CIDFontType2" => "CID TrueType".into(),
            _ => kind,
        },
        subset,
    }
}

/// What `page`, or the closest above it that says so, has for `key`.
fn inherited<'a>(page: &Page<'a>, key: &str) -> Option<Dict<'a>> {
    std::iter::successors(Some(page.raw().clone()), |d| d.get::<Dict<'a>>("Parent")).take(64).find_map(|d| d.get::<Dict<'a>>(key))
}

/// The fonts of `page`, each once and in the order of their names.
pub fn fonts(pdf: &Pdf, page: &Page<'_>) -> Vec<FontInfo> {
    let mut out: Vec<FontInfo> = vec![];
    let mut left = Vec::from_iter(inherited(page, "Resources"));
    let (mut seen, mut looked) = (HashSet::new(), 0);
    while let Some(res) = left.pop().filter(|_| looked < MAX_FONT_PLACES) {
        looked += 1;
        for (_, f) in res.get::<Dict<'_>>("Font").iter().flat_map(|d| d.entries()) {
            let f = match f {
                MaybeRef::Ref(r) => pdf.xref().get::<Dict<'_>>(r.into()),
                MaybeRef::NotRef(o) => Object::into_dict(o),
            };
            if let Some(one) = f.map(|f| font_info(&f)).filter(|one| !out.contains(one)) {
                out.push(one);
            }
        }
        for (_, form) in ["XObject", "Pattern"].iter().filter_map(|k| res.get::<Dict<'_>>(*k)).collect::<Vec<_>>().iter().flat_map(|d| d.entries()) {
            let MaybeRef::Ref(r) = form else { continue };
            if !seen.insert(r) {
                continue;
            }
            if let Some(more) = pdf.xref().get::<Stream<'_>>(r.into()).and_then(|s| s.dict().get::<Dict<'_>>("Resources")) {
                left.push(more);
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// How long `page` shows in a presentation before the next one comes, in seconds, if the file says.
pub fn page_time(page: &Page<'_>) -> Option<f64> { number(page.raw(), "Dur").filter(|t| (0.0..1e6).contains(t)) }

/// What lengths and areas mean in a part of a page.
#[derive(Debug, Clone, PartialEq)]
pub struct Scale {
    pub area: Rect,
    /// How the file puts it, such as "1 in = 10 ft".
    pub name: String,
    /// Units of length in a point, and units of area in a square point.
    pub length: f64,
    pub length_unit: String,
    pub surface: f64,
    pub surface_unit: String,
}

/// The scales of `page`. Where two overlap, the later one counts. Maps, and drawings whose two directions have different scales, are left
/// out.
pub fn scales(page: &Page<'_>) -> Vec<Scale> {
    let parts = page.raw().get::<Array<'_>>("VP").unwrap_or_default();
    parts.iter::<Dict<'_>>().filter_map(|part| scale_of(page, &part)).collect()
}

fn scale_of(page: &Page<'_>, part: &Dict<'_>) -> Option<Scale> {
    let v = crate::file::numbers(part, "BBox", 5).filter(|v| v.len() == 4)?;
    let m = part.get::<Dict<'_>>("Measure")?;
    if m.get::<Name<'_>>("Subtype").is_some_and(|n| &n[..] != b"RL") {
        return None;
    }
    // The largest unit of a list of them, and how many there are in what it is made from.
    let unit = |key: &str| -> Result<Option<(f64, String)>, ()> {
        let Some(first) = m.get::<Array<'_>>(key).and_then(|l| l.iter::<Dict<'_>>().next()) else { return Ok(None) };
        let n = number(&first, "C").unwrap_or(1.0);
        if n > 0.0 && n < 1e12 { Ok(Some((n, line(&first, "U")))) } else { Err(()) }
    };
    let across = unit("X").ok()??;
    if unit("Y").ok()?.is_some_and(|up| (up.0 - across.0).abs() > across.0 * 1e-6) {
        return None;
    }
    // Lengths and areas are counted in units of their own, made from the first.
    let (length, length_unit) = unit("D").ok()?.unwrap_or_else(|| (1.0, across.1.clone()));
    let (surface, surface_unit) = unit("A").ok()?.unwrap_or_else(|| (1.0, format!("sq {}", across.1)));
    Some(Scale {
        area: shown(page, kurbo::Rect::new(v[0], v[1], v[2], v[3]).abs()),
        name: line(&m, "R"),
        length: across.0 * length,
        length_unit,
        surface: across.0 * across.0 * surface,
        surface_unit,
    })
}

/// Puts opaque pixels, red lowest, on paper of color `paper`, with `ink` for black, both 0xRRGGBB. When the paper is the darker of the
/// two, light and dark trade places while red stays red.
pub fn recolor(pixels: &mut [u8], paper: u32, ink: u32) {
    let parts = |c: u32| [c >> 16 & 255, c >> 8 & 255, c & 255];
    let brightness = |c: u32| parts(c).iter().zip([3, 6, 1]).map(|(v, k)| v * k).sum::<u32>();
    let night = brightness(paper) < brightness(ink);
    let (low, high) = if night { (parts(paper), parts(ink)) } else { (parts(ink), parts(paper)) };
    // Most pixels are like the one before.
    let mut known: Option<([u8; 4], [u8; 4])> = None;
    for px in pixels.chunks_exact_mut(4) {
        let now = [px[0], px[1], px[2], px[3]];
        if known.is_none_or(|k| k.0 != now) {
            let mut c = [now[0], now[1], now[2]].map(u32::from);
            if night {
                let (most, least) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
                c = c.map(|v| 255 - most + v - least);
            }
            let mut after = now;
            for k in 0..3 {
                after[k] = ((low[k] * (255 - c[k]) + high[k] * c[k] + 127) / 255) as u8;
            }
            known = Some((now, after));
        }
        px.copy_from_slice(&known.unwrap().1);
    }
}
