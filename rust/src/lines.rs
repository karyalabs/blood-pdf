//! Changing the words of a page.

use std::sync::Arc;

use crate::engine::{ffi, Handle};
use crate::{navigate::Reader, Document, Edit, Error, NOT_DONE, NO_ROOM};

/// What keeps a line from changing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineBar {
    /// It is part of a drawing that other places may use too.
    Shared,
    /// It does not show, like the text behind a scan.
    Unseen,
    /// It runs from right to left.
    Leftward,
    /// The file does not say which letters it has.
    Unknown,
}

const BARS: [Option<LineBar>; 5] = [None, Some(LineBar::Shared), Some(LineBar::Unseen), Some(LineBar::Leftward), Some(LineBar::Unknown)];

/// Which common font a line looks most like, for a box to edit it in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LineLook {
    pub serif: bool,
    pub fixed: bool,
    pub bold: bool,
    pub italic: bool,
}

impl LineLook {
    /// From the number of a stand-in: sans, serif and fixed-width ones, each regular, bold, italic and bold italic.
    fn of(slot: u8) -> Self { Self { serif: slot / 4 == 1, fixed: slot / 4 == 2, bold: slot < 12 && slot % 2 == 1, italic: slot < 12 && slot % 4 > 1 } }
}

/// A line of text on a page, or the part of one up to a wide gap, as between columns.
#[derive(Debug, Clone, PartialEq)]
pub struct TextLine {
    pub page: usize,
    pub(crate) number: usize,
    pub text: String,
    /// The top left, top right, bottom left and bottom right corners of the letters, in points on the page as shown. A line can run in any direction.
    pub corners: [(f32, f32); 4],
    /// The size of its letters in points.
    pub size: f32,
    /// 0xRRGGBB.
    pub color: u32,
    pub look: LineLook,
    /// `None` when it can change.
    pub bar: Option<LineBar>,
}

/// What came of [`Document::change_line`] or [`Document::flow_line`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineChange {
    Done,
    /// Nothing changed, because the font of the line does not have these letters.
    Lacks(String),
    /// Nothing changed, because the page has no room for another line where [`Document::flow_line`] needs one.
    NoRoom,
}

/// `pdfr_change_line` or `pdfr_flow_line`.
type Says = unsafe fn(Handle, *const u8, usize, u64, u64, *const u8, usize, *const u8, usize) -> i64;

impl Document {
    /// The lines of text on `page`, for [`Document::change_line`].
    pub fn lines(&self, page: usize) -> Result<Vec<TextLine>, Error> {
        // SAFETY: as in `links`.
        let record = self.record(|h, p, n| unsafe { ffi::pdfr_lines(h, p, n, page as u64) })?;
        let mut number = 0;
        let line = |r: &mut Reader| {
            let text = r.string()?;
            let mut at = || Some((r.f32()?, r.f32()?));
            let corners = [at()?, at()?, at()?, at()?];
            let (size, color, font, bar) = (r.f32()?, r.u32()?, r.u8()?, r.u8()?);
            number += 1;
            Some(TextLine { page, number: number - 1, text, corners, size, color, look: LineLook::of(font), bar: BARS.get(bar as usize).copied()? })
        };
        Reader(&record).list(line).ok_or(Error::Internal)
    }

    /// Has a line say `text` instead, in every clone of this document. New letters look like those they replace, what follows on the line
    /// moves along, and everything else on the page stays where it is: a line that gets longer is not broken. [`Document::undo_annotation`] takes
    /// it back, and [`Document::save`] writes it. The file must permit changes; see [`Document::permissions`].
    ///
    /// Fonts in a PDF often have only the letters that the document used. When one that `text` needs is missing, nothing changes, and
    /// [`LineChange::Lacks`] names all that are. [`Error::Unsupported`] says that the line cannot change, that it says something else by now, or
    /// that new letters are of a script like Arabic or Devanagari, whose letters join.
    pub fn change_line(&self, line: &TextLine, text: &str) -> Result<LineChange, Error> { self.line_says(line, text, ffi::pdfr_change_line) }

    /// Like [`Document::change_line`], but the words after it flow: what no longer fits goes on to the next line of the paragraph, and what fits
    /// again comes back. When the paragraph takes another line, the text below it moves down, up to a wide gap. [`LineChange::NoRoom`] says that
    /// this would put it over something or off the page.
    ///
    /// A paragraph is lines of one size and spacing that are broken at a common edge. Lists, centered lines and lines by themselves
    /// change as with `change_line`. Lines and boxes drawn around words stay where they are, and so do links and annotations.
    pub fn flow_line(&self, line: &TextLine, text: &str) -> Result<LineChange, Error> { self.line_says(line, text, ffi::pdfr_flow_line) }

