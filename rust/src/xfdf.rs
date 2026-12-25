//! Comments as a file of their own: XFDF (ISO 19444-1), which Acrobat, Foxit and others write and read.

use std::{collections::HashMap, fmt::Write};

use crate::{Annotation, AnnotationId, AnnotationKind, Document, Error, LineEnd, Rect};

/// The kinds that go into the file, by their names there. An attached file does not.
const NAMES: [(AnnotationKind, &str); 14] = {
    use AnnotationKind::*;
    [
        (Note, "text"), (Highlight, "highlight"), (Underline, "underline"), (Squiggly, "squiggly"), (StrikeOut, "strikeout"), (FreeText, "freetext"), (Line, "line"),
        (Rectangle, "square"), (Ellipse, "circle"), (Polygon, "polygon"), (PolyLine, "polyline"), (Ink, "ink"), (Stamp, "stamp"), (Caret, "caret"),
    ]
};

const ENDS: [(LineEnd, &str); 10] = {
    use LineEnd::*;
    [
        (None, "None"), (Square, "Square"), (Circle, "Circle"), (Diamond, "Diamond"), (OpenArrow, "OpenArrow"), (ClosedArrow, "ClosedArrow"), (Butt, "Butt"),
        (BackOpenArrow, "ROpenArrow"), (BackClosedArrow, "RClosedArrow"), (Slash, "Slash"),
    ]
};

/// Elements within elements. The format needs seven or so, and rich text some more.
const MOST_DEEP: usize = 100;

/// What [`Document::export_comments`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenComments {
    pub xfdf: String,
    pub count: usize,
    /// Those that the file cannot hold: attached files, stamps that are a picture, such as signatures by hand, and shapes whose points the PDF lacks.
    pub left_out: usize,
}

/// What [`Document::import_comments`] added.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AddedComments {
    pub count: usize,
    /// Those on pages that the document does not have, of kinds that this does not know, or without a place.
    pub left_out: usize,
    /// The pages that got some, in order.
    pub pages: Vec<usize>,
}

/// Which part of the file's own space a page shows, and how it is turned.
#[derive(Clone, Copy)]
struct Place([f64; 4], u8);

impl Place {
    /// From points on the page as shown to the file's own space, as `PageView.transform` goes the other way.
    fn out(self, (x, y): (f32, f32)) -> (f64, f64) {
        let (Self([x0, y0, x1, y1], turns), x, y) = (self, f64::from(x), f64::from(y));
        match turns { 1 => (x0 + y, y0 + x), 2 => (x1 - x, y0 + y), 3 => (x1 - y, y1 - x), _ => (x0 + x, y1 - y) }
    }

    fn into_page(self, (x, y): (f64, f64)) -> (f32, f32) {
        let Self([x0, y0, x1, y1], turns) = self;
        let (a, b) = match turns { 1 => (y - y0, x - x0), 2 => (x1 - x, y - y0), 3 => (y1 - y, x1 - x), _ => (x - x0, y1 - y) };
        (a as f32, b as f32)
    }
}

fn escaped(out: &mut String, s: &str) {
    for c in s.replace("\r\n", "\n").chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\r' | '\n' => out.push_str("&#10;"),
            '\t' => out.push_str("&#9;"),
            // XML has no way to write these.
            c if c < ' ' || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
}

fn attribute(out: &mut String, name: &str, value: &str) {
    let _ = write!(out, " {name}=\"");
    escaped(out, value);
    out.push('"');
}

