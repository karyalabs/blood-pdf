//! Files that a document carries: those attached to the whole of it, and those pinned to a page. As in `render/attach.blood`.
use crate::copier::{Copier, is_locked, name_pairs, root};
use crate::file::{line, name, number, plain, text, words};
use crate::look::annotations;
use crate::marks::iso_date;
use hayro_interpret::hayro_syntax::{Filter, Pdf};
use hayro_interpret::hayro_syntax::object::{Dict, MaybeRef, ObjRef, Object, Stream};
use std::collections::HashSet;

/// A file inside a document. What is empty, or 0, the document does not say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Attachment {
    /// As the document has it, so it may hold a path. Take care where you store it.
    pub name: String,
    pub description: String,
    /// Its media type, such as `text/csv`.
    pub mime: String,
    /// Dates like `2024-05-31T09:30:00+02:00`.
    pub created: String,
    pub modified: String,
    pub size: u64,
    /// The page it is pinned to; `None` for one of the whole document.
    pub page: Option<usize>,
}

/// Where the document names a file.
pub struct Enclosed<'a> {
    /// Its key in the tree of names, if it is there.
    pub key: Option<Vec<u8>>,
    pub raw: MaybeRef<Object<'a>>,
    pub spec: Dict<'a>,
    pub page: Option<usize>,
    /// The annotation that pins it to the page.
    pub annotation: Option<ObjRef>,
}

pub fn enclosed(pdf: &Pdf) -> Vec<Enclosed<'_>> {
    let (mut out, mut seen) = (vec![], HashSet::new());
    let mut is_new = |spec: &Dict<'_>| spec.get::<Dict<'_>>("EF").is_some() && seen.insert(spec.data().as_ptr());
    let tree = root(pdf).and_then(|r| r.get::<Dict<'_>>("Names")?.get::<Dict<'_>>("EmbeddedFiles"));
    for (key, raw) in tree.iter().flat_map(name_pairs) {
        let Some(spec) = Copier::follow(pdf, &raw).and_then(Object::into_dict).filter(&mut is_new) else { continue };
        out.push(Enclosed { key: Some(key), raw, spec, page: None, annotation: None });
    }
    for (i, page) in pdf.pages().iter().enumerate() {
        for (annotation, a) in annotations(pdf, page) {
            if name(&a, "Subtype") != b"FileAttachment" {
                continue;
            }
            let (Some(raw), Some(spec)) = (a.get_raw::<Object<'_>>("FS"), a.get::<Dict<'_>>("FS").filter(&mut is_new)) else { continue };
            out.push(Enclosed { key: None, raw, spec, page: Some(i), annotation });
        }
    }
    out
}

/// The stream that holds the file of `spec`.
fn stream_of<'a>(spec: &Dict<'a>) -> Option<Stream<'a>> {
    let all = spec.get::<Dict<'a>>("EF")?;
    ["UF", "F", "Unix", "Mac", "DOS"].iter().find_map(|key| all.get::<Stream<'a>>(*key))
}

/// The files the document carries: first those of the whole document, then those pinned to pages.
pub fn attachments(pdf: &Pdf) -> Vec<Attachment> {
    let each = |e: Enclosed<'_>| {
        let named = ["UF", "F"].iter().map(|key| line(&e.spec, key)).find(|s| !s.is_empty());
        let mut a = Attachment {
            name: named.unwrap_or_else(|| words(&e.key.unwrap_or_default())),
            description: text(&e.spec, "Desc").unwrap_or_default(),
            page: e.page,
            ..Attachment::default()
        };
        let Some(s) = stream_of(&e.spec) else { return a };
        a.mime = plain(name(s.dict(), "Subtype"));
        if let Some(about) = s.dict().get::<Dict<'_>>("Params") {
            a.size = number(&about, "Size").unwrap_or(0.0).max(0.0) as u64;
            (a.created, a.modified) = (iso_date(&line(&about, "CreationDate")), iso_date(&line(&about, "ModDate")));
        }
        a
    };
    enclosed(pdf).into_iter().map(each).collect()
}

/// The bytes of file `index` of [`attachments`]. `None` too when only they are encrypted and the password was not given.
pub fn attachment(pdf: &Pdf, index: usize) -> Option<Vec<u8>> {
    let one = enclosed(pdf).into_iter().nth(index)?;
    let s = stream_of(&one.spec)?;
    if is_locked(pdf) && s.filters().first() == Some(&Filter::Crypt) { None } else { Some(s.decoded().ok()?.into_owned()) }
}
