use std::{cell::RefCell, rc::Rc};

use super::*;
use blood_pdf::{Annotation, AnnotationKind, Request};
use gpui::{point, size, Modifiers, Point, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext};

/// A PDF with a page for each of `pages`: its content and its annotations. Pages are 200 by 200 points and have Helvetica
/// as `/F`; object 3 + i is page i.
pub(crate) fn pdf(pages: &[(&str, &str)], trailer: &str) -> Vec<u8> { pdf_of(pages, "", &[], trailer) }

/// Like `pdf`, with more in its catalog and `more` objects, numbered from 3 + 2 * pages.
fn pdf_of(pages: &[(&str, &str)], catalog: &str, more: &[&str], trailer: &str) -> Vec<u8> {
    let n = pages.len();
    let kids: String = (0..n).map(|i| format!("{} 0 R ", 3 + i)).collect();
    let mut objects = vec![
        format!("<</Type/Catalog/Pages 2 0 R/PageLabels<</Nums[0<</S/r>>1<</S/D>>]>>/Outlines<</First<</Title(End)/Dest[{} 0 R/XYZ null null 0]>>>>{catalog}>>", 2 + n),
        format!("<</Type/Pages/Kids[{kids}]/Count {n}/MediaBox[0 0 200 200]/Resources<</Font<</F<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>>>>>>>"),
    ];
    for (i, (_, annots)) in pages.iter().enumerate() {
        objects.push(format!("<</Type/Page/Parent 2 0 R/Contents {} 0 R/Annots[{annots}]>>", 3 + n + i));
    }
    for (content, _) in pages { objects.push(format!("<</Length {}>>\nstream\n{content}\nendstream", content.len())); }
    objects.extend(more.iter().map(|o| o.to_string()));
    let mut out = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let xref = out.len();
    out += &format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for o in offsets { out += &format!("{o:010} 00000 n \n"); }
    out += &format!("trailer\n<</Size {}/Root 1 0 R{trailer}>>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1);
    out.into_bytes()
}

/// Three pages. The first says two lines and links to the third and to an address.
pub(crate) fn sample() -> Vec<u8> {
    pdf(
        &[
            (
                "BT /F 20 Tf 10 150 Td (Hello big) Tj 0 -30 Td (World) Tj ET",
                "<</Subtype/Link/Rect[10 80 60 100]/Dest[5 0 R/XYZ null 200 0]>><</Subtype/Link/Rect[100 80 160 100]/A<</S/URI/URI(https://a.b)>>>>",
            ),
            ("BT /F 20 Tf 10 150 Td (Second) Tj ET", ""),
            ("BT /F 20 Tf 10 150 Td (hello again) Tj ET", ""),
        ],
        "",
    )
}

type Events = Rc<RefCell<Vec<PdfEvent>>>;

/// Shows `bytes` in a window of 400 by 300 points and hands over what it says.
fn show(bytes: Vec<u8>, cx: &mut TestAppContext) -> (Entity<PdfView>, Events, &mut VisualTestContext) {
    cx.update(crate::init);
    let (view, cx) = cx.add_window_view(|window, cx| PdfView::new(bytes, window, cx));
    let events = Events::default();
    cx.update(|window, cx| {
        let events = events.clone();
        cx.subscribe(&view, move |_, event: &PdfEvent, _| events.borrow_mut().push(event.clone())).detach();
        window.focus(&view.focus_handle(cx), cx);
    });
    cx.simulate_resize(size(px(400.0), px(300.0)));
    cx.run_until_parked();
    (view, events, cx)
}

/// Where a point of a page is in the window.
fn on_page(view: &Entity<PdfView>, cx: &mut VisualTestContext, page: usize, x: f32, y: f32) -> Point<Pixels> {
    cx.run_until_parked();
    // A bar above the pages moves them down.
    let origin = cx.debug_bounds("pages").map_or(Point::default(), |b| b.origin);
    origin + view.read_with(cx, |v, _| {
        let s = v.layout.area_spot(page, Rect { x0: x, y0: y, x1: x, y1: y });
        let k = v.layout.backing;
        point(px((s.x / k) as f32), px((s.y / k) as f32))
    })
}

fn copied(cx: &mut VisualTestContext) -> String { cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default() }

fn click(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn it_opens_and_draws_what_shows(cx: &mut TestAppContext) {
    let (view, _, cx) = show(sample(), cx);
    view.read_with(cx, |v, _| {
        assert_eq!((v.page_count(), v.current_page(), v.fit()), (3, 0, Fit::Width));
        assert_eq!((v.page_name(0), v.page_name(2)), ("i".to_string(), "2".to_string()));
        assert_eq!(v.outline()[0].title, "End");
        assert!(v.layout.tiles(0.0).iter().all(|k| v.tiles.contains_key(k)));
        assert!(v.drawing.is_empty() && v.failed.is_empty());
        // The glyphs are drawn, in GPUI's order of colors.
        let k = v.layout.tiles(0.0)[0];
        assert!(v.tiles[&k].image.as_bytes(0).unwrap().chunks(4).any(|p| p[0] < 50));
    });
}

#[gpui::test]
fn keys_and_the_wheel_move_it(cx: &mut TestAppContext) {
    let (view, events, cx) = show(sample(), cx);
    cx.simulate_keystrokes("end");
    assert_eq!(view.read_with(cx, |v, _| v.current_page()), 2);
    assert!(events.borrow().contains(&PdfEvent::PageChanged(2)));
    cx.simulate_keystrokes("home");
    let wheel = |cx: &mut VisualTestContext, modifiers| {
        cx.simulate_event(ScrollEvent { position: point(px(200.0), px(150.0)), delta: ScrollDelta::Lines(point(0.0, -3.0)), modifiers, ..Default::default() });
        cx.run_until_parked();
    };
    wheel(cx, Modifiers::none());
    let (y, k) = view.read_with(cx, |v, _| (v.layout.y, v.layout.backing));
    assert_eq!(y, 60.0 * k);
    let before = view.read_with(cx, |v, _| v.zoom());
    let held = cx.update(|_, cx| Modifiers::secondary_key(cx));
    wheel(cx, held);
    let after = view.read_with(cx, |v, _| (v.zoom(), v.fit()));
    assert!(after.0 < before && after.1 == Fit::Free, "{after:?}");
    cx.simulate_keystrokes(command!("0"));
    assert_eq!(view.read_with(cx, |v, _| v.zoom()), 1.0);
    assert!(events.borrow().contains(&PdfEvent::ZoomChanged));
}

#[gpui::test]
fn text_is_selected_and_copied(cx: &mut TestAppContext) {
    let (view, _, cx) = show(sample(), cx);
    let (from, to) = (on_page(&view, cx, 0, 9.0, 45.0), on_page(&view, cx, 0, 150.0, 75.0));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.simulate_keystrokes(command!("c"));
    cx.run_until_parked();
    assert_eq!(copied(cx), "Hello big World");
    // Two clicks take a word.
    let big = on_page(&view, cx, 0, 70.0, 45.0);
    cx.simulate_event(gpui::MouseDownEvent { position: big, click_count: 2, ..Default::default() });
    cx.simulate_mouse_up(big, MouseButton::Left, Modifiers::none());
    cx.simulate_keystrokes(command!("c"));
    cx.run_until_parked();
    assert_eq!(copied(cx), "big");
    cx.simulate_keystrokes(command!("a"));
    cx.simulate_keystrokes(command!("c"));
    cx.run_until_parked();
    assert_eq!(copied(cx), "Hello big World\nSecond\nhello again");
    cx.simulate_keystrokes("escape");
    assert!(!view.read_with(cx, |v, _| v.has_selection()));
}

#[gpui::test]
fn search_finds_steps_and_closes(cx: &mut TestAppContext) {
    let (view, _, cx) = show(sample(), cx);
    cx.simulate_keystrokes(command!("f"));
    cx.simulate_input("hello ");
    cx.run_until_parked();
    let state = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| (v.search_summary(), v.current_page(), v.highlights(v.current_page()).len()));
    // A space typed here is part of the query, not a key that scrolls.
    assert_eq!(state(cx), ("1 of 2".into(), 0, 1));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(state(cx), ("2 of 2".into(), 2, 1));
    cx.simulate_keystrokes("shift-enter");
    cx.run_until_parked();
    assert_eq!(state(cx).1, 0);
    cx.simulate_input("x");
    cx.run_until_parked();
    assert_eq!(state(cx).0, "No matches");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(state(cx).2, 0);
    cx.simulate_keystrokes("end");
    assert_eq!(view.read_with(cx, |v, _| v.current_page()), 2);
}

#[gpui::test]
fn links_lead_to_pages_and_addresses(cx: &mut TestAppContext) {
    let (view, _, cx) = show(sample(), cx);
    let at = on_page(&view, cx, 0, 30.0, 110.0);
    cx.simulate_mouse_move(at, None, Modifiers::none());
    assert_eq!(view.read_with(cx, |v, _| v.hint()), Some("Page 2".into()));
    click(cx, at);
    assert_eq!(view.read_with(cx, |v, _| (v.current_page(), v.can_go_back())), (2, true));
    cx.simulate_keystrokes("alt-left");
    assert_eq!(view.read_with(cx, |v, _| (v.current_page(), v.can_go_back())), (0, false));
    let at = on_page(&view, cx, 0, 130.0, 110.0);
    click(cx, at);
    assert_eq!(cx.opened_url(), Some("https://a.b".into()));
}

#[gpui::test]
fn a_locked_file_asks_for_its_password(cx: &mut TestAppContext) {
    // Written by qpdf; the password is `u`. The page is empty, so only the dictionary has to be real.
    let lock = "/ID[<31415926535897932384626433832795><31415926535897932384626433832795>]/Encrypt<</Filter/Standard/V 1/R 2/P -12\
        /O<853fee3f6550fc3bc212797eaed99cc9be53347583a738e25fdfb1242bf93366>\
        /U<d233a934f8a794e352f70550015850f781b97a386736c78724ffbb51bebc0b59>>>";
    let (view, events, cx) = show(pdf(&[("", "")], lock), cx);
    // The box has the keyboard without a click.
    cx.simulate_input("not it");
    assert_eq!(view.read_with(cx, |v, cx| v.password.read(cx).text().to_string()), "not it");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.wrong_password && v.document().is_none()));
    // The wrong one is selected, so typing replaces it.
    cx.simulate_input("u");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.page_count()), 1);
    assert!(view.read_with(cx, |v, cx| v.password.read(cx).text().is_empty()));
    assert_eq!(events.borrow().iter().filter(|e| **e == PdfEvent::Opened).count(), 1);
    // The pages have the keyboard now.
    cx.simulate_keystrokes(command!("0"));
    assert_eq!(view.read_with(cx, |v, _| v.zoom()), 1.0);
}

#[gpui::test]
fn a_broken_file_says_so_and_another_can_follow(cx: &mut TestAppContext) {
    let (view, _, cx) = show(b"not a pdf".to_vec(), cx);
    assert!(view.read_with(cx, |v, _| matches!(v.state, State::Failed(Error::Unreadable))));
    view.update(cx, |v, cx| v.open(sample(), cx));
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| (v.page_count(), v.tiles.is_empty())), (3, false));
}

#[gpui::test]
fn old_tiles_are_let_go(cx: &mut TestAppContext) {
    let pages = vec![("BT /F 20 Tf 10 150 Td (x) Tj ET", ""); 200];
    let (view, _, cx) = show(pdf(&pages, ""), cx);
    for page in 0..200 {
        view.update(cx, |v, cx| v.go_to_page(page, cx));
        cx.run_until_parked();
    }
    view.read_with(cx, |v, _| {
        assert!(v.tiles.len() <= MAX_TILES + 12 && v.pages.len() <= MAX_PAGES, "{} {}", v.tiles.len(), v.pages.len());
        assert!(v.layout.tiles(0.0).iter().all(|k| v.tiles.contains_key(k)));
    });
}

/// Two pages: a text field, a check box and a list, and on the second page another text field.
fn a_form() -> Vec<u8> {
    pdf_of(
        &[("", "7 0 R 8 0 R 9 0 R"), ("", "10 0 R")],
        "/AcroForm<</Fields[7 0 R 8 0 R 9 0 R 10 0 R]>>",
        &[
            "<</Subtype/Widget/FT/Tx/T(name)/Rect[10 150 110 170]/DA(/Helv 12 Tf 0 g)>>",
            "<</Subtype/Widget/FT/Btn/T(box)/Rect[10 120 30 140]/AS/Off/AP<</N<</Yes<<>>/Off<<>>>>>>>>",
            "<</Subtype/Widget/FT/Ch/T(pick)/Rect[10 80 110 110]/DA(/Helv 12 Tf 0 g)/Opt[(One)(Two)(Three)]>>",
            "<</Subtype/Widget/FT/Tx/T(last)/Rect[10 150 110 170]/DA(/Helv 12 Tf 0 g)>>",
        ],
        "",
    )
}