    fn line_says(&self, line: &TextLine, text: &str, call: Says) -> Result<LineChange, Error> {
        let mut edits = self.0.edits.lock().unwrap_or_else(|e| e.into_inner());
        let (page, number) = (line.page as u64, line.number as u64);
        let (was, new): (Box<str>, Box<str>) = (line.text.as_str().into(), text.into());
        // SAFETY: the document's bytes and both texts are valid for the call and read-only.
        let edit = Edit::made(move |h, p, n| unsafe { call(h, p, n, page, number, was.as_ptr(), was.len(), new.as_ptr(), new.len()) });
        let (p, n) = (self.0.bytes.as_ptr(), self.0.bytes.len());
        let mut lacks = Vec::new();
        let mut no_room = false;
        let done = self.0.with_handle_at(&edits, 1, |h| {
            let len = self.0.put(h, &edit);
            no_room = len == NO_ROOM;
            if no_room { return NOT_DONE; }
            if len <= 0 { return len; }
            lacks = vec![0u8; len as usize];
            // SAFETY: `lacks` is exclusively borrowed and sized as asked.
            unsafe { ffi::pdfr_copy(h, p, n, lacks.as_mut_ptr(), lacks.len()) };
            // The handle has not made the change.
            NOT_DONE
        });
        if !lacks.is_empty() { return Ok(LineChange::Lacks(String::from_utf8(lacks).map_err(|_| Error::Internal)?)); }
        if no_room { return Ok(LineChange::NoRoom); }
        done?;
        Arc::make_mut(&mut edits).push(edit);
        Ok(LineChange::Done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines in Helvetica, which the file does not have, so the system's stand-in counts.
    fn lines() -> Document {
        Document::open(crate::tests::one_page("BT /F 12 Tf 10 50 Td (Total: 41) Tj 0 -20 Td (Next) Tj ET 1 0 0 rg 0 0 5 5 re f")).unwrap()
    }

    #[test]
    fn a_line_changes_in_every_clone_and_in_the_saved_file() {
        let (doc, other) = (lines(), lines().clone());
        let found = doc.lines(0).unwrap();
        assert_eq!(found.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["Total: 41", "Next"]);
        assert_eq!((found[0].bar, found[0].size, found[0].corners[0].0), (None, 12.0, 10.0));
        let clone = doc.clone();
        assert_eq!(doc.change_line(&found[0], "Total: 42"), Ok(LineChange::Done));
        assert!(clone.text(0).unwrap().text.starts_with("Total: 42"));
        assert!(other.text(0).unwrap().text.starts_with("Total: 41"));
        // The line it was asked for is not there any more.
        assert_eq!(doc.change_line(&found[0], "Total: 43"), Err(Error::Unsupported));
        let saved = Document::open(doc.save().unwrap()).unwrap();
        assert!(saved.text(0).unwrap().text.starts_with("Total: 42"));
        assert_eq!((doc.undo_annotation(), doc.can_undo()), (Ok(Some(0)), Ok((false, true))));
        assert_eq!(doc.lines(0).unwrap(), found);
    }

    #[test]
    fn words_go_on_to_the_next_line() {
        let doc = Document::open(crate::tests::one_page("BT /F 5 Tf 10 50 Td (some words here) Tj 0 -6 Td (and more of) Tj 0 -6 Td (them) Tj ET")).unwrap();
        let said = |doc: &Document| doc.lines(0).unwrap().into_iter().map(|l| l.text).collect::<Vec<_>>();
        let found = doc.lines(0).unwrap();
        assert_eq!(doc.flow_line(&found[0], "some more words here"), Ok(LineChange::Done));
        assert_eq!(said(&doc), ["some more", "words here and", "more of them"]);
        let saved = Document::open(doc.save().unwrap()).unwrap();
        assert_eq!(said(&saved), said(&doc));
        // The page is 100 points high.
        let long = doc.lines(0).unwrap();
        assert_eq!(doc.flow_line(&long[0], &"some words ".repeat(20)), Ok(LineChange::NoRoom));
        assert_eq!((doc.undo_annotation(), said(&doc)), (Ok(Some(0)), vec!["some words here".into(), "and more of".into(), "them".into()]));
    }

    #[test]
    fn letters_without_a_code_are_named() {
        let doc = lines();
        let found = doc.lines(0).unwrap();
        assert_eq!(doc.change_line(&found[1], "N\u{416}xt \u{4e00}\u{416}"), Ok(LineChange::Lacks("\u{416}\u{4e00}".into())));
        assert_eq!((doc.can_undo(), doc.lines(0).unwrap()), (Ok((false, false)), found));
    }
}
