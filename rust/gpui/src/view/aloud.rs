//! Reading aloud, sentence by sentence, with the system's voices or those of the host.

use gpui::AnyElement;

use super::*;
use crate::{sentences::{sentences, Sentence}, voices::{own_language, same_language, Speaker, Speaking, Speech, SystemVoices, Voice}};

/// The words of the bar that shows while the document is read aloud.
#[derive(Debug, Clone, PartialEq)]
pub struct AloudWords {
    pub play: SharedString,
    pub pause: SharedString,
    /// What a screen reader calls the buttons with signs.
    pub previous: SharedString,
    pub next: SharedString,
    pub slower: SharedString,
    pub faster: SharedString,
    pub stop: SharedString,
    pub voice: SharedString,
    /// The voice that nobody chose.
    pub own_voice: SharedString,
    pub looking: SharedString,
    pub no_voices: SharedString,
    pub no_text: SharedString,
    pub failed: SharedString,
}

impl Default for AloudWords {
    fn default() -> Self {
        Self {
            play: "Play".into(),
            pause: "Pause".into(),
            previous: "Previous sentence".into(),
            next: "Next sentence".into(),
            slower: "Slower".into(),
            faster: "Faster".into(),
            stop: "Stop reading aloud".into(),
            voice: "Voice".into(),
            own_voice: "As the system has it".into(),
            looking: "Looking for voices".into(),
            no_voices: "No voices were found on this computer.".into(),
            no_text: "There is no text to read from here on.".into(),
            failed: "Not read aloud: {reason}".into(),
        }
    }
}

const SPEEDS: [f32; 9] = [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];

/// Where on a page to begin.
#[derive(Clone, Copy)]
enum From {
    First,
    Last,
    /// With what shows of the page.
    Sight(Rect),
    /// With what the reader selected.
    Marked(Selection),
}

pub(super) struct Aloud {
    speaker: Arc<dyn Speaker>,
    /// What to do once a scan is read.
    waiting: Option<(u64, usize, From)>,
    /// Whether it was begun; it may be paused.
    on: bool,
    playing: bool,
    page: usize,
    at: usize,
    sentences: Vec<Sentence>,
    saying: Option<Box<dyn Speaking>>,
    /// Counts what was begun, so that answers to what is over do nothing.
    turn: u64,
    voice: Option<String>,
    speed: f32,
    voices: Option<Vec<Voice>>,
    /// Whether the list of voices is open.
    choosing: bool,
    trouble: Option<SharedString>,
    /// Ends the sound when the app ends.
    quitting: Option<gpui::Subscription>,
}

impl Default for Aloud {
    fn default() -> Self {
        Self {
            speaker: Arc::new(SystemVoices::default()), waiting: None, on: false, playing: false, page: 0, at: 0, sentences: Vec::new(), saying: None, turn: 0, voice: None, speed: 1.0,
            voices: None, choosing: false, trouble: None, quitting: None,
        }
    }
}

impl Aloud {
    fn hush(&mut self) {
        self.turn += 1;
        self.saying = None;
    }

    /// Ends it. Voice and speed stay.
    pub fn forget(&mut self) {
        self.hush();
        (self.on, self.playing, self.choosing, self.trouble) = (false, false, false, None);
        self.sentences.clear();
    }
}

impl PdfView {
    /// Whether the document is being read aloud, also while that is paused.
    pub fn reading_aloud(&self) -> bool { self.aloud.on }

    pub fn aloud_paused(&self) -> bool { self.aloud.on && !self.aloud.playing }

    /// Why nothing is read, when that failed.
    pub fn aloud_trouble(&self) -> Option<SharedString> { self.aloud.trouble.clone() }

