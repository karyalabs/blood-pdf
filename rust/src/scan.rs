//! Text that pages only have as a picture, such as scans: which pages those are, and the words that a reader of the system found there, which then
//! count as the page's text.

use std::{collections::BTreeMap, ops::Range, sync::{atomic::{AtomicBool, Ordering}, Mutex, MutexGuard}, time::{Duration, Instant}};

use super::{look::Look, structure::{wide, Break, Part, Role, Structure}, Bitmap, Document, Edit, Error, PageText, Rect};

#[cfg(all(feature = "scans", target_vendor = "apple"))]
#[path = "scan/vision.rs"]
mod system;
#[cfg(all(feature = "scans", windows))]
#[path = "scan/windows.rs"]
mod system;
#[cfg(all(feature = "scans", not(any(target_vendor = "apple", windows))))]
#[path = "scan/tesseract.rs"]
mod system;

#[path = "scan/save.rs"]
mod save;

pub(crate) use save::put_in;

/// A word in a picture of text.
#[derive(Debug, Clone, PartialEq)]
pub struct ScannedWord {
    pub text: String,
    pub area: Rect,
}

/// A line of them, from its beginning to its end.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ScannedLine {
    pub words: Vec<ScannedWord>,
    /// A paragraph begins here.
    pub begins: bool,
}

/// Why a picture was not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanError {
    /// The system has nothing that reads pictures, or not for any language of this reader.
    NoReader,
    /// It was told to stop.
    Stopped,
    /// The page could not be drawn, or changed meanwhile.
    Page(Error),
    /// What the reader said.
    Failed(String),
}

impl std::fmt::Display for ScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ScanError::NoReader => f.write_str("nothing on this system reads text in pictures"),
            ScanError::Stopped => f.write_str("stopped"),
            ScanError::Page(e) => e.fmt(f),
            ScanError::Failed(e) => f.write_str(e),
        }
    }
}

impl std::error::Error for ScanError {}

/// What reads the text in a picture. An app can bring its own.
pub trait ScanReader: Send + Sync {
    /// The lines in reading order, with places in pixels of `picture`, which is opaque. `languages` such as `en-US` are likely ones, the likeliest first.
    /// May take seconds, so not for the thread that draws a window. Ends early once `stop` is true.
    fn read(&self, picture: &Bitmap, languages: &[String], stop: &AtomicBool) -> Result<Vec<ScannedLine>, ScanError>;
    /// The most pixels that a side of a picture may have.
    fn largest(&self) -> u32 { 8000 }
}

/// The reader that the system has: Vision on Apple's systems, `Windows.Media.Ocr` on Windows, and elsewhere the program Tesseract when it is
/// installed. All of them work on this computer, and nothing is sent anywhere.
#[cfg(feature = "scans")]
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemReader;

#[cfg(feature = "scans")]
impl ScanReader for SystemReader {
    fn read(&self, picture: &Bitmap, languages: &[String], stop: &AtomicBool) -> Result<Vec<ScannedLine>, ScanError> {
        if stop.load(Ordering::Relaxed) { return Err(ScanError::Stopped); }
        system::read(picture, languages, stop)
    }

    fn largest(&self) -> u32 { system::largest() }
}

/// Pages with fewer letters than this may be scans, with no more than a stamp or a page number on them.
const FEW: usize = 100;
/// What readers want letters in print to be drawn at.
const DOTS_PER_INCH: f64 = 300.0;
/// Pixels of a picture to read, at most: A3 at 300 dots per inch has 17 million.
const MOST_PIXELS: f64 = 25_000_000.0;

/// What was found on one page, in points, on a page of `size` that was turned by `turns` quarters.
pub(crate) struct Scanned {
    lines: Vec<ScannedLine>,
    size: (f32, f32),
    turns: i32,
}