/// Up to four digits behind the point, and none that say nothing.
fn number(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

fn pairs(place: Place, points: &[(f32, f32)], between: &str) -> String {
    points.iter().map(|&p| { let (x, y) = place.out(p); format!("{},{}", number(x), number(y)) }).collect::<Vec<_>>().join(between)
}

/// `2024-05-31T09:30:00+02:00` as `D:20240531093000+02'00'`.
fn pdf_date(s: &str) -> Option<String> {
    let digits: String = s.get(..19)?.chars().filter(char::is_ascii_digit).collect();
    if digits.len() != 14 { return None; }
    let zone = &s[19..];
    Some(match zone.split_once(':') { Some((h, m)) => format!("D:{digits}{h}'{m}'"), None => format!("D:{digits}{zone}") })
}

/// A date as `Annotation` has it, from one of a PDF or of XML.
fn read_date(s: &str) -> String {
    let s = s.trim();
    if s.as_bytes().get(4) == Some(&b'-') { return s.into(); }
    let s = s.strip_prefix("D:").unwrap_or(s);
    let n = s.bytes().take(14).take_while(u8::is_ascii_digit).count();
    if n < 4 { return String::new(); }
    // Parts that are missing are the first there is.
    let full = format!("{}{}", &s[..n], &"00000101000000"[n..]);
    let zone: String = s[n..].chars().filter(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | 'Z')).collect();
    let zone = match zone.len() { 5 if !zone.starts_with('Z') => format!("{}:{}", &zone[..3], &zone[3..]), 3 if !zone.starts_with('Z') => format!("{zone}:00"), _ if zone.starts_with('Z') => "Z".into(), _ => String::new() };
    format!("{}-{}-{}T{}:{}:{}{zone}", &full[..4], &full[4..6], &full[6..8], &full[8..10], &full[10..12], &full[12..14])
}

fn end_name(end: LineEnd) -> &'static str { ENDS.iter().find(|e| e.0 == end).map_or("None", |e| e.1) }

/// Not a stamp that is a picture, nor a shape whose points the PDF does not give.
fn can_be_written(a: &Annotation) -> bool {
    use AnnotationKind::*;
    match a.kind {
        Stamp => !a.name.is_empty(),
        Highlight | Underline | Squiggly | StrikeOut | Line | Polygon | PolyLine | Ink => a.points.iter().any(|p| !p.is_empty()),
        _ => true,
    }
}

fn write_one(out: &mut String, page: usize, place: Place, a: &Annotation, tag: &str) {
    use AnnotationKind::*;
    let _ = write!(out, "<{tag} page=\"{page}\"");
    let corners = [place.out((a.area.x0, a.area.y0)), place.out((a.area.x1, a.area.y1))];
    let sides = [corners[0].0.min(corners[1].0), corners[0].1.min(corners[1].1), corners[0].0.max(corners[1].0), corners[0].1.max(corners[1].1)];
    attribute(out, "rect", &sides.map(number).join(","));
    if let Some(id) = a.id { attribute(out, "name", &unique(page, id)); }
    let flags = ["print", "hidden", "locked"];
    attribute(out, "flags", &flags.iter().zip([true, a.hidden, a.locked]).filter(|f| f.1).map(|f| *f.0).collect::<Vec<_>>().join(","));
    for (name, value) in [("title", &a.author), ("subject", &a.subject)] { if !value.is_empty() { attribute(out, name, value); } }
    for (name, date) in [("creationdate", &a.created), ("date", &a.modified)] { if let Some(d) = pdf_date(date) { attribute(out, name, &d); } }
    // The color of a text box is that behind the letters; theirs is in its appearance.
    let (color, inner) = if a.kind == FreeText { (a.fill, None) } else { (a.color, a.fill) };
    if let Some(c) = color { attribute(out, "color", &format!("#{:06X}", c & 0xff_ffff)); }
    if let Some(c) = inner { attribute(out, "interior-color", &format!("#{:06X}", c & 0xff_ffff)); }
    if a.opacity < 1.0 { attribute(out, "opacity", &number(f64::from(a.opacity))); }
    if let Some(to) = a.reply_to { attribute(out, "inreplyto", &unique(page, to)); }
    if matches!(a.kind, FreeText | Line | Rectangle | Ellipse | Polygon | PolyLine | Ink) {
        attribute(out, "width", &number(f64::from(a.width)));
        if a.dashed { out.push_str(" style=\"dash\" dashes=\"3,3\""); }
    }
    match a.kind {
        Note | Stamp if !a.name.is_empty() => attribute(out, "icon", &a.name),
        Highlight | Underline | Squiggly | StrikeOut => attribute(out, "coords", &pairs(place, &a.points.concat(), ",")),
        Line => if let [from, to] = a.points.concat()[..] {
            attribute(out, "start", &pairs(place, &[from], ","));
            attribute(out, "end", &pairs(place, &[to], ","));
        },
        _ => {}
    }
    if matches!(a.kind, Line | PolyLine) { attribute(out, "head", end_name(a.start)); attribute(out, "tail", end_name(a.end)); }
    out.push('>');
    match a.kind {
        Polygon | PolyLine => { let _ = write!(out, "<vertices>{}</vertices>", pairs(place, &a.points.concat(), ";")); }
        Ink => {
            out.push_str("<inklist>");
            for stroke in &a.points { let _ = write!(out, "<gesture>{}</gesture>", pairs(place, stroke, ";")); }
            out.push_str("</inklist>");
        }
        FreeText => {
            let c = a.color.unwrap_or(0);
            let part = |n: u32| number(f64::from(c >> n & 255) / 255.0);
            let _ = write!(out, "<defaultappearance>{} {} {} rg /Helv {} Tf</defaultappearance>", part(16), part(8), part(0), number(f64::from(a.size)));
        }
        _ => {}
    }
    if !a.text.is_empty() { out.push_str("<contents>"); escaped(out, &a.text); out.push_str("</contents>"); }
    let _ = writeln!(out, "</{tag}>");
}

