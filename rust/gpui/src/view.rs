//! The view's state, and the work it hands to other threads.

mod about;
mod aloud;
mod exchange;
mod handwriting;
mod host;
mod lens;
mod lines;
pub(crate) mod look;
mod motion;
mod page_lines;
mod marks;
mod measure;
mod redact;
mod scans;
mod pages;
mod pictures;
mod print;
mod tool;

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::Arc,
    time::{Duration, Instant},
};

use blood_pdf::{find_with, Attachment, Destination, Document, Error, Field, FindOptions, Info, Layer, Link, Opening, OutlineItem, PageText, Permissions, Rect, Source, Target, Tile};
use gpui::{
    div, prelude::*, px, App, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable, Hsla, KeyBinding, MouseButton, Pixels,
    RenderImage, Role, SharedString, Subscription, Task, Toggled, Window,
};
use image::{Frame, RgbaImage};

pub use about::AboutWords;
pub use handwriting::HandwritingWords;
pub use page_lines::PageLineWords;
pub use host::PdfWords;
pub use marks::{MarkTool, MarkWords};
pub(crate) use marks::Sketch;
pub use print::PrintWords;
pub use tool::{PdfPlace, Tool};
pub use look::Paper;
pub use measure::Measured;
pub use aloud::AloudWords;
pub use lines::LineWords;
pub use pictures::PictureWords;
pub use scans::ScanWords;
pub use redact::RedactWords;
pub use pages::Choose;

use crate::{
    access::{tell, Said},
    finder::Finder,
    form::{can_fill, Form},
    input::{Input, InputEvent},
    layout::{Across, Fit, Flow, Layout, Mark, Spot, TileKey, TILE},
    paint::pages,
    reading::Prose,
    stops::Stops,
    words::{may_open, nearest, page_named, pick, Unit},
    workers::Workers,
};

/// What the keys do, for menus and key bindings of the host's own.
pub mod actions {
    gpui::actions!(
        pdf,
        [
            Copy, SelectAll, Find, FindNext, FindPrevious, ZoomIn, ZoomOut, ActualSize, FitWidth, FitPage, NextPage, PreviousPage, FirstPage,
            LastPage, LineUp, LineDown, LineLeft, LineRight, ScreenUp, ScreenDown,
            GoBack, NextField, PreviousField, LeaveField, Toggle, Dismiss, OneColumn, TwoColumns, BookColumns, OneAtATime, TurnRight, TurnLeft,
            Present, AutoScroll, MatchAccents, Print, TextTool, HandTool, ZoomTool, PictureTool, MeasureTool, MagnifyTool, RedactTool, EditTextTool, EditPictureTool, Properties, EndPresentation, NextPaper, Annotate, NextDifference, PreviousDifference, Undo, Redo, DeleteAnnotation, MatchCase, WholeWords, Reflow, ReadAloud, ReadScans, NextTab, PreviousTab, CloseTab,
            DeletePages, UndoPages, RedoPages, ChooseAllPages,
        ]
    );
}

pub(crate) fn key_bindings() -> Vec<KeyBinding> {
    use actions::*;
    let (view, pages, side) = (Some("PdfView"), Some("PdfPages"), Some("PdfSidebar"));
    vec![
        KeyBinding::new(command!("f"), Find, view),
        KeyBinding::new(command!("g"), FindNext, view),
        KeyBinding::new(command!("shift-g"), FindPrevious, view),
        KeyBinding::new(command!("="), ZoomIn, view),
        KeyBinding::new(command!("+"), ZoomIn, view),
        KeyBinding::new(command!("-"), ZoomOut, view),
        KeyBinding::new(command!("0"), ActualSize, view),
        KeyBinding::new(command!("1"), FitWidth, view),
        KeyBinding::new(command!("2"), FitPage, view),
        KeyBinding::new("alt-c", MatchCase, view),
        KeyBinding::new("alt-w", WholeWords, view),
        KeyBinding::new("alt-a", MatchAccents, view),
        KeyBinding::new(command!("4"), OneColumn, view),
        KeyBinding::new(command!("5"), TwoColumns, view),
        KeyBinding::new(command!("6"), BookColumns, view),
        KeyBinding::new(command!("7"), OneAtATime, view),
        KeyBinding::new(command!("r"), TurnRight, view),
        KeyBinding::new(command!("shift-r"), TurnLeft, view),
        KeyBinding::new(command!("shift-d"), NextPaper, view),
        KeyBinding::new(command!("p"), Print, view),
        KeyBinding::new(command!("d"), Properties, view),
        KeyBinding::new("f5", Present, view),
        KeyBinding::new("shift-f5", AutoScroll, view),
        KeyBinding::new(command!("shift-y"), ReadAloud, view),
        KeyBinding::new(command!("e"), Annotate, view),
        KeyBinding::new(command!("z"), Undo, pages),
        KeyBinding::new(command!("shift-z"), Redo, pages),
        KeyBinding::new("delete", DeleteAnnotation, pages),
        KeyBinding::new("backspace", DeleteAnnotation, pages),
        KeyBinding::new(command!("8"), Reflow, view),
        KeyBinding::new("pagedown", ScreenDown, view),
        KeyBinding::new("pageup", ScreenUp, view),
        KeyBinding::new("f8", NextDifference, Some("PdfCompare")),
        KeyBinding::new("shift-f8", PreviousDifference, Some("PdfCompare")),
        KeyBinding::new("ctrl-tab", NextTab, Some("PdfTabs")),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, Some("PdfTabs")),
        KeyBinding::new(command!("w"), CloseTab, Some("PdfTabs")),
        KeyBinding::new("delete", DeletePages, side),
        KeyBinding::new("backspace", DeletePages, side),
        KeyBinding::new(command!("z"), UndoPages, side),
        KeyBinding::new(command!("shift-z"), RedoPages, side),
        KeyBinding::new(command!("a"), ChooseAllPages, side),
        KeyBinding::new(command!("c"), Copy, pages),
        KeyBinding::new(command!("a"), SelectAll, pages),
        KeyBinding::new("space", Toggle, pages),
        KeyBinding::new("tab", NextField, pages),
        KeyBinding::new("shift-tab", PreviousField, pages),
        KeyBinding::new("enter", LeaveField, pages),
        KeyBinding::new("shift-space", ScreenUp, pages),
        KeyBinding::new("down", LineDown, pages),
        KeyBinding::new("up", LineUp, pages),
        KeyBinding::new("left", LineLeft, pages),
        KeyBinding::new("right", LineRight, pages),
        KeyBinding::new("home", FirstPage, pages),
        KeyBinding::new("end", LastPage, pages),
        KeyBinding::new(command!("["), GoBack, pages),
        KeyBinding::new("alt-left", GoBack, pages),
        KeyBinding::new("escape", Dismiss, pages),
    ]
}

/// What a host may want to react to. Read the news from the view.
#[derive(Debug, Clone, PartialEq)]
pub enum PdfEvent {
    /// The document is there, and so are its pages, outline and details.
    Opened,
    /// The view asks the reader for a password.
    PasswordNeeded,
    /// The file cannot be read. The view says so too.
    Failed(Error),
    /// The file took longer than [`PdfView::set_time_limit`] allows, and the view gave it up.
    TooSlow,
    /// The reader is on another page.
    PageChanged(usize),
    /// The text in the pictures of a page is known now, or that there is none. See [`PdfView::read_scans`].
    ScanRead(usize),
    ZoomChanged,
    /// A presentation began or ended. Hide what is around the view while there is one.
    Presenting(bool),
    /// What the reader drew a box around is on the clipboard, as a picture.
    PictureCopied,
    /// The document went to the printer that the reader chose.
    Printed,
    /// Reading aloud began, came to the next sentence, paused, failed or is over, or the reader chose another voice or speed for it.
    AloudChanged,
    /// Pages were deleted, turned, moved or put in, or attachments changed. [`PdfView::save`] gives the new file.
    PagesChanged,
    /// The pages could not be changed.
    PagesNotChanged(Error),
    /// The system has no window to choose files with, and why. Some Linux desktops lack one.
    FilesNotAsked(SharedString),
    /// The reader asked for pages as a file of their own, which is for the host to store.
    PagesTaken(Arc<[u8]>),
    /// The reader asked for an attached file. Its name comes from the document, so take care where it is stored.
    AttachmentTaken { name: String, bytes: Arc<[u8]> },
    /// The attached file cannot be read.
    AttachmentNotTaken(Error),
    /// The reader filled in a field, or changed an annotation, the words of a line or a picture. [`PdfView::save`] gives the new file.
    Edited,
    /// The reader asked for the comments as an XFDF file, which is for the host to store. Attached files and stamps that are pictures are left out.
    CommentsTaken { xfdf: Arc<str>, count: usize, left_out: usize },
    /// Comments came in from an XFDF file, without those that do not fit this document.
    CommentsAdded { count: usize, left_out: usize },
    /// The reader kept or dropped a handwritten signature. [`PdfView::handwriting`] has those that are left, for the host to store.
    HandwritingKept,
    /// An annotation could not be changed.
    NotAnnotated(Error),
    /// A field did not take what the reader put in.
    NotFilled(Error),
    /// The form asks for something: a message for the reader, or to be printed, opened or sent. Ask the reader before opening or sending
    /// anything, since the file decides what is asked. `Document::submission` makes the data to send.
    Asked(blood_pdf::Request),
    /// A link leads to another file, which the view does not open: `path` as the document has it, and a page of it.
    /// It comes from the document, so check it.
    FileLink { path: String, page: Option<usize> },
}

