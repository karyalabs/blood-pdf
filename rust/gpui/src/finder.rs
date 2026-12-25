//! A search through the document, page by page from where the reader is, and its place in the hits.

use std::ops::Range;

use blood_pdf::FindOptions;

use crate::view::PdfWords;

/// The search stops once it has this many.
const MAX_HITS: usize = 10_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub page: usize,
    pub range: Range<usize>,
}

#[derive(Default)]
pub struct Finder {
    pub query: String,
    pub options: FindOptions,
    /// Where the search starts, as a page and an offset: it takes the first hit from here on as the current one.
    from: (usize, usize),
    pages: usize,
    scanned: usize,
    /// Hits on the pages before the starting one, which are searched last, and on the others.
    early: Vec<Hit>,
    late: Vec<Hit>,
    at: Option<usize>,
    full: bool,
}

impl Finder {
    /// Starts over for what is now typed, from the current hit, or from the top of `page` when there is none.
    pub fn start(&mut self, query: &str, options: FindOptions, page: usize, pages: usize) {
        let from = self.current().map_or((page, 0), |h| (h.page, h.range.start));
        *self = Self { query: query.to_string(), options, from, pages: if query.trim().is_empty() { 0 } else { pages }, ..Self::default() };
    }

    /// The next pages to search, at most `most`; empty when all are done.
    pub fn wants(&self, most: usize) -> Vec<usize> {
        if self.full { return Vec::new(); }
        (self.scanned..self.pages.min(self.scanned + most)).map(|i| (self.from.0 + i) % self.pages).collect()
    }

    pub fn busy(&self) -> bool { !self.full && self.scanned < self.pages }

    /// Takes in the hits of the next page. Returns whether that found the current hit.
    pub fn found(&mut self, ranges: Vec<Range<usize>>) -> bool {
        if !self.busy() { return false; }
        let page = (self.from.0 + self.scanned) % self.pages;
        let had = self.at.is_some();
        // The page the search starts on counts as late, and its first hits may lie before the start.
        for range in ranges {
            let here = page != self.from.0 || range.start >= self.from.1;
            let hit = Hit { page, range };
            if page < self.from.0 {
                self.early.push(hit);
                let new = self.early.len() - 1;
                // Hits on the later pages have moved up by one.
                self.at = Some(self.at.map_or(new, |i| if i >= new { i + 1 } else { i }));
            } else {
                self.late.push(hit);
                if self.at.is_none() && here { self.at = Some(self.count() - 1); }
            }
        }
        self.scanned += 1;
        self.full = self.count() >= MAX_HITS;
        if self.at.is_none() && !self.busy() && self.count() > 0 { self.at = Some(0); }
        !had && self.at.is_some()
    }

    pub fn count(&self) -> usize { self.early.len() + self.late.len() }

    pub fn hit(&self, i: usize) -> Option<&Hit> { self.early.get(i).or_else(|| self.late.get(i.checked_sub(self.early.len())?)) }

    pub fn current(&self) -> Option<&Hit> { self.hit(self.at?) }

    pub fn current_index(&self) -> Option<usize> { self.at }

    pub fn select(&mut self, i: usize) { if i < self.count() { self.at = Some(i); } }

    /// Moves to the next or the previous hit, round the ends.
    pub fn step(&mut self, forward: bool) {
        let n = self.count();
        self.at = self.at.map(|i| if forward { (i + 1) % n } else { (i + n - 1) % n });
    }

    /// Hits on one page.
    pub fn on_page(&self, page: usize) -> &[Hit] {
        let hits = if page < self.from.0 { &self.early } else { &self.late };
        &hits[hits.partition_point(|h| h.page < page)..hits.partition_point(|h| h.page <= page)]
    }

    /// What to tell the reader.
    pub fn summary(&self, words: &PdfWords) -> String {
        let n = self.count();
        let more = if self.busy() || self.full { "+" } else { "" };
        match self.at {
            _ if self.query.trim().is_empty() => String::new(),
            Some(i) => words.matches.replace("{at}", &(i + 1).to_string()).replace("{count}", &format!("{n}{more}")),
            None if self.busy() => words.searching.to_string(),
            None => words.no_matches.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_starts_at_the_reader_and_wraps() {
        let mut f = Finder::default();
        f.start("x", FindOptions::default(), 2, 4);
        assert_eq!((f.wants(9), f.summary(&PdfWords::default()).as_str()), (vec![2, 3, 0, 1], "Searching"));
        assert!(!f.found(vec![]));
        assert!(f.found(vec![5..6, 8..9]));
        assert_eq!(f.current(), Some(&Hit { page: 3, range: 5..6 }));
        assert!(!f.found(vec![1..2]));
        assert_eq!((f.current().unwrap().page, f.summary(&PdfWords::default()).as_str()), (3, "2 of 3+"));
        assert!(!f.found(vec![1..2, 3..4]));
        assert_eq!((f.current().unwrap().range.clone(), f.summary(&PdfWords::default()).as_str()), (5..6, "4 of 5"));
        f.step(true);
        f.step(true);
        assert_eq!(f.current(), Some(&Hit { page: 0, range: 1..2 }));
        f.step(false);
        assert_eq!(f.summary(&PdfWords::default()), "5 of 5");
        assert_eq!((f.on_page(1).len(), f.on_page(3).len(), f.on_page(2).len()), (2, 2, 0));
    }

    #[test]
    fn typing_on_stays_at_the_hit() {
        let mut f = Finder::default();
        f.start("a", FindOptions::default(), 0, 1);
        f.found(vec![1..2, 5..6, 9..10]);
        f.step(true);
        f.start("ab", FindOptions::default(), 0, 1);
        assert!(f.found(vec![1..3, 5..7]));
        assert_eq!(f.current().unwrap().range, 5..7);
        f.start("abc", FindOptions::default(), 0, 1);
        f.found(vec![]);
        assert_eq!((f.summary(&PdfWords::default()).as_str(), f.busy()), ("No matches", false));
        f.start(" ", FindOptions::default(), 0, 1);
        assert_eq!((f.summary(&PdfWords::default()).as_str(), f.wants(4).len()), ("", 0));
    }
}
