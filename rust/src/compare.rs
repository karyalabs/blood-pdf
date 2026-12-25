//! What is different between two files: words, how they look, and drawings and pictures.

mod look;
mod words;

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Mutex,
    },
};

use crate::{Document, PageText, Rect};
use look::Sight;
use words::{Margins, Names, Word, Words};

/// What a comparison looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompareOptions {
    /// Also draws the pages, and finds words that look different, and pictures and drawings that are. Takes most of the time.
    pub looks: bool,
    pub threads: usize,
}

impl Default for CompareOptions {
    fn default() -> Self { Self { looks: true, threads: std::thread::available_parallelism().map_or(1, |n| n.get().min(8)) } }
}

/// What kind of difference a [`Change`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChangeKind {
    /// Words that only the new file has.
    Added,
    /// Words that only the old file has.
    Removed,
    /// Words in place of others.
    Replaced,
    /// The same words somewhere else.
    Moved,
    /// The same words in another size, weight or color, or on another background.
    Restyled,
    /// A picture, a line or a drawing that only the new file has.
    DrawingAdded,
    DrawingRemoved,
    DrawingChanged,
    /// The same drawing in another place, away from the words around it.
    DrawingMoved,
    /// A whole page that the other file has nothing of.
    PageAdded,
    PageRemoved,
    /// A whole page at another place among those around it.
    PageMoved,
    /// The page has another size.
    PageResized,
}

/// Where a change is on a page.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub page: usize,
    pub areas: Vec<Rect>,
}

/// One difference between two files.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub kind: ChangeKind,
    /// Where it is in the old file. Where the old file has nothing of it, one place without a size: there it would be.
    pub old: Vec<Place>,
    pub new: Vec<Place>,
    /// The words that changed; empty for drawings.
    pub old_text: String,
    pub new_text: String,
}

/// What [`compare`] found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Comparison {
    /// The pages that belong together, in order; one side is missing for pages that only one file has.
    pub pages: Vec<(Option<usize>, Option<usize>)>,
    /// In the order of the new file.
    pub changes: Vec<Change>,
    /// Pages of the old and of the new file that could not be read or drawn, so that nothing is known of them.
    pub unread: (Vec<usize>, Vec<usize>),
    /// Lines that both files have: the page and how far down, in the old and in the new one.
    lines: Vec<[(usize, f32); 2]>,
}

/// One of the two files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version { Old, New }

impl Comparison {
    /// Where in the other file is what `version` has on `page`, `y` points from its top: a page, and how far down. For showing both side by
    /// side. Between lines that both have it is in proportion.
    pub fn across(&self, version: Version, page: usize, y: f32) -> (usize, f32) {
        let (own, other) = match version { Version::Old => (0, 1), Version::New => (1, 0) };
        let (mut above, mut below): (Option<&[(usize, f32); 2]>, Option<&[(usize, f32); 2]>) = (None, None);
        for line in self.lines.iter().filter(|l| l[own].0 == page) {
            if line[own].1 <= y { if above.is_none_or(|a| a[own].1 < line[own].1) { above = Some(line); } }
            else if below.is_none_or(|b| b[own].1 > line[own].1) { below = Some(line); }
        }
        match (above, below) {
            (Some(a), Some(b)) if a[other].0 == b[other].0 && a[other].1 <= b[other].1 => {
                let part = (y - a[own].1) / (b[own].1 - a[own].1).max(0.01);
                (a[other].0, a[other].1 + (b[other].1 - a[other].1) * part)
            }
            (Some(l), _) | (None, Some(l)) => (l[other].0, l[other].1 + y - l[own].1),
            (None, None) => {
                let side = |p: &(Option<usize>, Option<usize>)| if own == 0 { *p } else { (p.1, p.0) };
                let pairs = || self.pages.iter().map(side);
                if let Some(there) = pairs().find(|p| p.0 == Some(page)).and_then(|p| p.1) { return (there, y); }
                // A page that only this file has: the start of what comes next, or else the last page.
                let next = pairs().skip_while(|p| p.0 != Some(page)).find_map(|p| p.1);
                next.map_or_else(|| (pairs().filter_map(|p| p.1).max().unwrap_or(0), f32::MAX), |p| (p, 0.0))
            }
        }
    }
}

/// Pages larger than this many pixels are drawn smaller.
const MOST: f64 = 6_000_000.0;
/// Fewer words in a row that turn up elsewhere may do so by chance.
const MOVED: usize = 4;

