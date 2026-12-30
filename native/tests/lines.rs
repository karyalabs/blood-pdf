//! Changing the words on a page, through the interface that `rust/` calls. These are the tests of `render/text_lines_tests.blood` and
//! `text_flow_tests.blood`. Letters are 5 points wide, blanks 2.5.
#![cfg(feature = "data")]
use karya_pdf_native::engine::{Engine, LineBar};

fn file_of(objects: &[String]) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut at = vec![];
    for (i, o) in objects.iter().enumerate() {
        at.push(out.len());
        out.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let table = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", at.len() + 1).as_bytes());
    at.iter().for_each(|a| out.extend(format!("{a:010} 00000 n \n").as_bytes()));
    out.extend(format!("trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{table}\n%%EOF\n", at.len() + 1).as_bytes());
    out
}

fn stream(entries: &str, body: &str) -> String { format!("<<{entries}/Length {}>>\nstream\n{body}\nendstream", body.len()) }

/// A 612 by 792 page with the content `body` in `/F`, a font with the letters from a to p, half an em wide each, and a blank of a quarter,
/// whose code is `.
fn page(body: &str, more: &str) -> Vec<u8> {
    let names: String = ('a'..='z').map(|c| format!("/{c}")).collect();
    let drawn: String = ('a'..='p').map(|c| format!("/{c} 6 0 R")).collect();
    file_of(&[
        "<</Type/Catalog/Pages 2 0 R>>".into(),
        "<</Type/Pages/Kids[3 0 R]/Count 1>>".into(),
        format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Contents 4 0 R/Resources<</Font<</F 5 0 R>>{more}>>>>"),
        stream("", body),
        format!("<</Type/Font/Subtype/Type3/FontBBox[0 0 1000 1000]/FontMatrix[.001 0 0 .001 0 0]/FirstChar 96/LastChar 122/Widths[250 {}]/Encoding<</Differences[96/space{names}]>>/CharProcs<<{drawn}>>>>", "500 ".repeat(26)),
        stream("", "500 0 0 0 400 700 d1 0 0 400 700 re f"),
    ])
}

fn open(file: &[u8]) -> Engine { Engine::open(file.to_vec(), "").ok().expect("a sound file") }

fn said(e: &mut Engine) -> Vec<String> { e.lines(0).ok().unwrap().into_iter().map(|l| l.text).collect() }

/// The corners of a line.
fn at(e: &mut Engine, line: usize) -> [f32; 8] { e.lines(0).ok().unwrap()[line].corners }

fn change(e: &mut Engine, line: usize, was: &str, text: &str) -> Option<String> { e.change_line(0, line, was, text, false).ok().map(Option::unwrap) }

/// `None` when there is no room.
fn flow(e: &mut Engine, line: usize, was: &str, text: &str) -> Option<String> { e.change_line(0, line, was, text, true).ok().expect("a line that can change") }

fn done() -> Option<String> { Some(String::new()) }

fn is_close(a: f32, b: f32) -> bool { (a - b).abs() < 0.01 }

/// Lines of `texts`, 12 points apart from y = 700 down.
fn rows(texts: &[&str], more: &str) -> Vec<u8> {
    let shown: String = texts.iter().map(|s| format!("({s}) Tj T* ")).collect();
    page(&format!("BT /F 10 Tf 12 TL 50 700 Td {shown}ET {more}"), "")
}

