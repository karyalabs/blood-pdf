//! What a host can take over or set: the view's words, its search and password boxes, and how long a file may take.

use super::*;

/// The words the view shows, English unless the host sets others. `{…}` stands for what is put in there.
#[derive(Debug, Clone, PartialEq)]
pub struct PdfWords {
    /// In the empty search box.
    pub find: SharedString,
    pub searching: SharedString,
    pub no_matches: SharedString,
    /// Which match shows: `{at}` and `{count}`. A `+` follows the count while there may be more.
    pub matches: SharedString,
    pub whole_words: SharedString,
    /// The switch that makes accents count in a search.
    pub accents: SharedString,
    /// What the measuring tool found, and the units of a page without a scale.
    pub distance: SharedString,
    pub perimeter: SharedString,
    pub area: SharedString,
    pub millimeters: SharedString,
    pub square_millimeters: SharedString,
    /// What a screen reader calls the search bar's buttons that only show a sign.
    pub previous_match: SharedString,
    pub next_match: SharedString,
    pub match_case: SharedString,
    pub close_search: SharedString,
    /// What a screen reader calls a figure without a description, and a field that has to be filled in.
    pub figure: SharedString,
    pub required: SharedString,
    /// In the empty password box.
    pub password: SharedString,
    pub locked: SharedString,
    pub wrong_password: SharedString,
    /// On the button that tries the password.
    pub unlock: SharedString,
    pub opening: SharedString,
    pub no_pages: SharedString,
    pub unreadable: SharedString,
    pub unsupported: SharedString,
    pub too_large: SharedString,
    pub too_slow: SharedString,
    /// The view itself failed.
    pub internal: SharedString,
    /// Over a page that cannot be drawn.
    pub bad_page: SharedString,
    /// Names of the sidebar's lists.
    pub pages: SharedString,
    pub outline: SharedString,
    pub layers: SharedString,
    pub results: SharedString,
    pub attachments: SharedString,
    /// What a screen reader calls the buttons over the list of pages.
    pub turn_pages: SharedString,
    pub delete_pages: SharedString,
    pub take_pages: SharedString,
    pub insert_file: SharedString,
    pub insert_blank: SharedString,
    pub attach_file: SharedString,
    /// What a screen reader calls the sign that takes an attached file out.
    pub remove_attachment: SharedString,
    pub undo: SharedString,
    pub redo: SharedString,
    /// Where a link or a search result leads: `{page}`.
    pub to_page: SharedString,
    /// A link to an `{address}` that the view does not follow.
    pub not_opened: SharedString,
    /// A link into another file: `{path}`.
    pub other_file: SharedString,
    pub print: PrintWords,
    pub marks: MarkWords,
    pub about: AboutWords,
    pub redact: RedactWords,
    pub lines: LineWords,
    pub pictures: PictureWords,
    pub scans: ScanWords,
    pub aloud: AloudWords,
    pub handwriting: HandwritingWords,
    pub page_lines: PageLineWords,
}