/// The view's colors.
#[derive(Debug, Clone, Copy)]
pub struct PdfTheme {
    /// Behind the pages.
    pub background: Hsla,
    /// The search bar and the password box.
    pub panel: Hsla,
    pub text: Hsla,
    pub border: Hsla,
    /// Over the page, so these need to let it through.
    pub selection: Hsla,
    pub hit: Hsla,
    pub current_hit: Hsla,
    /// Over fields that can be filled in.
    pub field: Hsla,
}

impl PdfTheme {
    pub fn dark() -> Self {
        Self {
            background: gpui::rgb(0x1e1f22).into(),
            panel: gpui::rgb(0x2b2d30).into(),
            text: gpui::rgb(0xdfe1e5).into(),
            border: gpui::rgb(0x43454a).into(),
            selection: gpui::rgba(0x3b82f659).into(),
            hit: gpui::rgba(0xfacc1566).into(),
            current_hit: gpui::rgba(0xf9731699).into(),
            field: gpui::rgba(0x3b82f61f).into(),
        }
    }

    pub fn light() -> Self {
        Self {
            background: gpui::rgb(0xe4e5e9).into(),
            panel: gpui::rgb(0xf7f8fa).into(),
            text: gpui::rgb(0x1e1f22).into(),
            border: gpui::rgb(0xc9ccd6).into(),
            ..Self::dark()
        }
    }
}

/// A hit of the search with what is around it, on one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundText {
    pub page: usize,
    pub before: String,
    pub found: String,
    pub after: String,
}

/// Characters shown around a hit.
const BEFORE_HIT: usize = 24;
const AFTER_HIT: usize = 60;

/// Tiles kept, at up to 1 MB each. Those in the view are always kept.
const MAX_TILES: usize = 160;
/// Pages kept with a box for each character.
const MAX_PAGES: usize = 48;
const MAX_BACK: usize = 64;
/// How long a zoom gesture has to rest before pages are drawn at the new size.
const REST: Duration = Duration::from_millis(90);
/// How long one job may search before it reports.
const SEARCH_SLICE: Duration = Duration::from_millis(40);
/// Points the arrow keys scroll.
const LINE: f64 = 48.0;

enum State {
    Opening,
    Locked,
    Failed(Error),
    /// It took longer than the host allows.
    TooSlow,
    Open(Document),
}

/// What is read once, when the document opens.
struct Opened {
    doc: Document,
    sizes: Vec<(f64, f64)>,
    labels: Vec<String>,
    outline: Vec<OutlineItem>,
    info: Info,
    layers: Vec<Layer>,
    asked: Option<Opening>,
    rights: Permissions,
    attachments: Vec<Attachment>,
}

impl Opened {
    fn read(doc: Document) -> Self {
        // The library has no clock. Without the reader's time zone, the scripts of a form get the time in London's winter.
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |t| t.as_millis() as f64);
        let _ = doc.start(now);
        // A page without a size still gets its place, and says what is wrong when it is drawn.
        let sizes = (0..doc.page_count()).map(|i| doc.page_size(i).unwrap_or((612.0, 792.0))).collect();
        let (labels, outline, info) = (doc.page_labels().unwrap_or_default(), doc.outline().unwrap_or_default(), doc.info().unwrap_or_default());
        let (layers, asked) = (doc.layers().unwrap_or_default(), doc.opening().ok());
        let rights = doc.permissions().unwrap_or(Permissions::ALL);
        let attachments = doc.attachments().unwrap_or_default();
        Self { doc, sizes, labels, outline, info, layers, asked, rights, attachments }
    }
}

struct Drawn {
    image: Arc<RenderImage>,
    epoch: u64,
    /// The frame that last showed it.
    used: u64,
}

pub(crate) struct PageData {
    pub text: Arc<PageText>,
    pub links: Vec<Link>,
    /// What a screen reader says of the page, once one has asked.
    pub said: Option<Arc<[Said]>>,
    pub fields: Vec<Field>,
    /// With the text that was found in its pictures.
    scanned: bool,
    epoch: u64,
    used: u64,
}

/// What the reader has selected: everything between two places, taken by letters, words or lines.
#[derive(Clone, Copy)]
struct Selection {
    anchor: Mark,
    head: Mark,
    unit: Unit,
    all: bool,
}

impl Selection {
    fn pages(&self, count: usize) -> Range<usize> {
        if self.all { return 0..count; }
        self.anchor.page.min(self.head.page)..(self.anchor.page.max(self.head.page) + 1).min(count)
    }

    /// The selected part of a page.
    fn of(&self, page: usize, text: &PageText) -> Range<usize> {
        let len = text.text.len();
        if self.all { return 0..len; }
        let (first, last) = if self.anchor.page <= self.head.page { (self.anchor, self.head) } else { (self.head, self.anchor) };
        if page < first.page || page > last.page { return 0..0; }
        let at = |m: Mark| pick(text, m.x, m.y, self.unit);
        if first.page == last.page {
            let (p, q) = (at(first), at(last));
            return p.start.min(q.start)..p.end.max(q.end);
        }
        let from = if page == first.page { at(first).start } else { 0 };
        from..if page == last.page { at(last).end } else { len }
    }
}

/// What is under the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Over {
    Nothing,
    Text,
    /// Link `i` of a page.
    Link { page: usize, i: usize },
    /// Field `i` of a page, one the reader can fill in.
    Field { page: usize, i: usize },
    Bar,
}

/// What the pressed button is doing.
#[derive(Clone, Copy, PartialEq)]
enum Drag {
    None,
    /// Selecting, with the pointer at this place in the view.
    Select { x: f64, y: f64 },
    /// Moving the scroll bar's thumb, held this far below its top.
    Thumb { grip: f64 },
    /// Drawing, moving or resizing an annotation.
    Mark,
    /// Moving or resizing a picture of the page.
    Picture,
    /// Moving the pages, with the pointer at this place.
    Pan { x: f64, y: f64 },
    /// Drawing a box, `back` with Shift held.
    Box { from: (f64, f64), to: (f64, f64), back: bool },
}

type OpenAddress = Box<dyn Fn(&str, &mut Window, &mut App)>;

/// Shows one PDF. See the crate's documentation.
pub struct PdfView {
    pub(crate) focus: FocusHandle,
    theme: PdfTheme,
    words: PdfWords,
    /// The host draws the search and password boxes.
    host_controls: bool,
    /// Nothing in the document can be changed.
    read_only: bool,
    fill_in_only: bool,
    patience: host::Patience,
    pub(crate) workers: Workers,
    state: State,
    bytes: Source,
    /// Counts up whenever what was drawn or read no longer holds.
    pub(crate) epoch: u64,
    /// Counts the documents opened.
    pub(crate) opened: u64,
    pub(crate) layout: Layout,
    labels: Vec<String>,
    outline: Vec<OutlineItem>,
    info: Info,
    layers: Vec<Layer>,
    asked: Option<Opening>,
    /// Where the document begins, until the view has a size to go there.
    start: Option<Destination>,
    /// What the host or the reader chose, for the files to come.
    flow: Flow,
    paper: Paper,
    /// The pages were turned, and their new sizes are still to come.
    turning: bool,
    before: Option<look::Before>,
    rights: Permissions,
    print: Option<print::PrintBox>,
    marking: marks::Marking,
    /// Counts how often the pages were turned.
    turns: u64,
    tool: Tool,
    motion: motion::Motion,
    measuring: measure::Measuring,
    redacting: redact::Redacting,
    retyping: lines::Retyping,
    /// Waits for the reader to choose a file of comments.
    asking: Option<Task<()>>,
    placing: pictures::Placing,
    scanning: scans::Scanning,
    aloud: aloud::Aloud,
    handwriting: handwriting::Handwriting,
    line_box: Option<page_lines::LineBox>,
    /// What the host colored.
    tints: Vec<(usize, Rect, Hsla)>,
    lens: lens::Lens,
    /// The box that says what the document is shows.
    about: bool,
    /// The fonts of the page they were last asked for.
    fonts: Option<(usize, Vec<blood_pdf::FontInfo>)>,
    /// Where to go once the view has a size.
    returning: Option<PdfPlace>,
    rearranging: pages::Rearranging,
    attachments: Vec<Attachment>,
    push: look::Push,
    thumbs: HashMap<usize, Drawn>,
    thumbs_wanted: (Range<usize>, f64, f64),
    thumb_drawing: Option<usize>,
    frame: u64,
    tiles: HashMap<TileKey, Drawn>,
    drawing: HashSet<TileKey>,
    failed: HashMap<usize, Error>,
    pub(crate) pages: HashMap<usize, PageData>,
    reading: HashSet<usize>,
    /// The text of each page searched so far.
    plain: Vec<Option<Arc<str>>>,
    searching: bool,
    /// Images that are to leave the window's memory.
    pub(crate) trash: Vec<Arc<RenderImage>>,
    /// Until when to wait for a zoom gesture to go on.
    resting: Option<Instant>,
    selection: Option<Selection>,
    drag: Drag,
    dragged: Instant,
    pub(crate) over: Over,
    /// The link the button went down on, and where. It is followed when the button comes up there again.
    pressed: Option<(usize, usize, f64, f64)>,
    back: Vec<Mark>,
    finding: bool,
    finder: Finder,
    find_options: FindOptions,
    /// The current hit is still to be scrolled to.
    reveal: bool,
    query: Entity<Input>,
    password: Entity<Input>,
    wrong_password: bool,
    open_address: OpenAddress,
    /// What the host was last told.
    told: (usize, f64),
    pub(crate) form: Form,
    pub(crate) stops: Stops,
    /// A screen reader or the like has asked for what is in the window.
    heard: bool,
    /// The text without its pages, while the reader wants that.
    pub(crate) prose: Option<Prose>,
    /// The search for the next field.
    pub(crate) hopping: Task<()>,
    opening: Task<()>,
    copying: Task<()>,
    taking: Task<()>,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<PdfEvent> for PdfView {}

impl Focusable for PdfView {
    fn focus_handle(&self, _: &App) -> FocusHandle { self.focus.clone() }
}

/// As many threads as help one reader. Each keeps a copy of what it has parsed and decoded.
fn threads() -> usize {
    if cfg!(test) { return 0; }
    std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1).clamp(1, 3))
}

