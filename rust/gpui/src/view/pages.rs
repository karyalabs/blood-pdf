//! Changing pages: choosing, deleting, turning, moving and taking them out, putting other files in, and undoing that. Every change makes a
//! new file in memory, which the view shows in place of the one before. What the host opened stays as it was until the host saves.

use std::{collections::BTreeSet, path::PathBuf};

use blood_pdf::{NewFile, Pick};

use super::*;

/// How many steps can be undone. Each keeps a whole file in memory.
const MOST_UNDONE: usize = 20;

#[derive(Default)]
pub(super) struct Rearranging {
    chosen: BTreeSet<usize>,
    /// Where a range of chosen pages begins.
    anchor: usize,
    past: Vec<Document>,
    future: Vec<Document>,
    /// The new file is being made.
    making: Option<Task<()>>,
    /// Files are being asked for, or read.
    bringing: Option<Task<()>>,
}

/// How a click chooses a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choose {
    /// This one and no other.
    Only,
    /// This one as well, or no longer.
    Also,
    /// All from the one clicked before.
    Through,
}

/// Every page of `count` in its new order when `moved` go in front of page `before`, which may be `count`.
fn moved_order(count: usize, moved: &BTreeSet<usize>, before: usize) -> Vec<usize> {
    let left = |range: Range<usize>| range.filter(|p| !moved.contains(p));
    let there = moved.iter().copied().filter(|p| *p < count);
    left(0..before.min(count)).chain(there).chain(left(before.min(count)..count)).collect()
}

impl PdfView {
    /// Whether the document lets its reader change the pages, and there is one.
    pub fn can_change_pages(&self) -> bool { self.document().is_some() && (self.rights.assemble || self.rights.change) }

    /// The pages chosen in the sidebar, in order.
    pub fn chosen_pages(&self) -> Vec<usize> { self.rearranging.chosen.iter().copied().collect() }

    pub fn is_chosen(&self, page: usize) -> bool { self.rearranging.chosen.contains(&page) }

    pub fn choose_page(&mut self, page: usize, how: Choose, cx: &mut Context<Self>) {
        if page >= self.page_count() { return; }
        let r = &mut self.rearranging;
        match how {
            Choose::Only => r.chosen = BTreeSet::from([page]),
            Choose::Also => if !r.chosen.remove(&page) { r.chosen.insert(page); },
            Choose::Through => r.chosen = (r.anchor.min(page)..=r.anchor.max(page)).collect(),
        }
        if how != Choose::Through { r.anchor = page; }
        cx.notify();
    }

    pub fn choose_all_pages(&mut self, cx: &mut Context<Self>) {
        self.rearranging.chosen = (0..self.page_count()).collect();
        cx.notify();
    }

    /// Deletes pages. The last one stays, since a PDF needs one.
    pub fn delete_pages(&mut self, pages: &[usize], window: &mut Window, cx: &mut Context<Self>) {
        let left: Vec<usize> = (0..self.page_count()).filter(|p| !pages.contains(p)).collect();
        if left.is_empty() || left.len() == self.page_count() { return; }
        let next = left.iter().position(|p| pages.iter().all(|gone| p > gone)).unwrap_or(left.len() - 1);
        self.rearrange(move |doc| NewFile::new().pages(doc, left), BTreeSet::from([next]), next, window, cx);
    }

    /// Turns pages by quarters clockwise in the file itself, where [`PdfView::turn`] only turns how they show.
    pub fn turn_pages(&mut self, pages: &[usize], quarters: i32, window: &mut Window, cx: &mut Context<Self>) {
        let turns = quarters.rem_euclid(4) as u8;
        let chosen: BTreeSet<usize> = pages.iter().copied().filter(|p| *p < self.page_count()).collect();
        if turns == 0 || chosen.is_empty() { return; }
        let turned = chosen.clone();
        let make = move |doc: &Document| NewFile::new().pages(doc, (0..doc.page_count()).map(|page| Pick { page, turns: if turned.contains(&page) { turns } else { 0 } }));
        self.rearrange(make, chosen, self.current_page(), window, cx);
    }

