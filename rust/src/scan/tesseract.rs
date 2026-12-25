//! The program Tesseract, where it is installed. The picture goes to it through a pipe, and its answer comes back through another.

use std::{
    io::{ErrorKind, Read, Write},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use crate::{Bitmap, Rect, ScanError, ScannedLine, ScannedWord};

const PROGRAM: &str = "tesseract";
/// How long one page may take.
const LONGEST: Duration = Duration::from_secs(120);
/// How often to look whether it is done, or should stop.
const LOOK: Duration = Duration::from_millis(15);
/// Words it is less sure of, out of 100, are mostly specks and drawings.
const SURE: f32 = 30.0;
/// So many languages are used together when nobody says which; each one more takes longer.
const TOGETHER: usize = 3;

pub fn largest() -> u32 { 8000 }

/// Languages by the first part of names such as `en-US`, and by what Tesseract calls them.
const LANGUAGES: &str = "af:afr am:amh ar:ara as:asm az:aze be:bel bg:bul bn:ben bs:bos ca:cat cs:ces cy:cym da:dan de:deu el:ell en:eng eo:epo es:spa et:est eu:eus fa:fas fi:fin \
    fr:fra ga:gle gl:glg gu:guj he:heb hi:hin hr:hrv hu:hun hy:hye id:ind is:isl it:ita ja:jpn ka:kat kk:kaz km:khm kn:kan ko:kor ky:kir la:lat lo:lao lt:lit lv:lav mk:mkd ml:mal \
    mn:mon mr:mar ms:msa mt:mlt my:mya nb:nor ne:nep nl:nld nn:nor no:nor or:ori pa:pan pl:pol ps:pus pt:por ro:ron ru:rus sa:san sd:snd si:sin sk:slk sl:slv sq:sqi sr:srp sv:swe \
    sw:swa ta:tam te:tel tg:tgk th:tha tr:tur ug:uig uk:ukr ur:urd uz:uzb vi:vie yi:yid";

fn name_of(language: &str) -> Option<&'static str> {
    let lower = language.to_ascii_lowercase().replace('_', "-");
    let mut parts = lower.split('-');
    let first = parts.next()?;
    if first == "zh" { return Some(if parts.any(|p| matches!(p, "tw" | "hk" | "mo" | "hant")) { "chi_tra" } else { "chi_sim" }); }
    LANGUAGES.split_whitespace().filter_map(|l| l.split_once(':')).find(|l| l.0 == first).map(|l| l.1)
}

/// Those of `there` to use.
fn choose(there: &[&str], languages: &[String]) -> Vec<String> {
    let there: Vec<&str> = there.iter().copied().filter(|l| !matches!(*l, "osd" | "equ")).collect();
    let mut out: Vec<String> = Vec::new();
    for name in languages.iter().filter_map(|l| name_of(l)) {
        if there.contains(&name) && !out.iter().any(|o| o == name) { out.push(name.into()); }
    }
    // What is installed beside those is likely there for a reason.
    if there.len() <= TOGETHER || out.is_empty() {
        let rest = if there.len() <= TOGETHER { &there[..] } else if there.contains(&"eng") { &["eng"] } else { &there[..1] };
        for name in rest { if !out.iter().any(|o| o == name) { out.push((*name).into()); } }
    }
    out
}

fn failed(e: std::io::Error) -> ScanError { if e.kind() == ErrorKind::NotFound { ScanError::NoReader } else { ScanError::Failed(format!("{PROGRAM}: {e}")) } }