impl PdfView {
    /// Shows `bytes`, a PDF file. It opens on another thread; [`PdfEvent`] says how that went.
    pub fn new(bytes: impl Into<Source>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut view = Self::empty(window, cx);
        view.open(bytes, cx);
        view
    }

    /// Shows a document that is already open. Edits the host makes to its fields show after [`PdfView::refresh`].
    pub fn from_document(doc: Document, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut view = Self::empty(window, cx);
        view.opening = view.settle_open(cx, move || Ok(doc));
        view
    }

    fn empty(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let words = PdfWords::default();
        let query = cx.new(|cx| Input::new(words.find, false, cx));
        let password = cx.new(|cx| Input::new(words.password, true, cx));
        let subscriptions = [
            cx.subscribe_in(&query, window, |view, _, event, window, cx| match event {
                InputEvent::Changed => view.search(cx),
                InputEvent::Submitted { back } => view.step_hit(!back, cx),
                InputEvent::Moved { .. } => {}
                InputEvent::Cancelled => view.close_search(window, cx),
            }),
            cx.subscribe_in(&password, window, |view, _, event, _, cx| match event {
                InputEvent::Submitted { .. } => view.try_password(cx),
                InputEvent::Changed => { view.wrong_password = false; cx.notify(); }
                InputEvent::Moved { .. } | InputEvent::Cancelled => {}
            }),
            cx.on_release_in(window, |view, window, _| {
                for image in view.trash.drain(..).chain(view.tiles.drain().map(|t| t.1.image)).chain(view.thumbs.drain().map(|t| t.1.image)).chain(view.prose.take().into_iter().flat_map(|p| p.images())) { let _ = window.drop_image(image); }
            }),
        ];
        Self {
            focus: cx.focus_handle().tab_stop(true),
            theme: PdfTheme::dark(),
            words: PdfWords::default(),
            host_controls: false,
            read_only: false,
            fill_in_only: false,
            patience: host::Patience::default(),
            workers: Workers::new(threads()),
            state: State::Opening,
            bytes: Source::default(),
            epoch: 0,
            opened: 0,
            layout: Layout::new(Vec::new()),
            labels: Vec::new(),
            outline: Vec::new(),
            info: Info::default(),
            layers: Vec::new(),
            asked: None,
            rights: Permissions::ALL,
            print: None,
            marking: marks::Marking::default(),
            turns: 0,
            tool: Tool::Text,
            motion: Default::default(),
            measuring: Default::default(),
            redacting: Default::default(),
            retyping: Default::default(),
            asking: None,
            placing: Default::default(),
            scanning: Default::default(),
            aloud: Default::default(),
            handwriting: Default::default(),
            line_box: None,
            tints: Vec::new(),
            lens: Default::default(),
            about: false,
            fonts: None,
            returning: None,
            rearranging: pages::Rearranging::default(),
            attachments: Vec::new(),
            start: None,
            flow: Flow::default(),
            paper: Paper::default(),
            turning: false,
            before: None,
            push: look::Push::default(),
            thumbs: HashMap::new(),
            thumbs_wanted: (0..0, 0.0, 0.0),
            thumb_drawing: None,
            frame: 0,
            tiles: HashMap::new(),
            drawing: HashSet::new(),
            failed: HashMap::new(),
            pages: HashMap::new(),
            reading: HashSet::new(),
            plain: Vec::new(),
            searching: false,
            trash: Vec::new(),
            resting: None,
            selection: None,
            drag: Drag::None,
            dragged: Instant::now(),
            over: Over::Nothing,
            pressed: None,
            back: Vec::new(),
            finding: false,
            finder: Finder::default(),
            find_options: FindOptions::default(),
            reveal: false,
            query,
            password,
            wrong_password: false,
            open_address: Box::new(|address, _, cx| cx.open_url(address)),
            told: (0, 0.0),
            form: Form::default(),
            stops: Stops { at: None, focus: cx.focus_handle() },
            heard: false,
            prose: None,
            hopping: Task::ready(()),
            opening: Task::ready(()),
            copying: Task::ready(()),
            taking: Task::ready(()),
            _subscriptions: subscriptions,
        }
    }

    /// Shows another file in place of this one.
    pub fn open(&mut self, bytes: impl Into<Source>, cx: &mut Context<Self>) {
        self.bytes = bytes.into();
        self.clear();
        self.state = State::Opening;
        self.wrong_password = false;
        self.password.update(cx, |input, cx| input.set_text("", cx));
        let bytes = self.bytes.clone();
        self.opening = self.settle_open(cx, move || Document::open(bytes));
        cx.notify();
    }