#[gpui::test]
fn a_form_is_filled_in_with_the_keyboard_and_saved(cx: &mut TestAppContext) {
    let (view, events, cx) = show(a_form(), cx);
    let name = on_page(&view, cx, 0, 50.0, 40.0);
    click(cx, name);
    // The space bar types here.
    cx.simulate_input("Zoe and Co");
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    cx.simulate_keystrokes("space");
    cx.run_until_parked();
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    cx.simulate_keystrokes("down");
    cx.simulate_keystrokes("down");
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.form.open.as_ref().map(|o| o.page)), Some(1));
    // Saving takes along what is still being typed.
    cx.simulate_input("end");
    let saved = cx.update(|window, cx| view.update(cx, |v, cx| v.save(window, cx)));
    let saved = cx.foreground_executor().block_test(saved).unwrap();
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.is_edited()) && events.borrow().contains(&PdfEvent::Edited));
    let doc = Document::open(saved).unwrap();
    let (first, second) = (doc.fields(0).unwrap(), doc.fields(1).unwrap());
    assert_eq!((first[0].value.as_str(), first[1].on, first[2].value.as_str()), ("Zoe and Co", true, "Two"));
    assert_eq!(second[0].value, "end");
}

#[gpui::test]
fn a_button_clears_the_form_and_asks_to_send_it(cx: &mut TestAppContext) {
    let form = pdf_of(
        &[("", "5 0 R 6 0 R")],
        "/AcroForm<</Fields[5 0 R 6 0 R]>>/OpenAction<</S/JavaScript/JS(getField\\('name'\\).value = 'Zoe')>>",
        &[
            "<</Subtype/Widget/FT/Tx/T(name)/V(Ann)/Rect[10 150 110 170]/DA(/Helv 12 Tf 0 g)>>",
            "<</Subtype/Widget/FT/Btn/Ff 65536/T(send)/Rect[10 120 30 140]/A<</S/SubmitForm/F(https://example.org/)/Next[<</S/ResetForm>><</S/JavaScript/JS(app.alert\\('hello'\\))>>]>>>>",
        ],
        "",
    );
    let (view, events, cx) = show(form, cx);
    let hello = |e: &PdfEvent| matches!(e, PdfEvent::Asked(Request::Alert(s)) if s == "hello");
    let opened = view.read_with(cx, |v, _| v.pages[&0].fields[0].value.clone());
    assert_eq!(opened, if cfg!(feature = "scripts") { "Zoe" } else { "Ann" });
    let button = on_page(&view, cx, 0, 20.0, 70.0);
    click(cx, button);
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.pages[&0].fields[0].value.clone()), "");
    assert!(!cfg!(feature = "scripts") || events.borrow().iter().any(hello));
    let send = |e: &PdfEvent| matches!(e, PdfEvent::Asked(Request::Submit(s)) if s.url == "https://example.org/" && s.fields == ["name"]);
    assert_eq!(events.borrow().iter().filter(|e| send(e)).count(), 1);
}

#[gpui::test]
fn a_form_is_filled_in_with_the_pointer(cx: &mut TestAppContext) {
    let (view, _, cx) = show(a_form(), cx);
    let state = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        view.read_with(cx, |v, _| { let f = &v.pages[&0].fields; (f[0].value.clone(), f[1].on, f[2].picked.clone()) })
    };
    let check = on_page(&view, cx, 0, 20.0, 70.0);
    click(cx, check);
    assert!(state(cx).1);
    click(cx, check);
    assert!(!state(cx).1);
    let list = on_page(&view, cx, 0, 50.0, 100.0);
    click(cx, list);
    // The rows open under the field, 22 points each.
    let row = on_page(&view, cx, 0, 50.0, 120.0) + point(px(0.0), px(22.0 * 2.0 + 11.0));
    click(cx, row);
    assert_eq!(state(cx).2, vec![2]);
    assert!(view.read_with(cx, |v, _| v.form.open.is_none()));
    // Escape leaves a field as it was.
    let name = on_page(&view, cx, 0, 50.0, 40.0);
    click(cx, name);
    cx.simulate_input("no");
    cx.simulate_keystrokes("escape");
    assert_eq!(state(cx).0, "");
    // A click elsewhere keeps what was typed.
    click(cx, name);
    cx.simulate_input("yes");
    let blank = on_page(&view, cx, 0, 180.0, 60.0);
    click(cx, blank);
    assert_eq!(state(cx).0, "yes");
}

#[gpui::test]
fn pages_go_side_by_side_and_one_at_a_time(cx: &mut TestAppContext) {
    let (view, _, cx) = show(sample(), cx);
    cx.simulate_keystrokes(command!("5"));
    view.read_with(cx, |v, _| {
        assert_eq!((v.flow().across, v.current_page(), v.is_current(1), v.is_current(2)), (Across::Two, 0, true, false));
        assert_eq!(v.layout.page_spot(0).y, v.layout.page_spot(1).y);
        assert!(v.layout.tiles(0.0).iter().all(|k| v.tiles.contains_key(k)));
    });
    cx.simulate_keystrokes(command!("4"));
    cx.simulate_keystrokes(command!("7"));
    cx.simulate_keystrokes(command!("2"));
    assert_eq!(view.read_with(cx, |v, _| (v.current_page(), v.layout.visible_pages())), (0, 0..1));
    // Past the end of a page comes the next one.
    cx.simulate_keystrokes("down down");
    assert_eq!(view.read_with(cx, |v, _| v.current_page()), 2);
    cx.simulate_keystrokes("up");
    assert_eq!(view.read_with(cx, |v, _| v.current_page()), 1);
}

#[gpui::test]
fn turned_pages_are_read_again(cx: &mut TestAppContext) {
    let (view, _, cx) = show(sample(), cx);
    let before = view.read_with(cx, |v, _| v.pages[&0].links[0].areas[0]);
    cx.simulate_keystrokes(command!("r"));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        // Left of the page is up now.
        let after = v.pages[&0].links[0].areas[0];
        assert_eq!((after.x0, after.y0), (200.0 - before.y1, before.x0));
        assert!(!v.turning && v.layout.tiles(0.0).iter().all(|k| v.tiles.contains_key(k)));
    });
    cx.simulate_keystrokes(command!("shift-r"));
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.pages[&0].links[0].areas[0]), before);
}

#[gpui::test]
fn paper_layers_and_thumbnails(cx: &mut TestAppContext) {
    let layers = "/OCProperties<</OCGs[9 0 R]/D<<>>>>/PageLayout/TwoColumnLeft/OpenAction[5 0 R/Fit]";
    let page = ("0 0 1 rg 0 0 200 200 re f", "");
    let (view, _, cx) = show(pdf_of(&[page, page, page], layers, &["<</Type/OCG/Name(Notes)>>"], ""), cx);
    view.read_with(cx, |v, _| {
        assert_eq!((v.flow().across, v.current_page(), v.fit()), (Across::Two, 2, Fit::Width));
        assert_eq!((v.layers()[0].name.as_str(), v.layers()[0].shown), ("Notes", true));
    });
    let corner = |view: &Entity<PdfView>, cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.thumbnail(2).unwrap().as_bytes(0).unwrap()[..4].to_vec());
    view.update(cx, |v, cx| v.want_thumbnails(1..3, 40.0, 50.0, cx));
    cx.run_until_parked();
    assert_eq!(corner(&view, cx), [255, 0, 0, 255]);
    view.read_with(cx, |v, _| assert!(v.thumbnail(0).is_none() && v.thumbnail(1).is_some()));
    // Night turns blue light, and keeps it blue.
    view.update(cx, |v, cx| v.set_paper(Paper::Night, cx));
    cx.run_until_parked();
    assert_eq!(corner(&view, cx), [0xe8, 0x2d, 0x2b, 255]);
    view.update(cx, |v, cx| v.show_layer(0, false, cx));
    assert!(!view.read_with(cx, |v, _| v.layers()[0].shown));
}

#[gpui::test]
fn a_presentation_turns_pages_and_ends(cx: &mut TestAppContext) {
    let (view, events, cx) = show(sample(), cx);
    let before = view.read_with(cx, |v, _| (v.fit(), v.flow()));
    cx.simulate_keystrokes("f5");
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.presenting() && v.fit() == Fit::Page && v.layout.visible_pages() == (0..1)));
    let at = on_page(&view, cx, 0, 180.0, 20.0);
    click(cx, at);
    assert_eq!(view.read_with(cx, |v, _| v.current_page()), 1);
    cx.simulate_keystrokes("right");
    assert_eq!(view.read_with(cx, |v, _| v.current_page()), 2);
    cx.simulate_keystrokes("left escape");
    assert_eq!(view.read_with(cx, |v, _| (v.presenting(), v.current_page(), (v.fit(), v.flow()))), (false, 1, before));
    assert!(events.borrow().contains(&PdfEvent::Presenting(false)));
}

#[gpui::test]
fn a_file_that_takes_too_long_is_given_up(cx: &mut TestAppContext) {
    let (view, events, cx) = show(sample(), cx);
    let limit = Duration::from_millis(20);
    view.update(cx, |v, _| v.workers.pretend_stuck());
    view.update(cx, |v, cx| v.set_time_limit(Some(Duration::from_secs(3600)), cx));
    cx.executor().advance_clock(Duration::from_secs(2));
    assert!(view.read_with(cx, |v, _| v.document().is_some()), "there is time left");
    std::thread::sleep(limit * 2);
    view.update(cx, |v, cx| v.set_time_limit(Some(limit), cx));
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.document().is_none() && v.page_count() == 0 && !v.workers.busy()));
    assert_eq!(view.read_with(cx, |v, _| v.notice()), Some(PdfWords::default().too_slow));
    assert_eq!(events.borrow().iter().filter(|e| **e == PdfEvent::TooSlow).count(), 1);
    // Another file opens as usual.
    view.update(cx, |v, cx| v.open(sample(), cx));
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| (v.page_count(), v.notice())), (3, None));
}

#[gpui::test]
fn a_filled_in_form_is_never_given_up(cx: &mut TestAppContext) {
    let (view, _, cx) = show(a_form(), cx);
    let at = on_page(&view, cx, 0, 50.0, 40.0);
    click(cx, at);
    cx.simulate_input("typed");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        assert!(v.is_edited());
        v.workers.pretend_stuck();
        std::thread::sleep(Duration::from_millis(2));
        assert!(!v.give_up(Duration::from_millis(1), cx) && v.document().is_some());
        v.mark_saved(cx);
        assert!(v.give_up(Duration::from_millis(1), cx) && v.document().is_none());
    });
}

#[gpui::test]
fn nothing_can_be_changed_in_a_document_that_is_only_to_be_read(cx: &mut TestAppContext) {
    let (view, _, cx) = show(a_form(), cx);
    view.update(cx, |v, cx| v.set_read_only(true, cx));
    cx.run_until_parked();
    let check = on_page(&view, cx, 0, 20.0, 70.0);
    click(cx, check);
    // Tab finds no field either.
    cx.dispatch_action(actions::NextField);
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.pages[&0].fields.is_empty() && !v.in_field() && !v.is_edited());
        assert!(!v.can_change_pages() && !v.can_edit_text() && !v.can_redact() && v.may_print());
    });
    // And back.
    view.update(cx, |v, cx| v.set_read_only(false, cx));
    cx.run_until_parked();
    click(cx, check);
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.pages[&0].fields[1].on && v.can_change_pages()));
}

#[gpui::test]
fn only_fields_change_in_a_document_that_is_only_to_be_filled_in(cx: &mut TestAppContext) {
    let (view, _, cx) = show(a_form(), cx);
    view.update(cx, |v, cx| v.set_fill_in_only(true, cx));
    cx.run_until_parked();
    let check = on_page(&view, cx, 0, 20.0, 70.0);
    click(cx, check);
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        assert!(v.pages[&0].fields[1].on && v.is_edited());
        assert!(!v.can_change_pages() && !v.can_edit_text() && !v.can_redact() && v.may_print());
        v.mark_saved(cx);
        let note = Annotation::new(AnnotationKind::Note, Rect { x0: 100.0, y0: 100.0, x1: 120.0, y1: 120.0 });
        v.add_annotation(0, note, cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(!v.is_edited(), "no note");
        assert_eq!(v.document().unwrap().annotations(0).unwrap().iter().filter(|a| a.kind == AnnotationKind::Note).count(), 0);
    });
}

