//! Text in scanned pages. Pages that come into view, or that are to be read aloud, are read when they turn out to be scans, one after another and behind
//! everything else; the others only when the reader asks for all of them. What is found then counts as text of the page everywhere.

use std::{collections::{HashSet, VecDeque}, sync::atomic::{AtomicBool, Ordering}};

use blood_pdf::{NewFile, ScanError, ScanReader};

use crate::voices::own_language;

use super::*;

/// The words around reading scans.
#[derive(Debug, Clone, PartialEq)]
pub struct ScanWords {
    /// In the search bar, once pages were searched that are scans and not read: a button that reads them.
    pub read: SharedString,
    /// `{at}` and `{count}`.
    pub reading: SharedString,
    pub stop: SharedString,
    /// There is none to read.
    pub none: SharedString,
    /// The system has nothing that reads them.
    pub no_reader: SharedString,
    /// Some could not be read: `{count}`.
    pub failed: SharedString,
    /// In the search bar, once all are read: a button that puts their text into the document.
    pub keep: SharedString,
}

impl Default for ScanWords {
    fn default() -> Self {
        let no_reader = if cfg!(target_os = "linux") { "To read scanned pages, install Tesseract" } else { "This system has nothing that reads scanned pages" };
        Self {
            read: "Read scanned pages".into(),
            reading: "Reading scanned page {at} of {count}".into(),
            stop: "Stop".into(),
            none: "There are no scanned pages left to read".into(),
            no_reader: no_reader.into(),
            failed: "Scanned pages that could not be read: {count}".into(),
            keep: "Add their text to the file".into(),
        }
    }
}

/// What came of a page.
enum Outcome {
    NoScan,
    /// The page's text now, and whether some of it was found.
    Read(Arc<str>, bool),
    Not(ScanError),
}

pub(super) struct Scanning {
    reader: Option<Arc<dyn ScanReader>>,
    /// Reads what comes into view without being asked.
    alone: bool,
    /// The system has nothing that reads, so only asking tries again.
    missing: bool,
    /// Threads of its own: a page takes seconds, and others are to be drawn meanwhile.
    workers: Workers,
    /// The page a thread is at, and what tells it to stop.
    at: Option<(usize, Arc<AtomicBool>)>,
    /// Which pages are scans, as far as somebody looked.
    known: HashMap<usize, bool>,
    failed: HashSet<usize>,
    /// The reader asked for all: they are being looked for, or these are left, of so many.
    looking: bool,
    left: VecDeque<usize>,
    all: usize,
    /// A page that reading aloud waits for.
    first: Option<usize>,
    note: Option<SharedString>,
    /// Text was found that the file does not have.
    found: bool,
    /// Counts the pages read, so that a search under way does not bring back the text from before.
    pub(super) read: usize,
    /// The search began anew for a page read, and is not to take the reader anywhere.
    pub(super) calm: bool,
}

impl Default for Scanning {
    fn default() -> Self {
        #[cfg(all(feature = "scans", not(test)))]
        let reader: Option<Arc<dyn ScanReader>> = Some(Arc::new(blood_pdf::SystemReader));
        #[cfg(not(all(feature = "scans", not(test))))]
        let reader = None;
        Self {
            reader, alone: true, missing: false, workers: Workers::new(threads().min(1)), at: None, known: HashMap::new(), failed: HashSet::new(), looking: false, left: VecDeque::new(), all: 0, first: None,
            note: None, found: false, read: 0, calm: false,
        }
    }
}

impl Scanning {
    /// The document is another one.
    pub fn forget(&mut self) {
        self.stop();
        self.known.clear();
        self.failed.clear();
        (self.first, self.note, self.calm, self.found) = (None, None, false, false);
        self.read += 1;
    }

    fn stop(&mut self) {
        if let Some((_, stop)) = self.at.take() { stop.store(true, Ordering::Relaxed); }
        self.left.clear();
        (self.looking, self.all) = (false, 0);
    }

    pub fn found(&mut self, page: usize, scan: bool) { self.known.insert(page, scan); }

    fn asked(&self) -> bool { self.looking || self.all > 0 }
}

impl Drop for Scanning {
    fn drop(&mut self) { self.stop(); }
}

impl PdfView {
    /// Has something else than the system read scans, or nothing at all.
    pub fn set_scan_reader(&mut self, reader: Option<Arc<dyn ScanReader>>, cx: &mut Context<Self>) {
        self.scanning.stop();
        self.scanning.failed.clear();
        (self.scanning.reader, self.scanning.missing) = (reader, false);
        cx.notify();
    }