fn unique(page: usize, id: AnnotationId) -> String { format!("blood-pdf-{page}-{}", id.0) }

/// An element, with the text right in it.
#[derive(Default)]
struct Element { name: String, attributes: Vec<(String, String)>, text: String, children: Vec<Element> }

impl Element {
    fn get(&self, name: &str) -> Option<&str> { self.attributes.iter().find(|a| a.0 == name).map(|a| a.1.as_str()) }

    fn child(&self, name: &str) -> Option<&Element> { self.children.iter().find(|c| c.name == name) }

    fn numbers(&self, name: &str) -> Vec<f64> { self.get(name).map(numbers).unwrap_or_default() }

    fn points(&self, name: &str) -> Vec<(f64, f64)> { in_pairs(&self.numbers(name)) }

    fn color(&self, name: &str) -> Option<u32> { u32::from_str_radix(self.get(name)?.trim().strip_prefix('#')?, 16).ok().filter(|&c| c <= 0xff_ffff) }

    /// What rich text says, a line for each paragraph.
    fn plain(&self, out: &mut String) {
        out.push_str(&self.text);
        for c in &self.children {
            if (c.name == "p" || c.name == "br") && !out.is_empty() { out.push('\n'); }
            c.plain(out);
        }
    }
}

/// Numbers with commas, semicolons or blanks between them.
fn numbers(s: &str) -> Vec<f64> {
    s.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|p| !p.is_empty()).map_while(|p| p.parse().ok()).filter(|v: &f64| v.abs() < 1e7).collect()
}

fn in_pairs(v: &[f64]) -> Vec<(f64, f64)> { v.chunks_exact(2).map(|p| (p[0], p[1])).collect() }

/// `s` with what `&` begins put in. Only what XML itself names and characters by number; a file cannot bring names of its own.
fn unescaped(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.bytes().take(12).position(|b| b == b';');
        let c = end.and_then(|end| match &rest[1..end] {
            "amp" => Some('&'), "lt" => Some('<'), "gt" => Some('>'), "quot" => Some('"'), "apos" => Some('\''),
            name => {
                let digits = name.strip_prefix('#')?;
                char::from_u32(match digits.strip_prefix('x') { Some(hex) => u32::from_str_radix(hex, 16), None => digits.parse() }.ok()?)
            }
        });
        match (c, end) { (Some(c), Some(end)) => { out.push(c); rest = &rest[end + 1..]; } _ => { out.push('&'); rest = &rest[1..]; } }
    }
    out + rest
}

/// Reads XML as far as this format needs it. `None` when it is none, or is nested deeper than any comment.
fn read_xml(s: &str) -> Option<Element> {
    let mut open = vec![Element::default()];
    let mut rest = s;
    while let Some(at) = rest.find('<') {
        open.last_mut()?.text.push_str(&unescaped(&rest[..at]));
        rest = &rest[at..];
        let past = |from: &str, end: &str| rest[from.len()..].find(end).map(|n| from.len() + n + end.len());
        if rest.starts_with("<!--") { rest = &rest[past("<!--", "-->")?..]; continue; }
        if rest.starts_with("<![CDATA[") {
            let end = past("<![CDATA[", "]]>")?;
            open.last_mut()?.text.push_str(&rest[9..end - 3]);
            rest = &rest[end..];
            continue;
        }
        if rest.starts_with("<?") { rest = &rest[past("<?", "?>")?..]; continue; }
        if rest.starts_with("<!") { rest = &rest[past("<!", ">")?..]; continue; }
        if rest.starts_with("</") {
            rest = &rest[past("</", ">")?..];
            if open.len() < 2 { return None; }
            let done = open.pop()?;
            open.last_mut()?.children.push(done);
            continue;
        }
        let (element, more, closed) = read_tag(rest)?;
        rest = more;
        if closed { open.last_mut()?.children.push(element) } else if open.len() > MOST_DEEP { return None } else { open.push(element) }
    }
    // A file that ends early gives none of its comments.
    if open.len() == 1 { open.pop() } else { None }
}