/// What [`Document::text`] and the like need of the scans. An app that never has one read does not carry the code, since only
/// [`Document::set_scanned_text`] names it.
pub(crate) trait Overlay: Send + Sync {
    fn put(&self, page: usize, found: Option<Scanned>);
    fn has(&self, page: usize) -> bool;
    /// Puts the words behind those that the page has.
    fn add(&self, page: usize, turns: i32, text: &mut PageText);
    fn add_parts(&self, page: usize, turns: i32, parts: &mut Structure);
    /// What was found on a page, with places as the file shows it, without turning the view.
    fn lines(&self, page: usize) -> Option<Vec<ScannedLine>>;
}

#[derive(Default)]
struct Scans(Mutex<BTreeMap<usize, Scanned>>);

impl Scans {
    fn pages(&self) -> MutexGuard<'_, BTreeMap<usize, Scanned>> { self.0.lock().unwrap_or_else(|e| e.into_inner()) }
}

impl Overlay for Scans {
    fn put(&self, page: usize, found: Option<Scanned>) {
        let mut pages = self.pages();
        match found { Some(found) => pages.insert(page, found), None => pages.remove(&page) };
    }

    fn has(&self, page: usize) -> bool { self.pages().contains_key(&page) }

    fn add(&self, page: usize, turns: i32, text: &mut PageText) {
        let pages = self.pages();
        let Some(found) = pages.get(&page) else { return };
        let set = found.set(text.text.len(), turns);
        text.text.push_str(&set.text);
        text.chars.extend(set.chars);
    }

    fn add_parts(&self, page: usize, turns: i32, parts: &mut Structure) {
        let pages = self.pages();
        let Some(found) = pages.get(&page) else { return };
        let set = found.set(parts.text.len(), turns);
        parts.text.push_str(&set.text);
        parts.breaks.extend(set.breaks);
        parts.parts.extend(set.parts);
    }

    fn lines(&self, page: usize) -> Option<Vec<ScannedLine>> {
        let pages = self.pages();
        let found = pages.get(&page)?;
        let mut lines: Vec<ScannedLine> = found.lines.iter().filter(|l| !l.words.is_empty()).cloned().collect();
        for word in lines.iter_mut().flat_map(|l| &mut l.words) { word.area = turn(word.area, found.size, -found.turns); }
        Some(lines)
    }
}

impl ScannedLine {
    /// Its words with their places. On a level line all are as high as it is, so that a selection looks even.
    fn leveled(&self) -> Vec<(&str, Rect)> {
        let Some(around) = self.words.iter().map(|w| w.area).reduce(union) else { return Vec::new() };
        let mut heights: Vec<f32> = self.words.iter().map(|w| w.area.y1 - w.area.y0).collect();
        heights.sort_by(f32::total_cmp);
        let level = around.y1 - around.y0 < heights[heights.len() / 2] * 1.7;
        self.words.iter().map(|w| (w.text.as_str(), if level { Rect { y0: around.y0, y1: around.y1, ..w.area } } else { w.area })).collect()
    }
}