#[gpui::test]
fn the_host_can_bring_its_own_words_and_boxes(cx: &mut TestAppContext) {
    let (view, _, cx) = show(sample(), cx);
    let words = PdfWords { matches: "{count} Treffer, hier {at}".into(), too_slow: "Zu langsam".into(), ..PdfWords::default() };
    view.update(cx, |v, cx| {
        v.set_words(words, cx);
        v.set_host_controls(true, cx);
    });
    cx.update(|window, cx| view.update(cx, |v, cx| v.search_for("hello", window, cx)));
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.search_summary()), "2 Treffer, hier 1");
    // The keyboard stayed where the host had it.
    assert!(cx.update(|window, cx| view.read(cx).focus.is_focused(window)));
}

#[gpui::test]
fn keys_the_view_has_no_use_for_reach_the_host(cx: &mut TestAppContext) {
    struct Host(Entity<PdfView>, Rc<RefCell<Vec<&'static str>>>);
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let (a, b) = (self.1.clone(), self.1.clone());
            div()
                .size_full()
                .on_action(move |_: &actions::Dismiss, _, _| a.borrow_mut().push("dismiss"))
                .on_action(move |_: &actions::Find, _, _| b.borrow_mut().push("find"))
                .child(self.0.clone())
        }
    }
    cx.update(crate::init);
    let heard = Rc::new(RefCell::new(Vec::new()));
    let told = heard.clone();
    let (host, cx) = cx.add_window_view(|window, cx| Host(cx.new(|cx| PdfView::new(sample(), window, cx)), told));
    let view = host.read_with(cx, |h, _| h.0.clone());
    cx.update(|window, cx| window.focus(&view.focus_handle(cx), cx));
    cx.run_until_parked();
    let find = if cfg!(target_os = "macos") { "cmd-f" } else { "ctrl-f" };
    // The view's own search takes both keys.
    cx.simulate_keystrokes(find);
    cx.simulate_keystrokes("escape");
    assert!(heard.borrow().is_empty());
    cx.simulate_keystrokes("escape");
    view.update(cx, |v, cx| v.set_host_controls(true, cx));
    cx.simulate_keystrokes(find);
    assert_eq!(*heard.borrow(), ["dismiss", "find"]);
}

#[gpui::test]
fn a_search_can_be_strict_and_lists_its_hits(cx: &mut TestAppContext) {
    let (view, _, cx) = show(sample(), cx);
    view.update_in(cx, |v, window, cx| v.search_for("hello", window, cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!((v.hit_count(), v.current_hit()), (2, Some(0)));
        let hit = FoundText { page: 0, before: "".into(), found: "Hello".into(), after: " big World".into() };
        assert_eq!(v.hit(0), Some(hit));
    });
    cx.simulate_keystrokes("alt-c");
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| (v.hit_count(), v.hit(0).unwrap().page)), (1, 2));
    cx.simulate_keystrokes("alt-c");
    cx.run_until_parked();
    view.update(cx, |v, cx| v.go_to_hit(1, cx));
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| (v.current_hit(), v.current_page())), (Some(1), 2));
}

#[gpui::test]
fn the_sidebar_leads_around(cx: &mut TestAppContext) {
    use crate::{Panel, PdfSidebar};
    let (view, _, cx) = show(sample(), cx);
    let (side, cx) = cx.add_window_view(|_, cx| PdfSidebar::new(view.clone(), cx));
    cx.run_until_parked();
    // The document has bookmarks, but only one, so the pages show first.
    assert_eq!(side.read_with(cx, |s, _| s.panel()), Panel::Pages);
    assert!(view.read_with(cx, |v, _| v.thumbnail(0).is_some()));
    side.update(cx, |s, cx| s.show(Panel::Outline, cx));
    cx.run_until_parked();
    assert_eq!(side.read_with(cx, |s, cx| s.panels(cx)), vec![Panel::Pages, Panel::Outline, Panel::Files]);
}

#[gpui::test]
fn links_are_reached_with_the_keyboard(cx: &mut TestAppContext) {
    let (view, _, cx) = show(sample(), cx);
    let opened = Rc::new(RefCell::new(Vec::new()));
    view.update(cx, |v, _| {
        let opened = opened.clone();
        v.on_open_address(move |address, _, _| opened.borrow_mut().push(address.to_string()));
    });
    let press = |cx: &mut VisualTestContext, keys: &str| { cx.simulate_keystrokes(keys); cx.run_until_parked(); };
    press(cx, "tab");
    assert_eq!(view.read_with(cx, |v, _| v.stop_hint()).unwrap(), "Page 2");
    press(cx, "tab");
    assert_eq!(view.read_with(cx, |v, _| v.stop_hint()).unwrap(), "https://a.b");
    press(cx, "enter");
    assert_eq!(*opened.borrow(), ["https://a.b"]);
    // The other keys still work at a link, and Escape leaves it.
    press(cx, "escape");
    assert!(view.read_with(cx, |v, _| v.stops.at.is_none()));
    press(cx, "tab tab shift-tab");
    press(cx, "enter");
    assert_eq!(view.read_with(cx, |v, _| (v.current_page(), v.stops.at.is_none(), v.can_go_back())), (2, true, true));
    // Nothing comes after that page, so the keyboard goes on; the view is the only place here.
    press(cx, "tab");
    assert!(view.read_with(cx, |v, _| v.stops.at.is_none()));
    assert!(cx.update(|window, cx| view.focus_handle(cx).is_focused(window)));
    press(cx, "home");
    assert_eq!(view.read_with(cx, |v, _| v.current_page()), 0);
}

/// A page with a heading, a paragraph over two lines whose second holds a link, a list, a table and a figure, all tagged.
fn tagged() -> Vec<u8> {
    let content = "/H1 <</MCID 0>> BDC BT /F 20 Tf 10 170 Td (Title) Tj ET EMC \
        /P <</MCID 1>> BDC BT /F 10 Tf 10 150 Td (A para-) Tj 0 -12 Td (graph with a link.) Tj ET EMC \
        /TH <</MCID 2>> BDC BT /F 10 Tf 10 100 Td (Name) Tj ET EMC /TD <</MCID 3>> BDC BT /F 10 Tf 100 100 Td (Value) Tj ET EMC \
        /Figure <</MCID 4>> BDC 10 10 50 50 re f EMC";
    // The page is object 3, its content object 4.
    pdf_of(
        &[(content, "<</Subtype/Link/Rect[66 134 83 148]/A<</S/URI/URI(https://a.b)>>>>")],
        "/MarkInfo<</Marked true>>/Lang(en-GB)/StructTreeRoot 5 0 R",
        &[
            "<</Type/StructTreeRoot/K 6 0 R>>",
            "<</S/Document/P 5 0 R/K[7 0 R 8 0 R 9 0 R 13 0 R]>>",
            "<</S/H1/P 6 0 R/Pg 3 0 R/K 0>>",
            "<</S/P/P 6 0 R/Pg 3 0 R/K 1/Lang(de)>>",
            "<</S/Table/P 6 0 R/K 10 0 R>>",
            "<</S/TR/P 9 0 R/K[11 0 R 12 0 R]>>",
            "<</S/TH/P 10 0 R/Pg 3 0 R/K 2>>",
            "<</S/TD/P 10 0 R/Pg 3 0 R/K 3>>",
            "<</S/Figure/P 6 0 R/Pg 3 0 R/K 4/Alt(A black square)>>",
        ],
        "",
    )
}

#[gpui::test]
fn a_paragraph_is_copied_whole(cx: &mut TestAppContext) {
    let (_, _, cx) = show(tagged(), cx);
    cx.simulate_keystrokes(command!("a"));
    cx.simulate_keystrokes(command!("c"));
    cx.run_until_parked();
    assert_eq!(copied(cx).trim_end(), "Title\n\nA paragraph with a link.\n\nName\tValue");
}

#[gpui::test]
fn a_screen_reader_finds_the_parts_of_a_page(cx: &mut TestAppContext) {
    let (view, _, cx) = show(tagged(), cx);
    // Nobody asked yet.
    assert!(view.read_with(cx, |v, _| v.pages[&0].said.is_none()));
    cx.simulate_accessibility_activation();
    for _ in 0..3 { view.update(cx, |_, cx| cx.notify()); cx.run_until_parked(); }
    let tree = cx.update(|window, _| window.debug_a11y_tree_json()).unwrap();
    for part in ["Heading", "Title", "Paragraph", "A paragraph with", "Link", "Table", "ColumnHeader", "Cell", "Image", "A black square", "Document"] {
        assert!(tree.contains(part), "{part} is not in {tree}");
    }
    view.read_with(cx, |v, _| {
        let said = v.pages[&0].said.clone().unwrap();
        let link = said.iter().find(|s| matches!(s.what, crate::access::What::Link(0))).unwrap();
        assert_eq!((link.text.as_str(), link.depth), ("link", 1));
        assert!(said.iter().any(|s| s.lang == "de"));
    });
}

#[gpui::test]
fn printing_checks_the_pages_first(cx: &mut TestAppContext) {
    let (view, _, cx) = show(sample(), cx);
    cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-p" } else { "ctrl-p" });
    cx.run_until_parked();
    cx.update(|window, cx| view.update(cx, |v, cx| {
        assert!(v.may_print());
        v.pretend_printer("Desk", window, cx);
    }));
    cx.run_until_parked();
    // A button of the box does not take the keyboard from the box for pages.
    let more = cx.debug_bounds("more").unwrap().center();
    click(cx, more);
    cx.simulate_input("2-9");
    cx.simulate_keystrokes("enter");
    assert!(view.update(cx, |v, _| v.print_trouble()).is_some_and(|t| t.contains("1 to 3")));
    cx.simulate_keystrokes("escape");
    assert!(view.update(cx, |v, _| v.print_trouble()).is_none());
    let copy = cx.update(|window, cx| view.update(cx, |v, cx| v.print_copy(window, cx)));
    cx.run_until_parked();
    assert_eq!(cx.foreground_executor().block_test(copy).unwrap(), sample());
}

