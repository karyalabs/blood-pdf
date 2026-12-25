//! Changes words on a page: `edit_lines IN OUT PAGE` lists the lines, and changes a few so that `tools/check_lines.py` can look at the result in other programs.
//! `edit_lines IN OUT PAGE WAS TEXT` has the line that says WAS say TEXT.

use blood_pdf::{Document, LineChange, TextLine};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [from, to, page, rest @ ..] = args.as_slice() else { return eprintln!("edit_lines IN OUT PAGE [WAS TEXT]") };
    let page: usize = page.parse().unwrap_or(0);
    let doc = match std::fs::read(from).map_err(|e| e.to_string()).and_then(|b| Document::open(b).map_err(|e| e.to_string())) {
        Ok(doc) => doc,
        Err(e) => return println!("closed\t{e}"),
    };
    let lines = match doc.lines(page) { Ok(l) => l, Err(e) => return println!("closed\t{e}") };
    let mut changed = 0;
    let wide: Vec<usize> = (0..lines.len()).filter(|&i| lines[i].bar.is_none() && lines[i].text.split_whitespace().count() > 1).collect();
    for (i, line) in lines.iter().enumerate() {
        println!("line\t{}\t{}", line.bar.map_or("free".into(), |b| format!("{b:?}")), line.text);
        let text = match rest {
            [was, text] => if line.text == *was { text.clone() } else { continue },
            _ => {
                // The first, the middle and the last one with more than a word.
                if ![0, wide.len() / 2, wide.len().saturating_sub(1)].iter().any(|&k| wide.get(k) == Some(&i)) { continue; }
                let words: Vec<&str> = line.text.split_whitespace().collect();
                match changed % 3 {
                    0 => [&words[1..], &words[..1]].concat().join(" "),
                    1 => [&words[..1], &words[..]].concat().join(" "),
                    _ => words[1..].join(" "),
                }
            }
        };
        // Another line may have changed before.
        let now = doc.lines(page).unwrap_or_default();
        let near = |l: &TextLine| (l.corners[0].0 - line.corners[0].0).abs() + (l.corners[0].1 - line.corners[0].1).abs() < 0.01;
        let Some(now) = now.iter().find(|l| l.text == line.text && near(l)) else { println!("gone\t{}", line.text); continue };
        let answer = doc.change_line(now, &text);
        if answer == Ok(LineChange::Done) { changed += 1; }
        let corners: Vec<String> = line.corners.iter().map(|c| format!("{} {}", c.0, c.1)).collect();
        println!("change\t{answer:?}\t{}\t{}\t{text}", line.size, corners.join(" "));
    }
    if changed == 0 { return; }
    match doc.save() { Ok(bytes) => std::fs::write(to, bytes).unwrap(), Err(e) => println!("unsaved\t{e}") }
}