/// Runs `job` for each number below `count` on some threads. `None` where the work was stopped.
fn each<T: Send>(count: usize, threads: usize, go_on: &(dyn Fn() -> bool + Sync), job: &(dyn Fn(usize) -> T + Sync)) -> Option<Vec<T>> {
    let next = AtomicUsize::new(0);
    let stopped = AtomicBool::new(false);
    let done = Mutex::new((0..count).map(|_| None).collect::<Vec<Option<T>>>());
    let work = || loop {
        let i = next.fetch_add(1, Ordering::Relaxed);
        if i >= count || stopped.load(Ordering::Relaxed) { return; }
        let one = job(i);
        done.lock().unwrap_or_else(|e| e.into_inner())[i] = Some(one);
        if !go_on() { stopped.store(true, Ordering::Relaxed); }
    };
    std::thread::scope(|s| {
        // Pages can nest deep. Without another thread the work is done all the same.
        for _ in 1..threads.min(count) { let _ = std::thread::Builder::new().stack_size(8 * 1024 * 1024).spawn_scoped(s, work); }
        work();
    });
    done.into_inner().unwrap_or_else(|e| e.into_inner()).into_iter().collect()
}

/// Compares two files as they show now, with what is filled in. Words are compared across pages, so a passage put in at the front is one
/// change, however far it pushes the rest along. Lines that come back at the top or the bottom of pages are compared page by page, without
/// their page numbers.
///
/// `progress` hears how much of the work is done, from 0 to 1, from any of the threads, and stops it by returning false; there is no
/// answer then.
pub fn compare(old: &Document, new: &Document, options: CompareOptions, progress: &(dyn Fn(f32) -> bool + Sync)) -> Option<Comparison> {
    let docs = [old, new];
    let counts = [old.page_count(), new.page_count()];
    let steps = AtomicUsize::new(0);
    // Reading a page's words is a fraction of the work of drawing two.
    let all = (counts[0] + counts[1]) + if options.looks { 4 * counts[0].max(counts[1]) } else { 0 };
    let step = |by: usize| progress((steps.fetch_add(by, Ordering::Relaxed) + by) as f32 / all.max(1) as f32);
    let mut sides = Vec::new();
    for doc in 0..2 {
        let pages = each(counts[doc], options.threads, &|| step(1), &|page| Some((docs[doc].page_text(page).ok()?, docs[doc].page_size(page).ok()?)))?;
        let unread: Vec<usize> = (0..pages.len()).filter(|&i| pages[i].is_none()).collect();
        let (texts, sizes): (Vec<PageText>, Vec<(f64, f64)>) = pages.into_iter().map(Option::unwrap_or_default).unzip();
        sides.push((texts, sizes, unread));
    }
    let (b, a) = (sides.pop()?, sides.pop()?);
    let margins = (Margins::read(&a.0, &a.1), Margins::read(&b.0, &b.1));
    let mut names = Names::default();
    let words = (words::read(&a.0, &margins.0, &margins.1, &mut names), words::read(&b.0, &margins.1, &margins.0, &mut names));
    let mut job = Job { old: Side { texts: a.0, sizes: a.1, words: words.0 }, new: Side { texts: b.0, sizes: b.1, words: words.1 }, same: Vec::new(), pages: Vec::new() };
    job.same = words::same(&job.old.words.body, &job.new.words.body);
    job.pages = job.pair_pages();
    let mut out = Comparison { pages: job.pages.clone(), changes: job.word_changes(), unread: (a.2, b.2), lines: job.lines() };
    if options.looks {
        let pairs: Vec<(usize, usize)> = out.pages.iter().filter_map(|p| Some((p.0?, p.1?))).collect();
        let looked = each(pairs.len(), options.threads, &|| step(4), &|i| job.looks(old, new, pairs[i]))?;
        let mut drawn: Vec<(Change, Vec<u8>)> = Vec::new();
        for (pair, found) in pairs.iter().zip(looked) {
            match found {
                Some(found) => drawn.extend(found),
                // Where one of the two cannot be drawn, say so for both.
                None => {
                    if !out.unread.0.contains(&pair.0) { out.unread.0.push(pair.0); }
                    if !out.unread.1.contains(&pair.1) { out.unread.1.push(pair.1); }
                }
            }
        }
        out.changes.extend(join_moved(drawn));
    }
    Job::sort(&mut out.changes);
    progress(1.0).then_some(out)
}