#[test]
fn a_line_gets_other_words_and_what_follows_on_it_moves() {
    let file = page("BT /F 10 Tf 50 700 Td [(ab`c)-1000(d)]TJ 0 -20 Td (ef) Tj (gh) Tj ET BT /F 10 Tf 200 680 Td (kl) Tj ET", "");
    let mut e = open(&file);
    assert_eq!(said(&mut e), ["ab c d", "efgh", "kl"]);
    let l = e.lines(0).ok().unwrap().remove(0);
    assert_eq!((l.corners[0], l.size, l.bar, l.color), (50.0, 10.0, LineBar::Nothing, 0));
    // One letter more in the first of two operators moves the second, and nothing else.
    assert_eq!(change(&mut e, 1, "efgh", "eeffgh"), done());
    assert_eq!((at(&mut e, 1)[0], at(&mut e, 1)[2], at(&mut e, 2)[0]), (50.0, 80.0, 200.0));
    assert_eq!(said(&mut e), ["ab c d", "eeffgh", "kl"]);
    assert_eq!(change(&mut e, 0, "ab c d", "a c d"), done());
    assert!(is_close(at(&mut e, 0)[2], 77.5));
    // Undone one by one, then done again.
    assert_eq!(e.undo(false), Some(0));
    assert_eq!(said(&mut e), ["ab c d", "eeffgh", "kl"]);
    assert_eq!(e.undo(false), Some(0));
    assert!(e.save().ok().unwrap() == file && said(&mut e) == ["ab c d", "efgh", "kl"]);
    assert_eq!((e.undo(true), e.undo(true)), (Some(0), Some(0)));
    let saved = e.save().ok().unwrap();
    assert!(saved.starts_with(&file));
    assert_eq!(said(&mut open(&saved)), ["a c d", "eeffgh", "kl"]);
}

#[test]
fn letters_that_the_font_lacks_are_named_and_nothing_changes() {
    let file = page("BT /F 10 Tf 50 700 Td (ab) Tj ET", "");
    let mut e = open(&file);
    assert_eq!(change(&mut e, 0, "ab", "azbyz\u{e9}").unwrap(), "zy\u{e9}");
    // Another line than expected, or none, and letters that join.
    assert_eq!([change(&mut e, 0, "ba", "a"), change(&mut e, 3, "ab", "a"), change(&mut e, 0, "ab", "\u{627}")], [None, None, None]);
    assert_eq!(change(&mut e, 0, "ab", "ab"), done());
    assert!(e.save().ok().unwrap() == file);
    // All of it may go.
    assert_eq!((change(&mut e, 0, "ab", ""), said(&mut e).len()), (done(), 0));
}

#[test]
fn text_drawn_twice_exponents_and_turned_text_change_as_one_line() {
    let mut e = open(&page("BT /F 10 Tf 50 700 Td (abc) Tj 0.3 0 Td (abc) Tj ET", ""));
    assert_eq!((said(&mut e), change(&mut e, 0, "abc", "adc")), (vec!["abc".into()], done()));
    assert_eq!(said(&mut e), ["adc"]);
    // Both copies changed, and moved nowhere.
    assert!(is_close(at(&mut e, 0)[2], 65.0));
    let mut e = open(&page("BT /F 10 Tf 50 700 Td (ab) Tj /F 6 Tf 4 Ts (c) Tj /F 10 Tf 0 Ts (de) Tj ET", ""));
    assert_eq!((said(&mut e), change(&mut e, 0, "abcde", "aabcdde")), (vec!["abcde".into()], done()));
    assert_eq!((said(&mut e), at(&mut e, 0)[2]), (vec!["aabcdde".into()], 83.0));
    // A quarter turn, letters set apart, and the operators that start a line.
    let mut e = open(&page("BT /F 10 Tf 12 TL 0 1 -1 0 100 100 Tm 1 Tc (ab) Tj (cd) ' 3 2 (e`f) \" ET", ""));
    assert_eq!(said(&mut e), ["ab", "cd", "e f"]);
    assert_eq!((change(&mut e, 2, "e f", "eg f"), change(&mut e, 1, "cd", "c")), (done(), done()));
    assert_eq!(said(&mut e), ["ab", "c", "eg f"]);
    // Up the page: from 692 to 692 less three letters, a blank and three gaps of 2.
    let l = at(&mut e, 2);
    assert!(is_close(l[1], 692.0) && is_close(l[3], 692.0 - 15.0 - 2.5 - 6.0));
}