fn drag(cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
    cx.simulate_mouse_move(from, None, Modifiers::none());
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

fn marks(view: &Entity<PdfView>, cx: &mut VisualTestContext, page: usize) -> Vec<blood_pdf::Annotation> {
    view.read_with(cx, |v, _| v.document().unwrap().annotations(page).unwrap())
}

#[gpui::test]
fn text_is_marked_by_dragging_over_it(cx: &mut TestAppContext) {
    let (view, events, cx) = show(sample(), cx);
    cx.simulate_keystrokes(command!("e"));
    assert!(view.read_with(cx, |v, _| v.annotating()));
    // Without the bar, which would move the pages down.
    cx.simulate_keystrokes(command!("e"));
    view.update_in(cx, |v, window, cx| v.set_mark_tool(MarkTool::Highlight, window, cx));
    cx.run_until_parked();
    let (from, to) = (on_page(&view, cx, 0, 9.0, 45.0), on_page(&view, cx, 0, 150.0, 75.0));
    drag(cx, from, to);
    let made = marks(&view, cx, 0);
    assert_eq!((made.len(), made[0].kind, made[0].points.len()), (1, blood_pdf::AnnotationKind::Highlight, 2));
    assert!(events.borrow().contains(&PdfEvent::Edited));
    view.read_with(cx, |v, _| assert!(v.is_edited() && !v.has_selection() && v.can_undo() == (true, false)));
    // A click picks it, and the key deletes it. Then that is undone.
    cx.simulate_keystrokes("escape");
    let on_it = on_page(&view, cx, 0, 30.0, 45.0);
    click(cx, on_it);
    assert!(view.read_with(cx, |v, _| v.picked_annotation().is_some()));
    cx.simulate_keystrokes("delete");
    cx.run_until_parked();
    assert_eq!(marks(&view, cx, 0), vec![]);
    cx.simulate_keystrokes(command!("z"));
    cx.run_until_parked();
    assert_eq!(marks(&view, cx, 0).len(), 1);
}

#[gpui::test]
fn shapes_are_drawn_moved_and_resized(cx: &mut TestAppContext) {
    let (view, _, cx) = show(sample(), cx);
    view.update_in(cx, |v, window, cx| { v.set_mark_tool(MarkTool::Rectangle, window, cx); v.set_mark_color(0xff, cx); });
    let at = |cx: &mut VisualTestContext, x, y| on_page(&view, cx, 0, x, y);
    let (a, b) = (at(cx, 100.0, 20.0), at(cx, 140.0, 50.0));
    drag(cx, a, b);
    let near = |r: Rect, want: [f32; 4]| assert!([r.x0, r.y0, r.x1, r.y1].iter().zip(want).all(|(a, b)| (a - b).abs() < 1.0), "{r:?}");
    let made = marks(&view, cx, 0);
    assert_eq!((made.len(), made[0].color), (1, Some(0xff)));
    near(made[0].area, [100.0, 20.0, 140.0, 50.0]);
    cx.simulate_keystrokes("escape");
    let (from, to) = (at(cx, 120.0, 30.0), at(cx, 130.0, 40.0));
    drag(cx, from, to);
    near(marks(&view, cx, 0)[0].area, [110.0, 30.0, 150.0, 60.0]);
    let (from, to) = (at(cx, 150.0, 60.0), at(cx, 160.0, 80.0));
    drag(cx, from, to);
    near(marks(&view, cx, 0)[0].area, [110.0, 30.0, 160.0, 80.0]);
}

#[gpui::test]
fn notes_are_written_answered_and_listed(cx: &mut TestAppContext) {
    let (view, _, cx) = show(sample(), cx);
    view.update_in(cx, |v, window, cx| { v.set_author("Ada"); v.set_mark_tool(MarkTool::Note, window, cx); });
    cx.run_until_parked();
    let at = on_page(&view, cx, 0, 150.0, 30.0);
    click(cx, at);
    // Keys that do something on the pages type here.
    cx.simulate_input("Is it so");
    cx.simulate_keystrokes("space backspace enter");
    cx.run_until_parked();
    view.update_in(cx, |v, window, cx| v.write_in_picked(true, window, cx));
    cx.simulate_input("Yes");
    // Saving takes in what is still being written.
    let file = view.update_in(cx, |v, window, cx| v.save(window, cx));
    cx.run_until_parked();
    let saved = Document::open(cx.foreground_executor().block_test(file).unwrap()).unwrap().annotations(0).unwrap();
    assert_eq!(saved.iter().map(|a| (a.text.as_str(), a.author.as_str(), a.reply_to.is_some())).collect::<Vec<_>>(), vec![("Is it so", "Ada", false), ("Yes", "Ada", true)]);
    let side = cx.update(|_, cx| cx.new(|cx| crate::PdfSidebar::new(view.clone(), cx)));
    assert!(side.read_with(cx, |s, cx| s.panels(cx)).contains(&crate::Panel::Comments));
    view.read_with(cx, |v, _| assert_eq!(v.comments().iter().map(|c| (c.0, c.1.text.as_str(), c.2)).collect::<Vec<_>>(), vec![(0, "Is it so", 0), (0, "Yes", 1)]));
}

#[gpui::test]
fn the_text_is_read_without_its_pages(cx: &mut TestAppContext) {
    let (view, events, cx) = show(sample(), cx);
    cx.simulate_keystrokes(command!("8"));
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.is_reading()));
    cx.simulate_accessibility_activation();
    let tree = |cx: &mut VisualTestContext| {
        for _ in 0..3 { view.update(cx, |_, cx| cx.notify()); cx.run_until_parked(); }
        cx.update(|window, _| window.debug_a11y_tree_json()).unwrap()
    };
    let shown = tree(cx);
    for text in ["Hello big World", "Second", "hello again"] { assert!(shown.contains(text), "{text} is not in {shown}"); }
    // Zooming makes the text larger and leaves the pages alone.
    let zoom = view.read_with(cx, |v, _| v.zoom());
    cx.simulate_keystrokes(command!("="));
    assert_eq!(view.read_with(cx, |v, _| v.zoom()), zoom);
    // The first link leads to the third page.
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    assert!(tree(cx).contains("Page 2"));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.can_go_back()) && events.borrow().contains(&PdfEvent::PageChanged(2)));
    cx.simulate_keystrokes(command!("8"));
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| !v.is_reading() && v.drawing.is_empty()));
}

#[gpui::test]
fn tables_and_figures_are_read_too(cx: &mut TestAppContext) {
    let (view, _, cx) = show(tagged(), cx);
    view.update(cx, |v, cx| v.set_reading(true, cx));
    cx.run_until_parked();
    cx.simulate_accessibility_activation();
    for _ in 0..3 { view.update(cx, |_, cx| cx.notify()); cx.run_until_parked(); }
    let tree = cx.update(|window, _| window.debug_a11y_tree_json()).unwrap();
    for part in ["Title", "Heading", "A paragraph with a link.", "ColumnHeader", "Value", "A black square"] { assert!(tree.contains(part), "{part} is not in {tree}"); }
}

#[gpui::test]
fn tools_move_zoom_and_take_pictures(cx: &mut TestAppContext) {
    let (view, events, cx) = show(sample(), cx);
    let drag = |cx: &mut VisualTestContext, button, from, to| {
        cx.simulate_mouse_down(from, button, Modifiers::none());
        cx.simulate_mouse_move(to, button, Modifiers::none());
        cx.simulate_mouse_up(to, button, Modifiers::none());
        cx.run_until_parked();
    };
    let at = |x: f32, y: f32| point(px(x), px(y));
    let state = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| (v.layout.y / v.layout.backing, v.has_selection(), v.dragging()));
    let top = state(cx).0;
    view.update(cx, |v, cx| v.set_tool(Tool::Hand, cx));
    drag(cx, MouseButton::Left, at(100.0, 250.0), at(100.0, 150.0));
    assert_eq!(state(cx), (top + 100.0, false, false));
    // The middle button moves the pages with any tool.
    view.update(cx, |v, cx| v.set_tool(Tool::Text, cx));
    drag(cx, MouseButton::Middle, at(100.0, 150.0), at(100.0, 250.0));
    assert_eq!(state(cx), (top, false, false));

    // The box fills the view, and its middle stays the middle.
    let before = view.read_with(cx, |v, _| (v.zoom(), v.layout.mark_at(v.layout.vw / 2.0, v.layout.vh / 2.0)));
    view.update(cx, |v, cx| v.set_tool(Tool::Zoom, cx));
    drag(cx, MouseButton::Left, at(150.0, 112.5), at(250.0, 187.5));
    let after = view.read_with(cx, |v, _| (v.zoom(), v.layout.mark_at(v.layout.vw / 2.0, v.layout.vh / 2.0)));
    assert!((after.0 / before.0 - 4.0).abs() < 1e-6, "{before:?} {after:?}");
    assert!((after.1.x - before.1.x).abs() < 0.5 && (after.1.y - before.1.y).abs() < 0.5, "{before:?} {after:?}");
    cx.simulate_mouse_down(at(200.0, 150.0), MouseButton::Left, Modifiers::shift());
    cx.simulate_mouse_up(at(200.0, 150.0), MouseButton::Left, Modifiers::shift());
    assert!(view.read_with(cx, |v, _| v.zoom()) < after.0);

    view.update(cx, |v, cx| { v.fit_width(cx); v.go_to_page(0, cx); v.set_tool(Tool::Picture, cx) });
    let (from, to) = (on_page(&view, cx, 0, 0.0, 20.0), on_page(&view, cx, 0, 100.0, 60.0));
    drag(cx, MouseButton::Left, from, to);
    assert!(events.borrow().contains(&PdfEvent::PictureCopied));
    let item = cx.read_from_clipboard().unwrap();
    let Some(gpui::ClipboardEntry::Image(picture)) = item.entries().first() else { panic!("no picture") };
    let picture = image::load_from_memory(&picture.bytes).unwrap().to_rgb8();
    let (w, h) = (picture.width() as i32, picture.height() as i32);
    assert!((w - 417).abs() < 6 && (h - 167).abs() < 6, "{w} by {h}");
    assert!(picture.pixels().any(|p| p.0[0] < 40) && picture.pixels().any(|p| p.0 == [255; 3]));
    cx.simulate_keystrokes("escape");
    assert_eq!(view.read_with(cx, |v, _| v.tool()), Tool::Text);
}

#[gpui::test]
fn a_reader_comes_back_to_the_same_place(cx: &mut TestAppContext) {
    let (view, _, cx) = show(sample(), cx);
    view.update(cx, |v, cx| {
        v.set_flow(Flow { across: Across::Two, ..v.flow() }, cx);
        v.set_zoom(3.0, cx);
        v.go_to_page(1, cx);
        v.wheel(0.0, -40.0, cx);
    });
    cx.run_until_parked();
    let place = view.read_with(cx, |v, _| v.place()).unwrap();
    view.update(cx, |v, cx| v.open(sample(), cx));
    cx.run_until_parked();
    assert_ne!(view.read_with(cx, |v, _| v.place()), Some(place));
    view.update(cx, |v, cx| v.go_to_place(place, cx));
    cx.run_until_parked();
    let back = view.read_with(cx, |v, _| v.place()).unwrap();
    assert_eq!((back.page, back.zoom, back.flow), (place.page, place.zoom, place.flow));
    assert!((back.y - place.y).abs() < 0.6 && (back.x - place.x).abs() < 0.6, "{place:?} {back:?}");
    // One from another file does no harm.
    view.update(cx, |v, cx| v.go_to_place(PdfPlace { page: 99, y: f32::NAN, ..place }, cx));
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.page_count()), 3);
}

#[gpui::test]
fn properties_name_what_there_is(cx: &mut TestAppContext) {
    let (view, _, cx) = show(sample(), cx);
    cx.simulate_keystrokes(command!("d"));
    cx.run_until_parked();
    let all = view.read_with(cx, |v, _| v.properties());
    assert_eq!(all[0], ("Pages".into(), "3".into()));
    assert_eq!(all[1].1, "71 × 71 mm");
    assert!(view.read_with(cx, |v, _| v.about));
    assert!(all.contains(&("Fonts here".into(), "Helvetica (Type 1, not in the file)".into())));
    cx.simulate_keystrokes("escape");
    assert!(!view.read_with(cx, |v, _| v.about));
}

#[gpui::test]
fn slides_keep_the_times_of_the_file(cx: &mut TestAppContext) {
    let file = String::from_utf8(sample()).unwrap().replacen("<</Type/Page/", "<</Type/Page/Dur 3/", 1);
    assert!(file.contains("/Dur 3"));
    let (view, _, cx) = show(file.into_bytes(), cx);
    cx.simulate_keystrokes("f5");
    cx.run_until_parked();
    let after = |seconds, cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_secs(seconds));
        cx.run_until_parked();
        view.read_with(cx, |v, _| v.current_page())
    };
    assert_eq!((after(2, cx), after(2, cx)), (0, 1));
    // The next one has none, and waits for the reader.
    assert_eq!(after(60, cx), 1);
}

#[gpui::test]
fn the_magnifier_follows_the_pointer(cx: &mut TestAppContext) {
    let (view, _, cx) = show(sample(), cx);
    view.update(cx, |v, cx| v.set_tool(Tool::Magnify, cx));
    let spot = view.read_with(cx, |v, _| v.layout.page_spot(0));
    let mut look = |x: f64, y: f64| {
        view.update(cx, |v, cx| { v.point(spot.x + x, spot.y + y, true, cx); v.lens(cx) });
        cx.run_until_parked();
        view.update(cx, |v, cx| v.lens(cx).unwrap())
    };
    for (x, y) in [(50.0, 50.0), (60.0, 50.0), (90.0, 90.0)] {
        let shown = look(x, y);
        let (at, _) = shown.picture.unwrap();
        // The point under the pointer is three times as far from the page's corner, and the lens is full of page where there is any.
        let left = (shown.lens.x).max(spot.x + x - 3.0 * x);
        assert!(at.x <= left + 1.0 && at.x + at.w >= shown.lens.x + shown.lens.w - 3.0, "{at:?} {:?}", shown.lens);
    }
    view.update(cx, |v, cx| v.point(1.0, 1.0, false, cx));
    assert!(view.update(cx, |v, cx| v.lens(cx)).is_none());
    cx.update(|window, cx| view.update(cx, |v, cx| v.dismiss(window, cx)));
    assert_eq!(view.read_with(cx, |v, _| v.tool()), Tool::Text);
}

#[gpui::test]
fn measures_from_click_to_click(cx: &mut TestAppContext) {
    let (view, _, cx) = show(sample(), cx);
    view.update(cx, |v, cx| v.set_tool(Tool::Measure, cx));
    // A right angle of 30 by 40 points.
    let at = |x: f32, y: f32, cx: &mut VisualTestContext| {
        let (spot, k) = view.read_with(cx, |v, _| (v.layout.page_spot(0), v.layout.scale()));
        view.update(cx, |v, cx| v.point(spot.x + f64::from(x) * k, spot.y + f64::from(y) * k, true, cx));
        (spot.x + f64::from(x) * k, spot.y + f64::from(y) * k)
    };
    for (x, y) in [(10.0, 10.0), (40.0, 10.0), (40.0, 50.0)] {
        let (px, py) = at(x, y, cx);
        cx.update(|window, cx| view.update(cx, |v, cx| { v.press(px, py, 1, false, window, cx); v.release(window, cx) }));
    }
    cx.run_until_parked();
    let m = view.read_with(cx, |v, _| v.measurement().unwrap());
    assert!((m.length - 70.0 * 25.4 / 72.0).abs() < 0.01 && m.area.is_none() && m.scale.is_none());
    let feet = blood_pdf::Scale {
        area: Rect { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0 }, name: "1 pt = 2 ft".into(), length: 2.0, length_unit: "ft".into(), surface: 4.0, surface_unit: "sq ft".into(),
    };
    view.update(cx, |v, cx| v.set_scale(Some(feet), cx));
    let (px, py) = at(10.0, 10.0, cx);
    cx.update(|window, cx| view.update(cx, |v, cx| { v.press(px, py, 1, false, window, cx); v.release(window, cx) }));
    assert_eq!(view.read_with(cx, |v, _| v.hint()), Some("Area: 2400.0 sq ft   Perimeter: 240.0 ft   (1 pt = 2 ft)".into()));
    cx.update(|window, cx| view.update(cx, |v, cx| v.dismiss(window, cx)));
    assert_eq!(view.read_with(cx, |v, _| (v.measurement(), v.tool())), (None, Tool::Measure));
    cx.update(|window, cx| view.update(cx, |v, cx| v.dismiss(window, cx)));
    assert_eq!(view.read_with(cx, |v, _| v.tool()), Tool::Text);
}