    /// Reads the document aloud from the selection, or else from the first sentence that shows, and marks each sentence on the page. What an
    /// author forbids to copy may still be read aloud, for readers who cannot see it. While it was paused, it goes on.
    pub fn read_aloud(&mut self, cx: &mut Context<Self>) {
        if self.document().is_none() || self.page_count() == 0 || (self.aloud.on && self.aloud.playing) { return; }
        let marked = self.selection.take();
        if self.aloud.on && marked.is_none() && !self.aloud.sentences.is_empty() {
            self.aloud.playing = true;
            return self.say_it(cx);
        }
        if self.aloud.quitting.is_none() {
            self.aloud.quitting = Some(cx.on_app_quit(|view, _| {
                view.aloud.forget();
                async {}
            }));
        }
        (self.aloud.on, self.aloud.playing, self.aloud.trouble) = (true, true, None);
        let page = marked.map_or(self.current_page(), |s| s.pages(self.page_count()).start);
        self.find_sentence(page, marked.map_or(From::Sight(self.shown_of(page)), From::Marked), cx);
        cx.emit(PdfEvent::AloudChanged);
        cx.notify();
    }

    pub fn pause_aloud(&mut self, cx: &mut Context<Self>) {
        if !self.aloud.playing { return; }
        self.aloud.hush();
        self.aloud.playing = false;
        cx.emit(PdfEvent::AloudChanged);
        cx.notify();
    }

    pub fn stop_aloud(&mut self, cx: &mut Context<Self>) {
        if !self.aloud.on { return; }
        self.aloud.forget();
        cx.emit(PdfEvent::AloudChanged);
        cx.notify();
    }

    pub(super) fn toggle_aloud(&mut self, cx: &mut Context<Self>) { if self.aloud.playing { self.pause_aloud(cx) } else { self.read_aloud(cx) } }

    /// Goes to the next or the previous sentence, also while paused.
    pub fn skip_aloud(&mut self, forward: bool, cx: &mut Context<Self>) {
        if !self.aloud.on { return; }
        self.aloud.hush();
        let (page, at) = (self.aloud.page, self.aloud.at);
        if forward {
            if at + 1 < self.aloud.sentences.len() { self.aloud.at += 1; } else { return self.find_sentence(page + 1, From::First, cx); }
        } else if at > 0 {
            self.aloud.at -= 1;
        } else if page > 0 {
            return self.find_sentence(page - 1, From::Last, cx);
        }
        self.say_it(cx);
    }

    /// How fast it reads; 1 is the voice's own speed.
    pub fn aloud_speed(&self) -> f32 { self.aloud.speed }

    pub fn set_aloud_speed(&mut self, speed: f32, cx: &mut Context<Self>) {
        if !speed.is_finite() || speed == self.aloud.speed { return; }
        self.aloud.speed = speed.clamp(SPEEDS[0], SPEEDS[SPEEDS.len() - 1]);
        self.say_anew(cx);
    }

    /// The name of the voice that was chosen. `None` is the system's own.
    pub fn aloud_voice(&self) -> Option<&str> { self.aloud.voice.as_deref() }

    /// Reads with the voice of this name. Text in a language that it does not speak is read by one that does, if there is one.
    pub fn set_aloud_voice(&mut self, voice: Option<String>, cx: &mut Context<Self>) {
        if voice == self.aloud.voice { return; }
        self.aloud.voice = voice;
        self.say_anew(cx);
    }

    /// Reads with other voices than the system's.
    pub fn set_speaker(&mut self, speaker: impl Speaker + 'static, cx: &mut Context<Self>) {
        self.stop_aloud(cx);
        self.aloud.speaker = Arc::new(speaker);
        self.aloud.voices = None;
    }

    /// The sentence that is read: its page, its place in the page's text, and what is said.
    pub fn aloud_sentence(&self) -> Option<(usize, Range<usize>, &str)> {
        let s = self.aloud.sentences.get(self.aloud.at).filter(|_| self.aloud.on)?;
        Some((self.aloud.page, s.range.clone(), &s.text))
    }

    fn say_anew(&mut self, cx: &mut Context<Self>) {
        // While a page is still being looked at, the new choice counts from its first sentence on.
        if self.aloud.playing && self.aloud.saying.is_some() { self.say_it(cx); }
        cx.emit(PdfEvent::AloudChanged);
        cx.notify();
    }

