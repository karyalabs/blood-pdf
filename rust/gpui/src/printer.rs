//! Printers, through the `lp` and `lpstat` programs that CUPS brings on macOS and Linux. Nothing goes through a shell. Windows has no
//! such programs, so there [`printers`] finds none and [`PrintJob::send`] fails.

use std::{
    io::{self, Write},
    process::{Command, Stdio},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Printer {
    pub name: String,
    /// The one the system prints to when nobody chooses.
    pub default: bool,
}

/// Which sides of the paper to print on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sides {
    /// As the printer is set up.
    #[default]
    Any,
    One,
    /// Both, for sheets that turn like the pages of a book.
    LongEdge,
    /// Both, for sheets that turn upward.
    ShortEdge,
}

/// How to print a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintJob {
    /// The name of a printer; empty for the default one.
    pub printer: String,
    /// What the printer's queue calls it.
    pub title: String,
    /// The pages, as [`page_list`] writes them; empty for all.
    pub pages: String,
    pub copies: u32,
    pub sides: Sides,
    /// Pages on each side of a sheet: 1, 2, 4, 6, 9 or 16.
    pub per_sheet: u32,
    pub gray: bool,
    /// Makes pages as large as the paper lets them be. Otherwise they keep their size, and may lose their edges.
    pub fit: bool,
}

impl Default for PrintJob {
    fn default() -> Self {
        Self { printer: String::new(), title: String::new(), pages: String::new(), copies: 1, sides: Sides::Any, per_sheet: 1, gray: false, fit: true }
    }
}

/// The printers there are, the default one first. Asks another program, so not for the thread that draws a window.
pub fn printers() -> Vec<Printer> {
    let ask = |what: &str| {
        // The default printer comes in a sentence, which has to be in English.
        let out = Command::new("lpstat").arg(what).env("LC_ALL", "C").stdin(Stdio::null()).output().ok()?;
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let Some(names) = ask("-e") else { return Vec::new() };
    listed(&names, &ask("-d").unwrap_or_default())
}

fn listed(names: &str, default: &str) -> Vec<Printer> {
    let default = default.trim().split_once("destination: ").map(|d| d.1);
    let mut all: Vec<Printer> =
        names.lines().map(str::trim).filter(|n| !n.is_empty()).map(|n| Printer { name: n.into(), default: Some(n) == default }).collect();
    all.sort_by_key(|p| !p.default);
    all
}

/// Reads pages such as `1-3, 7, 12-` of a document with `count` of them, and writes them the way [`PrintJob::pages`] wants. Pages are
/// counted from 1, whatever is printed on them. `None` when it is not a list of pages, or names one that is not there.
pub fn page_list(typed: &str, count: usize) -> Option<String> {
    let mut all: Vec<(usize, usize)> = Vec::new();
    for part in typed.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        let page = |s: &str| s.trim().parse::<usize>().ok().filter(|n| (1..=count).contains(n));
        all.push(match part.split_once(['-', '–']) {
            Some((from, "")) => (page(from)?, count),
            Some(("", to)) => (1, page(to)?),
            Some((from, to)) => (page(from)?, page(to)?),
            None => (page(part)?, page(part)?),
        });
    }
    if all.iter().any(|r| r.0 > r.1) { return None; }
    // Printers take them in the order of the document, each once.
    all.sort();
    let mut joined: Vec<(usize, usize)> = Vec::new();
    for (from, to) in all {
        match joined.last_mut() {
            Some(last) if from <= last.1 + 1 => last.1 = last.1.max(to),
            _ => joined.push((from, to)),
        }
    }
    let texts: Vec<String> = joined.into_iter().map(|(a, b)| if a == b { a.to_string() } else { format!("{a}-{b}") }).collect();
    Some(texts.join(","))
}