#[gpui::test]
fn pages_move_by_themselves(cx: &mut TestAppContext) {
    let (view, _, cx) = show(sample(), cx);
    cx.simulate_keystrokes("shift-f5");
    let start = view.read_with(cx, |v, _| (v.auto_scroll().unwrap(), v.layout.y));
    // Half a pixel at a time adds up.
    view.update(cx, |v, cx| for _ in 0..200 { v.advance(0.5 / v.layout.backing, cx) });
    assert!((view.read_with(cx, |v, _| v.layout.y) - start.1 - 100.0).abs() < 10.0);
    cx.simulate_keystrokes("down");
    assert!(view.read_with(cx, |v, _| v.auto_scroll().unwrap()) > start.0);
    cx.simulate_keystrokes("escape");
    assert_eq!(view.read_with(cx, |v, _| v.auto_scroll()), None);
    // It ends with the document.
    view.update(cx, |v, cx| { v.set_auto_scroll(Some(1e9), cx); v.advance(1e6, cx); v.advance(10.0, cx) });
    assert_eq!(view.read_with(cx, |v, _| (v.auto_scroll(), v.current_page())), (None, 2));

    let second = Duration::from_secs(1);
    cx.simulate_keystrokes("home");
    view.update(cx, |v, cx| v.set_slide_time(Some(second), cx));
    cx.executor().advance_clock(second * 2);
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.current_page()), 0);
    cx.simulate_keystrokes("f5");
    cx.executor().advance_clock(second);
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.current_page()), 1);
    cx.executor().advance_clock(second);
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.current_page()), 2);
    cx.simulate_keystrokes("escape");
    assert!(!view.read_with(cx, |v, _| v.presenting()));
}

#[cfg(feature = "signatures")]
#[gpui::test]
fn signatures_are_checked_when_a_file_opens(cx: &mut TestAppContext) {
    use blood_pdf::{SignOptions, Trust, Verdict};
    let out = std::process::Command::new("openssl")
        .args(["req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256", "-nodes", "-days", "2", "-keyout", "-", "-subj", "/CN=Asha"])
        .output()
        .expect("this test needs the openssl command");
    let signed = Document::open(sample()).unwrap().sign(&out.stdout, "", &SignOptions::default()).unwrap();
    let (view, _, cx) = show(sample(), cx);
    let (line, cx) = cx.add_window_view(|_, cx| crate::PdfSignatures::with_trust(view.clone(), Trust::nobody(), cx));
    cx.run_until_parked();
    assert_eq!(line.read_with(cx, |l, _| l.summary()), None);
    view.update(cx, |v, cx| v.open(signed, cx));
    cx.run_until_parked();
    line.update(cx, |l, cx| l.show_details(true, cx));
    cx.run_until_parked();
    line.read_with(cx, |l, _| {
        assert_eq!((l.signatures().len(), l.signatures()[0].verdict), (1, Verdict::Unsure));
        assert!(l.summary().unwrap().contains("Asha"));
    });
    // The pages are of another file from here on, which nobody signed.
    cx.update(|window, cx| view.update(cx, |v, cx| v.insert_blank_page(0, window, cx)));
    cx.run_until_parked();
    line.read_with(cx, |l, _| assert!(l.signatures().iter().all(|s| s.verdict == Verdict::Invalid)));
}

fn widths(view: &Entity<PdfView>, cx: &mut VisualTestContext) -> Vec<f64> {
    view.read_with(cx, |v, _| (0..v.page_count()).map(|i| v.layout.size_of(i).0).collect())
}

/// Four pages, 100, 110, 120 and 130 points wide.
fn steps() -> Vec<u8> {
    let doc = Document::open(sample()).unwrap();
    let mut file = blood_pdf::NewFile::new();
    for i in 0..4 { file = file.blank(100.0 + 10.0 * i as f64, 150.0); }
    // A document has to give the rest, and its own page goes again.
    let bytes = file.all(&doc).attach("notes.txt", "text/plain", "", *b"words").save().unwrap();
    let doc = Document::open(bytes).unwrap();
    blood_pdf::NewFile::new().pages(&doc, 0..4).save().unwrap()
}

#[gpui::test]
fn pages_are_changed_and_changed_back(cx: &mut TestAppContext) {
    let (view, events, cx) = show(steps(), cx);
    assert_eq!(widths(&view, cx), [100.0, 110.0, 120.0, 130.0]);
    let act = |cx: &mut VisualTestContext, act: fn(&mut PdfView, &mut Window, &mut Context<PdfView>)| {
        cx.update(|window, cx| view.update(cx, |v, cx| act(v, window, cx)));
        cx.run_until_parked();
    };
    act(cx, |v, _, cx| v.set_zoom(1.5, cx));
    act(cx, |v, window, cx| v.move_pages(&[0, 1], 4, window, cx));
    assert_eq!(widths(&view, cx), [120.0, 130.0, 100.0, 110.0]);
    view.read_with(cx, |v, _| assert!(v.chosen_pages() == [2, 3] && v.is_edited() && v.zoom() == 1.5 && v.current_page() == 2));
    act(cx, |v, window, cx| v.delete_pages(&[1], window, cx));
    act(cx, |v, window, cx| v.turn_pages(&[0], -1, window, cx));
    assert_eq!(widths(&view, cx), [150.0, 100.0, 110.0]);
    act(cx, |v, window, cx| v.insert_blank_page(3, window, cx));
    assert_eq!(widths(&view, cx), [150.0, 100.0, 110.0, 110.0]);
    for _ in 0..4 { act(cx, |v, _, cx| v.undo_pages(cx)); }
    assert_eq!(widths(&view, cx), [100.0, 110.0, 120.0, 130.0]);
    assert!(view.read_with(cx, |v, _| !v.can_undo_pages() && v.can_redo_pages()));
    act(cx, |v, _, cx| v.redo_pages(cx));
    assert_eq!(widths(&view, cx), [120.0, 130.0, 100.0, 110.0]);
    // Nothing deletes every page.
    act(cx, |v, window, cx| v.delete_pages(&[0, 1, 2, 3], window, cx));
    assert_eq!(view.read_with(cx, |v, _| v.page_count()), 4);
    let events = events.borrow();
    // Hosts take that for another file.
    assert!(!events.contains(&PdfEvent::Opened));
    assert_eq!(events.iter().filter(|e| **e == PdfEvent::PagesChanged).count(), 9);
}

#[gpui::test]
fn a_damaged_file_keeps_its_password_when_pages_change(cx: &mut TestAppContext) {
    let doc = blood_pdf::Document::open(steps()).unwrap();
    let mut file = blood_pdf::NewFile::new().all(&doc).lock("u", "o", blood_pdf::Permissions::ALL).save().unwrap();
    file.truncate(file.windows(9).rposition(|w| w == b"startxref").unwrap());
    let (view, _, cx) = show(file, cx);
    cx.simulate_input("u");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let count = view.read_with(cx, |v, _| v.page_count());
    assert!(count > 1);
    cx.update(|window, cx| view.update(cx, |v, cx| v.delete_pages(&[0], window, cx)));
    cx.run_until_parked();
    let now = view.read_with(cx, |v, _| v.document().unwrap().clone());
    assert_eq!(now.page_count(), count - 1);
    let saved = now.save().unwrap();
    assert_eq!(blood_pdf::Document::open(saved.clone()).err(), Some(blood_pdf::Error::Locked));
    assert_eq!(blood_pdf::Document::open_with_password(saved, "u").unwrap().page_count(), count - 1);
}

#[gpui::test]
fn what_was_filled_in_or_turned_stays_when_pages_change(cx: &mut TestAppContext) {
    let field = "<</Subtype/Widget/FT/Tx/T(a)/Rect[10 100 110 120]/DA(/F 10 Tf 0 g)>>";
    let file = pdf_of(&[("", "7 0 R"), ("", "")], "/AcroForm<</Fields[7 0 R]>>", &[field], "");
    let (view, _, cx) = show(file, cx);
    let doc = view.read_with(cx, |v, _| v.document().unwrap().clone());
    let id = doc.fields(0).unwrap()[0].id.unwrap();
    doc.set_field(id, blood_pdf::FieldValue::Text("kept".into())).unwrap();
    view.update(cx, |v, cx| v.turn(1, cx));
    cx.run_until_parked();
    cx.update(|window, cx| view.update(cx, |v, cx| v.move_pages(&[0], 2, window, cx)));
    cx.run_until_parked();
    let doc = view.read_with(cx, |v, _| v.document().unwrap().clone());
    let field = &doc.fields(1).unwrap()[0];
    // Still turned: what was wide is high now.
    assert!(field.value == "kept" && field.area.y1 - field.area.y0 > 90.0);
}

