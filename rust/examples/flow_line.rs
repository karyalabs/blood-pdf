//! Puts words into a line on page 1 and has the paragraph flow: `flow_line IN OUT [WAS TEXT]`. Without a line, one in the middle of the page gets its first
//! three words twice, so that `tools/check_flow.py` can look at the result in other programs.

use blood_pdf::{Document, LineChange};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [from, to, rest @ ..] = args.as_slice() else { return eprintln!("flow_line IN OUT [WAS TEXT]") };
    let read = std::fs::read(from).map_err(|e| e.to_string()).and_then(|b| Document::open(b).map_err(|e| e.to_string()));
    let (doc, lines) = match read.and_then(|d| d.lines(0).map_err(|e| e.to_string()).map(|l| (d, l))) { Ok(all) => all, Err(e) => return println!("closed\t{e}") };
    let words = |i: usize| lines[i].text.split_whitespace().collect::<Vec<_>>();
    let wide: Vec<usize> = (0..lines.len()).filter(|&i| lines[i].bar.is_none() && words(i).len() > 5).collect();
    let found = match rest { [was, _] => lines.iter().position(|l| l.text == *was), _ => wide.get(wide.len() / 2).copied() };
    let Some(i) = found else { return println!("none") };
    let new = words(i)[..words(i).len().min(3)].join(" ");
    let text = match rest { [_, text] => text.clone(), _ => format!("{new} {}", lines[i].text) };
    let answer = doc.flow_line(&lines[i], &text);
    // How many lines are not what and where they were.
    let after = doc.lines(0).unwrap_or_default();
    let moved = lines.iter().filter(|l| !after.iter().any(|a| a.text == l.text && a.corners == l.corners)).count();
    println!("{answer:?}\t{moved}\t{}\t{new}\t{}", after.len() as i64 - lines.len() as i64, lines[i].text);
    if answer == Ok(LineChange::Done) { std::fs::write(to, doc.save().unwrap()).unwrap(); }
}
