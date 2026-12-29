//! Lists as bytes, the way `render/records.blood` and `marks_record.blood` lay them out: little-endian, without padding, a count or a
//! length as a `u32` in front. `rust/src` reads them.
use crate::annotate::Annotation;
use crate::facts::{FontInfo, Layer, Opening, Scale};
use crate::fields::{Field, FieldKind, Request, SubmitFormat};
use crate::lines::EditLine;
use crate::navigate::{Fit, Info, Link, OutlineItem, Target};
use crate::reading::Flow;
use crate::said::Letter;
use crate::structure::Role;
use crate::{Attachment, PagePicture, Rect};

/// Stands for "none" where a page number goes.
const NO_PAGE: u32 = u32::MAX;

#[derive(Default)]
pub struct Record(pub Vec<u8>);

/// Everything in `all`, each as `put` lays it out, after their count.
pub fn list<T>(all: &[T], put: impl Fn(&mut Record, &T)) -> Vec<u8> {
    let mut out = Record::default();
    out.each(all, put);
    out.0
}

/// What `put` lays out.
pub fn record(put: impl FnOnce(&mut Record)) -> Vec<u8> {
    let mut out = Record::default();
    put(&mut out);
    out.0
}

impl Record {
    pub fn u32(&mut self, v: usize) { self.0.extend(u32::try_from(v).unwrap_or(u32::MAX).to_le_bytes()); }
    fn color(&mut self, v: u32) { self.0.extend(v.to_le_bytes()); }
    fn f32s(&mut self, all: &[f32]) { all.iter().for_each(|v| self.0.extend(v.to_le_bytes())); }
    pub fn rect(&mut self, r: Rect) { self.f32s(&[r.x0, r.y0, r.x1, r.y1]); }
    fn page(&mut self, p: Option<usize>) { self.u32(p.unwrap_or(NO_PAGE as usize)); }
    /// The lowest bit first.
    fn bits(&mut self, all: &[bool]) { self.0.push(all.iter().enumerate().map(|(i, &on)| u8::from(on) << i).sum()); }

    pub fn string(&mut self, s: &str) {
        self.u32(s.len());
        self.0.extend(s.as_bytes());
    }

    pub fn each<T>(&mut self, all: &[T], put: impl Fn(&mut Record, &T)) {
        self.u32(all.len());
        all.iter().for_each(|one| put(self, one));
    }

    fn strings(&mut self, all: &[String]) { self.each(all, |r, s| r.string(s)); }

    pub fn line(&mut self, l: &EditLine) {
        self.string(&l.text);
        self.f32s(&l.corners);
        self.f32s(&[l.size]);
        self.color(l.color);
        self.0.extend([l.slot, l.bar as u8]);
    }

    fn target(&mut self, t: &Target) {
        match t {
            Target::Nothing => self.0.push(0),
            Target::Page(to) => {
                self.0.push(1);
                self.u32(to.page);
                self.f32s(&[to.x.unwrap_or(f32::NAN), to.y.unwrap_or(f32::NAN)]);
                let (kind, a, b) = match to.fit {
                    Fit::Keep => (0, 0.0, 0.0),
                    Fit::Zoom(z) => (1, z, 0.0),
                    Fit::Page => (2, 0.0, 0.0),
                    Fit::Width => (3, 0.0, 0.0),
                    Fit::Height => (4, 0.0, 0.0),
                    Fit::Area(r) => (5, r.x1, r.y1),
                };
                self.0.push(kind);
                self.f32s(&[a, b]);
            }
            Target::Uri(s) => {
                self.0.push(2);
                self.string(s);
            }
            Target::File { path, page } => {
                self.0.push(3);
                self.string(path);
                self.page(*page);
            }
        }
    }

    pub fn link(&mut self, l: &Link) {
        self.each(&l.areas, |r, a| r.rect(*a));
        self.target(&l.target);
    }

    pub fn picture(&mut self, p: &PagePicture) {
        self.rect(p.area);
        self.0.push(p.shared.into());
    }

    pub fn outline_item(&mut self, it: &OutlineItem) {
        self.u32(it.depth);
        self.bits(&[it.open, it.bold, it.italic]);
        self.color(it.color);
        self.string(&it.title);
        self.target(&it.target);
    }

    pub fn info(&mut self, d: &Info) {
        for s in [&d.title, &d.author, &d.subject, &d.keywords, &d.creator, &d.producer, &d.created, &d.modified] {
            self.string(s);
        }
    }

    pub fn layer(&mut self, l: &Layer) {
        self.0.push(l.shown.into());
        self.string(&l.name);
    }