pub fn read(picture: &Bitmap, languages: &[String], stop: &AtomicBool) -> Result<Vec<ScannedLine>, ScanError> {
    let list = Command::new(PROGRAM).arg("--list-langs").stdin(Stdio::null()).output().map_err(failed)?;
    // Old ones list them among the errors. The first line only says what follows.
    let list = [list.stdout, list.stderr].concat();
    let list = String::from_utf8_lossy(&list);
    let there: Vec<&str> = list.lines().skip(1).map(str::trim).filter(|l| !l.is_empty() && !l.contains(' ')).collect();
    let chosen = choose(&there, languages);
    if chosen.is_empty() { return Err(ScanError::NoReader); }
    let mut child = Command::new(PROGRAM)
        .args(["stdin", "stdout", "-l", &chosen.join("+"), "--dpi", "300", "--psm", if there.contains(&"osd") { "1" } else { "3" }, "tsv"])
        // More threads are slower here, and the reader wants to go on reading.
        .env("OMP_THREAD_LIMIT", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(failed)?;
    let (stdin, stdout) = (child.stdin.take(), child.stdout.take());
    let file = gray_file(picture);
    let begun = Instant::now();
    std::thread::scope(|scope| {
        // It may end before it took all of the picture, which its answer then tells.
        scope.spawn(move || stdin.map(|mut pipe| pipe.write_all(&file)));
        let answer = scope.spawn(move || {
            let mut out = Vec::new();
            stdout.map(|mut pipe| pipe.read_to_end(&mut out));
            out
        });
        let status = loop {
            if let Some(status) = child.try_wait().map_err(failed)? { break status; }
            let stopped = stop.load(Ordering::Relaxed);
            if stopped || begun.elapsed() > LONGEST {
                let _ = child.kill();
                let _ = child.wait();
                return Err(if stopped { ScanError::Stopped } else { ScanError::Failed(format!("{PROGRAM} took too long")) });
            }
            std::thread::sleep(LOOK);
        };
        let answer = answer.join().unwrap_or_default();
        if !status.success() { return Err(ScanError::Failed(format!("{PROGRAM}: {status}"))); }
        Ok(lines_of(&String::from_utf8_lossy(&answer)))
    })
}

/// The picture as a PGM file, in shades of gray.
fn gray_file(picture: &Bitmap) -> Vec<u8> {
    let mut out = format!("P5 {} {} 255\n", picture.width, picture.height).into_bytes();
    out.extend(picture.rgba.chunks_exact(4).map(|p| ((u32::from(p[0]) * 77 + u32::from(p[1]) * 151 + u32::from(p[2]) * 28) >> 8) as u8));
    out
}

/// Reads its table: level, page, block, paragraph, line, word, left, top, width, height, how sure it is, and the word.
fn lines_of(table: &str) -> Vec<ScannedLine> {
    let mut out: Vec<ScannedLine> = Vec::new();
    let (mut line, mut paragraph) = (None, None);
    for row in table.lines() {
        let cells: Vec<&str> = row.splitn(12, '\t').collect();
        let [level, _, block, par, number, _, x, y, w, h, sure, text] = cells[..] else { continue };
        let number_of = |cell: &str| cell.parse::<f32>().unwrap_or(0.0);
        if level != "5" || text.trim().is_empty() || number_of(sure) < SURE { continue; }
        if line != Some((block, par, number)) {
            out.push(ScannedLine { words: Vec::new(), begins: paragraph != Some((block, par)) });
            (line, paragraph) = (Some((block, par, number)), Some((block, par)));
        }
        let (x, y) = (number_of(x), number_of(y));
        let area = Rect { x0: x, y0: y, x1: x + number_of(w), y1: y + number_of(h) };
        if let Some(last) = out.last_mut() { last.words.push(ScannedWord { text: text.trim().into(), area }); }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_table_becomes_lines() {
        let table = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
            4\t1\t1\t1\t1\t0\t10\t20\t100\t12\t-1\t\n5\t1\t1\t1\t1\t1\t10\t20\t40\t12\t96.5\tTwo\n5\t1\t1\t1\t1\t2\t60\t20\t50\t12\t91\twords\n\
            5\t1\t1\t1\t2\t1\t10\t40\t5\t12\t3.2\t~~\n5\t1\t1\t1\t3\t1\t10\t60\t5\t12\t88\t\"x\"\n5\t1\t1\t2\t1\t1\t10\t90\t5\t12\t88\tNew\n";
        let lines = lines_of(table);
        let said: Vec<(bool, String)> = lines.iter().map(|l| (l.begins, l.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "))).collect();
        assert_eq!(said, [(true, "Two words".into()), (false, "\"x\"".into()), (true, "New".into())]);
        assert_eq!(lines[0].words[1].area, Rect { x0: 60.0, y0: 20.0, x1: 110.0, y1: 32.0 });
    }

    #[test]
    fn languages_go_by_who_reads_and_what_is_there() {
        let wants = |l: &[&str]| l.iter().map(|l| l.to_string()).collect::<Vec<_>>();
        assert_eq!(choose(&["eng", "hin", "osd"], &wants(&["hi-IN"])), ["hin", "eng"]);
        assert_eq!(choose(&["deu", "eng", "fra", "hin", "osd"], &wants(&["fr_FR.UTF-8", "xx"])), ["fra"]);
        assert_eq!(choose(&["deu", "eng", "fra", "hin"], &[]), ["eng"]);
        assert_eq!(choose(&["chi_sim", "chi_tra", "deu", "eng"], &wants(&["zh-Hant-TW", "en"])), ["chi_tra", "eng"]);
        assert!(choose(&["osd"], &wants(&["en"])).is_empty());
    }
}