    /// What shows of a page, on that page.
    fn shown_of(&self, page: usize) -> Rect {
        let whole = Rect { x0: f32::MIN, y0: f32::MIN, x1: f32::MAX, y1: f32::MAX };
        if self.is_reading() || self.layout.vw <= 0.0 { return whole; }
        let (s, k) = (self.layout.page_spot(page), self.layout.scale());
        let at = |v: f64| (v / k) as f32;
        Rect { x0: at(-s.x), y0: at(-s.y), x1: at(self.layout.vw - s.x), y1: at(self.layout.vh - s.y) }
    }

    /// Whether reading aloud goes on once `page` is read.
    pub(super) fn waits_for(&self, page: usize) -> bool { self.aloud.on && self.aloud.waiting.as_ref().is_some_and(|w| w.0 == self.aloud.turn && w.1 == page) }

    /// The text of `page` is there, if it has any.
    pub(super) fn scan_awaited(&mut self, page: usize, cx: &mut Context<Self>) {
        let Some((turn, _, from)) = self.aloud.waiting.take_if(|w| w.1 == page) else { return };
        if self.aloud.turn != turn || !self.aloud.on { return; }
        self.find_sentence(page, from, cx);
    }

    /// Looks for a sentence on `page`, and on the pages after it or, for the last one, before it. Then says it, or waits when paused.
    fn find_sentence(&mut self, page: usize, from: From, cx: &mut Context<Self>) {
        self.aloud.hush();
        let Some(doc) = self.document().cloned() else { return };
        let turn = self.aloud.turn;
        // The text of a scan has to be read before it can be read out.
        self.aloud.waiting = self.await_scan(page).then_some((turn, page, from));
        if self.aloud.waiting.is_some() { return self.read_next_scan(cx); }
        let found = self.workers.run(move || look(&doc, page, from));
        self.keep_watch(cx);
        cx.spawn(async move |view, cx| {
            let found = found.await.ok().flatten();
            let _ = view.update(cx, |view, cx| {
                if view.aloud.turn != turn || !view.aloud.on { return; }
                if let Some((at, sentences)) = found {
                    (view.aloud.page, view.aloud.at, view.aloud.sentences) = (page, at, sentences);
                    return view.say_it(cx);
                }
                match from {
                    From::Last if page > 0 => view.find_sentence(page - 1, from, cx),
                    // Nothing is before it, so it stays with the one it had.
                    From::Last => view.say_it(cx),
                    _ if page + 1 < view.page_count() => view.find_sentence(page + 1, From::First, cx),
                    // The end. Paused, or with nothing read at all, the bar stays and says so.
                    _ if !view.aloud.sentences.is_empty() => if view.aloud.playing { view.stop_aloud(cx) },
                    _ => view.fail_aloud(view.words.aloud.no_text.clone(), cx),
                }
            });
        })
        .detach();
    }

    fn fail_aloud(&mut self, why: SharedString, cx: &mut Context<Self>) {
        self.aloud.hush();
        self.aloud.playing = false;
        self.aloud.trouble = Some(why);
        cx.emit(PdfEvent::AloudChanged);
        cx.notify();
    }

    /// Shows the sentence it is at, and says it unless that is paused.
    fn say_it(&mut self, cx: &mut Context<Self>) {
        self.aloud.hush();
        let Some(s) = self.aloud.sentences.get(self.aloud.at) else { return };
        let speech = Speech { text: s.text.clone(), lang: s.lang.clone(), voice: self.aloud.voice.clone(), speed: self.aloud.speed };
        let (page, area) = (self.aloud.page, s.area);
        // Whoever moves the pages at this moment is not taken elsewhere.
        if !self.dragging() {
            if self.is_reading() { self.chase(page); } else if let Some(area) = area { self.show_area(page, area, cx); }
        }
        cx.notify();
        if !self.aloud.playing { return; }
        self.aloud.trouble = None;
        let turn = self.aloud.turn;
        let (send, said) = futures_channel::oneshot::channel();
        self.aloud.saying = Some(self.aloud.speaker.speak(speech, Box::new(move |end| { let _ = send.send(end); })));
        cx.emit(PdfEvent::AloudChanged);
        cx.spawn(async move |view, cx| {
            let end = said.await;
            let _ = view.update(cx, |view, cx| {
                if view.aloud.turn != turn { return; }
                match end {
                    Ok(Ok(())) => view.skip_aloud(true, cx),
                    Ok(Err(why)) => view.fail_aloud(view.words.aloud.failed.replace("{reason}", &why).into(), cx),
                    // The speaker let go of it without a word.
                    Err(_) => view.pause_aloud(cx),
                }
            });
        })
        .detach();
    }

