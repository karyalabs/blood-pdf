//! A new file in the making, as the crate in `rust/` asks for it: call by call, each document once, and the order of the pages last.
use super::{Answer, Fault};
use crate::{NewFile, Pick, Rect};
use hayro_interpret::InterpreterSettings;
use hayro_interpret::hayro_syntax::Pdf;
use std::sync::Arc;

enum Part {
    Page(&'static Pdf, Pick),
    Blank(f64, f64),
}

#[derive(Default)]
pub struct Making {
    /// It and `parts` borrow from `docs`, so they go first.
    pub new: NewFile<'static>,
    parts: Vec<Part>,
    docs: Vec<Arc<Pdf>>,
    /// Attachments to leave out of the document that is taken next.
    pub left_out: Vec<usize>,
    /// What goes on its pages: the page, how, the content and its resources.
    pub additions: Vec<(usize, u32, Vec<u8>, String)>,
    pub order: Option<Vec<u32>>,
    pub made: Vec<u8>,
}

impl Making {
    pub fn set(&mut self, how: impl FnOnce(NewFile<'static>) -> NewFile<'static>) -> Answer<i64> {
        self.new = how(std::mem::take(&mut self.new));
        Ok(0)
    }

    /// Takes pages of `doc`: for each its number and how many quarters it is turned. Answers the place of the first among all.
    pub fn take(&mut self, doc: Arc<Pdf>, picks: &[u32], redacted: &[(usize, Vec<Rect>, Option<u32>)], settings: &InterpreterSettings) -> Answer<i64> {
        // SAFETY: `docs` keeps the file where it is, and what borrows from it goes first.
        let pdf: &'static Pdf = unsafe { &*Arc::as_ptr(&doc) };
        self.docs.push(doc);
        self.new.doc(pdf);
        let first = self.parts.len();
        for pick in picks.chunks_exact(2) {
            let (page, turns) = (pick[0] as usize, (pick[1] % 4) as u8);
            if page >= pdf.pages().len() {
                return Err(Fault::NoSuchPage);
            }
            self.parts.push(Part::Page(pdf, Pick { page, turns }));
        }
        for (page, areas, color) in redacted {
            self.set(|new| new.redact(pdf, *page, areas, *color, settings))?;
        }
        for index in std::mem::take(&mut self.left_out) {
            self.set(|new| new.without_attachment(pdf, index))?;
        }
        for (page, flags, body, resources) in self.additions.drain(..) {
            self.new.put_on(pdf, page, flags & 1 != 0, flags & 2 != 0, body, &resources);
        }
        Ok(first as i64)
    }

    pub fn blank(&mut self, width: f64, height: f64) -> i64 {
        self.parts.push(Part::Blank(width, height));
        self.parts.len() as i64 - 1
    }

    /// Makes the file and answers its length.
    pub fn finish(&mut self) -> Answer<i64> {
        let order = self.order.take().unwrap_or_else(|| (0..self.parts.len() as u32).collect());
        for i in order {
            match *self.parts.get(i as usize).ok_or(Fault::NoSuchPage)? {
                Part::Page(doc, pick) => self.set(|new| new.page(doc, pick))?,
                Part::Blank(w, h) => self.set(|new| new.blank(w, h))?,
            };
        }
        self.made = self.new.save()?;
        Ok(self.made.len() as i64)
    }
}
