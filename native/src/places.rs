//! Ways around a document: the links on its pages, its outline, and the places both lead to. This is `render/navigate.blood` in Rust.
use crate::file::{follow, line, name, number, numbers, numbers_in, plain, sound_box, text};
use crate::look::{HIDDEN, NO_VIEW, annotations, flags};
use crate::form::shown;
use crate::navigate::{Destination, Fit, Link, OutlineItem, Target};
use crate::text::Rect;
use hayro_interpret::TransformExt;
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::object::{Array, Dict, MaybeRef, Name, Null, Object, ObjectIdentifier, String as PdfString};
use hayro_interpret::hayro_syntax::page::{Page, Rotation};
use hayro_interpret::kurbo::{self, Point};
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

/// Outline entries, and nodes of a tree of names or numbers, read at most.
const MAX_NODES: usize = 200_000;
/// Numbers read at most from a link's `QuadPoints`.
const MAX_CORNERS: usize = 80_000;

type Entry<'a> = MaybeRef<Object<'a>>;

/// Where the links and the outline of a document lead. What places are looked up in is read when one is first needed, so keep this for as
/// long as the document is open.
pub struct Places<'a> {
    pdf: &'a Pdf,
    /// The number of each page by that of its object.
    pages: OnceCell<HashMap<u32, usize>>,
    named: OnceCell<HashMap<Vec<u8>, Entry<'a>>>,
}

pub fn catalog(pdf: &Pdf) -> Option<Dict<'_>> { pdf.xref().get::<Dict<'_>>(pdf.xref().root_id()) }

fn found<'a>(pdf: &'a Pdf, v: &Entry<'a>) -> Option<Object<'a>> {
    match v {
        MaybeRef::Ref(r) => pdf.xref().get::<Object<'a>>((*r).into()),
        MaybeRef::NotRef(o) => Some(o.clone()),
    }
}

/// The pairs in the leaves of the name or number tree `top`: list `key` of each node. A tree that contains itself is read once.
pub fn pairs<'a>(pdf: &'a Pdf, top: Dict<'a>, key: &str) -> Vec<(Object<'a>, Entry<'a>)> {
    let (mut out, mut nodes, mut at) = (vec![], vec![top], 0);
    let mut seen: HashSet<ObjectIdentifier> = HashSet::new();
    while at < nodes.len() && nodes.len() < MAX_NODES {
        let node = nodes[at].clone();
        at += 1;
        for kid in node.get::<Array<'a>>("Kids").iter().flat_map(|k| k.raw_iter()) {
            match kid {
                MaybeRef::Ref(r) if seen.insert(r.into()) => nodes.extend(follow(pdf, r)),
                MaybeRef::NotRef(Object::Dict(d)) => nodes.push(d),
                _ => {}
            }
        }
        let Some(list) = node.get::<Array<'a>>(key) else { continue };
        let mut items = list.raw_iter();
        while let (Some(k), Some(v)) = (items.next(), items.next()) {
            out.extend(found(pdf, &k).map(|k| (k, v)));
        }
    }
    out
}

/// Whether `s` starts with a scheme, such as `https:`.
fn has_scheme(s: &str) -> bool {
    let Some((scheme, _)) = s.split_once(':') else { return false };
    let mut c = scheme.bytes();
    c.next().is_some_and(|c| c.is_ascii_alphabetic()) && c.all(|c| c.is_ascii_alphanumeric() || b"+-.".contains(&c))
}

/// The path in an action's file specification.
fn file_name(action: &Dict<'_>) -> String {
    match action.get::<Object<'_>>("F") {
        Some(Object::String(s)) => plain(s.as_bytes().to_vec()),
        Some(Object::Dict(f)) => text(&f, "UF").filter(|n| !n.is_empty()).or_else(|| text(&f, "F")).unwrap_or_default(),
        _ => String::new(),
    }
}

fn go_to(page: usize) -> Target { Target::Page(Destination { page, fit: Fit::Keep, x: None, y: None }) }