    /// The pages lie differently now, and so do the places of the sentences.
    pub(super) fn aloud_turned(&mut self, cx: &mut Context<Self>) {
        if self.aloud.sentences.is_empty() { return; }
        let page = self.aloud.page;
        self.answer(cx, move |doc| look(doc, page, From::First), move |view, found, cx| {
            let Some((_, sentences)) = found.flatten() else { return };
            if view.aloud.page != page || view.aloud.sentences.len() != sentences.len() { return; }
            view.aloud.sentences = sentences;
            cx.notify();
        });
    }

    /// The sentence that is read, if it is on this page.
    pub(crate) fn said_on(&self, page: usize) -> Option<&Sentence> { self.aloud.sentences.get(self.aloud.at).filter(|_| self.aloud.on && self.aloud.page == page) }

    pub(super) fn said_boxes(&self, page: usize, text: &PageText) -> Vec<Rect> {
        match self.said_on(page) {
            Some(s) if s.range.is_empty() => s.area.into_iter().collect(),
            Some(s) => text.rects(s.range.clone()),
            None => Vec::new(),
        }
    }

    fn choose_voice(&mut self, cx: &mut Context<Self>) {
        self.aloud.choosing = !self.aloud.choosing;
        cx.notify();
        if self.aloud.voices.is_some() || !self.aloud.choosing { return; }
        let speaker = self.aloud.speaker.clone();
        let voices = self.workers.run_untimed(move || speaker.voices());
        cx.spawn(async move |view, cx| {
            let voices = voices.await.unwrap_or_default();
            let _ = view.update(cx, |view, cx| {
                view.aloud.voices = Some(voices);
                cx.notify();
            });
        })
        .detach();
    }

    /// Closes the list of voices. Returns whether it was open.
    pub(super) fn close_voices(&mut self, cx: &mut Context<Self>) -> bool {
        let open = std::mem::take(&mut self.aloud.choosing);
        if open { cx.notify(); }
        open
    }