impl Default for PdfWords {
    fn default() -> Self {
        Self {
            find: "Find".into(),
            searching: "Searching".into(),
            no_matches: "No matches".into(),
            matches: "{at} of {count}".into(),
            whole_words: "Whole words".into(),
            accents: "Accents".into(),
            distance: "Distance".into(),
            perimeter: "Perimeter".into(),
            area: "Area".into(),
            millimeters: "mm".into(),
            square_millimeters: "mm²".into(),
            previous_match: "Previous match".into(),
            next_match: "Next match".into(),
            match_case: "Match case".into(),
            close_search: "Close the search bar".into(),
            figure: "Figure".into(),
            required: "Required".into(),
            password: "Password".into(),
            locked: "This file is locked. Type its password to open it.".into(),
            wrong_password: "That password does not open it.".into(),
            unlock: "Open".into(),
            opening: "Opening".into(),
            no_pages: "This document has no pages.".into(),
            unreadable: "This file is not a PDF that can be read.".into(),
            unsupported: "This file needs a PDF feature that is not supported.".into(),
            too_large: "This file is too large to show.".into(),
            too_slow: "This file takes too long to show.".into(),
            internal: "This file cannot be shown.".into(),
            bad_page: "This page cannot be drawn.".into(),
            pages: "Pages".into(),
            outline: "Outline".into(),
            layers: "Layers".into(),
            results: "Results".into(),
            attachments: "Files".into(),
            turn_pages: "Turn".into(),
            delete_pages: "Delete".into(),
            take_pages: "Extract".into(),
            insert_file: "Insert file".into(),
            insert_blank: "Empty page".into(),
            attach_file: "Attach".into(),
            remove_attachment: "Remove this file".into(),
            undo: "Undo".into(),
            redo: "Redo".into(),
            to_page: "Page {page}".into(),
            not_opened: "Not opened from here: {address}".into(),
            other_file: "In another file: {path}".into(),
            print: PrintWords::default(),
            marks: MarkWords::default(),
            about: AboutWords::default(),
            redact: RedactWords::default(),
            lines: LineWords::default(),
            pictures: PictureWords::default(),
            scans: ScanWords::default(),
            aloud: AloudWords::default(),
            handwriting: HandwritingWords::default(),
            page_lines: PageLineWords::default(),
        }
    }
}

impl PdfWords {
    pub(super) fn failure(&self, e: Error) -> SharedString {
        match e {
            Error::Unreadable | Error::NoSuchPage => &self.unreadable,
            Error::Unsupported => &self.unsupported,
            Error::Locked => &self.locked,
            Error::TooLarge => &self.too_large,
            Error::Internal => &self.internal,
        }
        .clone()
    }

    pub(crate) fn page(&self, name: &str) -> String { self.to_page.replace("{page}", name) }
}

/// How long files may take, and what looks after it.
#[derive(Default)]
pub(super) struct Patience {
    limit: Option<Duration>,
    /// Looks at the jobs from time to time while there are any.
    watch: Option<Task<()>>,
}

impl PdfView {
    /// Sets the words the view shows, for another language.
    pub fn set_words(&mut self, words: PdfWords, cx: &mut Context<Self>) {
        self.query.update(cx, |input, cx| input.set_placeholder(words.find.clone(), cx));
        self.password.update(cx, |input, cx| input.set_placeholder(words.password.clone(), cx));
        self.words = words;
        cx.notify();
    }

    pub fn words(&self) -> &PdfWords { &self.words }

    /// With `true` the host draws the search and password boxes and says why a file does not show, all with controls of its own.
    /// It passes on what is typed with [`PdfView::search_for`] and [`PdfView::unlock`], and the view leaves [`actions::Find`] to it.
    pub fn set_host_controls(&mut self, host: bool, cx: &mut Context<Self>) {
        self.host_controls = host;
        cx.notify();
    }

    /// With `true` nothing in the document can be changed: its fields take nothing, and pages, annotations, words and pictures stay as they
    /// are. For a host that has no way to save it. Set it before anything is edited.
    pub fn set_read_only(&mut self, on: bool, cx: &mut Context<Self>) {
        if on == self.read_only { return; }
        self.read_only = on;
        self.rights_changed(cx);
    }

    /// With `true` the reader fills in fields and changes nothing else: pages, annotations, words and pictures stay as they are. For a host
    /// that shows documents and saves a copy of a form with [`PdfView::save`]. [`PdfView::set_read_only`] wins over it.
    pub fn set_fill_in_only(&mut self, on: bool, cx: &mut Context<Self>) {
        if on == self.fill_in_only { return; }
        self.fill_in_only = on;
        self.rights_changed(cx);
    }