/// Reads a tag that opens an element: what it says, what comes after it, and whether it closes it too.
fn read_tag(s: &str) -> Option<(Element, &str, bool)> {
    let local = |s: &str| s.rsplit(':').next().unwrap_or(s).to_string();
    let stop = |c: char| c.is_whitespace() || matches!(c, '/' | '>' | '=');
    let at = 1 + s[1..].find(stop)?;
    let mut out = Element { name: local(&s[1..at]), ..Element::default() };
    let mut rest = s[at..].trim_start();
    loop {
        if let Some(more) = rest.strip_prefix('>') { return Some((out, more, false)); }
        if let Some(more) = rest.strip_prefix("/>") { return Some((out, more, true)); }
        let end = rest.find(stop).filter(|&n| n > 0)?;
        let name = &rest[..end];
        rest = rest[end..].trim_start().strip_prefix('=')?.trim_start();
        let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let end = 1 + rest[1..].find(quote)?;
        out.attributes.push((local(name), unescaped(&rest[1..end])));
        rest = rest[end + 1..].trim_start();
    }
}

/// The annotation that `e` says, but for what it answers.
fn read_one(e: &Element, kind: AnnotationKind, place: Place) -> Option<Annotation> {
    use AnnotationKind::*;
    let on_page = |v: Vec<(f64, f64)>| v.into_iter().map(|p| place.into_page(p)).collect::<Vec<_>>();
    let around = |v: &[(f32, f32)]| v.iter().map(|p| Rect { x0: p.0, y0: p.1, x1: p.0, y1: p.1 }).reduce(|a, b| Rect { x0: a.x0.min(b.x0), y0: a.y0.min(b.y0), x1: a.x1.max(b.x1), y1: a.y1.max(b.y1) });
    let mut a = Annotation::new(kind, Rect { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0 });
    a.points = match kind {
        Highlight | Underline | Squiggly | StrikeOut => on_page(e.points("coords")).chunks_exact(4).map(<[_]>::to_vec).collect(),
        Line => vec![on_page([e.points("start"), e.points("end")].concat())],
        Polygon | PolyLine => vec![on_page(in_pairs(&numbers(&e.child("vertices")?.text)))],
        Ink => e.child("inklist")?.children.iter().filter(|g| g.name == "gesture").map(|g| on_page(in_pairs(&numbers(&g.text)))).filter(|g| !g.is_empty()).collect(),
        _ => Vec::new(),
    };
    a.area = around(&on_page(e.points("rect"))).or_else(|| around(&a.points.concat()))?;
    // Some programs give a note only the corner where its icon goes.
    if kind == Note && (a.area.x0 == a.area.x1 || a.area.y0 == a.area.y1) { (a.area.x1, a.area.y1) = (a.area.x0 + 20.0, a.area.y0 + 20.0); }
    let text = |name| e.get(name).unwrap_or_default().to_string();
    (a.author, a.subject, a.name) = (text("title"), text("subject"), text("icon"));
    a.modified = read_date(e.get("date").unwrap_or_default());
    a.created = e.get("creationdate").map(read_date).unwrap_or_default();
    a.text = match (e.child("contents"), e.child("contents-richtext")) {
        (Some(c), _) => c.text.replace("\r\n", "\n").replace('\r', "\n"),
        (None, Some(rich)) => { let mut s = String::new(); rich.plain(&mut s); s.trim().into() }
        _ => String::new(),
    };
    let flags = e.get("flags").unwrap_or_default();
    let has = |flag| flags.split(',').any(|f| f.trim() == flag);
    (a.hidden, a.locked) = (has("hidden"), has("locked"));
    (a.color, a.fill) = (e.color("color"), e.color("interior-color"));
    let positive = |name| e.numbers(name).first().map(|&v| v as f32).filter(|&v| v >= 0.0);
    a.opacity = positive("opacity").unwrap_or(1.0).min(1.0);
    a.width = positive("width").unwrap_or(1.0).min(1000.0);
    a.dashed = e.get("style") == Some("dash");
    let end = |name| ENDS.iter().find(|n| e.get(name) == Some(n.1)).map_or(LineEnd::None, |n| n.0);
    (a.start, a.end) = (end("head"), end("tail"));
    if kind == FreeText {
        (a.fill, a.color) = (a.color, None);
        let words: Vec<&str> = e.child("defaultappearance").map(|d| d.text.split_whitespace().collect()).unwrap_or_default();
        let before = |op: &str, n: usize| { let at = words.iter().position(|w| *w == op)?; words[at.checked_sub(n)?..at].iter().map(|w| w.parse::<f64>().ok()).collect::<Option<Vec<_>>>() };
        if let Some(size) = before("Tf", 1) { if size[0] > 0.0 && size[0] < 1000.0 { a.size = size[0] as f32; } }
        a.color = before("rg", 3).or_else(|| before("g", 1).map(|v| vec![v[0]; 3])).map(|v| v.iter().fold(0, |c, &p| c << 8 | (p.clamp(0.0, 1.0) * 255.0).round() as u32));
    }
    Some(a)
}

