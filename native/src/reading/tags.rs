//! The structure of a tagged document: headings, paragraphs, lists, tables and figures, in reading order, and which marked content of
//! which page belongs to each. This is `render/tags.blood` in Rust.
use crate::file::{follow, line, name, number, text};
use crate::places::catalog;
use crate::structure::Role;
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::object::{Array, Dict, MaybeRef, Object, ObjectIdentifier};
use std::collections::{HashMap, HashSet};

/// Elements read at most, and how deep they may nest.
const MAX_TAGS: usize = 1_000_000;
const MAX_DEPTH: usize = 96;

pub struct Tag {
    /// `None` for one that holds others and says nothing itself.
    pub role: Option<Role>,
    pub parent: Option<u32>,
    pub alt: String,
    pub actual: Option<String>,
    pub lang: String,
    pub columns: u32,
    pub rows: u32,
}

/// Content of a page that belongs to an element. One without a number stands for an element that has none, such as an empty table cell.
pub struct TagPart {
    page: usize,
    pub tag: u32,
    pub mcid: Option<u32>,
    /// The form it is in, or `None` for the page itself.
    pub stream: Option<ObjectIdentifier>,
}

#[derive(Default)]
pub struct Tags {
    pub all: Vec<Tag>,
    /// By page, in reading order.
    parts: Vec<TagPart>,
    pub lang: String,
}

struct Reader<'a> {
    out: Tags,
    pdf: &'a Pdf,
    /// The number of each page by that of its object.
    pages: HashMap<u32, usize>,
    roles: Option<Dict<'a>>,
    seen: HashSet<ObjectIdentifier>,
    page: usize,
}

impl Tags {
    pub fn read(pdf: &Pdf) -> Tags {
        let Some(root) = catalog(pdf) else { return Tags::default() };
        let out = Tags { lang: line(&root, "Lang"), ..Tags::default() };
        let Some(tree) = root.get::<Dict<'_>>("StructTreeRoot") else { return out };
        let pages = pdf.pages().iter().enumerate().filter_map(|(i, p)| Some((p.raw().obj_id()?.obj_number as u32, i))).collect();
        let mut r = Reader { out, pdf, pages, roles: tree.get("RoleMap"), seen: HashSet::new(), page: 0 };
        r.kids(&tree, None, None, 0);
        r.out.parts.sort_by_key(|p| p.page);
        r.out
    }

    pub fn on_page(&self, page: usize) -> &[TagPart] {
        &self.parts[self.parts.partition_point(|p| p.page < page)..self.parts.partition_point(|p| p.page <= page)]
    }
}