    /// Whether scans are read by themselves once they come into view, as they are at first. Otherwise only [`PdfView::read_scans`] reads them.
    pub fn set_reads_scans_in_view(&mut self, on: bool, cx: &mut Context<Self>) {
        self.scanning.alone = on;
        cx.notify();
    }

    /// Reads all scanned pages that are not read yet, from the one that shows on. [`PdfEvent::ScanRead`] tells of each.
    pub fn read_scans(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.document().cloned() else { return };
        if self.scanning.asked() { return; }
        self.scanning.note = None;
        if self.scanning.reader.is_none() { return self.say_of_scans(self.words.scans.no_reader.clone(), cx); }
        self.scanning.failed.clear();
        self.scanning.looking = true;
        let (from, count, opened) = (self.current_page(), self.page_count(), self.opened);
        let known = self.scanning.known.clone();
        let look = self.workers.run_untimed(move || {
            let is_one = |p: &usize| !doc.has_scanned_text(*p) && known.get(p).copied().unwrap_or_else(|| doc.is_scan(*p) == Ok(true));
            (from..count).chain(0..from).filter(is_one).collect::<VecDeque<usize>>()
        });
        cx.spawn(async move |view, cx| {
            let found = look.await.unwrap_or_default();
            let _ = view.update(cx, |view, cx| {
                if view.opened != opened || !view.scanning.looking { return; }
                view.scanning.looking = false;
                for &page in &found { view.scanning.found(page, true); }
                if found.is_empty() { return view.say_of_scans(view.words.scans.none.clone(), cx); }
                (view.scanning.all, view.scanning.left) = (found.len(), found);
                view.read_next_scan(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Stops what [`PdfView::read_scans`] began. What was read stays.
    pub fn stop_reading_scans(&mut self, cx: &mut Context<Self>) {
        self.scanning.stop();
        cx.notify();
    }

    /// Whether text was found in scans that the document does not have yet, and it lets its reader change it.
    pub fn can_keep_scanned_text(&self) -> bool { self.scanning.found && self.can_change_pages() }

    /// Puts the text found in scans into the document, so that every program can search and copy it once the host saved. It does not show. Can be undone like a change of the pages.
    pub fn keep_scanned_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_keep_scanned_text() { return; }
        self.rearrange(|doc| NewFile::new().all(doc).scanned_text(doc), Default::default(), self.current_page(), window, cx);
    }

    /// How many of the pages that [`PdfView::read_scans`] reads are done, and how many there are, while it does.
    pub fn scans_read(&self) -> Option<(usize, usize)> { (self.scanning.all > 0).then(|| (self.scanning.all - self.scanning.left.len(), self.scanning.all)) }

    fn say_of_scans(&mut self, note: SharedString, cx: &mut Context<Self>) {
        self.scanning.note = Some(note);
        cx.notify();
    }

    pub(super) fn forget_scan_note(&mut self) { self.scanning.note = None; }

    /// Whether `page` has text to come, or may have. The page is then read next.
    pub(super) fn await_scan(&mut self, page: usize) -> bool {
        let to_come = self.may_read(page);
        if to_come { self.scanning.first = Some(page); }
        to_come
    }

    fn may_read(&self, page: usize) -> bool {
        let s = &self.scanning;
        s.reader.is_some() && s.alone && !s.missing && !s.failed.contains(&page) && s.known.get(&page) != Some(&false) && self.document().is_some_and(|d| !d.has_scanned_text(page))
    }

    /// Begins with the next page, unless one is under way. Called for each frame.
    pub(super) fn read_next_scan(&mut self, cx: &mut Context<Self>) {
        if self.scanning.at.is_some() || self.turning || self.document().is_none() { return; }
        let shown = if self.is_reading() { self.current_page()..self.current_page() + 1 } else { self.layout.visible_pages() };
        let mut shown = shown.take(MAX_PAGES / 2);
        // Pages are drawn first, and passing ones are left alone.
        let quiet = self.drawing.is_empty() && self.resting.is_none();
        let next = self.scanning.first.take().or_else(|| if quiet { shown.find(|&p| self.may_read(p)) } else { None }).or_else(|| self.scanning.left.front().copied());
        let (Some(page), Some(reader), Some(doc)) = (next, self.scanning.reader.clone(), self.document().cloned()) else { return };
        let (stop, opened) = (Arc::new(AtomicBool::new(false)), self.opened);
        self.scanning.at = Some((page, stop.clone()));
        let known = self.scanning.known.get(&page).copied();
        let stopped = stop.clone();
        let job = self.scanning.workers.run_untimed(move || {
            let text = || doc.text(page).map_or("".into(), |t| Arc::<str>::from(t.text));
            if doc.has_scanned_text(page) { return Outcome::Read(text(), true); }
            if !known.unwrap_or_else(|| doc.is_scan(page) == Ok(true)) { return Outcome::NoScan; }
            // The document may say what language it is in.
            let of = |parts: blood_pdf::Structure| parts.parts.into_iter().map(|p| p.lang).find(|l| !l.is_empty());
            let languages: Vec<String> = doc.structure(page).ok().and_then(of).into_iter().chain([own_language().to_string()]).filter(|l| !l.is_empty()).collect();
            let before = text().len();
            match doc.read_scan(page, &*reader, &languages, &stop) {
                Ok(()) => { let now = text(); let more = now.len() > before; Outcome::Read(now, more) }
                Err(e) => Outcome::Not(e),
            }
        });
        cx.spawn(async move |view, cx| {
            let outcome = job.await.unwrap_or(Outcome::Not(ScanError::Page(Error::Internal)));
            let _ = view.update(cx, |view, cx| {
                // Another document, or told to stop. What was read before that counts all the same.
                if view.opened != opened { return; }
                if view.scanning.at.as_ref().is_some_and(|a| Arc::ptr_eq(&a.1, &stopped)) { view.scanning.at = None; }
                view.scan_done(page, outcome, cx);
            });
        })
        .detach();
    }

    fn scan_done(&mut self, page: usize, outcome: Outcome, cx: &mut Context<Self>) {
        let s = &mut self.scanning;
        s.known.insert(page, !matches!(outcome, Outcome::NoScan));
        let mut done = true;
        match outcome {
            Outcome::NoScan => {}
            Outcome::Read(text, found) => {
                s.found |= found;
                s.read += 1;
                s.missing = false;
                self.search_scan(page, text, cx);
                cx.emit(PdfEvent::ScanRead(page));
            }
            // Something changed meanwhile, so it is read again.
            Outcome::Not(ScanError::Stopped) => done = false,
            Outcome::Not(ScanError::NoReader) => {
                let asked = s.asked();
                s.stop();
                s.missing = true;
                if asked { s.note = Some(self.words.scans.no_reader.clone()); }
            }
            Outcome::Not(_) => { s.failed.insert(page); }
        }
        let s = &mut self.scanning;
        if done && s.all > 0 {
            s.left.retain(|&p| p != page);
            if s.left.is_empty() {
                s.all = 0;
                if !s.failed.is_empty() { s.note = Some(self.words.scans.failed.replace("{count}", &s.failed.len().to_string()).into()); }
            }
        }
        if done { self.scan_awaited(page, cx); } else if self.waits_for(page) { self.scanning.first = Some(page); }
        self.read_next_scan(cx);
        cx.notify();
    }

    /// Takes a page's new text into the search.
    fn search_scan(&mut self, page: usize, text: Arc<str>, cx: &mut Context<Self>) {
        let found = self.finding && !find_with(&text, &self.finder.query, self.finder.options).is_empty();
        if let Some(plain) = self.plain.get_mut(page) { *plain = Some(text); }
        // A job still out has the text from before.
        self.searching = false;
        if !found { return; }
        self.scanning.calm = self.finder.current().is_some();
        let (query, options) = (self.finder.query.clone(), self.finder.options);
        self.finder.start(&query, options, self.layout.current(), self.plain.len());
        cx.notify();
    }

    /// What the search bar says of scans.
    pub(super) fn scans_in_search(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let words = &self.words.scans;
        if self.scanning.asked() {
            let line = div().flex().items_center().gap_1().child(self.scan_progress()?);
            return Some(line.child(self.button("stop-scans", words.stop.clone(), cx, |view, _, cx| view.stop_reading_scans(cx))).into_any_element());
        }
        let doc = self.document()?;
        let left = self.scanning.reader.is_some() && self.scanning.known.iter().any(|(&p, &scan)| scan && !self.scanning.failed.contains(&p) && !doc.has_scanned_text(p));
        if left { return Some(self.button("read-scans", words.read.clone(), cx, |view, _, cx| view.read_scans(cx)).into_any_element()); }
        self.can_keep_scanned_text().then(|| self.button("keep-scans", words.keep.clone(), cx, |view, window, cx| view.keep_scanned_text(window, cx)).into_any_element())
    }

    fn scan_progress(&self) -> Option<SharedString> {
        if self.scanning.looking { return Some(self.words.searching.clone()); }
        let (done, all) = self.scans_read()?;
        Some(self.words.scans.reading.replace("{at}", &(done + 1).min(all).to_string()).replace("{count}", &all.to_string()).into())
    }

    /// In the corner of the pages, while the search bar does not say it.
    pub(super) fn scan_hint(&self) -> Option<SharedString> {
        self.scan_progress().filter(|_| !self.finding || self.host_controls).or_else(|| self.scanning.note.clone())
    }
}