/// Makes one change of a drawing that is gone from one page and new on another, as happens when the text before it grows.
fn join_moved(mut drawn: Vec<(Change, Vec<u8>)>) -> Vec<Change> {
    let gone: Vec<usize> = (0..drawn.len()).filter(|&i| drawn[i].0.kind == ChangeKind::DrawingRemoved).collect();
    let mut double = HashSet::new();
    for i in gone {
        let size = |places: &[Place]| places.first().and_then(|p| p.areas.first()).map_or((0.0, 0.0), |r| (r.x1 - r.x0, r.y1 - r.y0));
        let (wide, high) = size(&drawn[i].0.old);
        let there = drawn.iter().position(|(c, picture)| {
            let (w, h) = size(&c.new);
            c.kind == ChangeKind::DrawingAdded && (w - wide).abs() <= 1.0 && (h - high).abs() <= 1.0 && look::alike(picture, &drawn[i].1)
        });
        let Some(there) = there else { continue };
        drawn[there].0.kind = ChangeKind::DrawingMoved;
        drawn[there].0.old = drawn[i].0.old.clone();
        double.insert(i);
    }
    drawn.into_iter().enumerate().filter(|(i, _)| !double.contains(i)).map(|(_, d)| d.0).collect()
}

struct Side {
    texts: Vec<PageText>,
    sizes: Vec<(f64, f64)>,
    words: Words,
}

impl Side {
    /// Places for some of the words, and what they say.
    fn places<'a>(&self, words: impl Iterator<Item = &'a Word>) -> (Vec<Place>, String) {
        let mut runs: Vec<(usize, usize, Range<usize>)> = Vec::new();
        for w in words {
            match runs.last_mut() {
                Some(run) if run.0 == w.page && run.1 + 1 == w.nth => (run.1, run.2.end) = (w.nth, w.range.end),
                _ => runs.push((w.page, w.nth, w.range.clone())),
            }
        }
        let (mut places, mut text): (Vec<Place>, String) = (Vec::new(), String::new());
        for (page, _, range) in runs {
            if !text.is_empty() { text.push(' '); }
            text.push_str(&self.texts[page].text[range.clone()]);
            let areas = self.texts[page].rects(range);
            match places.last_mut() {
                Some(last) if last.page == page => last.areas.extend(areas),
                _ => places.push(Place { page, areas }),
            }
        }
        (places, text)
    }

    /// The place between two words of the body, for what this side does not have.
    fn between(&self, at: usize) -> Vec<Place> {
        let body = &self.words.body;
        let spot = |r: Rect, x: f32| Rect { x0: x, x1: x, ..r };
        let (page, area) = match (at.checked_sub(1).and_then(|i| body.get(i)), body.get(at)) {
            (Some(w), _) => (w.page, spot(w.area, w.area.x1)),
            (None, Some(w)) => (w.page, spot(w.area, w.area.x0)),
            (None, None) => (0, Rect { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0 }),
        };
        vec![Place { page, areas: vec![area] }]
    }

    fn whole(&self, page: usize) -> Vec<Place> {
        let (w, h) = self.sizes[page];
        vec![Place { page, areas: vec![Rect { x0: 0.0, y0: 0.0, x1: w as f32, y1: h as f32 }] }]
    }
}

struct Job {
    old: Side,
    new: Side,
    /// Words of the bodies that both have.
    same: Vec<(usize, usize)>,
    pages: Vec<(Option<usize>, Option<usize>)>,
}

impl Job {
    /// Pages that share the most words belong together, in the order of both files. Pages between those, such as scans, go by their order.
    fn pair_pages(&self) -> Vec<(Option<usize>, Option<usize>)> {
        let mut shared: HashMap<(usize, usize), usize> = HashMap::new();
        for &(i, j) in &self.same { *shared.entry((self.old.words.body[i].page, self.new.words.body[j].page)).or_default() += 1; }
        // Two pages belong together when either has most of its words on the other, or more there than anywhere else.
        let mut links: Vec<((usize, usize), usize)> = shared.into_iter().collect();
        links.sort_unstable();
        // The heaviest row of links that rises on both sides: for each, the best row that ends there. Words are matched in order, so
        // there are only a few links to a page.
        let mut best: Vec<(usize, Option<usize>)> = Vec::new();
        for (at, &((i, j), n)) in links.iter().enumerate() {
            let near = (0..at).rev().take(64).filter(|&k| links[k].0.0 < i && links[k].0.1 < j).max_by_key(|&k| best[k].0);
            best.push((n + near.map_or(0, |k| best[k].0), near));
        }
        let mut pairs = Vec::new();
        let mut at = (0..best.len()).max_by_key(|&k| best[k].0);
        while let Some(k) = at {
            pairs.push(links[k].0);
            at = best[k].1;
        }
        pairs.reverse();
        let (old, new) = (self.old.texts.len(), self.new.texts.len());
        pairs.push((old, new));
        let mut out = Vec::new();
        let (mut i, mut j) = (0, 0);
        for (p, q) in pairs {
            // Pages with words of which none are on the other side stand alone, if there is one more on this side.
            let mut gap = ((i..p).collect::<Vec<_>>(), (j..q).collect::<Vec<_>>());
            let alone = |side: &Side, page: usize| side.words.counts[page] > 0;
            while gap.0.len() != gap.1.len() {
                let longer = if gap.0.len() > gap.1.len() { (&mut gap.0, &self.old) } else { (&mut gap.1, &self.new) };
                let at = longer.0.iter().rposition(|&page| alone(longer.1, page)).unwrap_or(longer.0.len() - 1);
                let page = longer.0.remove(at);
                out.push(if std::ptr::eq(longer.1, &self.old) { (Some(page), None) } else { (None, Some(page)) });
            }
            out.extend(gap.0.into_iter().zip(gap.1).map(|(i, j)| (Some(i), Some(j))));
            if p < old && q < new { out.push((Some(p), Some(q))); }
            (i, j) = (p + 1, q + 1);
        }
        // By the pages of the new file; a page that only the old one has comes after the page before it.
        let mut follows = HashMap::new();
        for pair in &out { if let (Some(i), Some(j)) = pair { follows.insert(*i, *j as isize); } }
        let place = |i: usize| (0..=i).rev().find_map(|i| follows.get(&i)).copied().unwrap_or(-1);
        out.sort_by_key(|pair| match *pair { (_, Some(j)) => (j as isize, 0), (Some(i), None) => (place(i), i + 1), _ => (0, 0) });
        out
    }