#[test]
fn what_the_content_was_said_to_be_goes_when_its_words_change() {
    let file = page(
        "BT /F 10 Tf 50 700 Td /Span<</MCID 3/ActualText(xy)>>BDC (ab) Tj EMC 0 -20 Td /Span/Q BDC (cd) Tj EMC ET",
        "/Properties<</Q<</ActualText(z)>>>>",
    );
    let mut e = open(&file);
    let text = |e: &mut Engine| e.text(0).ok().unwrap().text.clone();
    assert_eq!(text(&mut e), "xy\nz");
    assert_eq!((change(&mut e, 0, "ab", "abb"), change(&mut e, 1, "cd", "c")), (done(), done()));
    assert_eq!(text(&mut e), "abb\nc");
}

#[test]
fn hidden_lines_and_those_in_forms_cannot_change() {
    let mut e = open(&page("BT /F 10 Tf 3 Tr 50 700 Td (ab) Tj ET", ""));
    assert_eq!((e.lines(0).ok().unwrap()[0].bar, change(&mut e, 0, "ab", "a")), (LineBar::Unseen, None));
}

#[test]
fn words_go_on_to_the_next_line_and_come_back() {
    let mut e = open(&rows(&["aaaa`bbb`cc", "ddd`ee`fff", "aa"], "BT /F 10 Tf 50 300 Td (aaaaaaaaaa) Tj ET"));
    let gone_on = ["aaaa bbb", "bbb cc ddd", "ee fff aa", "aaaaaaaaaa"];
    assert_eq!((flow(&mut e, 0, "aaaa bbb cc", "aaaa bbb bbb cc"), said(&mut e)), (done(), gone_on.map(String::from).to_vec()));
    let (l1, l2) = (at(&mut e, 1), at(&mut e, 2));
    assert!(is_close(l1[0], 50.0) && is_close(l2[5] - l1[5], 12.0) && is_close(l1[2], 95.0));
    // In the content the words are in the order in which they are read.
    assert_eq!(e.text(0).ok().unwrap().text, "aaaa bbb\nbbb cc ddd\nee fff aa\naaaaaaaaaa");
    assert_eq!(flow(&mut e, 0, "aaaa bbb", "aaaa"), done());
    let back = ["aaaa bbb cc", "ddd ee fff", "aa", "aaaaaaaaaa"];
    assert_eq!(said(&mut e), back);
    // Two steps, each taken back by itself.
    assert!(e.undo(false).is_some() && said(&mut e) == gone_on);
    assert!(e.undo(false).is_some() && said(&mut e) == back);
}

#[test]
fn a_paragraph_that_takes_another_line_moves_what_is_below_it() {
    let mut e = open(&rows(&["aaaa`bbb`cc", "ddd`ee`ffff"], "BT /F 10 Tf 50 664 Td (kk) Tj 0 -60 Td (mm) Tj ET"));
    assert_eq!(flow(&mut e, 1, "ddd ee ffff", "ddd ee ffff gg hh"), done());
    assert_eq!(said(&mut e), ["aaaa bbb cc", "ddd ee ffff", "gg hh", "kk", "mm"]);
    let y = [2, 3, 4].map(|l| at(&mut e, l)[5]);
    // The next text keeps its distance, and the one after the wide gap its place.
    assert!(is_close(y[1] - y[0], 24.0) && is_close(y[2] - y[1], 48.0));
    // A drawing in the way.
    let barred = rows(&["aaaa`bbb`cc", "ddd`ee`ffff"], "40 675 50 6 re f");
    let mut e = open(&barred);
    assert_eq!(flow(&mut e, 1, "ddd ee ffff", "ddd ee ffff gg hh"), None);
    assert!(e.save().ok().unwrap() == barred);
    assert_eq!(flow(&mut e, 1, "ddd ee ffff", "ddd ee fff"), done());
}