    fn rights_changed(&mut self, cx: &mut Context<Self>) {
        // What the document itself allows is asked again when one comes back from this.
        if let State::Open(doc) = &self.state { self.rights = doc.permissions().unwrap_or(Permissions::ALL); }
        self.hold_rights();
        self.refresh(cx);
    }

    pub fn read_only(&self) -> bool { self.read_only }

    /// Takes the rights to change something away from a document that is only to be read.
    pub(super) fn hold_rights(&mut self) {
        if self.held() { self.rights = Permissions { change: false, annotate: false, assemble: false, ..self.rights }; }
        if self.read_only { self.rights.fill_in = false; }
    }

    /// Whether the host keeps annotations, pages, words and pictures as they are.
    pub(super) fn held(&self) -> bool { self.read_only || self.fill_in_only }

    /// How far the search is, in words; empty without one.
    pub fn search_summary(&self) -> String { if self.finding { self.finder.summary(&self.words) } else { String::new() } }

    /// Why no pages show, in words, or that they are on their way. `None` once they do.
    pub fn notice(&self) -> Option<SharedString> {
        match self.state {
            State::Open(_) if self.page_count() == 0 => Some(self.words.no_pages.clone()),
            State::Open(_) => None,
            State::Opening => Some(self.words.opening.clone()),
            State::Locked => Some(self.words.locked.clone()),
            State::TooSlow => Some(self.words.too_slow.clone()),
            State::Failed(e) => Some(self.words.failure(e)),
        }
    }

    /// Whether the document waits for its password.
    pub fn is_locked(&self) -> bool { matches!(self.state, State::Locked) }

    /// Whether the last password did not open the document.
    pub fn is_password_wrong(&self) -> bool { self.wrong_password }

    /// Tries `password` on a locked document.
    pub fn unlock(&mut self, password: &str, cx: &mut Context<Self>) {
        self.password.update(cx, |input, cx| input.set_text(password, cx));
        self.try_password(cx);
    }

    /// Gives a file up when opening it, or drawing or reading a page of it, takes longer than `limit`: some files are made to keep a
    /// reader busy for ever. The view then drops the document and tells of [`PdfEvent::TooSlow`]. There is no limit at first.
    ///
    /// A thread cannot be stopped from outside, so the one that is stuck stays until the engine is done; it no longer holds up
    /// the view. A document with something filled in is not dropped, so that nothing typed is lost.
    pub fn set_time_limit(&mut self, limit: Option<Duration>, cx: &mut Context<Self>) {
        self.patience.limit = limit;
        self.patience.watch = None;
        self.keep_watch(cx);
    }

    /// Looks after the jobs that are out, until there are none.
    pub(super) fn keep_watch(&mut self, cx: &mut Context<Self>) {
        let Some(limit) = self.patience.limit else { return };
        if self.patience.watch.is_some() || !self.workers.busy() { return; }
        let pause = (limit / 8).clamp(Duration::from_millis(10), Duration::from_millis(500));
        self.patience.watch = Some(cx.spawn(async move |view, cx| loop {
            cx.background_executor().timer(pause).await;
            let Ok(true) = view.update(cx, |view, cx| {
                let on = view.workers.busy() && !view.give_up(limit, cx);
                // This very task, which is about to end.
                if !on { if let Some(watch) = view.patience.watch.take() { watch.detach(); } }
                on
            }) else { return };
        }));
    }

    /// Drops a document that has kept a thread for longer than `limit`. Returns whether it did.
    pub(super) fn give_up(&mut self, limit: Duration, cx: &mut Context<Self>) -> bool {
        if self.is_edited() || self.in_field() || self.writing() || self.editing_line() || self.workers.longest().is_none_or(|t| t <= limit) { return false; }
        self.workers = Workers::new(threads());
        self.opening = Task::ready(());
        self.clear();
        self.layout = Layout::new(Vec::new());
        self.state = State::TooSlow;
        cx.emit(PdfEvent::TooSlow);
        cx.notify();
        true
    }
}