    /// Where each line begins that both have.
    fn lines(&self) -> Vec<[(usize, f32); 2]> {
        let mut out: Vec<[(usize, f32); 2]> = Vec::new();
        for &(i, j) in &self.same {
            let at = [&self.old.words.body[i], &self.new.words.body[j]].map(|w| (w.page, w.area.y0));
            if out.last().is_none_or(|l| l[0].0 != at[0].0 || l[1].0 != at[1].0 || (l[0].1 - at[0].1).abs() > 2.0) { out.push(at); }
        }
        out
    }

    fn word_changes(&self) -> Vec<Change> {
        let (old, new) = (&self.old.words.body, &self.new.words.body);
        // Pages of which the other file has no word at all are one change each.
        let mut kept = (HashSet::new(), HashSet::new());
        for &(i, j) in &self.same {
            kept.0.insert(old[i].page);
            kept.1.insert(new[j].page);
        }
        let gone: HashSet<usize> = self.pages.iter().filter_map(|p| if p.1.is_none() { p.0 } else { None }).filter(|p| !kept.0.contains(p)).collect();
        let come: HashSet<usize> = self.pages.iter().filter_map(|p| if p.0.is_none() { p.1 } else { None }).filter(|p| !kept.1.contains(p)).collect();
        let mut out = Vec::new();
        let mut taken: Vec<(Vec<u32>, usize)> = Vec::new();
        let mut put: HashMap<Vec<u32>, usize> = HashMap::new();
        let keys = |words: &[&Word]| words.iter().map(|w| w.key).collect::<Vec<_>>();
        let (mut i, mut j) = (0, 0);
        for &(p, q) in self.same.iter().chain([&(old.len(), new.len())]) {
            let (a, b) = (i..p, j..q);
            (i, j) = (p + 1, q + 1);
            if a.is_empty() && b.is_empty() { continue; }
            let was: Vec<&Word> = old[a.clone()].iter().filter(|w| !gone.contains(&w.page)).collect();
            let is: Vec<&Word> = new[b.clone()].iter().filter(|w| !come.contains(&w.page)).collect();
            if was.is_empty() && is.is_empty() { continue; }
            let ((mut from, old_text), (mut to, new_text)) = (self.old.places(was.iter().copied()), self.new.places(is.iter().copied()));
            // A word that was broken at a line's end with a hyphen of its own.
            if was.iter().chain(&is).any(|w| w.broken) {
                let bare = |s: &str| s.chars().filter(|c| !c.is_whitespace() && !matches!(c, '-' | '\u{ad}' | '\u{2010}')).collect::<String>();
                if bare(&old_text) == bare(&new_text) { continue; }
            }
            if from.is_empty() { from = self.old.between(a.end); }
            if to.is_empty() { to = self.new.between(b.end); }
            let kind = match (was.is_empty(), is.is_empty()) { (true, _) => ChangeKind::Added, (_, true) => ChangeKind::Removed, _ => ChangeKind::Replaced };
            if kind == ChangeKind::Removed && was.len() >= MOVED { taken.push((keys(&was), out.len())); }
            if kind == ChangeKind::Added && is.len() >= MOVED { put.insert(keys(&is), out.len()); }
            out.push(Change { kind, old: from, new: to, old_text, new_text });
        }
        // What is gone here and new there was moved.
        let mut double = HashSet::new();
        for (words, at) in taken {
            let Some(there) = put.remove(&words) else { continue };
            (out[there].old, out[there].old_text) = (out[at].old.clone(), out[at].old_text.clone());
            out[there].kind = ChangeKind::Moved;
            double.insert(at);
        }
        let mut at = 0;
        out.retain(|_| { at += 1; !double.contains(&(at - 1)) });
        self.margin_changes(&mut out);
        for &(i, j) in &self.pages {
            let near = |side: &Side, page: usize| vec![Place { page: page.min(side.sizes.len().saturating_sub(1)), areas: vec![Rect { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0 }] }];
            // The page of the other file that this one would come after.
            let before = |own: usize, of: &dyn Fn(&(Option<usize>, Option<usize>)) -> (Option<usize>, Option<usize>)| {
                self.pages.iter().map(of).filter(|p| p.0.is_some_and(|p| p < own)).filter_map(|p| p.1).max().unwrap_or(0)
            };
            let text = |side: &Side, page: usize| side.texts[page].text.clone();
            match (i, j) {
                (Some(i), None) if gone.contains(&i) => out.push(Change {
                    kind: ChangeKind::PageRemoved, old: self.old.whole(i), new: near(&self.new, before(i, &|p| *p)), old_text: text(&self.old, i), new_text: String::new(),
                }),
                (None, Some(j)) if come.contains(&j) => out.push(Change {
                    kind: ChangeKind::PageAdded, old: near(&self.old, before(j, &|p| (p.1, p.0))), new: self.new.whole(j), old_text: String::new(), new_text: text(&self.new, j),
                }),
                (Some(i), Some(j)) => {
                    let (a, b) = (self.old.sizes[i], self.new.sizes[j]);
                    if (a.0 - b.0).abs() > 1.0 || (a.1 - b.1).abs() > 1.0 {
                        let size = |s: (f64, f64)| format!("{:.0} × {:.0}", s.0, s.1);
                        out.push(Change { kind: ChangeKind::PageResized, old: self.old.whole(i), new: self.new.whole(j), old_text: size(a), new_text: size(b) });
                    }
                }
                _ => {}
            }
        }
        // The same words on a page that is gone and on one that is new.
        let gone: Vec<usize> = (0..out.len()).filter(|&i| out[i].kind == ChangeKind::PageRemoved).collect();
        let mut double = HashSet::new();
        for i in gone {
            let same = |c: &Change| c.kind == ChangeKind::PageAdded && c.new_text.split_whitespace().eq(out[i].old_text.split_whitespace());
            let Some(there) = out.iter().position(same) else { continue };
            (out[there].old, out[there].old_text, out[there].kind) = (out[i].old.clone(), out[i].old_text.clone(), ChangeKind::PageMoved);
            double.insert(i);
        }
        let mut at = 0;
        out.retain(|_| { at += 1; !double.contains(&(at - 1)) });
        out
    }