impl<'a> Reader<'a> {
    /// Reads what `K` of `of` holds, which is one kid or an array of them. Damaged ones are passed over.
    fn kids(&mut self, of: &Dict<'a>, parent: Option<u32>, page: Option<usize>, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        if let Some(all) = of.get::<Array<'a>>("K") {
            all.raw_iter().for_each(|kid| self.kid(kid, parent, page, depth));
        } else if let Some(kid) = of.get_raw::<Object<'a>>("K") {
            self.kid(kid, parent, page, depth);
        }
    }

    fn part(&mut self, page: Option<usize>, tag: Option<u32>, mcid: Option<u32>, stream: Option<ObjectIdentifier>) {
        let Some(tag) = tag else { return };
        self.page = page.unwrap_or(self.page);
        self.out.parts.push(TagPart { page: self.page, tag, mcid, stream });
    }

    fn kid(&mut self, raw: MaybeRef<Object<'a>>, parent: Option<u32>, page: Option<usize>, depth: usize) {
        let id = raw.as_obj_ref();
        let d = match raw {
            MaybeRef::NotRef(Object::Dict(d)) => d,
            MaybeRef::NotRef(Object::Number(n)) => return self.number(n.as_f64(), parent, page),
            MaybeRef::NotRef(_) => return,
            MaybeRef::Ref(r) => match follow(self.pdf, r) {
                Some(d) => d,
                None => {
                    if let Some(Object::Number(n)) = self.pdf.xref().get::<Object<'a>>(r.into()) {
                        self.number(n.as_f64(), parent, page);
                    }
                    return;
                }
            },
        };
        let on = d.get_ref("Pg").and_then(|p| self.pages.get(&(p.obj_number as u32)).copied()).or(page);
        if name(&d, "Type") == b"OBJR" {
            return;
        }
        if !d.contains_key("S") {
            if let Some(n) = number(&d, "MCID").filter(|n| *n >= 0.0) {
                self.part(on, parent, Some(n as u32), d.get_ref("Stm").map(Into::into));
            }
            return;
        }
        if id.is_some_and(|id| !self.seen.insert(id.into())) || self.out.all.len() >= MAX_TAGS {
            return;
        }
        let mut tag = self.tag(&d, parent);
        if let Some(p) = parent.filter(|_| tag.lang.is_empty()) {
            tag.lang = self.out.all[p as usize].lang.clone();
        }
        let at = self.out.all.len() as u32;
        self.out.all.push(tag);
        let before = self.out.parts.len();
        self.kids(&d, Some(at), on, depth + 1);
        if self.out.parts.len() == before {
            self.part(on, Some(at), None, None);
        }
    }

    fn number(&mut self, n: f64, parent: Option<u32>, page: Option<usize>) {
        if n >= 0.0 {
            self.part(page, parent, Some(n as u32), None);
        }
    }

    fn tag(&self, d: &Dict<'a>, parent: Option<u32>) -> Tag {
        let role = self.role(name(d, "S"));
        let mut tag = Tag { role, parent, alt: line(d, "Alt"), actual: text(d, "ActualText"), lang: line(d, "Lang"), columns: 1, rows: 1 };
        if matches!(role, Some(Role::Cell | Role::HeaderCell)) {
            let several = d.get::<Array<'a>>("A").map(|l| l.iter::<Dict<'a>>().collect());
            for a in several.unwrap_or_else(|| Vec::from_iter(d.get::<Dict<'a>>("A"))) {
                let span = |key: &str| number(&a, key).filter(|n| (1.0..=1000.0).contains(n)).map(|n| n as u32);
                tag.columns = span("ColSpan").unwrap_or(tag.columns);
                tag.rows = span("RowSpan").unwrap_or(tag.rows);
            }
        }
        tag
    }

    /// What the standard type that `called` stands for is.
    fn role(&self, mut called: Vec<u8>) -> Option<Role> {
        for _ in 0..8 {
            if let Some(found) = known(&called) {
                return found;
            }
            let next = name(self.roles.as_ref()?, std::str::from_utf8(&called).ok()?);
            if next.is_empty() || next == called {
                break;
            }
            called = next;
        }
        None
    }
}

/// What a standard type is, or `None` when `called` is none.
fn known(called: &[u8]) -> Option<Option<Role>> {
    Some(Some(match called {
        b"P" => Role::Paragraph,
        b"H" | b"Title" => Role::Heading(1),
        [b'H', n @ b'1'..=b'6'] => Role::Heading(n - b'0'),
        b"L" => Role::List,
        b"LI" => Role::ListItem,
        b"Lbl" => Role::Label,
        b"Table" => Role::Table,
        b"TR" => Role::Row,
        b"TH" => Role::HeaderCell,
        b"TD" => Role::Cell,
        b"Caption" => Role::Caption,
        b"Figure" => Role::Figure,
        b"Formula" => Role::Formula,
        b"BlockQuote" => Role::Quote,
        b"Code" => Role::Code,
        b"Note" | b"FENote" => Role::Note,
        b"TOC" => Role::Contents,
        b"TOCI" => Role::ContentsItem,
        b"Artifact" => Role::Artifact,
        b"Document" | b"DocumentFragment" | b"Part" | b"Art" | b"Sect" | b"Div" | b"Aside" | b"Index" | b"NonStruct" | b"Private" | b"Span"
        | b"Quote" | b"Reference" | b"BibEntry" | b"Link" | b"Annot" | b"Form" | b"LBody" | b"THead" | b"TBody" | b"TFoot" | b"Sub" | b"Em"
        | b"Strong" | b"Ruby" | b"Warichu" => return Some(None),
        _ => return None,
    }))
}