    fn try_password(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.state, State::Locked) { return; }
        let (bytes, password) = (self.bytes.clone(), self.password.read(cx).text().to_string());
        self.opening = self.settle_open(cx, move || Document::open_with_password(bytes, &password));
    }

    fn settle_open(&mut self, cx: &mut Context<Self>, open: impl FnOnce() -> Result<Document, Error> + Send + 'static) -> Task<()> {
        let opened = self.workers.run(move || open().map(Opened::read));
        self.keep_watch(cx);
        cx.spawn(async move |view, cx| {
            let opened = opened.await.unwrap_or(Err(Error::Internal));
            let _ = view.update(cx, |view, cx| view.opened(opened, cx));
        })
    }

    fn opened(&mut self, opened: Result<Opened, Error>, cx: &mut Context<Self>) {
        match opened {
            Ok(o) => {
                self.take_in(o);
                self.password.update(cx, |input, cx| input.set_text("", cx));
                if self.finding { self.search(cx); }
                cx.emit(PdfEvent::Opened);
                self.serve(cx);
            }
            Err(Error::Locked) => {
                self.wrong_password = matches!(self.state, State::Locked);
                if self.wrong_password { self.password.update(cx, |input, cx| input.select_everything(cx)); }
                self.state = State::Locked;
                if !self.wrong_password { cx.emit(PdfEvent::PasswordNeeded); }
            }
            Err(e) => {
                self.state = State::Failed(e);
                cx.emit(PdfEvent::Failed(e));
            }
        }
        cx.notify();
    }

    fn take_in(&mut self, o: Opened) {
        self.clear();
        self.plain = vec![None; o.sizes.len()];
        self.layout = Layout::new(o.sizes);
        if self.prose.is_some() { self.restart_reading(self.layout.page_count()); }
        self.rights = o.rights;
        self.hold_rights();
        (self.labels, self.outline, self.info, self.layers, self.asked) = (o.labels, o.outline, o.info, o.layers, o.asked);
        self.attachments = o.attachments;
        self.begin();
        self.state = State::Open(o.doc);
    }

    /// Forgets the document.
    fn clear(&mut self) {
        self.epoch += 1;
        self.opened += 1;
        self.form = Form::default();
        self.stops.at = None;
        self.hopping = Task::ready(());
        self.trash.extend(self.tiles.drain().map(|t| t.1.image));
        if self.prose.is_some() { self.restart_reading(0); }
        self.trash.extend(self.thumbs.drain().map(|t| t.1.image));
        self.thumb_drawing = None;
        self.turning = false;
        self.start = None;
        self.layers.clear();
        self.asked = None;
        self.rights = Permissions::ALL;
        self.print = None;
        self.marking.forget();
        self.measuring.turned();
        self.redacting.forget();
        self.retyping.forget();
        self.placing.forget();
        self.scanning.forget();
        self.aloud.forget();
        self.handwriting.forget();
        self.line_box = None;
        self.drop_lens();
        self.returning = None;
        self.rearranging = pages::Rearranging::default();
        self.tints.clear();
        self.attachments.clear();
        self.about = false;
        self.fonts = None;
        self.drawing.clear();
        self.reading.clear();
        self.failed.clear();
        self.pages.clear();
        self.plain.clear();
        self.searching = false;
        self.selection = None;
        self.drag = Drag::None;
        self.pressed = None;
        self.over = Over::Nothing;
        self.back.clear();
        self.finder = Finder::default();
        self.reveal = false;
        self.copying = Task::ready(());
        self.layout = Layout::new(Vec::new());
        self.labels.clear();
        self.outline.clear();
        self.info = Info::default();
    }

    /// Draws and reads the pages again, after the host filled in a field of [`PdfView::document`].
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.redraw(cx);
        self.plain.fill(None);
        if self.finding { self.search(cx); }
    }

    /// Like `refresh`, but the search stays where it is.
    pub(crate) fn redraw(&mut self, cx: &mut Context<Self>) {
        self.epoch += 1;
        self.marking.interrupted();
        self.retyping.interrupted();
        self.placing.interrupted();
        self.drawing.clear();
        self.thumb_drawing = None;
        self.reading.clear();
        self.failed.clear();
        self.searching = false;
        cx.notify();
    }

    pub(crate) fn theme(&self) -> &PdfTheme { &self.theme }

    // What a host reads.

    pub fn document(&self) -> Option<&Document> { if let State::Open(doc) = &self.state { Some(doc) } else { None } }

    pub fn page_count(&self) -> usize { self.layout.page_count() }

    /// The page the reader is on, counted from 0.
    pub fn current_page(&self) -> usize { self.layout.current() }

    /// What the document calls a page: its label, or its number when it has none.
    pub fn page_name(&self, page: usize) -> String {
        self.labels.get(page).filter(|l| !l.is_empty()).cloned().unwrap_or_else(|| (page + 1).to_string())
    }

    /// Screen pixels per point; 1 is actual size.
    pub fn zoom(&self) -> f64 { self.layout.zoom }

    pub fn fit(&self) -> Fit { self.layout.fit }

    /// The document's bookmarks, each followed by its children.
    pub fn outline(&self) -> &[OutlineItem] { &self.outline }

    pub fn info(&self) -> &Info { &self.info }

    pub fn has_selection(&self) -> bool { self.selection.is_some() }

    // What a host tells the view.

    pub fn set_theme(&mut self, theme: PdfTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    /// Opens the addresses of links in place of the system's browser. Only `http`, `https` and `mailto` ones get here.
    pub fn on_open_address(&mut self, open: impl Fn(&str, &mut Window, &mut App) + 'static) { self.open_address = Box::new(open); }

    pub fn go_to_page(&mut self, page: usize, cx: &mut Context<Self>) {
        self.layout.go_to(page);
        self.read_from(page);
        self.moved(cx);
    }

    /// Goes to the page with this label, or else with this number. Returns whether there is one.
    pub fn go_to_page_named(&mut self, name: &str, cx: &mut Context<Self>) -> bool {
        let page = page_named(name, &self.labels, self.page_count());
        if let Some(page) = page { self.go_to_page(page, cx); }
        page.is_some()
    }

    /// Zooms around the middle of the view.
    pub fn set_zoom(&mut self, zoom: f64, cx: &mut Context<Self>) {
        self.layout.zoom_to(zoom, self.layout.vw / 2.0, self.layout.vh / 2.0);
        self.moved(cx);
    }

    pub fn zoom_in(&mut self, cx: &mut Context<Self>) { if !self.resize_text(Some(1.1), cx) { self.set_zoom(self.layout.step(true), cx); } }

    pub fn zoom_out(&mut self, cx: &mut Context<Self>) { if !self.resize_text(Some(1.0 / 1.1), cx) { self.set_zoom(self.layout.step(false), cx); } }

    pub fn fit_width(&mut self, cx: &mut Context<Self>) {
        self.layout.fit_width();
        self.moved(cx);
    }

    pub fn fit_page(&mut self, cx: &mut Context<Self>) {
        self.layout.fit_page();
        self.moved(cx);
    }

    /// Goes where a link or an outline entry leads, and remembers the way back.
    pub fn follow(&mut self, target: &Target, window: &mut Window, cx: &mut Context<Self>) {
        match target {
            Target::Nothing => {}
            Target::Page(to) => {
                if self.back.len() >= MAX_BACK { self.back.remove(0); }
                self.back.push(self.layout.mark_at(0.0, 0.0));
                self.layout.follow(*to);
                self.read_from(to.page);
                self.moved(cx);
            }
            Target::Uri(address) => if may_open(address) { (self.open_address)(address, window, cx); },
            Target::File { path, page } => cx.emit(PdfEvent::FileLink { path: path.clone(), page: *page }),
        }
    }

    pub fn can_go_back(&self) -> bool { !self.back.is_empty() }

    /// Goes back to before the last link or outline entry.
    pub fn go_back(&mut self, cx: &mut Context<Self>) {
        let Some(m) = self.back.pop() else { return };
        self.layout.go_to_mark(m);
        self.read_from(m.page);
        self.moved(cx);
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        if self.document().is_none() { return; }
        let m = Mark { page: 0, x: 0.0, y: 0.0 };
        self.selection = Some(Selection { anchor: m, head: m, unit: Unit::Letter, all: true });
        cx.notify();
    }

    /// The selected text, with a line end between pages. Paragraphs run on and words split by a line end are whole again. It is gathered on another thread.
    pub fn selected_text(&self, cx: &App) -> Task<String> {
        let (Some(s), Some(doc)) = (self.selection, self.document()) else { return Task::ready(String::new()) };
        let doc = doc.clone();
        let text = self.workers.run_untimed(move || {
            let mut out = String::new();
            let pages = s.pages(doc.page_count());
            for page in pages.clone() {
                let (Ok(text), Ok(parts)) = (doc.text(page), doc.structure(page)) else { continue };
                if page > pages.start && !out.is_empty() && !out.ends_with('\n') { out.push('\n'); }
                out.push_str(&parts.copied(s.of(page, &text)));
            }
            out
        });
        cx.foreground_executor().spawn(async move { text.await.unwrap_or_default() })
    }

    pub fn copy(&mut self, cx: &mut Context<Self>) {
        let text = self.selected_text(cx);
        self.copying = cx.spawn(async move |_, cx| {
            let text = text.await;
            if !text.is_empty() { cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(text))); }
        });
    }

    /// Opens the search bar.
    pub fn show_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finding = true;
        if !self.host_controls {
            self.query.update(cx, |input, cx| input.select_everything(cx));
            window.focus(&self.query.focus_handle(cx), cx);
        }
        self.search(cx);
        cx.notify();
    }

    /// Opens the search bar with `text` in it.
    pub fn search_for(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.query.update(cx, |input, cx| input.set_text(text, cx));
        self.show_search(window, cx);
    }

    pub fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finding = false;
        if !self.host_controls { window.focus(&self.focus, cx); }
        cx.notify();
    }

    pub fn find_options(&self) -> FindOptions { self.find_options }

    /// Makes the search stricter or less so, and searches again.
    pub fn set_find_options(&mut self, options: FindOptions, cx: &mut Context<Self>) {
        self.find_options = options;
        if self.finding { self.search(cx); }
        cx.notify();
    }

    /// How many hits the search has found so far, while its bar is open.
    pub fn hit_count(&self) -> usize { if self.finding { self.finder.count() } else { 0 } }

    /// The hit the reader is at, counted from 0 in the order of the pages.
    pub fn current_hit(&self) -> Option<usize> { self.finder.current_index().filter(|_| self.finding) }

    /// Where hit `i` is, and what it says, for a list of them.
    pub fn hit(&self, i: usize) -> Option<FoundText> {
        let hit = self.finder.hit(i).filter(|_| self.finding)?;
        let text = self.plain.get(hit.page)?.as_ref()?;
        let line = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        let from = text[..hit.range.start].char_indices().rev().take(BEFORE_HIT).last().map_or(hit.range.start, |c| c.0);
        let to = text[hit.range.end..].char_indices().nth(AFTER_HIT).map_or(text.len(), |c| hit.range.end + c.0);
        let (before, after) = (&text[from..hit.range.start], &text[hit.range.end..to]);
        // Spaces next to the hit count.
        let spaced = |s: String, start: bool, there: bool| if !there || s.is_empty() { s } else if start { format!(" {s}") } else { format!("{s} ") };
        Some(FoundText {
            page: hit.page,
            before: spaced(line(before), false, before.ends_with(char::is_whitespace)),
            found: line(text.get(hit.range.clone())?),
            after: spaced(line(after), true, after.starts_with(char::is_whitespace)),
        })
    }

    pub fn go_to_hit(&mut self, i: usize, cx: &mut Context<Self>) {
        if !self.finding { return; }
        self.finder.select(i);
        self.reveal = true;
        cx.notify();
    }

    pub fn next_hit(&mut self, cx: &mut Context<Self>) { self.step_hit(true, cx); }

    pub fn previous_hit(&mut self, cx: &mut Context<Self>) { self.step_hit(false, cx); }

    fn step_hit(&mut self, forward: bool, cx: &mut Context<Self>) {
        if !self.finding { return; }
        self.finder.step(forward);
        self.reveal = true;
        cx.notify();
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        let query = self.query.read(cx).text().to_string();
        if query != self.finder.query || self.finder.options != self.find_options || self.plain.iter().all(|p| p.is_none()) {
            self.finder.start(&query, self.find_options, self.layout.current(), self.plain.len());
            self.scanning.calm = false;
            // A job still out answers for the old query.
            self.searching = false;
        }
        cx.notify();
    }

    /// Something other than the pages' contents changed.
    pub(crate) fn moved(&mut self, cx: &mut Context<Self>) {
        self.tell(cx);
        cx.notify();
    }

    pub(crate) fn tell(&mut self, cx: &mut Context<Self>) {
        if self.page_count() == 0 { return; }
        let now = (self.layout.current(), self.layout.zoom);
        if now.0 != self.told.0 { cx.emit(PdfEvent::PageChanged(now.0)); }
        if now.1 != self.told.1 { cx.emit(PdfEvent::ZoomChanged); }
        self.told = now;
    }

    // Work for other threads. Whatever comes back for an older epoch is dropped.

    pub(crate) fn answer<T: Send + 'static>(
        &mut self, cx: &mut Context<Self>, job: impl FnOnce(&Document) -> T + Send + 'static,
        then: impl FnOnce(&mut Self, Option<T>, &mut Context<Self>) + 'static,
    ) {
        let Some(doc) = self.document().cloned() else { return };
        let epoch = self.epoch;
        let answer = self.workers.run(move || job(&doc));
        self.keep_watch(cx);
        cx.spawn(async move |view, cx| {
            let answer = answer.await.ok();
            let _ = view.update(cx, |view, cx| {
                if view.epoch != epoch { return; }
                then(view, answer, cx);
                view.pump(cx);
            });
        })
        .detach();
    }

    fn missing(&self, k: &TileKey) -> bool {
        !self.drawing.contains(k) && !self.failed.contains_key(&k.page) && self.tiles.get(k).is_none_or(|t| t.epoch != self.epoch)
    }

    /// Hands out the most pressing work: tiles in the view, the text of its pages, tiles just outside it, then the search.
    /// It hands out little at a time, because what presses changes as the reader scrolls.
    pub(crate) fn pump(&mut self, cx: &mut Context<Self>) {
        let most = threads().max(1) + 1;
        if self.document().is_none() || self.layout.vw <= 0.0 || self.turning { return; }
        while self.drawing.len() + self.reading.len() + usize::from(self.searching) + usize::from(self.thumb_drawing.is_some()) < most {
            let rested = self.resting.is_none();
            let visible = self.layout.visible_pages();
            // At a tiny zoom more pages show than are kept, and nobody selects text there.
            let visible = visible.start..visible.end.min(visible.start + MAX_PAGES / 2);
            if let Some(k) = self.layout.tiles(0.0).into_iter().find(|k| rested && self.prose.is_none() && self.missing(k)) {
                self.draw_tile(k, cx);
            } else if let Some(page) = visible.chain(self.wanted_page()).chain(self.spoken_pages().filter(|_| self.heard)).find(|&p| self.unread(p)) {
                self.read_page(page, cx);
            } else if let Some(page) = self.wanted_thumb().filter(|_| self.thumb_drawing.is_none()) {
                self.draw_thumb(page, cx);
            } else if let Some(k) = self.layout.tiles(self.layout.vh * 0.75).into_iter().find(|k| rested && self.prose.is_none() && self.missing(k)) {
                self.draw_tile(k, cx);
            } else if self.finding && self.finder.busy() && !self.searching {
                self.search_on(cx);
            } else {
                break;
            }
        }
    }

    /// The page of a hit that is to be scrolled to.
    fn wanted_page(&self) -> Option<usize> { self.finder.current().filter(|_| self.reveal).map(|h| h.page) }

    pub(crate) fn is_scanned(&self, page: usize) -> bool { self.document().is_some_and(|d| d.has_scanned_text(page)) }

    fn unread(&self, page: usize) -> bool { !self.reading.contains(&page) && self.pages.get(&page).is_none_or(|p| p.epoch != self.epoch || (self.heard && p.said.is_none()) || p.scanned != self.is_scanned(page)) }

    fn draw_tile(&mut self, k: TileKey, cx: &mut Context<Self>) {
        // Cut at the page's edge, where the box that shows the tile ends too.
        let spot = self.layout.tile_spot(k);
        let tile = Tile { x: k.col * TILE, y: k.row * TILE, width: spot.w as u32, height: spot.h as u32 };
        self.drawing.insert(k);
        let paper = self.paper;
        let draw = move |doc: &Document| look::image_of(doc.render_tile(k.page, k.scale(), tile)?, paper);
        self.answer(cx, draw, move |view, image, cx| {
            view.drawing.remove(&k);
            match image.unwrap_or(Err(Error::Internal)) {
                Ok(image) => {
                    let old = view.tiles.insert(k, Drawn { image, epoch: view.epoch, used: view.frame });
                    view.trash.extend(old.map(|t| t.image));
                }
                Err(e) => { view.failed.insert(k.page, e); }
            }
            cx.notify();
        });
    }

    fn read_page(&mut self, page: usize, cx: &mut Context<Self>) {
        self.reading.insert(page);
        let (heard, read_only) = (self.heard, self.read_only);
        let read = move |doc: &Document| {
            // Asked first, so that a text that comes in between is read again.
            let scanned = doc.has_scanned_text(page);
            let (text, links) = (doc.text(page).unwrap_or_default(), doc.links(page).unwrap_or_default());
            let said = heard.then(|| tell(&text, &doc.structure(page).unwrap_or_default(), &links).into());
            let fields = if read_only { Vec::new() } else { doc.fields(page).unwrap_or_default() };
            (text, links, said, fields, doc.annotations(page).unwrap_or_default(), scanned)
        };
        self.answer(cx, read, move |view, read, cx| {
            view.reading.remove(&page);
            let (text, links, said, fields, marks, scanned) = read.unwrap_or_default();
            view.marking.read(page, marks);
            if view.pages.len() >= MAX_PAGES {
                let oldest = view.pages.iter().min_by_key(|p| p.1.used).map(|p| *p.0);
                oldest.map(|p| view.pages.remove(&p));
            }
            view.pages.insert(page, PageData { text: Arc::new(text), links, said, fields, scanned, epoch: view.epoch, used: view.frame });
            cx.notify();
        });
    }

    /// Searches the next pages, as many as fit in a slice of time.
    fn search_on(&mut self, cx: &mut Context<Self>) {
        self.searching = true;
        let (query, options) = (self.finder.query.clone(), self.finder.options);
        let next: Vec<(usize, Option<Arc<str>>)> = self.finder.wants(256).into_iter().map(|p| (p, self.plain[p].clone())).collect();
        let (asked, scans) = (query.clone(), self.scanning.read);
        let look = move |doc: &Document| {
            let begun = Instant::now();
            let mut out = Vec::new();
            for (page, known) in next {
                // Pages with little text may be scans, which the search bar then offers to read.
                let little = |text: &str| text.len() < 1000 && !doc.has_scanned_text(page);
                let scan = known.is_none();
                let text = known.unwrap_or_else(|| doc.text(page).map_or("".into(), |t| t.text.into()));
                let scan = (scan && little(&text)).then(|| doc.is_scan(page) == Ok(true));
                let found = find_with(&text, &query, options);
                out.push((page, text, found, scan));
                if begun.elapsed() > SEARCH_SLICE { break; }
            }
            out
        };
        self.answer(cx, look, move |view, found, cx| {
            // A page got more text meanwhile, and the search goes on from there.
            if view.scanning.read != scans { return; }
            for (page, .., scan) in found.iter().flatten() { if let Some(scan) = scan { view.scanning.found(*page, *scan); } }
            // The query changed meanwhile, and another job is out for it or will be.
            if (&view.finder.query, view.finder.options) != (&asked, options) {
                for (page, text, ..) in found.into_iter().flatten() { view.plain[page] = Some(text); }
                return;
            }
            view.searching = false;
            let next = view.finder.wants(1);
            let Some(found) = found.filter(|f| f.first().map(|f| f.0) == next.first().copied()) else {
                // A page that cannot even be read holds no hits.
                view.finder.found(Vec::new());
                return cx.notify();
            };
            for (page, text, ranges, _) in found {
                view.plain[page] = Some(text);
                if view.finder.found(ranges) { view.reveal = !std::mem::take(&mut view.scanning.calm); }
            }
            cx.notify();
        });
    }

    /// Brings the view up to date before it is painted: its size, what lies in it, and what it still needs.
    pub(crate) fn prepare(&mut self, vw: f64, vh: f64, backing: f64, window: &mut Window, cx: &mut Context<Self>) {
        self.frame += 1;
        self.layout.resize(vw, vh, backing);
        if let Some(to) = self.start.take() { self.layout.follow(to); }
        self.settle_in();
        self.drag_scroll(window);
        self.roll(window, cx);
        if self.reveal {
            if let Some(hit) = self.finder.current().cloned() {
                if let Some(data) = self.pages.get(&hit.page).filter(|p| p.epoch == self.epoch && p.scanned == self.is_scanned(hit.page)) {
                    self.reveal = false;
                    match data.text.rects(hit.range).first() {
                        Some(&area) => self.layout.reveal(hit.page, area),
                        None => self.layout.go_to(hit.page),
                    }
                }
            } else { self.reveal = false; }
        }
        self.tell(cx);
        let now = Instant::now();
        if let Some(until) = self.resting {
            if until <= now { self.resting = None; } else { window.request_animation_frame(); }
        }
        for page in self.layout.visible_pages() {
            if let Some(p) = self.pages.get_mut(&page) { p.used = self.frame; }
        }
        self.pump(cx);
        self.read_next_scan(cx);
        self.make_room();
        for image in self.trash.drain(..) { let _ = window.drop_image(image); }
    }

    /// What is searched for, while it is.
    pub(crate) fn searched(&self) -> Option<(&str, FindOptions)> { Some((self.finder.query.as_str(), self.finder.options)).filter(|q| self.finding && !q.0.is_empty()) }

    /// The page of a hit the reader just asked for.
    pub(crate) fn found_page(&mut self) -> Option<usize> {
        if !std::mem::take(&mut self.reveal) { return None; }
        self.finder.current().map(|h| h.page)
    }

    /// The tiles to paint, each with its place. Tiles of another size stand in until the right ones are there.
    pub(crate) fn shown_tiles(&mut self) -> Vec<(Spot, Arc<RenderImage>)> {
        let wanted = self.layout.tiles(0.0);
        let waiting: HashSet<usize> = wanted.iter().filter(|k| !self.tiles.contains_key(k)).map(|k| k.page).collect();
        let scale = self.layout.scale();
        let mut out = Vec::new();
        for (k, t) in &mut self.tiles {
            let right = k.scale() == scale;
            if !right && !waiting.contains(&k.page) { continue; }
            let spot = self.layout.tile_spot(*k);
            if !self.layout.shows(spot) { continue; }
            t.used = self.frame;
            // The nearest size goes on top.
            let off = if right { 0.0 } else { (k.scale() / scale).ln().abs() };
            out.push((off, k.scale(), spot, t.image.clone()));
        }
        out.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.total_cmp(&b.1)));
        out.into_iter().map(|t| (t.2, t.3)).collect()
    }

    /// Lets go of the tiles unused for longest once there are too many.
    fn make_room(&mut self) {
        if self.tiles.len() <= MAX_TILES { return; }
        let mut old: Vec<(u64, TileKey)> = self.tiles.iter().map(|(k, t)| (t.used, *k)).filter(|t| t.0 + 1 < self.frame).collect();
        old.sort_by_key(|t| t.0);
        for (_, k) in old.into_iter().take(self.tiles.len() - MAX_TILES) {
            self.trash.extend(self.tiles.remove(&k).map(|t| t.image));
        }
    }

    pub(crate) fn failure(&self, page: usize) -> Option<SharedString> { self.failed.get(&page).map(|_| self.words.bad_page.clone()) }

    /// The boxes to highlight on a page, with their colors.
    pub(crate) fn highlights(&self, page: usize) -> Vec<(Rect, Hsla)> {
        let mut out: Vec<(Rect, Hsla)> = self.tints.iter().filter(|t| t.0 == page).map(|t| (t.1, t.2)).collect();
        let Some(data) = self.pages.get(&page) else { return out };
        let mut add = |range: Range<usize>, color: Hsla| out.extend(data.text.rects(range).into_iter().map(|r| (r, color)));
        if self.finding {
            let current = self.finder.current();
            for hit in self.finder.on_page(page) { add(hit.range.clone(), if Some(hit) == current { self.theme.current_hit } else { self.theme.hit }); }
        }
        if let Some(s) = self.selection { add(s.of(page, &data.text), self.theme.selection); }
        out.extend(self.said_boxes(page, &data.text).into_iter().map(|r| (r, self.theme.selection)));
        out
    }

    // The pointer. Places are in device pixels from the view's top left corner.

    fn under(&self, x: f64, y: f64) -> Over {
        if self.over_bar(x) { return Over::Bar; }
        let m = self.layout.mark_at(x, y);
        let Some(data) = self.pages.get(&m.page) else { return Over::Nothing };
        let inside = |r: &Rect| m.x >= r.x0 && m.x <= r.x1 && m.y >= r.y0 && m.y <= r.y1;
        if let Some(i) = data.fields.iter().rposition(|f| can_fill(f) && inside(&f.area)) { return Over::Field { page: m.page, i }; }
        // Later links lie on top of earlier ones.
        if let Some(i) = data.links.iter().rposition(|l| l.target != Target::Nothing && l.areas.iter().any(inside)) {
            return Over::Link { page: m.page, i };
        }
        if nearest(&data.text, m.x, m.y).is_some_and(|n| n.2 < 3.0) { Over::Text } else { Over::Nothing }
    }

    fn over_bar(&self, x: f64) -> bool { !self.presenting() && self.layout.thumb().is_some() && x >= self.layout.vw - 14.0 * self.layout.backing }

    pub(crate) fn press(&mut self, x: f64, y: f64, clicks: usize, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.document().is_none() { return; }
        self.forget_scan_note();
        if let Some((top, height)) = self.layout.thumb().filter(|_| self.over_bar(x)) {
            let grip = if y >= top && y <= top + height { y - top } else { height / 2.0 };
            self.drag = Drag::Thumb { grip };
            self.layout.drag_thumb(y - grip);
            return self.moved(cx);
        }
        if self.press_mark(x, y, window, cx) { return self.leave_field(window, cx); }
        if self.tool == Tool::EditText && !self.presenting() {
            self.leave_field(window, cx);
            return self.press_line(x, y, cx);
        }
        if self.tool == Tool::EditPicture && !self.presenting() {
            self.leave_field(window, cx);
            return self.press_picture(x, y, extend, cx);
        }
        let boxing = matches!(self.tool, Tool::Zoom | Tool::Picture | Tool::Measure | Tool::Redact) && !self.presenting();
        let under = if boxing { Over::Nothing } else { self.under(x, y) };
        if let Over::Field { page, i } = under {
            self.selection = None;
            if let Some(field) = self.pages.get(&page).and_then(|p| p.fields.get(i)).cloned() { self.enter_field(page, field, true, window, cx); }
            return cx.notify();
        }
        self.leave_field(window, cx);
        self.stops.at = None;
        self.pressed = match under {
            Over::Link { page, i } if clicks == 1 && !extend => Some((page, i, x, y)),
            _ => None,
        };
        if self.presenting() && self.pressed.is_none() { self.flip(!extend, cx); return; }
        if !self.presenting() && self.use_tool(x, y, clicks, extend, cx) { return; }
        let head = self.layout.mark_at(x, y);
        let unit = match clicks { 0 | 1 => Unit::Letter, 2 => Unit::Word, _ => Unit::Line };
        self.selection = Some(match self.selection.filter(|s| extend && !s.all) {
            Some(s) => Selection { head, ..s },
            None => Selection { anchor: head, head, unit, all: false },
        });
        self.drag = Drag::Select { x, y };
        self.dragged = Instant::now();
        cx.notify();
    }

    pub(crate) fn point(&mut self, x: f64, y: f64, inside: bool, cx: &mut Context<Self>) {
        match self.drag {
            Drag::Thumb { grip } => {
                self.layout.drag_thumb(y - grip);
                self.moved(cx);
            }
            Drag::Pan { x: from, y: top } => {
                self.keep_press(x, y);
                self.drag = Drag::Pan { x, y };
                self.pan(x - from, y - top, cx);
            }
            Drag::Box { from, back, .. } => {
                self.drag = Drag::Box { from, to: (x, y), back };
                cx.notify();
            }
            Drag::Select { .. } => {
                self.keep_press(x, y);
                self.drag = Drag::Select { x, y };
                self.drag_to(x, y);
                cx.notify();
            }
            Drag::Mark => self.drag_mark(x, y, cx),
            Drag::Picture => self.drag_picture(x, y, cx),
            Drag::None => {
                if self.measure_to(x, y, cx) || self.move_lens(x, y, inside, cx) { return; }
                if self.tool == Tool::EditText && inside && !self.presenting() { self.hover_line(x, y, cx); }
                if self.tool == Tool::EditPicture && inside && !self.presenting() { self.hover_picture(x, y, cx); }
                let over = if inside { self.under(x, y) } else { Over::Nothing };
                if over != self.over { self.over = over; cx.notify(); }
            }
        }
    }

    /// A press on a link that moves on is no click.
    fn keep_press(&mut self, x: f64, y: f64) {
        let far = 4.0 * self.layout.backing;
        if self.pressed.is_some_and(|p| (p.2 - x).abs() + (p.3 - y).abs() > far) { self.pressed = None; }
    }

    pub(crate) fn dragging(&self) -> bool { self.drag != Drag::None }

    pub(crate) fn release(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.release_mark(window, cx);
        if self.drag == Drag::Picture { self.drop_picture(cx); }
        if let Drag::Box { from, to, back } = std::mem::replace(&mut self.drag, Drag::None) { self.end_box(from, to, back, cx); }
        // A click that took nothing leaves nothing selected.
        if let Some(s) = self.selection.filter(|s| !s.all && s.anchor == s.head) {
            if self.pages.get(&s.head.page).is_none_or(|p| s.of(s.head.page, &p.text).is_empty()) { self.selection = None; }
        }
        if let Some((page, i, ..)) = self.pressed.take() {
            self.selection = None;
            self.over = Over::Nothing;
            self.follow_link(page, i, window, cx);
        }
        cx.notify();
    }

    fn drag_to(&mut self, x: f64, y: f64) {
        let head = self.layout.mark_at(x, y);
        if let Some(s) = &mut self.selection { s.head = head; }
    }

    /// Scrolls while a selection is dragged past the top or the bottom, faster the further out.
    fn drag_scroll(&mut self, window: &mut Window) {
        let Drag::Select { x, y } = self.drag else { return };
        let past = if y < 0.0 { y } else { (y - self.layout.vh).max(0.0) };
        let now = Instant::now();
        let passed = (now - self.dragged).as_secs_f64().min(0.1);
        self.dragged = now;
        if past == 0.0 { return; }
        let from = self.layout.y;
        self.layout.scroll(0.0, (past * 18.0 * passed).abs().max(1.0).copysign(past));
        self.drag_to(x, y);
        if self.layout.y != from { window.request_animation_frame(); }
    }

    pub(crate) fn wheel(&mut self, dx: f64, dy: f64, cx: &mut Context<Self>) {
        self.scroll_on(-dx, -dy, false, cx);
    }

    /// Zooms by a gesture, around the pointer.
    pub(crate) fn zoom_by(&mut self, factor: f64, x: f64, y: f64, cx: &mut Context<Self>) {
        self.layout.zoom_to(self.layout.zoom * factor, x, y);
        self.resting = Some(Instant::now() + REST);
        self.moved(cx);
    }

    fn scroll_points(&mut self, dx: f64, dy: f64, cx: &mut Context<Self>) {
        let k = self.layout.backing;
        self.scroll_on(dx * k, dy * k, true, cx);
    }

    fn scroll_screens(&mut self, screens: f64, cx: &mut Context<Self>) {
        self.scroll_on(0.0, self.layout.vh * screens, true, cx);
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.about { return self.show_properties(false, cx); }
        if self.print.is_some() { return self.close_print(window, cx); }
        if self.showing_page_line() { return self.close_page_line(window, cx); }
        if self.showing_handwriting() { return self.close_handwriting(window, cx); }
        if self.form.open.is_some() { return self.drop_field(window, cx); }
        if self.editing_line() { return self.close_line(cx); }
        if self.dismiss_mark() || self.drop_picked() { return cx.notify(); }
        if self.leave_stop(window, cx) { return; }
        if self.close_voices(cx) { return; }
        if self.finding { return self.close_search(window, cx); }
        if self.presenting() { return self.end_presentation(window, cx); }
        if self.motion_stops(cx) { return; }
        if self.reading_aloud() { return self.stop_aloud(cx); }
        if self.measuring.forget() || self.redacting.forget() { return cx.notify(); }
        if self.tool != Tool::Text { return self.set_tool(Tool::Text, cx); }
        // With nothing of its own to leave, the key is the host's.
        if self.selection.take().is_none() { cx.propagate(); }
        cx.notify();
    }

    /// Where the link the keyboard is at leads, or the one under the pointer.
    fn hint(&self) -> Option<SharedString> {
        self.handwriting_hint().or_else(|| self.line_note()).or_else(|| self.picture_note_shown()).or_else(|| self.scan_hint()).or_else(|| self.measured()).or_else(|| self.stop_hint()).or_else(|| if let Over::Link { page, i } = self.over { self.leads_to(page, i) } else { None })
    }

    fn button(&self, id: &'static str, label: impl Into<SharedString>, cx: &mut Context<Self>, act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static) -> gpui::Stateful<gpui::Div> {
        let label: SharedString = label.into();
        let hover = self.theme.text.opacity(0.12);
        div()
            .id(id)
            .debug_selector(move || id.to_string())
            .role(Role::Button)
            .aria_label(label.clone())
            .px_2()
            .rounded_md()
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .child(label)
            .on_click(cx.listener(move |view, _, window, cx| act(view, window, cx)))
    }

    /// A button that stays down while it is on.
    fn switch(&self, id: &'static str, label: impl Into<SharedString>, on: bool, cx: &mut Context<Self>, act: impl Fn(&mut Self, &mut Context<Self>) + 'static) -> impl IntoElement {
        let down = self.theme.selection;
        let label: SharedString = label.into();
        let name = if id == "case" { self.words.match_case.clone() } else { label.clone() };
        div().rounded_md().when(on, |d| d.bg(down)).child(self.button(id, label, cx, move |view, _, cx| act(view, cx)).aria_label(name).aria_toggled(if on { Toggled::True } else { Toggled::False }))
    }

    fn field(&self, input: &Entity<Input>, width: Pixels) -> impl IntoElement {
        div().w(width).h(px(26.0)).px_2().rounded_md().border_1().border_color(self.theme.border).bg(self.theme.background).child(input.clone())
    }

    fn search_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap_2()
            .p_1()
            .bg(self.theme.panel)
            .border_b_1()
            .border_color(self.theme.border)
            .child(self.field(&self.query, px(260.0)))
            .child(self.button("previous", "‹", cx, |view, _, cx| view.previous_hit(cx)).aria_label(self.words.previous_match.clone()))
            .child(self.button("next", "›", cx, |view, _, cx| view.next_hit(cx)).aria_label(self.words.next_match.clone()))
            .child(self.switch("case", "Aa", self.find_options.match_case, cx, |view, cx| {
                view.set_find_options(FindOptions { match_case: !view.find_options.match_case, ..view.find_options }, cx);
            }))
            .child(self.switch("words", self.words.whole_words.clone(), self.find_options.whole_words, cx, |view, cx| {
                view.set_find_options(FindOptions { whole_words: !view.find_options.whole_words, ..view.find_options }, cx);
            }))
            .child(div().id("summary").role(Role::Status).aria_value(self.finder.summary(&self.words)).flex_1().child(self.finder.summary(&self.words)))
            .children(self.scans_in_search(cx))
            .child(self.button("close", "×", cx, |view, window, cx| view.close_search(window, cx)).aria_label(self.words.close_search.clone()))
    }

    /// What stands in for the pages while there are none.
    fn notice_box(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let text = self.notice().filter(|_| !self.host_controls)?;
        let middle = || div().absolute().size_full().flex().items_center().justify_center();
        match self.state {
            State::Locked => {
                let panel = div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .rounded_lg()
                    .bg(self.theme.panel)
                    .border_1()
                    .border_color(self.theme.border)
                    .child(text)
                    .child(self.field(&self.password, px(320.0)))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .child(if self.wrong_password { self.words.wrong_password.clone() } else { "".into() })
                            .child(self.button("unlock", self.words.unlock.clone(), cx, |view, _, cx| view.try_password(cx))),
                    );
                Some(middle().child(panel).into_any_element())
            }
            _ => Some(middle().child(text).into_any_element()),
        }
    }
}