    /// Compares the lines that come back on pages. The same change on many of them is one, with a place on each.
    fn margin_changes(&self, out: &mut Vec<Change>) {
        let none = Vec::new();
        let mut known: HashMap<(String, String), usize> = HashMap::new();
        for (i, j) in self.pages.iter().filter_map(|p| Some((p.0?, p.1?))) {
            let (a, b) = (self.old.words.margins.get(&i).unwrap_or(&none), self.new.words.margins.get(&j).unwrap_or(&none));
            let (mut p, mut q) = (0, 0);
            for (x, y) in words::same(a, b).into_iter().chain([(a.len(), b.len())]) {
                let ((mut from, old_text), (mut to, new_text)) = (self.old.places(a[p..x].iter()), self.new.places(b[q..y].iter()));
                let kind = match (p == x, q == y) { (true, true) => None, (true, _) => Some(ChangeKind::Added), (_, true) => Some(ChangeKind::Removed), _ => Some(ChangeKind::Replaced) };
                (p, q) = (x + 1, y + 1);
                let Some(kind) = kind else { continue };
                // Where it would be on the page that lacks it, which is about where it is on the other.
                let opposite = |places: &[Place], page: usize| {
                    let area = places[0].areas.first().copied().unwrap_or(Rect { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0 });
                    vec![Place { page, areas: vec![Rect { x1: area.x0, ..area }] }]
                };
                if from.is_empty() { from = opposite(&to, i); }
                if to.is_empty() { to = opposite(&from, j); }
                match known.get(&(old_text.clone(), new_text.clone())) {
                    Some(&at) => {
                        let change: &mut Change = &mut out[at];
                        change.old.extend(from);
                        change.new.extend(to);
                    }
                    None => {
                        known.insert((old_text.clone(), new_text.clone()), out.len());
                        out.push(Change { kind, old: from, new: to, old_text, new_text });
                    }
                }
            }
        }
    }