impl Document {
    /// The comments of all pages as XFDF, which other programs can put on their copy of the document. `name` is the document's file name, or empty.
    ///
    /// Text is written plain, without the looks of rich text. What another program added to a comment that [`Annotation`] does not have is not written.
    pub fn export_comments(&self, name: &str) -> Result<WrittenComments, Error> {
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xfdf xmlns=\"http://ns.adobe.com/xfdf/\" xml:space=\"preserve\"><annots>\n");
        let (mut count, mut left_out) = (0, 0);
        for page in 0..self.page_count() {
            // A page that cannot be read has none.
            let list = self.annotations(page).unwrap_or_default();
            if list.is_empty() { continue; }
            let (area, turns) = self.page_place(page)?;
            for a in &list {
                let tag = NAMES.iter().find(|n| n.0 == a.kind).filter(|_| can_be_written(a));
                let Some((_, tag)) = tag else { left_out += 1; continue };
                write_one(&mut out, page, Place(area, turns), a, tag);
                count += 1;
            }
        }
        out.push_str("</annots>");
        if !name.is_empty() { out.push_str("<f"); attribute(&mut out, "href", name); out.push_str("/>"); }
        out.push_str("</xfdf>\n");
        Ok(WrittenComments { xfdf: out, count, left_out })
    }

    /// Adds the comments of an XFDF file, in every clone of this document. Those that are there stay, so the same file twice gives them twice. Each
    /// is one step for [`Document::undo_annotation`]. The file must permit comments; see [`Document::permissions`].
    ///
    /// [`Error::Unreadable`] says that `xfdf` is something else, and then nothing was added.
    pub fn import_comments(&self, xfdf: &[u8]) -> Result<AddedComments, Error> {
        let text = std::str::from_utf8(xfdf).map_err(|_| Error::Unreadable)?;
        let whole = read_xml(text.trim_start_matches('\u{feff}')).ok_or(Error::Unreadable)?;
        let annots = whole.child("xfdf").ok_or(Error::Unreadable)?.child("annots");
        let mut out = AddedComments::default();
        let mut waiting: Vec<&Element> = annots.map(|a| a.children.iter().collect()).unwrap_or_default();
        let mut known: HashMap<&str, (usize, AnnotationId)> = HashMap::new();
        // An answer can come before what it answers.
        loop {
            let before = waiting.len();
            let names: std::collections::HashSet<&str> = waiting.iter().filter_map(|e| e.get("name")).collect();
            let mut later = Vec::new();
            for e in waiting {
                let to = e.get("inreplyto").filter(|t| !t.is_empty());
                if to.is_some_and(|t| !known.contains_key(t) && names.contains(t)) { later.push(e); continue; }
                match self.import_one(e, to.and_then(|t| known.get(t).copied())) {
                    Some((page, id)) => {
                        if let Some(name) = e.get("name") { known.insert(name, (page, id)); }
                        out.count += 1;
                        out.pages.push(page);
                    }
                    None => out.left_out += 1,
                }
            }
            if later.is_empty() || later.len() == before { out.left_out += later.len(); break; }
            waiting = later;
        }
        out.pages.sort_unstable();
        out.pages.dedup();
        Ok(out)
    }

    fn import_one(&self, e: &Element, to: Option<(usize, AnnotationId)>) -> Option<(usize, AnnotationId)> {
        let kind = NAMES.iter().find(|n| n.1 == e.name)?.0;
        // "Accepted" and the like, which only programs that keep such a state show.
        if e.get("statemodel").is_some() { return None; }
        let page: usize = e.get("page")?.trim().parse().ok().filter(|&p| p < self.page_count())?;
        let (area, turns) = self.page_place(page).ok()?;
        let mut a = read_one(e, kind, Place(area, turns))?;
        a.reply_to = to.filter(|t| t.0 == page).map(|t| t.1);
        Some((page, self.add_annotation(page, &a).ok()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> Document { Document::open(crate::tests::one_page("")).unwrap() }

    /// One of each kind, and an answer.
    fn commented() -> Document {
        use AnnotationKind::*;
        let doc = page();
        let area = Rect { x0: 10.0, y0: 20.0, x1: 50.0, y1: 60.0 };
        let mut note = Annotation::new(Note, area);
        (note.text, note.author, note.name) = ("a < b & \"c\"\nकखग".into(), "Ada <x>".into(), "Comment".into());
        (note.created, note.modified) = ("2024-05-31T09:30:00+02:00".into(), "2024-06-01T00:00:00Z".into());
        let first = doc.add_annotation(0, &note).unwrap();
        doc.add_annotation(0, &Annotation { text: "yes".into(), reply_to: Some(first), ..Annotation::new(Note, area) }).unwrap();
        doc.add_annotation(0, &Annotation { opacity: 0.5, ..Annotation::mark(Highlight, &[area, Rect { x0: 10.0, y0: 70.0, x1: 30.0, y1: 80.0 }], 0xffd400) }).unwrap();
        doc.add_annotation(0, &Annotation { text: "box".into(), size: 9.0, color: Some(0xff0000), fill: Some(0xffff00), ..Annotation::new(FreeText, area) }).unwrap();
        let line = vec![vec![(10.0, 10.0), (60.0, 30.0)]];
        doc.add_annotation(0, &Annotation { points: line, end: LineEnd::ClosedArrow, dashed: true, width: 2.0, color: Some(0xff), ..Annotation::new(Line, area) }).unwrap();
        doc.add_annotation(0, &Annotation { points: vec![vec![(10.0, 10.0), (60.0, 30.0), (30.0, 50.0)]], fill: Some(0x00ff00), color: Some(0), ..Annotation::new(Polygon, area) }).unwrap();
        doc.add_annotation(0, &Annotation { points: vec![vec![(10.0, 10.0), (60.0, 30.0)], vec![(5.0, 5.0), (6.0, 9.0)]], color: Some(0), locked: true, ..Annotation::new(Ink, area) }).unwrap();
        doc.add_annotation(0, &Annotation { color: Some(0x123456), ..Annotation::new(Ellipse, area) }).unwrap();
        doc.add_annotation(0, &Annotation { name: "Approved".into(), ..Annotation::new(Stamp, area) }).unwrap();
        doc
    }

    /// Without what differs from file to file.
    fn said(doc: &Document) -> Vec<Annotation> {
        let list = doc.annotations(0).unwrap();
        let number = |id| list.iter().position(|a| a.id == Some(id)).map(|n| AnnotationId(n as u64));
        list.iter().map(|a| Annotation { id: None, reply_to: a.reply_to.and_then(number), ..a.clone() }).collect()
    }

    fn assert_alike(a: &Annotation, b: &Annotation) {
        let near = |x: f32, y: f32| (x - y).abs() < 0.01;
        assert!(near(a.area.x0, b.area.x0) && near(a.area.y0, b.area.y0) && near(a.area.x1, b.area.x1) && near(a.area.y1, b.area.y1), "{a:?} {b:?}");
        assert_eq!(a.points.iter().map(Vec::len).collect::<Vec<_>>(), b.points.iter().map(Vec::len).collect::<Vec<_>>());
        assert!(a.points.concat().iter().zip(b.points.concat()).all(|(p, q)| near(p.0, q.0) && near(p.1, q.1)));
        let rest = |a: &Annotation| Annotation { area: Rect { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0 }, points: Vec::new(), ..a.clone() };
        assert_eq!(rest(a), rest(b));
    }

    #[test]
    fn comments_go_out_and_come_back_the_same_also_on_a_turned_page() {
        for turns in 0..4 {
            let doc = commented();
            doc.turn_view(turns);
            let file = doc.export_comments("a&b.pdf").unwrap();
            assert_eq!((file.count, file.left_out), (9, 0));
            assert!(file.xfdf.contains("<f href=\"a&amp;b.pdf\"/>"));
            let other = page();
            other.turn_view(turns);
            let added = other.import_comments(file.xfdf.as_bytes()).unwrap();
            assert_eq!(added, AddedComments { count: 9, left_out: 0, pages: vec![0] });
            let (a, b) = (said(&doc), said(&other));
            assert_eq!(a[3].size, 9.0);
            assert_eq!(a.len(), b.len());
            for (a, b) in a.iter().zip(&b) { assert_alike(a, b); }
        }
    }

    #[test]
    fn a_file_of_another_program_is_read() {
        let file = r#"<?xml version='1.0' encoding='UTF-8'?><!-- <a> --><x:xfdf xmlns:x="http://ns.adobe.com/xfdf/"><x:annots>
            <text page="0" rect="20,50,20,50" name="b" inreplyto="a" title='B'><contents><![CDATA[1 < 2]]></contents></text>
            <text page="0" rect="40,50,20,30" name="a" title="&#x41;da &unknown;" date="D:20240531093000+02'00'"><contents-richtext><body><p>One <b>two</b></p><p>three</p></body></contents-richtext><popup page="0" rect="1,2,3,4"/></text>
            <text page="0" rect="1,2,3,4" state="Accepted" statemodel="Review" inreplyto="a"/>
            <square page="7" rect="1,2,3,4"/><sound page="0" rect="1,2,3,4"/><circle page="0"/><ink page="0" rect="0,0,9,9"/>
            <freetext page="0" rect="10,10,60,30"><defaultappearance>0.5 g /F 7 Tf</defaultappearance></freetext>
        </x:annots></x:xfdf>"#;
        let doc = page();
        assert_eq!(doc.import_comments(file.as_bytes()), Ok(AddedComments { count: 3, left_out: 5, pages: vec![0] }));
        let list = doc.annotations(0).unwrap();
        let first = list.iter().find(|a| a.author == "Ada &unknown;").unwrap();
        // The page is 100 points high.
        assert_eq!((first.area, first.text.as_str()), (Rect { x0: 20.0, y0: 50.0, x1: 40.0, y1: 70.0 }, "One two\nthree"));
        assert_eq!(first.modified, "2024-05-31T09:30:00+02:00");
        let answer = list.iter().find(|a| a.author == "B").unwrap();
        assert_eq!((answer.reply_to, answer.text.as_str()), (first.id, "1 < 2"));
        assert_eq!(answer.area, Rect { x0: 20.0, y0: 50.0, x1: 40.0, y1: 70.0 });
        let text = list.iter().find(|a| a.kind == AnnotationKind::FreeText).unwrap();
        assert_eq!((text.size, text.color), (7.0, Some(0x808080)));
    }

    #[test]
    fn what_is_no_such_file_adds_nothing() {
        let doc = page();
        let deep = "<xfdf>".repeat(100_000);
        for file in [&b"%PDF-1.7"[..], b"", b"\xff\xfe<", b"<xfdf><annots><text page=\"0\" rect=\"1,2,3,4\">", b"</a>", b"<html></html>", b"<xfdf a=>", b"<xfdf", b"<", deep.as_bytes()] {
            assert_eq!(doc.import_comments(file), Err(Error::Unreadable));
        }
        assert_eq!(doc.import_comments(b"<xfdf><fields/></xfdf>"), Ok(AddedComments::default()));
        assert_eq!(doc.can_undo(), Ok((false, false)));
    }

    #[test]
    fn dates_are_told_apart() {
        assert_eq!(pdf_date("2024-05-31T09:30:00+02:00").as_deref(), Some("D:20240531093000+02'00'"));
        assert_eq!(pdf_date("2024-05-31T09:30:00Z").as_deref(), Some("D:20240531093000Z"));
        assert_eq!(pdf_date("yesterday"), None);
        for (from, to) in [("D:2024", "2024-01-01T00:00:00"), ("D:20240531093000-05'30'", "2024-05-31T09:30:00-05:30"), ("20240531093000Z00'00'", "2024-05-31T09:30:00Z"), ("é", ""), ("D:2024é", "2024-01-01T00:00:00")] { assert_eq!(read_date(from), to); }
    }
}