/// Whether letters of `word` go from right to left.
fn is_backward(word: &str) -> bool { word.chars().any(|c| matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}')) }

/// The words of a page as text, for behind what the page has.
#[derive(Default)]
struct Set {
    text: String,
    chars: Vec<(u32, Rect)>,
    breaks: Vec<Break>,
    parts: Vec<Part>,
}

impl Scanned {
    /// `from` is how long the page's own text is.
    fn set(&self, from: usize, turns: i32) -> Set {
        let mut out = Set::default();
        let turned = |r: Rect| turn(r, self.size, turns - self.turns);
        let lines: Vec<&ScannedLine> = self.lines.iter().filter(|l| !l.words.is_empty()).collect();
        let mut begun: Option<(usize, Rect)> = None;
        // Room between two words or lines has an empty box.
        let gap = |out: &mut Set, kind: Break, r: Rect| {
            out.chars.push(((from + out.text.len()) as u32, turned(Rect { x0: r.x1, x1: r.x1, y0: r.y1, ..r })));
            out.text.push(if kind == Break::Space { ' ' } else { '\n' });
            out.breaks.push(kind);
        };
        if from > 0 && !lines.is_empty() { gap(&mut out, Break::Block, Rect { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0 }); }
        for (i, line) in lines.iter().enumerate() {
            let around = line.words.iter().map(|w| w.area).reduce(union).unwrap_or(line.words[0].area);
            let start = from + out.text.len();
            begun = Some(begun.map_or((start, around), |b| (b.0, union(b.1, around))));
            for (k, (word, (_, r))) in line.words.iter().zip(line.leveled()).enumerate() {
                let backward = is_backward(&word.text);
                let whole: f32 = word.text.chars().map(breadth).sum::<f32>().max(0.1);
                let mut done = 0.0;
                for c in word.text.chars() {
                    let next = done + breadth(c);
                    let at = |part: f32| r.x0 + (r.x1 - r.x0) * if backward { 1.0 - part / whole } else { part / whole };
                    let (a, b) = (at(done), at(next));
                    out.chars.push(((from + out.text.len()) as u32, turned(Rect { x0: a.min(b), x1: a.max(b), ..r })));
                    out.text.push(c);
                    out.breaks.push(Break::None);
                    done = next;
                }
                let joined = |next: &ScannedWord| word.text.chars().next_back().is_some_and(wide) && next.text.chars().next().is_some_and(wide);
                if line.words.get(k + 1).is_some_and(|n| !joined(n)) { gap(&mut out, Break::Space, r); }
            }
            let next = lines.get(i + 1);
            if next.is_none_or(|n| n.begins) {
                if let Some((start, area)) = begun.take() {
                    let range: Range<usize> = start..from + out.text.len();
                    out.parts.push(Part { role: Role::Paragraph, depth: 0, range, columns: 1, rows: 1, area: Some(turned(area)), alt: String::new(), lang: String::new() });
                }
                if next.is_some() { gap(&mut out, Break::Block, around); }
            } else if let Some(next) = next {
                let mut end = out.text.chars().rev();
                let split = end.next() == Some('-') && end.next().is_some_and(char::is_alphabetic) && next.words[0].text.starts_with(char::is_lowercase);
                gap(&mut out, if split { Break::Join } else { Break::Wrap }, around);
            }
        }
        out
    }
}

/// About how wide a letter is, against most others.
fn breadth(c: char) -> f32 {
    match c {
        'i' | 'j' | 'l' | 'I' | '.' | ',' | ':' | ';' | '!' | '|' | '\'' | '\u{2019}' => 0.5,
        'f' | 't' | 'r' | '(' | ')' | '[' | ']' | '-' => 0.65,
        'm' | 'w' | 'M' | 'W' | '@' | '%' | '\u{2014}' => 1.5,
        _ if c.is_uppercase() => 1.2,
        // A mark goes on the letter before.
        '\u{300}'..='\u{36f}' => 0.0,
        _ => 1.0,
    }
}

fn union(a: Rect, b: Rect) -> Rect { Rect { x0: a.x0.min(b.x0), y0: a.y0.min(b.y0), x1: a.x1.max(b.x1), y1: a.y1.max(b.y1) } }

/// Where `r` lies once its page of `size` was turned clockwise by quarters.
fn turn(mut r: Rect, (mut w, mut h): (f32, f32), quarters: i32) -> Rect {
    for _ in 0..quarters.rem_euclid(4) {
        r = Rect { x0: h - r.y1, y0: r.x0, x1: h - r.y0, y1: r.x1 };
        (w, h) = (h, w);
    }
    r
}

/// Finds where paragraphs begin, for readers that only tell lines: after more room than between the lines before, at another size, or in another column.
#[cfg_attr(not(any(target_vendor = "apple", windows)), allow(dead_code))]
fn part_paragraphs(lines: &mut [ScannedLine]) {
    let mut before: Option<(Rect, Option<f32>)> = None;
    for line in lines {
        let Some(r) = line.words.iter().map(|w| w.area).reduce(union) else { continue };
        let height = r.y1 - r.y0;
        let mut room = None;
        line.begins = before.is_none_or(|(b, last)| {
            let (above, gap) = (b.y1 - b.y0, r.y0 - b.y1);
            let beside = r.x0 > b.x1 || r.x1 < b.x0;
            let sizes = height > above * 1.4 || above > height * 1.4;
            let far = gap > height.max(above) * 0.9 || last.is_some_and(|l| gap > l + height * 0.4);
            let up = gap < -height * 0.5;
            // The first line of a paragraph is set in, or the last one ended early.
            let set_in = r.x0 > b.x0 + height * 0.8 && r.x0 < b.x0 + height * 4.0;
            let begins = beside || sizes || far || up || set_in;
            if !begins { room = Some(gap); }
            begins
        });
        before = Some((r, room));
    }
}

/// Tries again after each of `waits` while a reader that has never worked in this program, which `ready` tells, fails: a system may still be getting it ready.
#[cfg_attr(not(target_vendor = "apple"), allow(dead_code))]
fn once_ready<T>(ready: &AtomicBool, stop: &AtomicBool, waits: &[Duration], mut read: impl FnMut() -> Result<T, ScanError>) -> Result<T, ScanError> {
    let mut waits = waits.iter();
    loop {
        let answer = read();
        if answer.is_ok() { ready.store(true, Ordering::Relaxed); }
        if !matches!(answer, Err(ScanError::Failed(_))) || ready.load(Ordering::Relaxed) { return answer; }
        let Some(wait) = waits.next() else { return answer };
        let begun = Instant::now();
        while begun.elapsed() < *wait {
            if stop.load(Ordering::Relaxed) { return Err(ScanError::Stopped); }
            std::thread::sleep(Duration::from_millis(20).min(*wait));
        }
    }
}

impl Document {
    /// How many quarters clockwise the pages show turned.
    pub(crate) fn view_turns(&self) -> i32 {
        let edits = self.0.edits.lock().unwrap_or_else(|e| e.into_inner());
        edits.iter().map(|e| if let Edit::Look(Look::Turn(q)) = e { *q } else { 0 }).sum::<i32>().rem_euclid(4)
    }

    /// Counts the changes made, other than to how pages show, which may have changed what pictures a page has.
    fn changes(&self) -> usize { self.0.edits.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|e| !matches!(e, Edit::Look(_))).count() }

    /// Whether `page` is mostly pictures and has next to no text of its own, so that a [`ScanReader`] may find some. A scan that another program
    /// has put its text in is none.
    pub fn is_scan(&self, page: usize) -> Result<bool, Error> {
        if self.page_text(page)?.text.chars().filter(|c| !c.is_whitespace()).take(FEW).count() >= FEW { return Ok(false); }
        let (w, h) = self.page_size(page)?;
        let (w, h) = (w as f32, h as f32);
        let shown = |r: Rect| (r.x1.min(w) - r.x0.max(0.0)).max(0.0) * (r.y1.min(h) - r.y0.max(0.0)).max(0.0);
        Ok(self.pictures(page)?.iter().map(|p| shown(p.area)).sum::<f32>() > w * h / 2.0)
    }

    /// Whether the text in the pictures of `page` is known, even if there is none.
    pub fn has_scanned_text(&self, page: usize) -> bool { self.0.scans.get().is_some_and(|s| s.has(page)) }

    /// Puts text that was found in pictures behind the text that `page` has, in every clone of this document, for [`Document::text`],
    /// [`Document::search`] and [`Document::structure`]. Places are in points on the page as shown. Words over text of the page's own are left out. `None` forgets
    /// what was found. [`Document::save`] does not write it, [`crate::NewFile::scanned_text`] does; [`Document::export`] and [`crate::compare`] leave it out.
    pub fn set_scanned_text(&self, page: usize, lines: Option<Vec<ScannedLine>>) -> Result<(), Error> {
        let (w, h) = self.page_size(page)?;
        let own = self.page_text(page)?;
        let covered = |r: &Rect| {
            let (x, y) = ((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0);
            own.chars().any(|(_, c)| x >= c.x0 && x <= c.x1 && y >= c.y0 && y <= c.y1)
        };
        let clean = |mut line: ScannedLine| {
            line.words.retain(|w| !w.text.trim().is_empty() && !covered(&w.area));
            line
        };
        let found = lines.map(|lines| Scanned { lines: lines.into_iter().map(clean).collect(), size: (w as f32, h as f32), turns: self.view_turns() });
        let scans = self.0.scans.get_or_init(|| Box::<Scans>::default());
        scans.put(page, found);
        Ok(())
    }

    /// Draws `page`, has `reader` read it and keeps what it finds, as [`Document::set_scanned_text`] does. Takes seconds. `languages` such as `en-US` are the likely
    /// ones, the likeliest first, and may be empty.
    pub fn read_scan(&self, page: usize, reader: &dyn ScanReader, languages: &[String], stop: &AtomicBool) -> Result<(), ScanError> {
        let (turns, changes) = (self.view_turns(), self.changes());
        let (w, h) = self.page_size(page).map_err(ScanError::Page)?;
        let scale = (DOTS_PER_INCH / 72.0).min((MOST_PIXELS / (w * h)).sqrt()).min(f64::from(reader.largest().saturating_sub(1)) / w.max(h));
        let picture = self.render(page, scale).map_err(ScanError::Page)?;
        if stop.load(Ordering::Relaxed) { return Err(ScanError::Stopped); }
        let mut lines = reader.read(&picture, languages, stop)?;
        for word in lines.iter_mut().flat_map(|l| &mut l.words) {
            let (r, k) = (word.area, scale as f32);
            word.area = Rect { x0: r.x0 / k, y0: r.y0 / k, x1: r.x1 / k, y1: r.y1 / k };
        }
        // What was drawn is not what is there now.
        if (turns, changes) != (self.view_turns(), self.changes()) { return Err(ScanError::Stopped); }
        self.set_scanned_text(page, Some(lines)).map_err(ScanError::Page)
    }

    /// After a change to the pictures of `page`.
    pub(crate) fn forget_scan(&self, page: usize) { if let Some(scans) = self.0.scans.get() { scans.put(page, None); } }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn line(begins: bool, y: f32, words: &[(&str, f32, f32)]) -> ScannedLine {
        ScannedLine { begins, words: words.iter().map(|w| ScannedWord { text: w.0.into(), area: Rect { x0: w.1, y0: y, x1: w.2, y1: y + 10.0 } }).collect() }
    }

    /// 100 by 100 points, all of it a gray picture, and `more`.
    pub(super) fn scan(more: &str) -> Document { Document::open(crate::tests::one_page(&format!("q 100 0 0 100 0 0 cm BI /W 1 /H 1 /BPC 8 /CS /G ID \x7f EI Q {more}"))).unwrap() }

    #[test]
    fn words_from_a_picture_become_the_text_of_the_page() {
        let doc = scan("");
        let (w, h) = doc.page_size(0).unwrap();
        assert!(doc.is_scan(0).unwrap() == (w * h < 20_000.0) && !doc.has_scanned_text(0), "{w} {h}");
        let clone = doc.clone();
        let lines = vec![line(true, 10.0, &[("Read", 10.0, 30.0), ("me", 35.0, 45.0), ("care-", 50.0, 70.0)]), line(false, 22.0, &[("fully", 10.0, 30.0)]), line(true, 50.0, &[("\u{4f60}", 10.0, 20.0), ("\u{597d}", 20.0, 30.0)])];
        doc.set_scanned_text(0, Some(lines)).unwrap();
        let text = clone.text(0).unwrap();
        assert_eq!(text.text, "Read me care-\nfully\n\u{4f60}\u{597d}");
        let hit = text.find("me")[0].clone();
        assert_eq!(text.rects(hit), [Rect { x0: 35.0, y0: 10.0, x1: 45.0, y1: 20.0 }]);
        assert_eq!(clone.search(0..1, "FULLY", Default::default(), 1), [(0, vec![14..19])]);
        let parts = clone.structure(0).unwrap();
        assert_eq!((parts.text.as_str(), parts.breaks.len()), (text.text.as_str(), text.chars.len()));
        assert_eq!(parts.copied(0..parts.text.len()), "Read me carefully\n\n\u{4f60}\u{597d}");
        assert_eq!(parts.parts.iter().filter(|p| p.role == Role::Paragraph).map(|p| &parts.text[p.range.clone()]).collect::<Vec<_>>(), ["Read me care-\nfully", "\u{4f60}\u{597d}"]);
        // The words turn with the page.
        doc.turn_view(1);
        let turned = doc.text(0).unwrap();
        let r = turned.rects(turned.find("me")[0].clone())[0];
        assert!((r.x0 - (h as f32 - 20.0)).abs() < 0.01 && (r.y0 - 35.0).abs() < 0.01 && (r.y1 - 45.0).abs() < 0.01, "{r:?}");
        doc.set_scanned_text(0, None).unwrap();
        assert!(doc.text(0).unwrap().text.is_empty() && !doc.has_scanned_text(0));
    }

    #[test]
    fn a_reader_gets_the_page_and_a_changed_picture_is_forgotten() {
        struct Fixed;
        impl ScanReader for Fixed {
            fn read(&self, picture: &Bitmap, _: &[String], stop: &AtomicBool) -> Result<Vec<ScannedLine>, ScanError> {
                if stop.load(Ordering::Relaxed) { return Err(ScanError::Stopped); }
                let (w, h) = (picture.width as f32, picture.height as f32);
                Ok(vec![ScannedLine { begins: true, words: vec![ScannedWord { text: "all".into(), area: Rect { x0: 0.0, y0: 0.0, x1: w, y1: h } }] }])
            }
            fn largest(&self) -> u32 { 50 }
        }
        let doc = scan("");
        assert_eq!(doc.read_scan(0, &Fixed, &[], &AtomicBool::new(true)), Err(ScanError::Stopped));
        doc.read_scan(0, &Fixed, &[], &AtomicBool::new(false)).unwrap();
        let (w, h) = doc.page_size(0).unwrap();
        let r = doc.text(0).unwrap().rects(0..3)[0];
        assert!((f64::from(r.x1) - w).abs() < 3.0 && (f64::from(r.y1) - h).abs() < 3.0, "{r:?} {w} {h}");
        doc.delete_picture(&doc.pictures(0).unwrap()[0]).unwrap();
        assert!(!doc.has_scanned_text(0) && doc.text(0).unwrap().text.is_empty());
        // Nothing was found there now, but the picture comes back.
        doc.set_scanned_text(0, Some(Vec::new())).unwrap();
        doc.undo_annotation().unwrap();
        assert!(!doc.has_scanned_text(0));
    }

    #[test]
    fn a_reader_that_is_not_ready_is_asked_again() {
        let (ready, stop) = (AtomicBool::new(false), AtomicBool::new(false));
        let short = [Duration::from_millis(1); 3];
        let failing = |times: usize| {
            let mut asked = 0;
            move || { asked += 1; if asked > times { Ok(asked) } else { Err(ScanError::Failed("not yet".into())) } }
        };
        assert!(once_ready(&ready, &stop, &short, failing(4)).is_err() && !ready.load(Ordering::Relaxed));
        assert_eq!(once_ready(&ready, &stop, &short, failing(2)), Ok(3));
        // It worked before, so this is the picture's fault.
        assert!(once_ready(&ready, &stop, &short, failing(1)).is_err());
        assert_eq!(once_ready(&AtomicBool::new(false), &AtomicBool::new(true), &[Duration::from_secs(60)], failing(1)), Err(ScanError::Stopped));
    }

    #[test]
    fn lines_are_put_together_to_paragraphs() {
        let mut lines = vec![line(false, 0.0, &[("a", 0.0, 90.0)]), line(false, 13.0, &[("b", 0.0, 50.0)]), line(false, 32.0, &[("c", 0.0, 90.0)]), line(false, 45.0, &[("d", 0.0, 90.0)]),
            line(false, 58.0, &[("e", 12.0, 90.0)]), line(false, 0.0, &[("f", 100.0, 190.0)])];
        part_paragraphs(&mut lines);
        assert_eq!(lines.iter().map(|l| l.begins).collect::<Vec<_>>(), [true, false, true, false, true, true]);
    }
}