    /// What looks different on two pages that belong together. `None` when one of them cannot be drawn.
    fn looks(&self, old: &Document, new: &Document, (i, j): (usize, usize)) -> Option<Vec<(Change, Vec<u8>)>> {
        let largest = [self.old.sizes[i], self.new.sizes[j]].iter().map(|s| s.0 * s.1).fold(1.0, f64::max);
        let scale = look::SCALE.min((MOST / largest).sqrt());
        let drawn = (old.render(i, scale).ok()?, new.render(j, scale).ok()?);
        if drawn.0.width == drawn.1.width && drawn.0.rgba == drawn.1.rgba { return Some(Vec::new()); }
        let range = |side: &Side, page: usize| side.words.body.partition_point(|w| w.page < page)..side.words.body.partition_point(|w| w.page <= page);
        let (mine, theirs) = (range(&self.old, i), range(&self.new, j));
        let from = self.same.partition_point(|s| s.0 < mine.start);
        let both: Vec<(usize, usize)> = self.same[from..].iter().take_while(|s| s.0 < mine.end).filter(|s| theirs.contains(&s.1)).copied().collect();
        let words = |side: &Side, page: usize, range: Range<usize>, kept: HashSet<usize>| {
            let margin = side.words.margins.get(&page).into_iter().flatten().map(|w| (w.area, true));
            range.map(|i| (side.words.body[i].area, kept.contains(&i))).chain(margin).collect::<Vec<_>>()
        };
        let sights = (
            Sight::new(drawn.0, scale, &words(&self.old, i, mine, both.iter().map(|s| s.0).collect())),
            Sight::new(drawn.1, scale, &words(&self.new, j, theirs, both.iter().map(|s| s.1).collect())),
        );
        // A broken word has a box over two lines, which says nothing of its size.
        let pairs: Vec<(&Word, &Word)> = both.iter().map(|s| (&self.old.words.body[s.0], &self.new.words.body[s.1])).filter(|w| !w.0.broken && !w.1.broken).collect();
        let mut out = Vec::new();
        let mut run: Vec<(&Word, &Word)> = Vec::new();
        let end = |run: &mut Vec<(&Word, &Word)>, out: &mut Vec<(Change, Vec<u8>)>| {
            if run.is_empty() { return; }
            let ((old, old_text), (new, new_text)) = (self.old.places(run.iter().map(|w| w.0)), self.new.places(run.iter().map(|w| w.1)));
            out.push((Change { kind: ChangeKind::Restyled, old, new, old_text, new_text }, Vec::new()));
            run.clear();
        };
        let moves: Vec<(Rect, (f32, f32))> = pairs.iter().map(|(a, b)| (a.area, (b.area.x0 - a.area.x0, b.area.y0 - a.area.y0))).collect();
        let mut drawings = look::drawings(&sights.0, &sights.1, &moves);
        // A word that something was drawn over did not change itself.
        let spots: Vec<(Option<Rect>, Option<Rect>)> = drawings.iter().map(|d| (d.old, d.new)).collect();
        let over = |r: Rect, spot: Option<Rect>| spot.is_some_and(|s| s.x0 < r.x1 + 3.0 && r.x0 < s.x1 + 3.0 && s.y0 < r.y1 + 3.0 && r.y0 < s.y1 + 3.0);
        for &(a, b) in &pairs {
            if !look::looks_different(&sights.0, &sights.1, a.area, b.area) {
                end(&mut run, &mut out);
                continue;
            }
            let Some(at) = spots.iter().position(|s| over(a.area, s.0) || over(b.area, s.1)) else {
                run.push((a, b));
                continue;
            };
            end(&mut run, &mut out);
            let d = &mut drawings[at];
            for (side, area) in [(&mut d.old, a.area), (&mut d.new, b.area)] { if let Some(side) = side { *side = words::join(*side, area); } }
        }
        end(&mut run, &mut out);
        // Nor did the few words next to those, which only came to touch it now.
        out.retain(|(c, _)| {
            if c.new_text.split_whitespace().count() > 3 { return true; }
            let areas = (c.old.iter().flat_map(|p| &p.areas), c.new.iter().flat_map(|p| &p.areas));
            !drawings.iter().any(|d| areas.0.clone().any(|&r| over(r, d.old)) || areas.1.clone().any(|&r| over(r, d.new)))
        });
        for look::Difference { old: a, new: b, moved, picture } in drawings {
            let kind = match (a, b) {
                _ if moved => ChangeKind::DrawingMoved,
                (None, _) => ChangeKind::DrawingAdded,
                (_, None) => ChangeKind::DrawingRemoved,
                _ => ChangeKind::DrawingChanged,
            };
            let place = |page: usize, own: Option<Rect>, other: Option<Rect>| {
                let area = own.or_else(|| other.map(|r| Rect { x1: r.x0, ..r }));
                vec![Place { page, areas: area.into_iter().collect() }]
            };
            out.push((Change { kind, old: place(i, a, b), new: place(j, b, a), old_text: String::new(), new_text: String::new() }, picture));
        }
        Some(out)
    }

