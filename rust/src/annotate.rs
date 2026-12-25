//! Annotations: notes, marked text, shapes and stamps, and changing them.

use crate::navigate::Reader;
use crate::Rect;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnnotationKind {
    Note, Highlight, Underline, Squiggly, StrikeOut, FreeText, Line, Rectangle, Ellipse, Polygon, PolyLine, Ink, Stamp, Caret,
    /// An attached file. These can be moved and deleted, but not added.
    File,
}

const KINDS: [AnnotationKind; 15] = {
    use AnnotationKind::*;
    [Note, Highlight, Underline, Squiggly, StrikeOut, FreeText, Line, Rectangle, Ellipse, Polygon, PolyLine, Ink, Stamp, Caret, File]
};

/// What an end of a line looks like. `BackOpenArrow` and `BackClosedArrow` point back along it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum LineEnd {
    #[default]
    None,
    Square, Circle, Diamond, OpenArrow, ClosedArrow, Butt, BackOpenArrow, BackClosedArrow, Slash,
}

const ENDS: [LineEnd; 10] = {
    use LineEnd::*;
    [None, Square, Circle, Diamond, OpenArrow, ClosedArrow, Butt, BackOpenArrow, BackClosedArrow, Slash]
};

/// Names an annotation of one document. A saved copy gives new ones to what was added.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AnnotationId(pub(crate) u64);

/// An annotation on a page. Start from [`Annotation::new`] or [`Annotation::mark`] and set the rest. Places are in points on the page as
/// shown, from its top left corner.
#[derive(Debug, Clone, PartialEq)]
pub struct Annotation {
    /// `None` until it is added.
    pub id: Option<AnnotationId>,
    pub kind: AnnotationKind,
    /// The box it fills. When only this changes, what `points` say is moved and stretched along.
    pub area: Rect,
    /// Four corners for each patch of marked text (top left, top right, bottom left, bottom right of the letters), the two ends of a
    /// line, the corners of a polygon, or the strokes of ink. Empty for the others. For kinds that have points, a new annotation's area
    /// follows from them.
    pub points: Vec<Vec<(f32, f32)>>,
    pub text: String,
    pub author: String,
    pub subject: String,
    /// Dates like `2024-05-31T09:30:00+02:00`. The document does not know the time, so set them.
    pub created: String,
    pub modified: String,
    /// The icon of a note, or the words of a stamp, such as `Approved`.
    pub name: String,
    /// 0xRRGGBB, of the lines or of the letters of a text box. `None` leaves it to the program that shows it.
    pub color: Option<u32>,
    pub fill: Option<u32>,
    /// 0 to 1.
    pub opacity: f32,
    /// Of the lines, in points.
    pub width: f32,
    pub dashed: bool,
    /// The size of a text box's letters.
    pub size: f32,
    pub start: LineEnd,
    pub end: LineEnd,
    /// The annotation that this one answers.
    pub reply_to: Option<AnnotationId>,
    pub locked: bool,
    pub hidden: bool,
}

impl Annotation {
    pub fn new(kind: AnnotationKind, area: Rect) -> Self {
        Self {
            id: None, kind, area, points: Vec::new(), text: String::new(), author: String::new(), subject: String::new(), created: String::new(),
            modified: String::new(), name: String::new(), color: None, fill: None, opacity: 1.0, width: 1.0, dashed: false, size: 12.0,
            start: LineEnd::None, end: LineEnd::None, reply_to: None, locked: false, hidden: false,
        }
    }

    /// Marks the text in `areas`, such as [`crate::PageText::rects`] gives, with a highlight, an underline, a squiggly line or a strike-out.
    pub fn mark(kind: AnnotationKind, areas: &[Rect], color: u32) -> Self {
        let around = areas.iter().copied().reduce(|a, b| Rect { x0: a.x0.min(b.x0), y0: a.y0.min(b.y0), x1: a.x1.max(b.x1), y1: a.y1.max(b.y1) });
        let points = areas.iter().map(|r| vec![(r.x0, r.y0), (r.x1, r.y0), (r.x0, r.y1), (r.x1, r.y1)]).collect();
        Self { points, color: Some(color), ..Self::new(kind, around.unwrap_or(Rect { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0 })) }
    }

    /// As `annotation_record` in `render/marks_record.blood` lays it out.
    pub(crate) fn record(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend(self.id.map_or(0, |id| id.0).to_le_bytes());
        out.push(KINDS.iter().position(|&k| k == self.kind).unwrap_or(0) as u8);
        for v in [self.area.x0, self.area.y0, self.area.x1, self.area.y1] { out.extend(v.to_le_bytes()); }
        let flags = [self.dashed, self.locked, self.hidden, self.color.is_some(), self.fill.is_some()];
        out.push(flags.iter().enumerate().map(|(i, &on)| u8::from(on) << i).sum());
        for v in [self.color, self.fill] { out.extend(v.unwrap_or(0).to_le_bytes()); }
        for v in [self.opacity, self.width, self.size] { out.extend(v.to_le_bytes()); }
        for end in [self.start, self.end] { out.push(ENDS.iter().position(|&e| e == end).unwrap_or(0) as u8); }
        out.extend(self.reply_to.map_or(0, |id| id.0).to_le_bytes());
        for s in [&self.text, &self.author, &self.subject, &self.created, &self.modified, &self.name] {
            out.extend((s.len() as u32).to_le_bytes());
            out.extend(s.as_bytes());
        }
        out.extend((self.points.len() as u32).to_le_bytes());
        for list in &self.points {
            out.extend((list.len() as u32 * 2).to_le_bytes());
            for (x, y) in list { out.extend(x.to_le_bytes()); out.extend(y.to_le_bytes()); }
        }
        out
    }
}

impl Reader<'_> {
    pub fn annotations(&mut self) -> Option<Vec<Annotation>> {
        self.list(|r| {
            let id = |v: u64| (v != 0).then_some(AnnotationId(v));
            let me = id(r.u64()?);
            let kind = *KINDS.get(r.u8()? as usize)?;
            let mut a = Annotation::new(kind, r.rect()?);
            a.id = me;
            let flags = r.u8()?;
            (a.dashed, a.locked, a.hidden) = (flags & 1 != 0, flags & 2 != 0, flags & 4 != 0);
            let (color, fill) = (r.u32()?, r.u32()?);
            a.color = (flags & 8 != 0).then_some(color);
            a.fill = (flags & 16 != 0).then_some(fill);
            (a.opacity, a.width, a.size) = (r.f32()?, r.f32()?, r.f32()?);
            (a.start, a.end) = (*ENDS.get(r.u8()? as usize)?, *ENDS.get(r.u8()? as usize)?);
            a.reply_to = id(r.u64()?);
            (a.text, a.author, a.subject) = (r.string()?, r.string()?, r.string()?);
            (a.created, a.modified, a.name) = (r.string()?, r.string()?, r.string()?);
            a.points = r.list(|r| {
                let values = r.list(Self::f32)?;
                Some(values.chunks_exact(2).map(|p| (p[0], p[1])).collect())
            })?;
            Some(a)
        })
    }
}