#[gpui::test]
fn pages_are_dragged_and_deleted_in_the_sidebar(cx: &mut TestAppContext) {
    use crate::PdfSidebar;
    let (view, events, cx) = show(steps(), cx);
    let (_, cx) = cx.add_window_view(|_, cx| PdfSidebar::new(view.clone(), cx));
    cx.simulate_resize(size(px(200.0), px(900.0)));
    cx.run_until_parked();
    // The list begins below the tabs and the buttons, and a page takes 186 points.
    let row = |i: usize| point(px(100.0), px(82.0 + 186.0 * i as f32 + 90.0));
    click(cx, row(1));
    assert_eq!(view.read_with(cx, |v, _| (v.chosen_pages(), v.current_page())), (vec![1], 1));
    cx.simulate_click(row(2), Modifiers::shift());
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.chosen_pages()), [1, 2]);
    // Both go along when one of them is dragged.
    cx.simulate_mouse_down(row(2), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(row(1), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(row(0), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(row(0), MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(widths(&view, cx), [110.0, 120.0, 100.0, 130.0]);
    cx.simulate_keystrokes("delete");
    cx.run_until_parked();
    assert_eq!(widths(&view, cx), [100.0, 130.0]);
    cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-z" } else { "ctrl-z" });
    cx.run_until_parked();
    assert_eq!(widths(&view, cx), [110.0, 120.0, 100.0, 130.0]);
    cx.update(|window, cx| view.update(cx, |v, cx| { v.choose_page(3, Choose::Only, cx); v.take_pages(window, cx); }));
    cx.run_until_parked();
    let taken = events.borrow().iter().find_map(|e| if let PdfEvent::PagesTaken(b) = e { Some(b.clone()) } else { None }).unwrap();
    let taken = Document::open(taken).unwrap();
    assert_eq!((taken.page_count(), taken.page_size(0).unwrap().0), (1, 130.0));
}

#[gpui::test]
fn attached_files_are_listed_and_handed_over(cx: &mut TestAppContext) {
    use crate::{Panel, PdfSidebar};
    let (view, events, cx) = show(steps(), cx);
    let (side, cx) = cx.add_window_view(|_, cx| PdfSidebar::new(view.clone(), cx));
    assert!(side.read_with(cx, |s, cx| s.panels(cx)).contains(&Panel::Files));
    view.update(cx, |v, cx| v.take_attachment(0, cx));
    cx.run_until_parked();
    assert!(events.borrow().contains(&PdfEvent::AttachmentTaken { name: "notes.txt".into(), bytes: Arc::from(*b"words") }));
    cx.update(|window, cx| view.update(cx, |v, cx| v.remove_attachment(0, window, cx)));
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.attachments().is_empty() && v.can_undo_pages()));
}

/// Lets go of files from elsewhere at `at`.
fn drop_files(cx: &mut VisualTestContext, at: gpui::Point<gpui::Pixels>, paths: &[&std::path::Path]) {
    let paths = gpui::ExternalPaths(paths.iter().map(|p| p.to_path_buf()).collect());
    cx.simulate_event(gpui::FileDropEvent::Entered { position: at, paths });
    cx.simulate_event(gpui::FileDropEvent::Pending { position: at });
    cx.simulate_event(gpui::FileDropEvent::Submit { position: at });
    cx.run_until_parked();
}

#[gpui::test]
fn files_are_dropped_on_the_sidebar(cx: &mut TestAppContext) {
    use crate::{Panel, PdfSidebar};
    let (view, events, cx) = show(steps(), cx);
    let (side, cx) = cx.add_window_view(|_, cx| PdfSidebar::new(view.clone(), cx));
    cx.simulate_resize(size(px(200.0), px(900.0)));
    cx.run_until_parked();
    let folder = std::env::temp_dir().join(format!("blood-pdf-drop-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (two, text) = (folder.join("two.pdf"), folder.join("table.csv"));
    let doc = Document::open(steps()).unwrap();
    std::fs::write(&two, blood_pdf::NewFile::new().pages(&doc, [3, 2]).save().unwrap()).unwrap();
    std::fs::write(&text, "1,2").unwrap();
    let second = point(px(100.0), px(82.0 + 186.0 + 90.0));
    drop_files(cx, second, &[&two]);
    assert_eq!(widths(&view, cx), [100.0, 130.0, 120.0, 110.0, 120.0, 130.0]);
    // One that is no PDF keeps the others out too.
    drop_files(cx, second, &[&two, &text]);
    assert!(events.borrow().contains(&PdfEvent::PagesNotChanged(Error::Unreadable)));
    assert_eq!(view.read_with(cx, |v, _| v.page_count()), 6);
    // Any file can be attached, here below the one that is there.
    side.update(cx, |s, cx| s.show(Panel::Files, cx));
    cx.run_until_parked();
    drop_files(cx, point(px(100.0), px(600.0)), &[&text, &two]);
    let mut names: Vec<String> = view.read_with(cx, |v, _| v.attachments().iter().map(|a| a.name.clone()).collect());
    names.sort();
    // The pages that went in brought their document's own.
    assert_eq!(names, ["notes.txt", "notes.txt", "table.csv", "two.pdf"]);
    std::fs::remove_dir_all(folder).unwrap();
}

#[gpui::test]
fn annotations_stay_when_pages_change(cx: &mut TestAppContext) {
    let (view, _, cx) = show(steps(), cx);
    let doc = view.read_with(cx, |v, _| v.document().unwrap().clone());
    let note = blood_pdf::Annotation::new(blood_pdf::AnnotationKind::Rectangle, Rect { x0: 10.0, y0: 10.0, x1: 40.0, y1: 40.0 });
    doc.add_annotation(0, &note).unwrap();
    cx.update(|window, cx| view.update(cx, |v, cx| v.move_pages(&[0], 4, window, cx)));
    cx.run_until_parked();
    let doc = view.read_with(cx, |v, _| v.document().unwrap().clone());
    assert_eq!(doc.annotations(3).unwrap().iter().map(|a| a.kind).collect::<Vec<_>>(), [blood_pdf::AnnotationKind::Rectangle]);
    assert!(doc.annotations(0).unwrap().is_empty());
}

#[gpui::test]
fn marked_content_is_removed_for_good(cx: &mut TestAppContext) {
    let (view, _, cx) = show(sample(), cx);
    let was = view.read_with(cx, |v, _| v.document().unwrap().text(0).unwrap());
    let letter = was.chars().find(|c| c.1.x1 > c.1.x0).unwrap();
    let area = letter.1;
    view.update(cx, |v, cx| v.set_tool(Tool::Redact, cx));
    let drag = |from: (f32, f32), to: (f32, f32), cx: &mut VisualTestContext| {
        let (spot, k) = view.read_with(cx, |v, _| (v.layout.page_spot(0), v.layout.scale()));
        let on = |p: (f32, f32)| (spot.x + f64::from(p.0) * k, spot.y + f64::from(p.1) * k);
        let (a, b) = (on(from), on(to));
        cx.update(|window, cx| view.update(cx, |v, cx| { v.press(a.0, a.1, 1, false, window, cx); v.point(b.0, b.1, true, cx); v.release(window, cx) }));
    };
    // Drawn from any corner; a click takes a mark back.
    drag((area.x1 + 40.0, area.y1 + 1.0), (area.x0 - 3.0, area.y0 - 1.0), cx);
    let middle = (area.x0 + 1.0, (area.y0 + area.y1) / 2.0);
    assert_eq!(view.read_with(cx, |v, _| v.redaction_marks().len()), 1);
    drag(middle, middle, cx);
    assert!(view.read_with(cx, |v, _| v.redaction_marks().is_empty()));
    // The page still has it all until the marks are applied.
    drag((area.x0 - 3.0, area.y0 - 1.0), (area.x1 + 40.0, area.y1 + 1.0), cx);
    assert_eq!(view.read_with(cx, |v, _| v.document().unwrap().text(0).unwrap().text), was.text);
    cx.update(|window, cx| view.update(cx, |v, cx| v.apply_redactions(Some(0), window, cx)));
    cx.run_until_parked();
    let now = view.read_with(cx, |v, _| v.document().unwrap().text(0).unwrap());
    assert!(now.text.len() < was.text.len());
    let (x, y) = ((area.x0 + area.x1) / 2.0, (area.y0 + area.y1) / 2.0);
    assert!(!now.chars().any(|(_, r)| r.x0 < x && r.x1 > x && r.y0 < y && r.y1 > y));
    assert!(view.read_with(cx, |v, _| v.redaction_marks().is_empty() && v.can_undo_pages()));
}

#[gpui::test]
fn selected_and_found_text_is_marked(cx: &mut TestAppContext) {
    let (view, _, cx) = show(sample(), cx);
    view.update(cx, |v, cx| { v.select_all(cx); v.mark_selection_for_redaction(cx) });
    cx.run_until_parked();
    let all = view.read_with(cx, |v, _| v.redaction_marks().len());
    assert!(all > 0);
    view.update(cx, |v, cx| v.clear_redaction_marks(cx));
    assert!(view.read_with(cx, |v, _| v.redaction_marks().is_empty()));
}

#[gpui::test]
fn a_signature_is_drawn_and_put_on_the_page(cx: &mut TestAppContext) {
    let (view, events, cx) = show(sample(), cx);
    cx.simulate_resize(size(px(700.0), px(700.0)));
    cx.run_until_parked();
    view.update_in(cx, |v, window, cx| { v.set_author("Ada"); v.set_handwriting(Some(Vec::new()), cx); v.show_handwriting(window, cx) });
    cx.run_until_parked();
    let pad = cx.debug_bounds("signature-pad").unwrap();
    let (a, b) = (pad.origin + point(px(100.0), px(40.0)), pad.origin + point(px(300.0), px(100.0)));
    drag(cx, a, b);
    // Nothing under the box hears of this.
    assert!(view.read_with(cx, |v, _| !v.has_selection() && v.comments().is_empty()));
    for name in ["keep-signature", "place-signature"] { let at = cx.debug_bounds(name).unwrap().center(); click(cx, at); }
    assert!(events.borrow().contains(&PdfEvent::HandwritingKept));
    view.read_with(cx, |v, _| assert!(!v.showing_handwriting() && v.mark_tool() == MarkTool::Handwritten && v.handwriting().len() == 1 && v.hint().is_some()));
    let at = on_page(&view, cx, 0, 100.0, 50.0);
    click(cx, at);
    cx.run_until_parked();
    let made = marks(&view, cx, 0);
    assert_eq!((made.len(), made[0].kind, made[0].author.as_str(), made[0].subject.as_str()), (1, blood_pdf::AnnotationKind::Ink, "Ada", blood_pdf::HANDWRITTEN));
    let r = made[0].area;
    assert!(((r.x0 + r.x1) / 2.0 - 100.0).abs() < 1.0 && ((r.y0 + r.y1) / 2.0 - 50.0).abs() < 1.0 && r.x1 - r.x0 > 100.0, "{r:?}");
    // One click signs once. The next picks it, and its corner keeps its shape.
    click(cx, at);
    view.read_with(cx, |v, _| assert_eq!((v.mark_tool(), v.picked_annotation().is_some(), v.hint()), (MarkTool::Select, true, None)));
    let (from, to) = (on_page(&view, cx, 0, r.x1, r.y1), on_page(&view, cx, 0, r.x1 + 20.0, r.y1));
    drag(cx, from, to);
    cx.run_until_parked();
    let now = marks(&view, cx, 0).remove(0);
    let (n, shape) = (now.area, |r: Rect| (r.x1 - r.x0) / (r.y1 - r.y0));
    assert!(marks(&view, cx, 0).len() == 1 && n.x1 > r.x1 + 15.0 && (shape(n) / shape(r) - 1.0).abs() < 0.05 && now.width > made[0].width * 1.1, "{r:?} {n:?}");
    // Kept ones can be used again and forgotten.
    let kept = view.read_with(cx, |v, _| v.handwriting().remove(0));
    view.update_in(cx, |v, window, cx| v.take_handwritten(kept, window, cx));
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |v, _| assert!(v.mark_tool() == MarkTool::Select && v.hint().is_none()));
}

#[gpui::test]
fn a_signature_is_typed_or_a_picture(cx: &mut TestAppContext) {
    let (view, _, cx) = show(sample(), cx);
    cx.simulate_resize(size(px(700.0), px(700.0)));
    view.update_in(cx, |v, window, cx| v.set_mark_tool(MarkTool::Handwritten, window, cx));
    cx.run_until_parked();
    // Without anything in it the box stays, and without a host that keeps any it does not offer to.
    let at = cx.debug_bounds("place-signature").unwrap().center();
    click(cx, at);
    assert!(view.read_with(cx, |v, _| v.showing_handwriting()) && cx.debug_bounds("keep-signature").is_none());
    let at = cx.debug_bounds("type").unwrap().center();
    click(cx, at);
    cx.simulate_input("Ada L");
    cx.run_until_parked();
    if !blood_pdf::Handwritten::styles("Ada L").is_empty() {
        cx.simulate_keystrokes("enter");
        let (from, to) = (on_page(&view, cx, 0, 20.0, 20.0), on_page(&view, cx, 0, 120.0, 60.0));
        drag(cx, from, to);
        cx.run_until_parked();
        let made = marks(&view, cx, 0);
        assert_eq!((made.len(), made[0].kind, made[0].subject.as_str()), (1, blood_pdf::AnnotationKind::Stamp, blood_pdf::HANDWRITTEN));
        assert!(made[0].area.x0 > 19.0 && made[0].area.x1 < 121.0);
    } else { cx.simulate_keystrokes("escape"); }
    // A picture of ink on paper, and a file that is none.
    let photo = std::env::temp_dir().join(format!("blood-pdf-ink-{}.png", std::process::id()));
    let paper = image::RgbImage::from_fn(200, 100, |x, y| image::Rgb(if (50..150).contains(&x) && (45..55).contains(&y) { [20, 20, 90] } else { [220, 215, 205] }));
    paper.save(&photo).unwrap();
    view.update_in(cx, |v, window, cx| { v.show_handwriting(window, cx); v.read_picture(photo.clone(), cx) });
    cx.run_until_parked();
    std::fs::remove_file(&photo).unwrap();
    let before = marks(&view, cx, 0).len();
    let at = cx.debug_bounds("picture").unwrap().center();
    click(cx, at);
    let at = cx.debug_bounds("place-signature").unwrap().center();
    click(cx, at);
    let at = on_page(&view, cx, 0, 100.0, 80.0);
    click(cx, at);
    cx.run_until_parked();
    let made = marks(&view, cx, 0);
    assert!(made.len() == before + 1 && (made[before].area.x1 - made[before].area.x0) / (made[before].area.y1 - made[before].area.y0) > 7.0);
    view.update_in(cx, |v, window, cx| { v.show_handwriting(window, cx); v.read_picture(photo, cx) });
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    assert!(!view.read_with(cx, |v, _| v.showing_handwriting()));
}

/// What it was told to say, and how to tell that it was heard. Dropped speeches leave no way to tell.
#[derive(Clone, Default)]
struct Pretend(Arc<std::sync::Mutex<Heard>>);

#[derive(Default)]
struct Heard {
    said: Vec<crate::voices::Speech>,
    done: Option<Box<dyn FnOnce(Result<(), String>) + Send>>,
    cut: usize,
}

struct Mouth(Pretend);

impl crate::voices::Speaking for Mouth {}

impl Drop for Mouth {
    fn drop(&mut self) { self.0 .0.lock().unwrap().cut += 1; }
}

impl crate::voices::Speaker for Pretend {
    fn voices(&self) -> Vec<crate::voices::Voice> {
        [("Ann", "en-US"), ("Lekha", "hi-IN")].map(|v| crate::voices::Voice { name: v.0.into(), lang: v.1.into() }).to_vec()
    }

    fn speak(&self, speech: crate::voices::Speech, done: Box<dyn FnOnce(Result<(), String>) + Send>) -> Box<dyn crate::voices::Speaking> {
        let mut heard = self.0.lock().unwrap();
        heard.said.push(speech);
        heard.done = Some(done);
        Box::new(Mouth(self.clone()))
    }
}

impl Pretend {
    fn last(&self) -> String { self.0.lock().unwrap().said.last().map(|s| s.text.clone()).unwrap_or_default() }

    fn count(&self) -> usize { self.0.lock().unwrap().said.len() }

    fn end(&self, how: Result<(), String>, cx: &mut VisualTestContext) {
        let done = self.0.lock().unwrap().done.take().unwrap();
        done(how);
        cx.run_until_parked();
    }
}

/// Four pages: two paragraphs, nothing, one, and one out of sight at the bottom.
fn spoken_sample() -> Vec<u8> {
    pdf(
        &[
            ("BT /F 12 Tf 10 180 Td (One is here. Two goes) Tj 0 -14 Td (on below.) Tj 0 -60 Td (Three.) Tj ET", ""),
            ("0 0 10 10 re f", ""),
            ("BT /F 12 Tf 10 150 Td (Four.) Tj ET", ""),
            ("BT /F 12 Tf 10 20 Td (Five.) Tj ET", ""),
        ],
        "",
    )
}

fn press(id: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(id).unwrap_or_else(|| panic!("no {id}")).center();
    click(cx, at);
}

#[gpui::test]
fn it_reads_aloud_from_page_to_page(cx: &mut TestAppContext) {
    let (view, events, cx) = show(spoken_sample(), cx);
    let voice = Pretend::default();
    view.update(cx, |v, cx| v.set_speaker(voice.clone(), cx));
    cx.simulate_keystrokes(command!("shift-y"));
    cx.run_until_parked();
    assert_eq!(voice.last(), "One is here.");
    let marked = |cx: &mut VisualTestContext, page| view.read_with(cx, |v, _| v.highlights(page).len());
    assert_eq!(marked(cx, 0), 1);
    voice.end(Ok(()), cx);
    assert_eq!((voice.last().as_str(), marked(cx, 0)), ("Two goes on below.", 2));
    // The page without text is passed over, and the last sentence is brought into view.
    for next in ["Three.", "Four.", "Five."] {
        voice.end(Ok(()), cx);
        assert_eq!(voice.last(), next);
    }
    assert_eq!((view.read_with(cx, |v, _| v.current_page()), marked(cx, 0), marked(cx, 3)), (3, 0, 1));
    let shown = on_page(&view, cx, 3, 10.0, 180.0).y;
    assert!(shown > px(0.0) && shown < px(300.0), "{shown:?}");
    voice.end(Ok(()), cx);
    assert!(!view.read_with(cx, |v, _| v.reading_aloud()) && voice.count() == 5 && marked(cx, 3) == 0);
    assert_eq!(events.borrow().last(), Some(&PdfEvent::AloudChanged));
}

#[gpui::test]
fn the_bar_pauses_skips_and_sets_how_it_reads(cx: &mut TestAppContext) {
    let (view, _, cx) = show(spoken_sample(), cx);
    let voice = Pretend::default();
    view.update(cx, |v, cx| { v.set_speaker(voice.clone(), cx); v.read_aloud(cx) });
    cx.run_until_parked();
    press("aloud-play", cx);
    assert!(view.read_with(cx, |v, _| v.aloud_paused()) && voice.0.lock().unwrap().cut == 1);
    // What was cut off and still says that it is done changes nothing.
    voice.end(Ok(()), cx);
    assert_eq!(voice.count(), 1);
    press("aloud-next", cx);
    assert_eq!((voice.count(), view.read_with(cx, |v, _| v.aloud_sentence().map(|s| s.2.to_string()))), (1, Some("Two goes on below.".into())));
    press("aloud-play", cx);
    assert_eq!(voice.last(), "Two goes on below.");
    press("aloud-next", cx);
    press("aloud-next", cx);
    assert_eq!(voice.last(), "Four.");
    press("aloud-previous", cx);
    assert_eq!(voice.last(), "Three.");
    press("aloud-faster", cx);
    press("aloud-voice", cx);
    press("voice-1", cx);
    assert_eq!(voice.0.lock().unwrap().said.last().map(|s| (s.speed, s.voice.clone(), s.text.clone())), Some((1.25, Some("Ann".into()), "Three.".into())));
    voice.end(Err("no sound".into()), cx);
    assert_eq!(view.read_with(cx, |v, _| (v.aloud_trouble(), v.aloud_paused())), (Some("Not read aloud: no sound".into()), true));
    press("aloud-play", cx);
    assert!(view.read_with(cx, |v, _| v.aloud_trouble().is_none()));
    // Escape closes the list first, then ends it. The choices stay for the next time.
    press("aloud-voice", cx);
    cx.simulate_keystrokes("escape");
    assert!(view.read_with(cx, |v, _| v.reading_aloud()) && cx.debug_bounds("voice-1").is_none());
    let cut = voice.0.lock().unwrap().cut;
    cx.simulate_keystrokes("escape");
    assert!(!view.read_with(cx, |v, _| v.reading_aloud()) && voice.0.lock().unwrap().cut == cut + 1);
    assert_eq!(view.read_with(cx, |v, _| (v.aloud_speed(), v.aloud_voice().map(str::to_string))), (1.25, Some("Ann".into())));
}

#[gpui::test]
fn reading_aloud_begins_with_what_is_selected_or_shown(cx: &mut TestAppContext) {
    let (view, _, cx) = show(spoken_sample(), cx);
    let voice = Pretend::default();
    view.update(cx, |v, cx| v.set_speaker(voice.clone(), cx));
    // Two clicks take a word of the second sentence.
    let at = on_page(&view, cx, 0, 15.0, 30.0);
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_event(gpui::MouseDownEvent { position: at, button: MouseButton::Left, modifiers: Modifiers::none(), click_count: 2, first_mouse: false });
    cx.simulate_event(gpui::MouseUpEvent { position: at, button: MouseButton::Left, modifiers: Modifiers::none(), click_count: 2 });
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.has_selection()));
    view.update(cx, |v, cx| v.read_aloud(cx));
    cx.run_until_parked();
    assert_eq!(voice.last(), "Two goes on below.");
    // Scrolled past the first two.
    view.update(cx, |v, cx| { v.stop_aloud(cx); v.scroll_points(0.0, 90.0, cx); v.read_aloud(cx) });
    cx.run_until_parked();
    assert_eq!(voice.last(), "Three.");
    // Turned pages keep the sentence and its place in the text.
    view.update(cx, |v, cx| v.turn(1, cx));
    cx.run_until_parked();
    assert_eq!((voice.count(), view.read_with(cx, |v, _| v.highlights(0).len())), (2, 1));
    // Without its pages, the text shows the sentence too, and another file ends it.
    view.update(cx, |v, cx| { v.set_reading(true, cx); v.skip_aloud(false, cx) });
    cx.run_until_parked();
    assert_eq!(voice.last(), "Two goes on below.");
    view.update(cx, |v, cx| v.open(sample(), cx));
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| !v.reading_aloud()));
    let bare = pdf(&[("0 0 10 10 re f", "")], "");
    view.update(cx, |v, cx| v.open(bare, cx));
    cx.run_until_parked();
    view.update(cx, |v, cx| v.read_aloud(cx));
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.aloud_trouble()), Some("There is no text to read from here on.".into()));
}