    /// By place in the new file, with removed pages after the one before them.
    fn sort(changes: &mut [Change]) {
        changes.sort_by_key(|c| {
            let place = &c.new[0];
            let area = place.areas.first().copied().unwrap_or(Rect { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0 });
            let late = c.kind == ChangeKind::PageRemoved && c.old[0].page > 0;
            (place.page, late, area.y0.round() as i64, area.x0.round() as i64)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pages of 300 by 300 points with Courier, which every machine has something for, as `/F` and its bold as `/B`.
    fn pages(contents: &[String]) -> Document {
        let n = contents.len();
        let kids: String = (0..n).map(|i| format!("{} 0 R ", 3 + i)).collect();
        let font = |name: &str| format!("<</Type/Font/Subtype/Type1/BaseFont/{name}>>");
        let mut objects = vec![
            "<</Type/Catalog/Pages 2 0 R>>".to_string(),
            format!("<</Type/Pages/Kids[{kids}]/Count {n}/MediaBox[0 0 300 300]/Resources<</Font<</F {}/B {}>>>>>>", font("Courier"), font("Courier-Bold")),
        ];
        objects.extend((0..n).map(|i| format!("<</Type/Page/Parent 2 0 R/Contents {} 0 R>>", 3 + n + i)));
        objects.extend(contents.iter().map(|c| format!("<</Length {}>>\nstream\n{c}\nendstream", c.len())));
        Document::open(crate::tests::file_of(&objects)).unwrap()
    }

    /// Lines of text from `top` down, then `more`.
    fn page(top: u32, lines: &[&str], more: &str) -> String {
        let shown: String = lines.iter().map(|l| format!("({l}) Tj 0 -16 Td ")).collect();
        format!("BT /F 10 Tf 20 {top} Td {shown}ET {more}")
    }

    fn found(old: &[String], new: &[String]) -> Comparison { compare(&pages(old), &pages(new), CompareOptions { threads: 2, looks: true }, &|_| true).unwrap() }

    fn kinds(found: &Comparison) -> Vec<(ChangeKind, &str, &str)> { found.changes.iter().map(|c| (c.kind, c.old_text.as_str(), c.new_text.as_str())).collect() }

    const LINES: [&str; 4] = ["The first line of it", "goes on with a second", "and then comes a third", "before the last of all"];

    #[test]
    fn the_same_is_the_same() {
        let one = [page(250, &LINES, "20 20 50 50 re f"), page(250, &["More"], "")];
        let got = found(&one, &one);
        assert_eq!((got.changes.len(), got.pages), (0, vec![(Some(0), Some(0)), (Some(1), Some(1))]));
    }

    #[test]
    fn words_and_where_they_are() {
        let mut lines = LINES;
        lines[1] = "goes on with a different";
        let got = found(&[page(250, &LINES, "")], &[page(250, &lines, "")]);
        assert_eq!(kinds(&got), [(ChangeKind::Replaced, "second", "different")]);
        let (was, is) = (&got.changes[0].old[0], &got.changes[0].new[0]);
        // Letters of Courier are 6 points wide at this size, and there are 15 before the word.
        assert_eq!((was.page, was.areas.len(), is.areas.len()), (0, 1, 1));
        assert!((was.areas[0].x0 - 110.0).abs() < 1.0 && (was.areas[0].x1 - 146.0).abs() < 1.0 && (is.areas[0].x1 - 164.0).abs() < 1.0);
    }

    #[test]
    fn what_goes_along_with_the_text_did_not_change() {
        let picture = |y: u32| format!("0.2 0.4 0.8 rg 20 {y} 80 40 re f 0 g 20 {} m 200 {} l S", y - 10, y - 10);
        let mut lines = vec!["A line put in on top"];
        lines.extend(LINES);
        let got = found(&[page(250, &LINES, &picture(140))], &[page(250, &lines, &picture(124))]);
        assert_eq!(kinds(&got), [(ChangeKind::Added, "", "A line put in on top")]);
        assert_eq!(got.across(Version::Old, 0, 66.0).0, 0);
        assert!((got.across(Version::Old, 0, 66.0).1 - 82.0).abs() < 1.0 && (got.across(Version::New, 0, 82.0).1 - 66.0).abs() < 1.0);
    }

    #[test]
    fn drawings_come_go_and_change() {
        let with = |more: &str| [page(250, &LINES, more)];
        let square = "1 0 0 rg 200 40 50 50 re f";
        let kind = |a: &str, b: &str| kinds(&found(&with(a), &with(b))).iter().map(|k| k.0).collect::<Vec<_>>();
        assert_eq!(kind("", square), [ChangeKind::DrawingAdded]);
        assert_eq!(kind(square, ""), [ChangeKind::DrawingRemoved]);
        assert_eq!(kind(square, "0 1 0 rg 200 40 50 50 re f"), [ChangeKind::DrawingChanged]);
        assert_eq!(kind(square, "1 0 0 rg 60 60 50 50 re f"), [ChangeKind::DrawingMoved]);
        let got = found(&with(""), &with(square));
        let area = got.changes[0].new[0].areas[0];
        assert!((area.x0 - 200.0).abs() < 1.5 && (area.y0 - 210.0).abs() < 1.5 && (area.x1 - 250.0).abs() < 1.5 && (area.y1 - 260.0).abs() < 1.5, "{area:?}");
        // A hair to the side is rounding, not a change.
        assert_eq!(kind(square, "1 0 0 rg 200.1 40.1 50 50 re f"), []);
    }

    #[test]
    fn words_that_only_look_different() {
        let line = |font: &str, color: &str| [format!("BT /F 10 Tf 20 200 Td (Some words) Tj {font} 10 Tf {color} 0 -16 Td (stand out) Tj /F 10 Tf 0 g 0 -16 Td (among others) Tj ET")];
        for (font, color) in [("/F", "1 0 0 rg"), ("/F", "0.6 g")] {
            assert_eq!(kinds(&found(&line("/F", "0 g"), &line(font, color))), [(ChangeKind::Restyled, "stand out", "stand out")], "{font} {color}");
        }
        // Behind a word, not on it.
        let marked = [format!("1 1 0 rg 18 180 60 14 re f 0 g {}", line("/F", "0 g")[0])];
        assert_eq!(found(&line("/F", "0 g"), &marked).changes.len(), 1);
    }

    #[test]
    fn pages_come_go_and_move() {
        let text = |i: usize| page(250, &[&format!("one{i} two{i} three{i} four{i}"), &format!("five{i} six{i} seven{i}")], "");
        let all: Vec<String> = (0..5).map(text).collect();
        let mut less = all.clone();
        less.remove(2);
        let got = found(&all, &less);
        assert_eq!(got.pages, [(Some(0), Some(0)), (Some(1), Some(1)), (Some(2), None), (Some(3), Some(2)), (Some(4), Some(3))]);
        assert_eq!(got.changes.iter().map(|c| (c.kind, c.old[0].page, c.new[0].page)).collect::<Vec<_>>(), [(ChangeKind::PageRemoved, 2, 1)]);
        assert_eq!(got.across(Version::Old, 2, 50.0), (2, 0.0));
        let got = found(&less, &all);
        assert_eq!(got.changes.iter().map(|c| (c.kind, c.old[0].page, c.new[0].page)).collect::<Vec<_>>(), [(ChangeKind::PageAdded, 1, 2)]);
        let mut moved = all.clone();
        moved.swap(3, 4);
        assert_eq!(kinds(&found(&all, &moved)).iter().map(|k| k.0).collect::<Vec<_>>(), [ChangeKind::PageMoved]);
    }

    #[test]
    fn page_numbers_follow_from_the_pages() {
        let numbered = |i: usize, n: usize, year: u32| {
            page(280, &[&format!("Report {year}")], &page(200, &[&format!("one{i} two{i} three{i} four{i}")], &page(12, &[&format!("Page {n}")], "")))
        };
        let old: Vec<String> = (0..4).map(|i| numbered(i, i + 1, 2019)).collect();
        let mut new: Vec<String> = (0..4).map(|i| numbered(i, i + 2, 2019)).collect();
        new.insert(0, numbered(9, 1, 2019));
        assert_eq!(kinds(&found(&old, &new)).iter().map(|k| k.0).collect::<Vec<_>>(), [ChangeKind::PageAdded]);
        // The same change on every page is one.
        let later: Vec<String> = (0..4).map(|i| numbered(i, i + 1, 2020)).collect();
        let got = found(&old, &later);
        assert_eq!((kinds(&got), got.changes[0].new.len()), (vec![(ChangeKind::Replaced, "2019", "2020")], 4));
    }

    #[test]
    fn a_comparison_can_be_stopped() {
        let one = pages(&[page(250, &LINES, ""), page(250, &LINES, "")]);
        assert!(compare(&one, &one, CompareOptions::default(), &|_| false).is_none());
        assert!(compare(&one, &one, CompareOptions { looks: false, threads: 0 }, &|part| part <= 1.0).is_some());
    }
}