    pub fn opening(&mut self, o: &Opening) {
        self.0.extend([o.layout, o.panel]);
        self.bits(&[o.full_screen, o.show_title, o.right_to_left]);
        self.target(&o.start);
    }

    pub fn font(&mut self, f: &FontInfo) {
        self.string(&f.name);
        self.string(&f.kind);
        self.bits(&[f.embedded, f.subset]);
    }

    pub fn scale(&mut self, s: &Scale) {
        self.rect(s.area);
        self.string(&s.name);
        self.f32s(&[s.length as f32]);
        self.string(&s.length_unit);
        self.f32s(&[s.surface as f32]);
        self.string(&s.surface_unit);
    }

    pub fn field(&mut self, f: &Field) {
        self.u32(f.id.map_or(0, |id| id.0 as usize));
        self.0.push(match f.kind {
            FieldKind::Text => 0,
            FieldKind::Check => 1,
            FieldKind::Radio => 2,
            FieldKind::Button => 3,
            FieldKind::List => 4,
            FieldKind::Combo => 5,
            FieldKind::Signature => 6,
        });
        self.bits(&[f.on, f.read_only, f.required, f.multiline, f.password, f.several, f.editable]);
        self.rect(f.area);
        self.u32(f.limit.unwrap_or(0));
        [&f.name, &f.label, &f.value].iter().for_each(|s| self.string(s));
        self.strings(&f.options);
        self.each(&f.picked, |r, i| r.u32(*i));
    }

    pub fn request(&mut self, q: &Request) {
        let (kind, number, text, format, names): (u8, usize, &str, &str, &[String]) = match q {
            Request::Alert(s) => (0, 0, s, "", &[]),
            Request::Beep => (1, 0, "", "", &[]),
            Request::Page(p) => (2, *p, "", "", &[]),
            Request::Print => (3, 0, "", "", &[]),
            Request::Open(s) => (4, 0, s, "", &[]),
            Request::Submit(s) => {
                let format = match s.format {
                    SubmitFormat::Html => "HTML",
                    SubmitFormat::Fdf => "FDF",
                    SubmitFormat::Xfdf => "XFDF",
                    SubmitFormat::Pdf => "PDF",
                };
                (5, s.empty.into(), &s.url, format, &s.fields)
            }
            Request::Focus(s) => (6, 0, s, "", &[]),
        };
        self.0.push(kind);
        self.u32(number);
        self.string(text);
        self.string(format);
        self.strings(names);
    }

    pub fn attachment(&mut self, a: &Attachment) {
        [&a.name, &a.description, &a.mime, &a.created, &a.modified].iter().for_each(|s| self.string(s));
        self.0.extend(a.size.to_le_bytes());
        self.page(a.page);
    }

    pub fn structure(&mut self, f: &Flow) {
        let text = f.text();
        let at = |i: usize| text.chars.get(i).map_or(text.text.len(), |c| c.0 as usize);
        self.string(&text.text);
        self.u32(f.breaks.len());
        self.0.extend(f.breaks.iter().map(|b| *b as u8));
        self.each(&f.nodes, |r, n| {
            let level = if let Role::Heading(level) = n.role { level } else { 0 };
            r.0.extend([role_number(n.role), level]);
            [n.depth, at(n.from), at(n.to), n.columns as usize, n.rows as usize].iter().for_each(|v| r.u32(*v));
            r.rect(n.area);
            r.string(&n.alt);
            r.string(&n.lang);
        });
        let mut runs = vec![];
        let mut from = 0;
        for run in f.letters.chunk_by(|a: &Letter, b: &Letter| a.look.style == b.look.style) {
            if run[0].look.style != 0 {
                runs.push((at(from), at(from + run.len()), run[0].look.style));
            }
            from += run.len();
        }
        self.each(&runs, |r, run| {
            r.u32(run.0);
            r.u32(run.1);
            r.0.push(run.2);
        });
    }

    pub fn annotation(&mut self, a: &Annotation) { self.0.extend(a.record()); }
}

fn role_number(role: Role) -> u8 {
    match role {
        Role::Heading(_) => 1,
        Role::Paragraph => 2,
        Role::List => 3,
        Role::ListItem => 4,
        Role::Label => 5,
        Role::Table => 6,
        Role::Row => 7,
        Role::HeaderCell => 8,
        Role::Cell => 9,
        Role::Caption => 10,
        Role::Figure => 11,
        Role::Formula => 12,
        Role::Quote => 13,
        Role::Code => 14,
        Role::Note => 15,
        Role::Contents => 16,
        Role::ContentsItem => 17,
        Role::Artifact => 18,
    }
}