impl PrintJob {
    /// What to tell `lp`.
    fn arguments(&self) -> Vec<String> {
        let mut args: Vec<String> = Vec::new();
        let mut add = |flag: &str, value: String| args.extend([flag.to_string(), value]);
        if !self.printer.is_empty() { add("-d", self.printer.clone()); }
        // Control characters could upset the queue's own lists.
        let title: String = self.title.chars().filter(|c| !c.is_control()).take(120).collect();
        if !title.trim().is_empty() { add("-t", title.trim().into()); }
        add("-n", self.copies.clamp(1, 999).to_string());
        if self.copies > 1 { add("-o", "collate=true".into()); }
        if !self.pages.is_empty() { add("-P", self.pages.clone()); }
        let sides = match self.sides {
            Sides::Any => None,
            Sides::One => Some("one-sided"),
            Sides::LongEdge => Some("two-sided-long-edge"),
            Sides::ShortEdge => Some("two-sided-short-edge"),
        };
        if let Some(sides) = sides { add("-o", format!("sides={sides}")); }
        if self.per_sheet > 1 { add("-o", format!("number-up={}", self.per_sheet)); }
        if self.gray { add("-o", "print-color-mode=monochrome".into()); }
        // Older systems know only the first of these.
        if self.fit { add("-o", "fit-to-page".into()); }
        add("-o", format!("print-scaling={}", if self.fit { "fit" } else { "none" }));
        args
    }

    /// Hands a PDF to the printer's queue and waits until that has it. What the system says comes back when it does not take it.
    pub fn send(&self, pdf: &[u8]) -> io::Result<()> { self.send_with("lp", pdf) }

    fn send_with(&self, program: &str, pdf: &[u8]) -> io::Result<()> {
        let mut lp = Command::new(program)
            .args(self.arguments())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| if e.kind() == io::ErrorKind::NotFound { io::Error::new(e.kind(), "this system has no lp to print with") } else { e })?;
        // One that refuses may do so before it has read everything; what it says matters more than the broken pipe.
        let written = lp.stdin.take().map_or(Ok(()), |mut pipe| pipe.write_all(pdf));
        let out = lp.wait_with_output()?;
        if out.status.success() { return written; }
        let said = String::from_utf8_lossy(&out.stderr);
        let said = said.lines().next().unwrap_or("").trim();
        let said = said.strip_prefix("lp: ").unwrap_or(said);
        Err(io::Error::other(if said.is_empty() { "the system refused it".to_string() } else { said.to_string() }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_lists_are_checked() {
        let list = |s| page_list(s, 12);
        assert_eq!(list("1-3, 7,10-").as_deref(), Some("1-3,7,10-12"));
        assert_eq!(list("5 , 4;-2").as_deref(), Some("1-2,4-5"));
        assert_eq!(list("3,3,2-4").as_deref(), Some("2-4"));
        assert_eq!(list(" ").as_deref(), Some(""));
        for bad in ["0", "13", "3-1", "a", "-", "1-13", "1 2", "-o x", "1--2"] { assert_eq!(list(bad), None, "{bad}"); }
    }

    #[test]
    fn printers_are_read() {
        let p = |name: &str, default| Printer { name: name.into(), default };
        assert_eq!(listed("Hall\nDesk_2\n", "system default destination: Desk_2\n"), [p("Desk_2", true), p("Hall", false)]);
        assert_eq!(listed("Hall\n", "no system default destination\n"), [p("Hall", false)]);
    }

    #[test]
    fn a_job_says_what_was_chosen() {
        let plain = PrintJob::default().arguments();
        assert_eq!(plain.join(" "), "-n 1 -o fit-to-page -o print-scaling=fit");
        let job = PrintJob {
            printer: "Desk".into(), title: "-a; rm\n x".into(), pages: "1-3".into(), copies: 2, sides: Sides::LongEdge, per_sheet: 4, gray: true, fit: false,
        };
        let want = ["-d", "Desk", "-t", "-a; rm x", "-n", "2", "-o", "collate=true", "-P", "1-3", "-o", "sides=two-sided-long-edge", "-o", "number-up=4", "-o", "print-color-mode=monochrome", "-o", "print-scaling=none"];
        assert_eq!(job.arguments(), want);
    }

    #[cfg(unix)]
    #[test]
    fn the_file_goes_to_the_program_and_its_refusal_comes_back() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("blood-pdf-print-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let program = |name: &str, script: &str| {
            let path = dir.join(name);
            std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path.to_string_lossy().into_owned()
        };
        let got = dir.join("got");
        let takes = program("takes", &format!("cat > '{}'", got.display()));
        let big = vec![7u8; 300_000];
        PrintJob::default().send_with(&takes, &big).unwrap();
        assert_eq!(std::fs::read(&got).unwrap(), big);
        let refuses = program("refuses", "echo 'lp: The printer does not exist.' >&2; exit 1");
        assert_eq!(PrintJob::default().send_with(&refuses, &big).unwrap_err().to_string(), "The printer does not exist.");
        assert!(PrintJob::default().send_with("/no/such/lp", &big).unwrap_err().to_string().contains("no lp"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