#[gpui::test]
fn a_click_opens_a_line_and_enter_changes_it(cx: &mut TestAppContext) {
    let (view, events, cx) = show(sample(), cx);
    view.update(cx, |v, cx| v.set_tool(Tool::EditText, cx));
    let at = on_page(&view, cx, 0, 30.0, 45.0);
    click(cx, at);
    assert!(view.read_with(cx, |v, _| v.editing_line()) && cx.debug_bounds("line-box").is_some());
    cx.simulate_keystrokes("end");
    cx.simulate_input("ger \u{1F600}");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    // No font has that, so the box stays and says so.
    assert!(view.read_with(cx, |v, _| v.editing_line() && v.text_note().is_some_and(|n| n.contains('\u{1F600}')) && !v.is_edited()));
    cx.simulate_keystrokes("backspace backspace enter");
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| !v.editing_line() && v.text_note().is_none() && v.is_edited() && v.can_undo().0));
    assert!(events.borrow().contains(&PdfEvent::Edited));
    // The page is read again, and the keyboard is back on it.
    let text = |cx: &mut VisualTestContext| {
        view.update(cx, |v, cx| v.set_tool(Tool::Text, cx));
        cx.simulate_keystrokes(command!("a"));
        cx.simulate_keystrokes(command!("c"));
        cx.run_until_parked();
        copied(cx)
    };
    assert_eq!(text(cx), "Hello bigger World\nSecond\nhello again");
    cx.simulate_keystrokes(command!("z"));
    cx.run_until_parked();
    assert_eq!(text(cx), "Hello big World\nSecond\nhello again");
}

#[gpui::test]
fn comments_go_out_as_a_file_and_come_into_another_document(cx: &mut TestAppContext) {
    let (view, events, cx) = show(sample(), cx);
    let area = blood_pdf::Rect { x0: 20.0, y0: 30.0, x1: 60.0, y1: 50.0 };
    let note = blood_pdf::Annotation { text: "look".into(), ..blood_pdf::Annotation::new(blood_pdf::AnnotationKind::Rectangle, area) };
    // The file has what was only just added.
    view.update(cx, |v, cx| { v.add_annotation(0, note, cx); v.take_comments(cx); });
    cx.run_until_parked();
    let file = events.borrow().iter().find_map(|e| match e { PdfEvent::CommentsTaken { xfdf, count: 1, left_out: 0 } => Some(xfdf.clone()), _ => None }).unwrap();
    assert!(file.contains("<contents>look</contents>"));
    events.borrow_mut().clear();
    view.update(cx, |v, cx| v.open(sample(), cx));
    cx.run_until_parked();
    assert!(!view.read_with(cx, |v, _| v.is_edited() || v.has_comments()));
    view.update(cx, |v, cx| v.add_comments(file.as_bytes().to_vec(), cx));
    cx.run_until_parked();
    assert!(events.borrow().contains(&PdfEvent::CommentsAdded { count: 1, left_out: 0 }) && events.borrow().contains(&PdfEvent::Edited));
    assert!(view.read_with(cx, |v, _| v.is_edited() && v.can_undo().0 && v.comments()[0].1.text == "look"));
    view.update(cx, |v, cx| v.add_comments(b"something else".to_vec(), cx));
    cx.run_until_parked();
    assert!(events.borrow().contains(&PdfEvent::NotAnnotated(blood_pdf::Error::Unreadable)));
}

#[gpui::test]
fn words_that_no_longer_fit_go_on_to_the_next_line(cx: &mut TestAppContext) {
    let page = "BT /F 10 Tf 12 TL 20 160 Td (some words to read) Tj T* (and a few more of) Tj T* (them) Tj ET";
    let (view, _, cx) = show(pdf(&[(page, "")], ""), cx);
    view.update(cx, |v, cx| v.set_tool(Tool::EditText, cx));
    let change = |cx: &mut VisualTestContext, typed: &str| {
        let at = on_page(&view, cx, 0, 30.0, 37.0);
        click(cx, at);
        cx.simulate_keystrokes("end");
        cx.simulate_input(typed);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
    };
    let lines = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.document().unwrap().lines(0).unwrap().into_iter().map(|l| l.text).collect::<Vec<_>>());
    change(cx, " now");
    assert_eq!(lines(cx), ["some words to read", "now and a few", "more of them"]);
    // It says so when the page is full, and the box stays.
    change(cx, &" some words".repeat(30));
    assert!(view.read_with(cx, |v, _| v.editing_line() && v.text_note().is_some_and(|n| n.contains("no room"))));
    cx.simulate_keystrokes("escape");
    press("line-flows", cx);
    assert!(!view.read_with(cx, |v, _| v.text_flows()));
    change(cx, " now");
    assert_eq!(lines(cx), ["some words to read now", "now and a few", "more of them"]);
}

#[gpui::test]
fn what_is_typed_into_a_line_is_in_the_saved_file(cx: &mut TestAppContext) {
    let (view, _, cx) = show(sample(), cx);
    view.update(cx, |v, cx| v.set_tool(Tool::EditText, cx));
    let at = on_page(&view, cx, 0, 30.0, 75.0);
    click(cx, at);
    cx.simulate_keystrokes("end");
    cx.simulate_input("s");
    let file = view.update_in(cx, |v, window, cx| v.save(window, cx));
    cx.run_until_parked();
    let saved = Document::open(cx.foreground_executor.block_test(file).unwrap()).unwrap();
    assert!(saved.text(0).unwrap().text.starts_with("Hello big\nWorlds"));
    // Escape leaves a line as it is, then the tool.
    let at = on_page(&view, cx, 0, 30.0, 45.0);
    click(cx, at);
    cx.simulate_input("x");
    cx.simulate_keystrokes("escape");
    assert!(view.read_with(cx, |v, _| !v.editing_line() && v.tool() == Tool::EditText));
    cx.simulate_keystrokes("escape");
    assert_eq!(view.read_with(cx, |v, _| v.tool()), Tool::Text);
}