    pub(super) fn aloud_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let words = self.words.aloud.clone();
        let speed = self.aloud.speed;
        let voice = self.aloud.voice.clone().map_or(words.own_voice, SharedString::from);
        let slower = SPEEDS.iter().rev().copied().find(|&s| s < speed - 0.01);
        let faster = SPEEDS.iter().copied().find(|&s| s > speed + 0.01);
        let set = |to: Option<f32>| move |view: &mut Self, _: &mut Window, cx: &mut Context<Self>| if let Some(to) = to { view.set_aloud_speed(to, cx) };
        div().flex().flex_none().flex_wrap().items_center().gap_1().p_1().bg(self.theme.panel).border_b_1().border_color(self.theme.border)
            .child(self.button("aloud-previous", "‹", cx, |view, _, cx| view.skip_aloud(false, cx)).aria_label(words.previous))
            .child(self.button("aloud-play", if self.aloud.playing { words.pause } else { words.play }, cx, |view, _, cx| view.toggle_aloud(cx)))
            .child(self.button("aloud-next", "›", cx, |view, _, cx| view.skip_aloud(true, cx)).aria_label(words.next))
            .child(self.button("aloud-slower", "−", cx, set(slower)).aria_label(words.slower))
            .child(div().w(px(44.0)).text_center().child(format!("{speed}×")))
            .child(self.button("aloud-faster", "+", cx, set(faster)).aria_label(words.faster))
            .child(self.button("aloud-voice", format!("{}: {voice}", words.voice), cx, |view, _, cx| view.choose_voice(cx)))
            .child(div().id("aloud-says").role(Role::Status).flex_1().min_w_0().px_2().truncate().children(self.aloud.trouble.clone()))
            .child(self.button("aloud-stop", "×", cx, |view, _, cx| view.stop_aloud(cx)).aria_label(words.stop))
    }

    /// The list of voices, with those for the language of the sentence at the top.
    pub(super) fn voices_box(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.aloud.choosing || self.host_controls || self.presenting() { return None; }
        let (theme, words) = (self.theme, &self.words.aloud);
        let panel = div().id("voices").occlude().absolute().top_1().left_1().w(px(320.0)).max_w_full().max_h(px(360.0)).overflow_y_scroll().flex().flex_col().p_1()
            .rounded_lg().bg(theme.panel).border_1().border_color(theme.border);
        let Some(voices) = &self.aloud.voices else { return Some(panel.child(words.looking.clone()).into_any_element()) };
        if voices.is_empty() { return Some(panel.child(words.no_voices.clone()).into_any_element()); }
        let lang = self.aloud.sentences.get(self.aloud.at).map(|s| s.lang.as_str()).filter(|l| !l.is_empty()).unwrap_or_else(|| own_language());
        let mut order: Vec<usize> = (0..voices.len()).collect();
        order.sort_by_key(|&i| !same_language(&voices[i].lang, lang));
        let row = |id: usize, label: SharedString, name: Option<String>| {
            let on = self.aloud.voice == name;
            div().id(id).debug_selector(move || format!("voice-{id}")).role(Role::Button).aria_label(label.clone()).aria_toggled(if on { Toggled::True } else { Toggled::False })
                .flex_none().w_full().px_2().rounded_md().truncate().cursor_pointer().when(on, |d| d.bg(theme.selection)).hover(move |s| s.bg(theme.text.opacity(0.12))).child(label)
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.aloud.choosing = false;
                    view.set_aloud_voice(name.clone(), cx);
                    cx.notify();
                }))
        };
        let own = row(0, words.own_voice.clone(), None);
        let rows = order.into_iter().map(|i| row(i + 1, format!("{} ({})", voices[i].name, voices[i].lang).into(), Some(voices[i].name.clone())));
        Some(panel.child(own).children(rows).into_any_element())
    }
}

/// The sentences of a page and which of them to begin with; `None` when there is none.
fn look(doc: &Document, page: usize, from: From) -> Option<(usize, Vec<Sentence>)> {
    let mut all = sentences(&doc.structure(page).ok()?);
    let text = doc.text(page).ok()?;
    for s in all.iter_mut().filter(|s| !s.range.is_empty()) {
        s.area = text.rects(s.range.clone()).into_iter().reduce(|a, b| Rect { x0: a.x0.min(b.x0), y0: a.y0.min(b.y0), x1: a.x1.max(b.x1), y1: a.y1.max(b.y1) });
    }
    let at = match from {
        From::First => (!all.is_empty()).then_some(0),
        From::Last => all.len().checked_sub(1),
        From::Marked(marked) => {
            let start = marked.of(page, &text).start;
            all.iter().position(|s| s.range.end > start)
        }
        From::Sight(r) => {
            let shows = |a: &Rect| a.x0 < r.x1 && a.x1 > r.x0 && a.y0 < r.y1 && a.y1 > r.y0;
            let of = |f: &dyn Fn(&Rect) -> bool| all.iter().position(|s| s.area.is_some_and(|a| f(&a)));
            // One that began above the view was likely read already.
            of(&|a| shows(a) && a.y0 >= r.y0 - 1.0).or_else(|| of(&shows)).or_else(|| of(&|a| a.y0 >= r.y1))
        }
    };
    at.map(|at| (at, all))
}