impl Render for PdfView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The keyboard belongs in the password box as long as the view has it.
        if !self.host_controls && matches!(self.state, State::Locked) && self.focus.is_focused(window) { window.focus(&self.password.focus_handle(cx), cx); }
        if self.document().is_some() && self.password.focus_handle(cx).is_focused(window) { window.focus(&self.focus, cx); }
        if self.stops.at.is_none() && self.stops.focus.is_focused(window) { window.focus(&self.focus, cx); }
        self.focus_line(window, cx);
        self.heard = window.is_a11y_active();
        use actions::*;
        div()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .key_context("PdfView")
            .bg(self.backdrop())
            .text_color(self.theme.text)
            .text_sm()
            .on_action(cx.listener(|v, _: &Copy, _, cx| v.copy(cx)))
            .on_action(cx.listener(|v, _: &SelectAll, _, cx| v.select_all(cx)))
            .on_action(cx.listener(|v, _: &Find, window, cx| if v.host_controls { cx.propagate() } else { v.show_search(window, cx) }))
            .on_action(cx.listener(|v, _: &FindNext, _, cx| v.next_hit(cx)))
            .on_action(cx.listener(|v, _: &FindPrevious, _, cx| v.previous_hit(cx)))
            .on_action(cx.listener(|v, _: &ZoomIn, _, cx| v.zoom_in(cx)))
            .on_action(cx.listener(|v, _: &ZoomOut, _, cx| v.zoom_out(cx)))
            .on_action(cx.listener(|v, _: &ActualSize, _, cx| if !v.resize_text(None, cx) { v.set_zoom(1.0, cx) }))
            .on_action(cx.listener(|v, _: &FitWidth, _, cx| v.fit_width(cx)))
            .on_action(cx.listener(|v, _: &FitPage, _, cx| v.fit_page(cx)))
            .on_action(cx.listener(|v, _: &NextPage, _, cx| v.next_page(cx)))
            .on_action(cx.listener(|v, _: &PreviousPage, _, cx| v.previous_page(cx)))
            .on_action(cx.listener(|v, _: &FirstPage, _, cx| v.go_to_page(0, cx)))
            .on_action(cx.listener(|v, _: &LastPage, _, cx| v.go_to_page(v.page_count().saturating_sub(1), cx)))
            .on_action(cx.listener(|v, _: &LineUp, _, cx| if !v.change_speed(false, cx) && !v.move_row(false, cx) { v.scroll_points(0.0, -LINE, cx) }))
            .on_action(cx.listener(|v, _: &LineDown, _, cx| if !v.change_speed(true, cx) && !v.move_row(true, cx) { v.scroll_points(0.0, LINE, cx) }))
            .on_action(cx.listener(|v, _: &LineLeft, _, cx| if !v.flip(false, cx) { v.scroll_points(-LINE, 0.0, cx) }))
            .on_action(cx.listener(|v, _: &LineRight, _, cx| if !v.flip(true, cx) { v.scroll_points(LINE, 0.0, cx) }))
            .on_action(cx.listener(|v, _: &ScreenUp, _, cx| v.scroll_screens(-0.9, cx)))
            .on_action(cx.listener(|v, _: &ScreenDown, _, cx| v.scroll_screens(0.9, cx)))
            .on_action(cx.listener(|v, _: &GoBack, _, cx| v.go_back(cx)))
            .on_action(cx.listener(|v, _: &Toggle, window, cx| if !v.toggle_field(window, cx) { v.scroll_screens(0.9, cx) }))
            // Past the last link or field these keys are the host's.
            .on_action(cx.listener(|v, _: &NextField, window, cx| if v.in_field() { v.next_field(true, window, cx) } else { v.next_stop(true, window, cx) }))
            .on_action(cx.listener(|v, _: &PreviousField, window, cx| if v.in_field() { v.next_field(false, window, cx) } else { v.next_stop(false, window, cx) }))
            .on_action(cx.listener(|v, _: &LeaveField, window, cx| if v.in_field() { v.leave_field(window, cx) } else if !v.follow_stop(window, cx) { cx.propagate() }))
            .on_action(cx.listener(|v, _: &MatchCase, _, cx| v.set_find_options(FindOptions { match_case: !v.find_options.match_case, ..v.find_options }, cx)))
            .on_action(cx.listener(|v, _: &WholeWords, _, cx| v.set_find_options(FindOptions { whole_words: !v.find_options.whole_words, ..v.find_options }, cx)))
            .on_action(cx.listener(|v, _: &MatchAccents, _, cx| v.set_find_options(FindOptions { accents: !v.find_options.accents, ..v.find_options }, cx)))
            .on_action(cx.listener(|v, _: &AutoScroll, _, cx| v.toggle_auto_scroll(cx)))
            .on_action(cx.listener(|v, _: &OneColumn, _, cx| v.set_flow(Flow { across: Across::One, ..v.flow() }, cx)))
            .on_action(cx.listener(|v, _: &TwoColumns, _, cx| v.set_flow(Flow { across: Across::Two, ..v.flow() }, cx)))
            .on_action(cx.listener(|v, _: &BookColumns, _, cx| v.set_flow(Flow { across: Across::Book, ..v.flow() }, cx)))
            .on_action(cx.listener(|v, _: &OneAtATime, _, cx| v.set_flow(Flow { paged: !v.flow().paged, ..v.flow() }, cx)))
            .on_action(cx.listener(|v, _: &TurnRight, _, cx| v.turn(1, cx)))
            .on_action(cx.listener(|v, _: &TurnLeft, _, cx| v.turn(-1, cx)))
            .on_action(cx.listener(|v, _: &Reflow, _, cx| v.set_reading(!v.is_reading(), cx)))
            .on_action(cx.listener(|v, _: &ReadAloud, _, cx| v.toggle_aloud(cx)))
            .on_action(cx.listener(|v, _: &ReadScans, _, cx| if v.scans_read().is_some() { v.stop_reading_scans(cx) } else { v.read_scans(cx) }))
            .on_action(cx.listener(|v, _: &NextPaper, _, cx| {
                let next = match v.paper() { Paper::White => Paper::Night, Paper::Night => Paper::Sepia, _ => Paper::White };
                v.set_paper(next, cx);
            }))
            .on_action(cx.listener(|v, _: &Present, window, cx| if v.presenting() { v.end_presentation(window, cx) } else { v.present(window, cx) }))
            .on_action(cx.listener(|v, _: &EndPresentation, window, cx| v.end_presentation(window, cx)))
            .on_action(cx.listener(|v, _: &TextTool, _, cx| v.set_tool(Tool::Text, cx)))
            .on_action(cx.listener(|v, _: &HandTool, _, cx| v.set_tool(Tool::Hand, cx)))
            .on_action(cx.listener(|v, _: &ZoomTool, _, cx| v.set_tool(Tool::Zoom, cx)))
            .on_action(cx.listener(|v, _: &MeasureTool, _, cx| v.set_tool(Tool::Measure, cx)))
            .on_action(cx.listener(|v, _: &MagnifyTool, _, cx| v.set_tool(Tool::Magnify, cx)))
            .on_action(cx.listener(|v, _: &RedactTool, _, cx| if v.can_redact() { v.set_tool(Tool::Redact, cx) }))
            .on_action(cx.listener(|v, _: &EditTextTool, _, cx| if v.can_edit_text() { v.set_tool(Tool::EditText, cx) }))
            .on_action(cx.listener(|v, _: &EditPictureTool, _, cx| if v.can_edit_pictures() { v.set_tool(Tool::EditPicture, cx) }))
            .on_action(cx.listener(|v, _: &PictureTool, _, cx| v.set_tool(Tool::Picture, cx)))
            .on_action(cx.listener(|v, _: &Properties, _, cx| if v.host_controls { cx.propagate() } else { v.show_properties(!v.about, cx) }))
            .on_action(cx.listener(|v, _: &Print, window, cx| if v.host_controls { cx.propagate() } else { v.show_print(window, cx) }))
            .on_action(cx.listener(|v, _: &Annotate, window, cx| if v.host_controls { cx.propagate() } else { v.set_annotating(!v.annotating(), window, cx) }))
            // With nothing to do, these keys are the host's.
            .on_action(cx.listener(|v, _: &Undo, _, cx| if v.can_undo().0 { v.undo(cx) } else { cx.propagate() }))
            .on_action(cx.listener(|v, _: &Redo, _, cx| if v.can_undo().1 { v.redo(cx) } else { cx.propagate() }))
            .on_action(cx.listener(|v, _: &DeleteAnnotation, _, cx| if !v.delete_picked(cx) && !v.delete_picture(cx) { cx.propagate() }))
            .on_action(cx.listener(|v, _: &Dismiss, window, cx| v.dismiss(window, cx)))
            .on_mouse_down(MouseButton::Navigate(gpui::NavigationDirection::Back), cx.listener(|v, _, _, cx| v.go_back(cx)))
            .when(self.annotating() && !self.host_controls && !self.presenting() && self.document().is_some(), |d| d.child(self.mark_bar(cx)))
            .when(self.tool == Tool::Redact && !self.host_controls && !self.presenting() && self.document().is_some(), |d| d.child(self.redact_bar(cx)))
            .when(self.tool == Tool::EditText && !self.host_controls && !self.presenting() && self.document().is_some(), |d| d.child(self.line_bar(cx)))
            .when(self.tool == Tool::EditPicture && !self.host_controls && !self.presenting() && self.document().is_some(), |d| d.child(self.picture_bar(cx)))
            .when(self.reading_aloud() && !self.host_controls && !self.presenting(), |d| d.child(self.aloud_bar(cx)))
            .when(self.finding && !self.host_controls && self.document().is_some(), |d| d.child(self.search_bar(cx)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    // Only around the pages: in the boxes over them, keys such as the space bar have to type.
                    .child(
                        div()
                            .id("pages")
                            .role(Role::Document)
                            .aria_label(self.info.title.clone())
                            .absolute()
                            .size_full()
                            .overflow_hidden()
                            .key_context("PdfPages")
                            .debug_selector(|| "pages".into())
                            .track_focus(&self.focus)
                            .map(|d| match self.reading_list(window, cx) {
                                Some(text) => d.child(text),
                                None => d.child(pages(cx.entity())).when(self.heard, |d| d.children(self.spoken(cx))).children(self.stop_ring()),
                            }),
                    )
                    .children(self.field_box(cx))
                    .children(self.writing_box())
                    .children(self.line_box())
                    .children(self.notice_box(cx))
                    .children(self.voices_box(cx))
                    .children(self.print_box(cx))
                    .children(self.handwriting_box(cx))
                    .children(self.page_line_box(cx))
                    .children(self.about_box(cx))
                    .children(self.hint().map(|hint| {
                        div()
                            .absolute()
                            .left_0()
                            .bottom_0()
                            .max_w_full()
                            .px_2()
                            .bg(self.theme.panel)
                            .truncate()
                            .child(hint)
                    })),
            )
    }
}

#[cfg(test)]
pub(crate) mod tests;
