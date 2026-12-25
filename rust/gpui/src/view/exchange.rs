//! Comments as a file of their own (XFDF), to give to others and to bring theirs in.

use std::{path::PathBuf, sync::Mutex};

use super::*;

impl PdfView {
    /// Whether the document lets its reader add comments.
    pub fn can_comment(&self) -> bool { self.document().is_some() && self.rights.annotate }

    /// Hands the host the comments of all pages as an XFDF file, with [`PdfEvent::CommentsTaken`].
    pub fn take_comments(&mut self, cx: &mut Context<Self>) {
        let file = Arc::new(Mutex::new(None));
        let tell = file.clone();
        // In line with the edits, so that it has those still on their way.
        let write = move |doc: &Document| { *tell.lock().unwrap_or_else(|e| e.into_inner()) = Some(doc.export_comments("")?); Ok(Vec::new()) };
        self.edit_marks_then(cx, write, move |_, done, cx| {
            let file = file.lock().unwrap_or_else(|e| e.into_inner()).take();
            cx.emit(match (file, done) {
                (Some(file), _) => PdfEvent::CommentsTaken { xfdf: file.xfdf.into(), count: file.count, left_out: file.left_out },
                (None, done) => PdfEvent::NotAnnotated(done.err().unwrap_or(Error::Internal)),
            });
        });
    }

    /// Adds the comments of an XFDF file to those that are there, and tells the host with [`PdfEvent::CommentsAdded`].
    pub fn add_comments(&mut self, xfdf: Vec<u8>, cx: &mut Context<Self>) { self.add_comments_with(move || Some(xfdf), cx); }

    fn add_comments_with(&mut self, file: impl FnOnce() -> Option<Vec<u8>> + Send + 'static, cx: &mut Context<Self>) {
        if !self.can_comment() { return; }
        let added = Arc::new(Mutex::new(None));
        let tell = added.clone();
        let add = move |doc: &Document| {
            let added = doc.import_comments(&file().ok_or(Error::Unreadable)?)?;
            let touched = added.pages.iter().map(|&page| (page, None)).collect();
            *tell.lock().unwrap_or_else(|e| e.into_inner()) = Some(added);
            Ok(touched)
        };
        self.edit_marks_then(cx, add, move |_, done, cx| {
            let added = added.lock().unwrap_or_else(|e| e.into_inner()).take();
            let Some(added) = added else { return cx.emit(PdfEvent::NotAnnotated(done.err().unwrap_or(Error::Internal))) };
            if added.count > 0 { cx.emit(PdfEvent::Edited); }
            cx.emit(PdfEvent::CommentsAdded { count: added.count, left_out: added.left_out });
        });
    }

    /// Asks the reader for an XFDF file with the system's own window and adds its comments.
    pub fn ask_for_comments(&mut self, cx: &mut Context<Self>) {
        if !self.can_comment() { return; }
        let asked = cx.prompt_for_paths(gpui::PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
        let opened = self.opened;
        self.asking = Some(cx.spawn(async move |view, cx| {
            // An error at the first level is a window that went away.
            let Ok(answer) = asked.await else { return };
            let _ = view.update(cx, |view, cx| match answer {
                Ok(Some(paths)) => if let Some(path) = paths.into_iter().next().filter(|_| view.opened == opened) { view.add_comments_of(path, cx) },
                Ok(None) => {}
                Err(e) => cx.emit(PdfEvent::FilesNotAsked(e.to_string().into())),
            });
        }));
    }

    pub(super) fn add_comments_of(&mut self, path: PathBuf, cx: &mut Context<Self>) { self.add_comments_with(move || std::fs::read(path).ok(), cx); }
}