/// A page of 200 by 200 points with a gray picture from (20, 20) to (60, 40).
fn gray_picture() -> Vec<u8> { pdf(&[("q 40 0 0 20 20 160 cm BI /W 1 /H 1 /BPC 8 /CS /G ID \x7f EI Q", "")], "") }

#[gpui::test]
fn a_picture_is_dragged_resized_deleted_and_brought_back(cx: &mut TestAppContext) {
    let (view, events, cx) = show(gray_picture(), cx);
    view.update(cx, |v, cx| v.set_tool(Tool::EditPicture, cx));
    let at = |x, y, cx: &mut VisualTestContext| on_page(&view, cx, 0, x, y);
    let is_at = |want: [f32; 4], cx: &mut VisualTestContext| {
        let a = view.read_with(cx, |v, _| v.picked_picture()).unwrap().area;
        assert!([a.x0, a.y0, a.x1, a.y1].iter().zip(want).all(|(a, b)| (a - b).abs() < 1.0), "{a:?} {want:?}");
    };
    let middle = at(40.0, 30.0, cx);
    click(cx, middle);
    is_at([20.0, 20.0, 60.0, 40.0], cx);
    // A click alone changes nothing.
    assert!(!view.read_with(cx, |v, _| v.is_edited()));
    let to = at(70.0, 50.0, cx);
    drag(cx, middle, to);
    cx.run_until_parked();
    is_at([50.0, 40.0, 90.0, 60.0], cx);
    assert!(events.borrow().contains(&PdfEvent::Edited));
    let (corner, out) = (at(90.0, 60.0, cx), at(130.0, 60.0, cx));
    drag(cx, corner, out);
    cx.run_until_parked();
    is_at([50.0, 40.0, 130.0, 80.0], cx);
    cx.simulate_keystrokes("delete");
    cx.run_until_parked();
    let count = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.document().unwrap().pictures(0).unwrap().len());
    assert!(count(cx) == 0 && view.read_with(cx, |v, _| v.picked_picture().is_none()));
    cx.simulate_keystrokes(command!("z"));
    cx.run_until_parked();
    assert_eq!(count(cx), 1);
    // A click beside it picks nothing, and Escape leaves the tool.
    let beside = at(10.0, 150.0, cx);
    click(cx, beside);
    assert!(view.read_with(cx, |v, _| v.picked_picture().is_none()));
    cx.simulate_keystrokes("escape");
    assert_eq!(view.read_with(cx, |v, _| v.tool()), Tool::Text);
}

#[gpui::test]
fn a_file_takes_the_place_of_a_picture_and_keeps_its_shape(cx: &mut TestAppContext) {
    let (view, _, cx) = show(gray_picture(), cx);
    view.update(cx, |v, cx| v.set_tool(Tool::EditPicture, cx));
    let middle = on_page(&view, cx, 0, 40.0, 30.0);
    click(cx, middle);
    view.update(cx, |v, cx| v.replace_picture(b"no picture".to_vec(), cx));
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.picture_note().is_some() && !v.is_edited() && v.picked_picture().is_some()));
    for format in [image::ImageFormat::Png, image::ImageFormat::Jpeg] {
        let mut file = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(8, 8, image::Rgb([200, 0, 0])).write_to(&mut file, format).unwrap();
        view.update(cx, |v, cx| v.replace_picture(file.into_inner(), cx));
        cx.run_until_parked();
        let (page, area) = view.read_with(cx, |v, _| (v.document().unwrap().render(0, 1.0).unwrap(), v.picked_picture().unwrap().area));
        assert!((area.x0 - 30.0).abs() < 0.1 && (area.x1 - 50.0).abs() < 0.1 && (area.y1 - 40.0).abs() < 0.1, "{area:?}");
        let dot = |x: usize, y: usize| page.rgba[(y * page.width as usize + x) * 4..][..3].to_vec();
        assert!(dot(40, 30)[0] > 190 && dot(40, 30)[1] < 12 && dot(24, 30) == [255; 3], "{:?}", dot(40, 30));
    }
}

/// Finds `Hello scan` in the middle of every picture, and counts how often it was asked.
struct Seer(std::sync::atomic::AtomicUsize, Option<blood_pdf::ScanError>);

impl blood_pdf::ScanReader for Seer {
    fn read(&self, picture: &blood_pdf::Bitmap, _: &[String], _: &std::sync::atomic::AtomicBool) -> Result<Vec<blood_pdf::ScannedLine>, blood_pdf::ScanError> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if let Some(e) = &self.1 { return Err(e.clone()); }
        let k = picture.width as f32 / 200.0;
        let word = |text: &str, x0: f32, x1: f32| blood_pdf::ScannedWord { text: text.into(), area: Rect { x0: x0 * k, y0: 95.0 * k, x1: x1 * k, y1: 105.0 * k } };
        Ok(vec![blood_pdf::ScannedLine { words: vec![word("Hello", 50.0, 90.0), word("scan", 100.0, 140.0)], begins: true }])
    }
}

/// Pages of 200 by 200 points that are all picture, after one with text.
fn scanned_pages(count: usize) -> Vec<u8> {
    let scan = "q 200 0 0 200 0 0 cm BI /W 1 /H 1 /BPC 8 /CS /G ID \x7f EI Q";
    let mut pages = vec![("BT /F 12 Tf 20 100 Td (Only text here) Tj ET", "")];
    pages.extend((0..count).map(|_| (scan, "")));
    pdf(&pages, "")
}

#[gpui::test]
fn a_scan_in_view_is_read_and_its_text_selected_and_copied(cx: &mut TestAppContext) {
    let (view, events, cx) = show(scanned_pages(3), cx);
    let seer = Arc::new(Seer(Default::default(), None));
    let asked = |seer: &Seer| seer.0.load(std::sync::atomic::Ordering::Relaxed);
    view.update(cx, |v, cx| { v.fit_page(cx); v.set_scan_reader(Some(seer.clone()), cx) });
    cx.run_until_parked();
    let shown = view.read_with(cx, |v, _| v.layout.visible_pages());
    view.update(cx, |v, cx| v.go_to_page(3, cx));
    cx.run_until_parked();
    assert!(events.borrow().contains(&PdfEvent::ScanRead(3)));
    // Only what came into view, and each page once.
    let seen = events.borrow().iter().filter(|e| matches!(e, PdfEvent::ScanRead(_))).count();
    assert!(seen == asked(&seer) && seen <= 3 && !events.borrow().contains(&PdfEvent::ScanRead(0)), "{seen} {shown:?}");
    let (from, to) = (on_page(&view, cx, 3, 101.0, 100.0), on_page(&view, cx, 3, 141.0, 100.0));
    drag(cx, from, to);
    let copied = view.read_with(cx, |v, cx| v.selected_text(cx));
    assert_eq!(cx.foreground_executor().block_test(copied), "scan");
}

#[gpui::test]
fn all_scans_are_read_when_asked_and_the_search_takes_them_in(cx: &mut TestAppContext) {
    let (view, events, cx) = show(scanned_pages(5), cx);
    let seer = Arc::new(Seer(Default::default(), None));
    view.update(cx, |v, cx| { v.set_reads_scans_in_view(false, cx); v.set_scan_reader(Some(seer.clone()), cx) });
    view.update_in(cx, |v, window, cx| v.search_for("scan", window, cx));
    cx.run_until_parked();
    assert_eq!((view.read_with(cx, |v, _| v.hit_count()), seer.0.load(std::sync::atomic::Ordering::Relaxed)), (0, 0));
    press("read-scans", cx);
    cx.run_until_parked();
    assert_eq!(events.borrow().iter().filter(|e| matches!(e, PdfEvent::ScanRead(_))).count(), 5);
    view.read_with(cx, |v, _| {
        assert_eq!((v.hit_count(), v.scans_read(), v.current_hit()), (5, None, Some(0)));
        assert_eq!(v.hit(0).unwrap().before, "Hello ");
    });
    // Nothing is left to offer.
    assert!(cx.debug_bounds("read-scans").is_none());
    // Text that was found is marked for redaction like any other.
    view.update(cx, |v, cx| { v.set_tool(Tool::Redact, cx); v.mark_results_for_redaction(cx) });
    cx.run_until_parked();
    let marks = view.read_with(cx, |v, _| v.redaction_marks().to_vec());
    assert!(marks.len() == 5 && marks[0].1.x0 > 90.0 && marks[0].1.x1 < 150.0, "{marks:?}");
    view.update(cx, |v, cx| v.read_scans(cx));
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.scan_hint()), Some(PdfWords::default().scans.none));
    // The text goes into the file, which then needs no reader.
    view.update(cx, |v, cx| { v.set_tool(Tool::Text, cx); v.set_scan_reader(None, cx) });
    cx.run_until_parked();
    press("keep-scans", cx);
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!((v.hit_count(), v.can_undo_pages(), v.can_keep_scanned_text()), (5, true, false));
        let kept = blood_pdf::Document::open(v.document().unwrap().save().unwrap()).unwrap();
        assert_eq!(kept.text(3).unwrap().text.trim(), "Hello scan");
    });
    assert!(cx.debug_bounds("keep-scans").is_none());
}

#[gpui::test]
fn without_a_reader_only_asking_says_so(cx: &mut TestAppContext) {
    let (view, _, cx) = show(scanned_pages(1), cx);
    let seer = Arc::new(Seer(Default::default(), Some(blood_pdf::ScanError::NoReader)));
    view.update(cx, |v, cx| { v.set_scan_reader(Some(seer.clone()), cx); v.go_to_page(1, cx) });
    cx.run_until_parked();
    assert_eq!((seer.0.load(std::sync::atomic::Ordering::Relaxed), view.read_with(cx, |v, _| v.scan_hint())), (1, None));
    view.update(cx, |v, cx| v.read_scans(cx));
    cx.run_until_parked();
    assert_eq!((seer.0.load(std::sync::atomic::Ordering::Relaxed), view.read_with(cx, |v, _| v.scan_hint())), (2, Some(PdfWords::default().scans.no_reader)));
}

#[gpui::test]
fn scans_are_read_before_they_are_read_aloud(cx: &mut TestAppContext) {
    let (view, _, cx) = show(scanned_pages(1), cx);
    let voice = Pretend::default();
    view.update(cx, |v, cx| { v.set_speaker(voice.clone(), cx); v.set_scan_reader(Some(Arc::new(Seer(Default::default(), None))), cx); v.read_aloud(cx) });
    cx.run_until_parked();
    assert_eq!(voice.last(), "Only text here");
    voice.end(Ok(()), cx);
    assert_eq!(voice.last(), "Hello scan");
}

#[gpui::test]
fn a_header_and_a_watermark_go_on_the_pages(cx: &mut TestAppContext) {
    let (view, _, cx) = show(scanned_pages(2), cx);
    cx.simulate_resize(size(px(800.0), px(700.0)));
    let said = |view: &Entity<PdfView>, cx: &mut VisualTestContext| view.read_with(cx, |v, _| (0..3).map(|p| v.document().unwrap().text(p).unwrap().text.trim().replace('\n', "|")).collect::<Vec<_>>());
    view.update_in(cx, |v, window, cx| v.show_page_line(window, cx));
    cx.run_until_parked();
    // Without a text nothing happens.
    press("add-line", cx);
    assert!(view.read_with(cx, |v, _| v.showing_page_line()));
    cx.simulate_input("No. ");
    press("line-number", cx);
    press("line-top-right", cx);
    press("line-not-first", cx);
    cx.run_until_parked();
    press("add-line", cx);
    cx.run_until_parked();
    assert_eq!(said(&view, cx), ["Only text here", "No. 2", "No. 3"]);
    // On the chosen page alone, and with the return key.
    view.update_in(cx, |v, window, cx| { v.choose_page(0, Choose::Only, cx); v.show_page_line(window, cx) });
    cx.run_until_parked();
    cx.simulate_input("DRAFT");
    press("line-middle", cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let all = said(&view, cx);
    assert!(all[0].contains("DRAFT") && all[0].contains("Only text here") && !all[1].contains("DRAFT"), "{all:?}");
    view.update(cx, |v, cx| v.undo_pages(cx));
    cx.run_until_parked();
    view.update(cx, |v, cx| v.undo_pages(cx));
    cx.run_until_parked();
    assert_eq!(said(&view, cx), ["Only text here", "", ""]);
    // Escape closes it.
    view.update_in(cx, |v, window, cx| v.show_page_line(window, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    assert!(!view.read_with(cx, |v, _| v.showing_page_line()));
}