    /// Moves pages in front of page `before`, or to the end when it is the number of pages.
    pub fn move_pages(&mut self, pages: &[usize], before: usize, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.page_count();
        let order = moved_order(count, &pages.iter().copied().collect(), before);
        if order.iter().copied().eq(0..count) { return; }
        let chosen: BTreeSet<usize> = order.iter().enumerate().filter(|(_, p)| pages.contains(p)).map(|(i, _)| i).collect();
        let first = chosen.first().copied().unwrap_or(0);
        self.rearrange(move |doc| NewFile::new().pages(doc, order), chosen, first, window, cx);
    }

    /// Puts all pages of `other` in front of page `before`, with its outline, fields and attachments.
    pub fn insert_document(&mut self, other: Document, before: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.insert_documents(vec![other], before, window, cx);
    }

    /// Like [`PdfView::insert_document`], for several, one after another. It is one step to undo.
    pub fn insert_documents(&mut self, others: Vec<Document>, before: usize, window: &mut Window, cx: &mut Context<Self>) {
        if others.is_empty() { return; }
        let before = before.min(self.page_count());
        let make = move |doc: &Document| others.iter().fold(NewFile::new().pages(doc, 0..before), NewFile::all).pages(doc, before..doc.page_count());
        self.rearrange(make, BTreeSet::new(), before, window, cx);
    }

    /// Reads PDFs and puts their pages in front of page `before`. When one cannot be opened, nothing changes.
    pub fn insert_files(&mut self, paths: Vec<PathBuf>, before: usize, window: &mut Window, cx: &mut Context<Self>) {
        let read = |path: PathBuf| std::fs::read(path).map_err(|_| Error::Unreadable).and_then(Document::open);
        self.bring_in(paths, read, move |view, files, window, cx| view.insert_documents(files, before, window, cx), window, cx);
    }

    /// Attaches files under the names they have. It is one step to undo.
    pub fn attach_files(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let read = |path: PathBuf| {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            std::fs::read(path).map(|body| (name, body)).map_err(|_| Error::Unreadable)
        };
        let attach = |view: &mut Self, files: Vec<(String, Vec<u8>)>, window: &mut Window, cx: &mut Context<Self>| {
            let make = move |doc: &Document| files.into_iter().fold(NewFile::new().all(doc), |new, (name, body)| new.attach(&name, "", "", body));
            view.rearrange(make, BTreeSet::new(), view.current_page(), window, cx);
        };
        self.bring_in(paths, read, attach, window, cx);
    }