impl<'a> Places<'a> {
    pub fn new(pdf: &'a Pdf) -> Self { Self { pdf, pages: OnceCell::new(), named: OnceCell::new() } }

    fn page_of(&self, num: u32) -> Option<usize> {
        let read = || {
            let mut out = HashMap::new();
            for (i, page) in self.pdf.pages().iter().enumerate() {
                if let Some(id) = page.raw().obj_id() {
                    out.entry(id.obj_number).or_insert(i);
                }
            }
            out
        };
        self.pages.get_or_init(read).get(&num).copied()
    }

    /// The first place with the name: those of the name tree, then the older dictionary's.
    fn named(&self, name: &[u8]) -> Option<Object<'a>> {
        let read = || {
            let mut out = HashMap::new();
            let Some(root) = catalog(self.pdf) else { return out };
            if let Some(top) = root.get::<Dict<'a>>("Names").and_then(|n| n.get::<Dict<'a>>("Dests")) {
                for (key, value) in pairs(self.pdf, top, "Names") {
                    if let Object::String(key) = key {
                        out.entry(key.as_bytes().to_vec()).or_insert(value);
                    }
                }
            }
            for (key, value) in root.get::<Dict<'a>>("Dests").iter().flat_map(|d| d.entries()) {
                out.entry(key.to_vec()).or_insert(value);
            }
            out
        };
        found(self.pdf, self.named.get_or_init(read).get(name)?)
    }

    /// Follows names and dictionaries to the array that describes a place.
    fn array(&self, mut at: Object<'a>) -> Option<Array<'a>> {
        // A name leads to an array, or to a dictionary with one.
        for _ in 0..4 {
            at = match at {
                Object::Array(list) => return Some(list),
                Object::Dict(d) => d.get::<Object<'a>>("D")?,
                Object::String(s) => self.named(s.as_bytes())?,
                Object::Name(n) => self.named(&n)?,
                _ => return None,
            };
        }
        None
    }

    fn destination(&self, at: Object<'a>) -> Option<Destination> {
        let list = self.array(at)?;
        let index = match list.raw_iter().next()? {
            MaybeRef::Ref(r) => self.page_of(r.obj_number)?,
            // Meant for other files, but some use it for their own pages.
            MaybeRef::NotRef(Object::Number(n)) => usize::try_from(n.as_i64()).ok()?,
            MaybeRef::NotRef(_) => return None,
        };
        let page = self.pdf.pages().get(index)?;
        // hayro does not follow the page's number from inside the page, so go past it unread.
        let mut rest = list.raw_iter().skip(1).map(|v| found(self.pdf, &v).unwrap_or(Object::Null(Null)));
        let kind = rest.next().and_then(Object::into_name).map_or(vec![], |n: Name<'_>| n.to_vec());
        let mut n = [None; 4];
        for (to, v) in n.iter_mut().zip(rest) {
            *to = v.into_number().map(|v| v.as_f64());
        }
        let mut out = Destination { page: index, fit: Fit::Keep, x: None, y: None };
        match &kind[..] {
            b"XYZ" => {
                if let Some(zoom) = n[2].filter(|&z| z > 0.0) {
                    out.fit = Fit::Zoom(zoom as f32);
                }
                bring(&mut out, page, n[0], n[1]);
            }
            b"FitH" | b"FitBH" => {
                out.fit = Fit::Width;
                bring(&mut out, page, None, n[0]);
            }
            b"FitV" | b"FitBV" => {
                out.fit = Fit::Height;
                bring(&mut out, page, n[0], None);
            }
            b"FitR" => {
                if let [Some(x0), Some(y0), Some(x1), Some(y1)] = n {
                    let area = shown(page, kurbo::Rect::new(x0, y0, x1, y1).abs());
                    (out.fit, out.x, out.y) = (Fit::Area(area), Some(area.x0), Some(area.y0));
                }
            }
            b"Fit" | b"FitB" => out.fit = Fit::Page,
            _ => {}
        }
        Some(out)
    }

    /// Where a destination or an action leads, for objects that hold either, as the catalog's `OpenAction` does.
    pub fn target(&self, of: Object<'a>) -> Target {
        match of {
            Object::Dict(d) if d.contains_key("S") => self.action(&d, None),
            other => self.destination(other).map_or(Target::Nothing, Target::Page),
        }
    }

    /// What `owner`, a link or an outline entry, leads to. `here` is the page it is on.
    fn target_of(&self, owner: &Dict<'a>, here: Option<usize>) -> Target {
        if let Some(d) = owner.get::<Object<'a>>("Dest").filter(|d| !matches!(d, Object::Null(_))) {
            return self.destination(d).map_or(Target::Nothing, Target::Page);
        }
        owner.get::<Dict<'a>>("A").map_or(Target::Nothing, |a| self.action(&a, here))
    }

    fn action(&self, action: &Dict<'a>, here: Option<usize>) -> Target {
        let to = action.get::<Object<'a>>("D");
        match &name(action, "S")[..] {
            b"GoTo" => to.and_then(|d| self.destination(d)).map_or(Target::Nothing, Target::Page),
            b"URI" => {
                let uri = action.get::<PdfString<'_>>("URI").map_or(String::new(), |s| plain(s.as_bytes().to_vec()));
                if uri.is_empty() {
                    Target::Nothing
                } else if has_scheme(&uri) {
                    Target::Uri(uri)
                } else {
                    Target::Uri(self.base() + &uri)
                }
            }
            b"GoToR" | b"Launch" => {
                let path = file_name(action);
                if path.is_empty() {
                    return Target::Nothing;
                }
                let first = to.and_then(Object::into_array).and_then(|list: Array<'_>| list.iter::<Object<'_>>().next());
                let page = first.and_then(Object::into_number).and_then(|n| usize::try_from(n.as_i64()).ok());
                Target::File { path, page }
            }
            b"Named" => {
                let last = self.pdf.pages().len().saturating_sub(1);
                let page = match &name(action, "N")[..] {
                    b"FirstPage" => Some(0),
                    b"LastPage" => Some(last),
                    b"NextPage" => here.map(|i| (i + 1).min(last)),
                    b"PrevPage" => here.map(|i| i.saturating_sub(1)),
                    _ => None,
                };
                page.map_or(Target::Nothing, go_to)
            }
            _ => Target::Nothing,
        }
    }

    /// What addresses without a scheme continue.
    fn base(&self) -> String {
        let all = catalog(self.pdf).and_then(|root| root.get::<Dict<'_>>("URI"));
        all.and_then(|d| d.get::<PdfString<'_>>("Base")).map_or(String::new(), |s| plain(s.as_bytes().to_vec()))
    }

    /// The links of page `page`, counted from 0. Where two overlap, the later one is on top. Links that lead nowhere are left out.
    pub fn links(&self, page: usize) -> Option<Vec<Link>> {
        let on = self.pdf.pages().get(page)?;
        Some(annotations(self.pdf, on).iter().filter_map(|(_, a)| self.link(a, on, page)).collect())
    }

    fn link(&self, a: &Dict<'a>, on: &Page<'a>, page: usize) -> Option<Link> {
        // Buttons of a form can lead somewhere too.
        if !matches!(&name(a, "Subtype")[..], b"Link" | b"Widget") || flags(a) & (HIDDEN | NO_VIEW) != 0 {
            return None;
        }
        let target = self.target_of(a, Some(page));
        if target == Target::Nothing {
            return None;
        }
        let whole = shown(on, sound_box(a, "Rect")?);
        let mut areas = quads(a, on);
        // Patches that reach outside the link's box are wrong, and the box counts.
        let outside = |q: &Rect| q.x0 < whole.x0 - 1.0 || q.y0 < whole.y0 - 1.0 || q.x1 > whole.x1 + 1.0 || q.y1 > whole.y1 + 1.0;
        if areas.is_empty() || areas.iter().any(outside) {
            areas = vec![whole];
        }
        Some(Link { areas, target })
    }

    /// The document's outline (its bookmarks), each item followed by its children. Empty when it has none.
    pub fn outline(&self) -> Vec<OutlineItem> {
        let mut out = vec![];
        let top = catalog(self.pdf).and_then(|root| root.get::<Dict<'a>>("Outlines"));
        // One that loops is read once. Items that are not objects of their own cannot loop.
        let mut seen = HashSet::new();
        let entry = |of: &Dict<'a>, key: &str, depth: usize| Some((of.get_ref(key), of.get::<Dict<'a>>(key)?, depth));
        let mut todo: Vec<_> = top.and_then(|top| entry(&top, "First", 0)).into_iter().collect();
        while let Some((at, item, depth)) = todo.pop().filter(|_| out.len() < MAX_NODES) {
            if at.is_some_and(|r| !seen.insert(r.obj_number)) {
                continue;
            }
            out.push(self.outline_item(&item, depth));
            todo.extend(entry(&item, "Next", depth));
            todo.extend(entry(&item, "First", depth + 1));
        }
        out
    }

    fn outline_item(&self, d: &Dict<'a>, depth: usize) -> OutlineItem {
        let style = number(d, "F").unwrap_or(0.0) as i64;
        let color = numbers(d, "C", 3).unwrap_or_default();
        let level = |i: usize| (color.get(i).map_or(0.0, |v| v.clamp(0.0, 1.0)) * 255.0 + 0.5) as u32;
        OutlineItem {
            title: line(d, "Title"),
            depth,
            open: number(d, "Count").unwrap_or(0.0) > 0.0,
            bold: style & 2 != 0,
            italic: style & 1 != 0,
            color: level(0) << 16 | level(1) << 8 | level(2),
            target: self.target_of(d, None),
        }
    }
}

/// Has `to` bring a point of the page into view, when only some of it may be given. On a page turned sideways, left and top trade places.
fn bring(to: &mut Destination, page: &Page<'_>, left: Option<f64>, top: Option<f64>) {
    let b = page.intersected_crop_box();
    let p = page.initial_transform(true).to_kurbo() * Point::new(left.unwrap_or(b.x0.into()), top.unwrap_or(b.y1.into()));
    let sideways = matches!(page.rotation(), Rotation::Horizontal | Rotation::FlippedHorizontal);
    let (x, y) = if sideways { (top, left) } else { (left, top) };
    (to.x, to.y) = (x.map(|_| p.x as f32), y.map(|_| p.y as f32));
}

/// The patches in `QuadPoints`, as boxes on the page as shown.
fn quads(a: &Dict<'_>, on: &Page<'_>) -> Vec<Rect> {
    let tf = on.initial_transform(true).to_kurbo();
    let all = a.get::<Array<'_>>("QuadPoints").map_or(vec![], |list| numbers_in(&list, MAX_CORNERS));
    let each = |q: &[f64]| {
        let at = |i: usize| tf * Point::new(q[i], q[i + 1]);
        let b = kurbo::Rect::from_points(at(0), at(2)).union(kurbo::Rect::from_points(at(4), at(6)));
        let r = Rect { x0: b.x0 as f32, y0: b.y0 as f32, x1: b.x1 as f32, y1: b.y1 as f32 };
        (r.x1 > r.x0 && r.y1 > r.y0).then_some(r)
    };
    all.chunks_exact(8).filter_map(each).collect()
}