#[test]
fn a_word_broken_by_a_hyphen_is_whole_again_on_one_line() {
    let mut e = open(&rows(&["aaaa`bb`cc-", "ddd`ee`ffff", "aa`bbbbb", "", "kk"], "BT /F 10 Tf 50 300 Td (aa-) Tj ET"));
    assert_eq!(flow(&mut e, 0, "aaaa bb cc-", "aaaa bbbbb cc-"), done());
    assert_eq!(said(&mut e), ["aaaa bbbbb", "ccddd ee", "ffff aa", "bbbbb", "kk", "aa-"]);
    // Where only one line ends in one, it stays.
    let mut e = open(&rows(&["aaaa`bb`cc-", "ddd`ee`ffff", "aa`bbbbb"], ""));
    assert_eq!((flow(&mut e, 0, "aaaa bb cc-", "aaaa bbbbb cc-"), said(&mut e).remove(1)), (done(), "cc-ddd ee".into()));
}

#[test]
fn lists_centered_lines_and_single_lines_keep_their_breaks() {
    let mut e = open(&rows(&["aa", "bbbb`cc`dd", "cc", "dd"], ""));
    assert_eq!((flow(&mut e, 0, "aa", "aa bb cc dd ee ff"), said(&mut e).remove(0)), (done(), "aa bb cc dd ee ff".into()));
    let mut e = open(&page("BT /F 10 Tf 50 700 Td (aaaa`bbb`cc) Tj 17.5 -12 Td (ddd) Tj ET", ""));
    assert_eq!(flow(&mut e, 0, "aaaa bbb cc", "aaaa bbb cc cc"), done());
    assert_eq!(said(&mut e), ["aaaa bbb cc cc", "ddd"]);
}

#[test]
fn text_set_to_both_edges_stays_so() {
    // Three lines from 50 to 105.
    let lines = "[(aaaa)-500(bbb)-500(cc)]TJ T* [(ddd)-500(ee)-500(ffff)]TJ T* [(ggg)-500(hhhh)-500(ii)]TJ T* (aa) Tj";
    let mut e = open(&page(&format!("BT /F 10 Tf 12 TL 50 700 Td {lines} ET"), ""));
    assert_eq!((flow(&mut e, 0, "aaaa bbb cc", "aaaa bbb"), flow(&mut e, 1, "ddd ee ffff", "ddd e ffff")), (done(), done()));
    assert_eq!(said(&mut e), ["aaaa bbb", "ddd e ffff", "ggg hhhh ii", "aa"]);
    assert!(is_close(at(&mut e, 1)[2], 105.0) && is_close(at(&mut e, 2)[2], 105.0));
}

#[test]
fn a_line_by_itself_is_broken_before_it_runs_into_other_text() {
    let mut e = open(&rows(&["aa", "", "", "aaaa`bbb`cc"], "BT /F 10 Tf 110 700 Td (kk) Tj ET"));
    // There is room up to 110.
    assert_eq!((flow(&mut e, 0, "aa", "aa bb cc dd"), said(&mut e).remove(0)), (done(), "aa bb cc dd".into()));
    assert_eq!(flow(&mut e, 0, "aa bb cc dd", "aa bb cc dd eee"), done());
    assert_eq!(said(&mut e), ["aa bb cc dd", "kk", "eee", "aaaa bbb cc"]);
}

/// A damaged matrix can leave the tiles of a pattern without a width, and there is no end to how many fit.
#[test]
fn tiles_without_a_width_draw_nothing() {
    let file = page("/Pattern cs /P scn 0 0 300 300 re f", "/Pattern<</P 7 0 R>>");
    let more = stream("/Type/Pattern/PatternType 1/PaintType 1/TilingType 1/BBox[0 0 10 10]/XStep 10/YStep 10/Matrix[0 0 0 1 50 0]/Resources<<>>", "0 0 5 5 re f");
    let text = String::from_utf8(file).unwrap();
    let file = text.replace("\nxref\n", &format!("\n7 0 obj\n{more}\nendobj\nxref\n")).replace("startxref", "startxxxx");
    let mut px = vec![7; 306 * 396 * 4];
    assert!(open(file.as_bytes()).render(0, 0.5, 0, 0, 306, 396, &mut px).is_ok());
    assert!(px.iter().all(|&v| v == 255));
}