    /// Reads files on another thread and hands them to `then`.
    fn bring_in<T: Send + 'static>(
        &mut self, paths: Vec<PathBuf>, read: impl Fn(PathBuf) -> Result<T, Error> + Send + 'static,
        then: impl FnOnce(&mut Self, Vec<T>, &mut Window, &mut Context<Self>) + 'static, window: &mut Window, cx: &mut Context<Self>,
    ) {
        if paths.is_empty() || !self.can_change_pages() { return; }
        let files = self.workers.run_untimed(move || paths.into_iter().map(read).collect::<Result<Vec<T>, Error>>());
        self.rearranging.bringing = Some(cx.spawn_in(window, async move |view, cx| {
            let files = files.await.unwrap_or(Err(Error::Internal));
            let _ = view.update_in(cx, |view, window, cx| match files {
                Ok(files) => then(view, files, window, cx),
                Err(e) => cx.emit(PdfEvent::PagesNotChanged(e)),
            });
        }));
    }

    /// Where new pages go: behind the last chosen one, or behind the one that shows.
    pub fn insertion_point(&self) -> usize { self.rearranging.chosen.last().copied().unwrap_or_else(|| self.current_page()) + 1 }

    /// Asks the reader for PDFs with the system's own window and puts their pages at [`PdfView::insertion_point`].
    pub fn ask_to_insert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.insertion_point();
        self.ask_for_files(move |view, paths, window, cx| view.insert_files(paths, before, window, cx), window, cx);
    }

    /// Asks the reader for files with the system's own window and attaches them.
    pub fn ask_to_attach(&mut self, window: &mut Window, cx: &mut Context<Self>) { self.ask_for_files(Self::attach_files, window, cx); }

    fn ask_for_files(
        &mut self, then: impl FnOnce(&mut Self, Vec<PathBuf>, &mut Window, &mut Context<Self>) + 'static, window: &mut Window, cx: &mut Context<Self>,
    ) {
        if !self.can_change_pages() { return; }
        let asked = cx.prompt_for_paths(gpui::PathPromptOptions { files: true, directories: false, multiple: true, prompt: None });
        self.rearranging.bringing = Some(cx.spawn_in(window, async move |view, cx| {
            // An error at the first level is a window that went away.
            let Ok(answer) = asked.await else { return };
            let _ = view.update_in(cx, |view, window, cx| match answer {
                Ok(Some(paths)) => then(view, paths, window, cx),
                Ok(None) => {}
                Err(e) => cx.emit(PdfEvent::FilesNotAsked(e.to_string().into())),
            });
        }));
    }

    /// Puts an empty page in front of page `before`, as large as the one it follows.
    pub fn insert_blank_page(&mut self, before: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.page_count() == 0 { return; }
        let before = before.min(self.page_count());
        let beside = before.saturating_sub(1);
        let make = move |doc: &Document| {
            let (width, height) = doc.page_size(beside).unwrap_or((612.0, 792.0));
            NewFile::new().pages(doc, 0..before).blank(width, height).pages(doc, before..doc.page_count())
        };
        self.rearrange(make, BTreeSet::from([before]), before, window, cx);
    }

    /// A file of these pages alone, in this order. The document stays as it is.
    pub fn extract_pages(&mut self, pages: Vec<usize>, window: &mut Window, cx: &mut Context<Self>) -> Task<Result<Vec<u8>, Error>> {
        if !self.can_change_pages() { return Task::ready(Err(Error::Unsupported)); }
        self.write_file(move |doc| NewFile::new().pages(doc, pages).save(), window, cx)
    }

    /// Hands the host a file of the chosen pages, with [`PdfEvent::PagesTaken`].
    pub fn take_pages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pages = self.chosen_pages();
        if pages.is_empty() { return; }
        let file = self.extract_pages(pages, window, cx);
        self.taking = cx.spawn(async move |view, cx| {
            let event = match file.await { Ok(bytes) => PdfEvent::PagesTaken(bytes.into()), Err(e) => PdfEvent::PagesNotChanged(e) };
            let _ = view.update(cx, |_, cx| cx.emit(event));
        });
    }

    pub fn can_undo_pages(&self) -> bool { !self.rearranging.past.is_empty() }

    pub fn can_redo_pages(&self) -> bool { !self.rearranging.future.is_empty() }

    /// Takes the last change of the pages back. What was filled in since then goes with it.
    pub fn undo_pages(&mut self, cx: &mut Context<Self>) { self.step_pages(true, cx); }

    pub fn redo_pages(&mut self, cx: &mut Context<Self>) { self.step_pages(false, cx); }

    fn step_pages(&mut self, back: bool, cx: &mut Context<Self>) {
        if self.rearranging.making.is_some() { return; }
        let Some(now) = self.document().cloned() else { return };
        let r = &mut self.rearranging;
        let (from, to) = if back { (&mut r.past, &mut r.future) } else { (&mut r.future, &mut r.past) };
        let Some(doc) = from.pop() else { return };
        to.push(now);
        let page = self.current_page();
        self.put_in(async move { Ok(doc) }, BTreeSet::new(), page, false, cx);
    }

    /// Shows the file that `make` makes of the document, which can be undone.
    pub(super) fn rearrange(
        &mut self, make: impl FnOnce(&Document) -> NewFile + Send + 'static, chosen: BTreeSet<usize>, page: usize, window: &mut Window, cx: &mut Context<Self>,
    ) {
        if !self.can_change_pages() || self.rearranging.making.is_some() { return; }
        let Some(doc) = self.document().cloned() else { return };
        let file = self.write_file(move |doc| make(doc).save(), window, cx);
        self.put_in(async move { doc.reopen(file.await?) }, chosen, page, true, cx);
    }

    /// Shows the document that `new` comes to in place of this one, at the same size. `step` is a change to be undone.
    fn put_in(
        &mut self, new: impl std::future::Future<Output = Result<Document, Error>> + 'static, chosen: BTreeSet<usize>, page: usize, step: bool,
        cx: &mut Context<Self>,
    ) {
        self.rearranging.making = Some(cx.spawn(async move |view, cx| {
            let new = match new.await {
                Ok(doc) => {
                    let Ok(read) = view.update(cx, |view, _| view.workers.run_untimed(move || Opened::read(doc))) else { return };
                    read.await.map_err(|_| Error::Internal)
                }
                Err(e) => Err(e),
            };
            let _ = view.update(cx, |view, cx| {
                view.rearranging.making = None;
                match new {
                    Ok(new) => view.replace(new, chosen, page, step, cx),
                    Err(e) => cx.emit(PdfEvent::PagesNotChanged(e)),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn replace(&mut self, new: Opened, chosen: BTreeSet<usize>, page: usize, step: bool, cx: &mut Context<Self>) {
        let place = self.place();
        let mut r = std::mem::take(&mut self.rearranging);
        if step {
            r.past.extend(self.document().cloned());
            if r.past.len() > MOST_UNDONE { r.past.remove(0); }
            r.future.clear();
        }
        r.chosen = chosen;
        self.take_in(new);
        self.rearranging = r;
        // Not to where the file would begin.
        self.start = None;
        let page = page.min(self.page_count().saturating_sub(1));
        self.returning = place.map(|p| if p.page == page { p } else { PdfPlace { page, x: 0.0, y: 0.0, ..p } });
        self.form.set_edited();
        if self.finding { self.search(cx); }
        cx.emit(PdfEvent::PagesChanged);
    }

    /// The files the document carries.
    pub fn attachments(&self) -> &[Attachment] { &self.attachments }

    /// The bytes of attachment `index`, read on another thread.
    pub fn attachment(&self, index: usize, cx: &mut Context<Self>) -> Task<Result<Vec<u8>, Error>> {
        let Some(doc) = self.document().cloned() else { return Task::ready(Err(Error::Unreadable)) };
        let file = self.workers.run_untimed(move || doc.attachment(index));
        cx.foreground_executor().spawn(async move { file.await.unwrap_or(Err(Error::Internal)) })
    }

    /// Hands the host the bytes of attachment `index`, with [`PdfEvent::AttachmentTaken`].
    pub fn take_attachment(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(name) = self.attachments.get(index).map(|a| a.name.clone()) else { return };
        let file = self.attachment(index, cx);
        self.taking = cx.spawn(async move |view, cx| {
            let event = match file.await { Ok(bytes) => PdfEvent::AttachmentTaken { name, bytes: bytes.into() }, Err(e) => PdfEvent::AttachmentNotTaken(e) };
            let _ = view.update(cx, |_, cx| cx.emit(event));
        });
    }

    /// Attaches a file. `mime` may be empty.
    pub fn attach(&mut self, name: String, mime: String, body: Vec<u8>, window: &mut Window, cx: &mut Context<Self>) {
        self.rearrange(move |doc| NewFile::new().all(doc).attach(&name, &mime, "", body), BTreeSet::new(), self.current_page(), window, cx);
    }

    /// Takes attachment `index` out.
    pub fn remove_attachment(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.attachments.len() { return; }
        self.rearrange(move |doc| NewFile::new().all(doc).without_attachment(doc, index), BTreeSet::new(), self.current_page(), window, cx);
    }
}

#[test]
fn pages_move_together() {
    let order = |moved: &[usize], before| moved_order(5, &moved.iter().copied().collect(), before);
    assert_eq!(order(&[0], 5), [1, 2, 3, 4, 0]);
    assert_eq!(order(&[4, 1], 0), [1, 4, 0, 2, 3]);
    // Onto one of their own they gather there.
    assert_eq!(order(&[1, 3], 3), [0, 2, 1, 3, 4]);
    assert_eq!(order(&[2], 2), [0, 1, 2, 3, 4]);
}
