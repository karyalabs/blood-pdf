//! Links, the outline, and where they lead.

use crate::Rect;

/// How large to show the page a link leads to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fit {
    /// As large as pages are shown now.
    Keep,
    /// Pixels per point.
    Zoom(f32),
    Page,
    Width,
    Height,
    Area(Rect),
}

/// A place in the document, in points on the page as shown, from its top left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Destination {
    /// Counted from 0, and always a page the document has.
    pub page: usize,
    pub fit: Fit,
    /// What to bring to the window's left edge. `None` leaves that direction to the viewer.
    pub x: Option<f32>,
    /// The same for its top edge.
    pub y: Option<f32>,
}

/// What a link or an outline entry does.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// Nothing, or something the renderer does not know, such as a script.
    Nothing,
    Page(Destination),
    /// An address, as the file has it. It may have any scheme, so check before opening it.
    Uri(String),
    /// Another file, and the page of it when the link names one by number.
    File { path: String, page: Option<usize> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    /// Where to click. There is more than one when the link's text breaks across lines.
    pub areas: Vec<Rect>,
    pub target: Target,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OutlineItem {
    pub title: String,
    /// 0 for the top level. An item's children follow it, one deeper.
    pub depth: usize,
    /// Whether its children show at first.
    pub open: bool,
    pub bold: bool,
    pub italic: bool,
    /// 0xRRGGBB.
    pub color: u32,
    pub target: Target,
}

/// What a document says about itself. Each is empty when it does not say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Info {
    pub title: String,
    pub author: String,
    pub subject: String,
    pub keywords: String,
    /// The program the document was written in.
    pub creator: String,
    /// The program that made the PDF.
    pub producer: String,
    /// A date like `2024-05-31T09:30:00+02:00`, without the offset when it is not known.
    pub created: String,
    pub modified: String,
}

/// Reads the records `render/records.blood` writes. `None` means the two disagree.
pub(crate) struct Reader<'a>(pub &'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*head)
    }

    pub fn u8(&mut self) -> Option<u8> { Some(self.take::<1>()?[0]) }

    pub fn u32(&mut self) -> Option<u32> { Some(u32::from_le_bytes(self.take()?)) }

    pub fn u64(&mut self) -> Option<u64> { Some(u64::from_le_bytes(self.take()?)) }

    pub fn f32(&mut self) -> Option<f32> { Some(f32::from_le_bytes(self.take()?)) }

    pub fn string(&mut self) -> Option<String> {
        let len = self.u32()? as usize;
        let (head, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        String::from_utf8(head.to_vec()).ok()
    }

    /// A count, then that many of what `item` reads.
    pub fn list<T>(&mut self, mut item: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let count = self.u32()?;
        (0..count).map(|_| item(self)).collect()
    }

    fn page(&mut self) -> Option<Option<usize>> {
        let page = self.u32()?;
        Some((page != u32::MAX).then_some(page as usize))
    }

    pub fn rect(&mut self) -> Option<Rect> { Some(Rect { x0: self.f32()?, y0: self.f32()?, x1: self.f32()?, y1: self.f32()? }) }

    pub fn target(&mut self) -> Option<Target> {
        Some(match self.u8()? {
            0 => Target::Nothing,
            1 => {
                let page = self.u32()? as usize;
                let (x, y) = (self.f32()?, self.f32()?);
                let (kind, a, b) = (self.u8()?, self.f32()?, self.f32()?);
                let fit = match kind {
                    0 => Fit::Keep,
                    1 => Fit::Zoom(a),
                    2 => Fit::Page,
                    3 => Fit::Width,
                    4 => Fit::Height,
                    5 => Fit::Area(Rect { x0: x, y0: y, x1: a, y1: b }),
                    _ => return None,
                };
                let given = |v: f32| (!v.is_nan()).then_some(v);
                Target::Page(Destination { page, fit, x: given(x), y: given(y) })
            }
            2 => Target::Uri(self.string()?),
            3 => Target::File { path: self.string()?, page: self.page()? },
            _ => return None,
        })
    }

    pub fn links(&mut self) -> Option<Vec<Link>> { self.list(|r| Some(Link { areas: r.list(Self::rect)?, target: r.target()? })) }

    pub fn outline(&mut self) -> Option<Vec<OutlineItem>> {
        self.list(|r| {
            let (depth, flags, color) = (r.u32()? as usize, r.u8()?, r.u32()?);
            Some(OutlineItem {
                title: r.string()?,
                depth,
                open: flags & 1 != 0,
                bold: flags & 2 != 0,
                italic: flags & 4 != 0,
                color,
                target: r.target()?,
            })
        })
    }

    pub fn info(&mut self) -> Option<Info> {
        Some(Info {
            title: self.string()?,
            author: self.string()?,
            subject: self.string()?,
            keywords: self.string()?,
            creator: self.string()?,
            producer: self.string()?,
            created: self.string()?,
            modified: self.string()?,
        })
    }
}
