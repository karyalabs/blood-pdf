//! Links, the outline, page labels and properties of small files. The cases are those of `render/navigate_tests.blood` and
//! `render/about_tests.blood`.
use karya_pdf_native::*;
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::object::{Dict, Object};

/// A document of `pages` dictionaries, numbered from object 3 on, followed by `objects`. `root` goes into the catalog, `trailer` into the
/// trailer.
fn file(root: &str, pages: &[&str], objects: &[&str], trailer: &str) -> Pdf {
    let kids: String = (0..pages.len()).map(|i| format!("{} 0 R ", i + 3)).collect();
    let mut all = vec![
        format!("<</Type/Catalog/Pages 2 0 R{root}>>"),
        format!("<</Type/Pages/Kids[{kids}]/Count {}/MediaBox[0 0 100 200]>>", pages.len()),
    ];
    all.extend(pages.iter().map(|p| format!("<</Type/Page/Parent 2 0 R{p}>>")));
    all.extend(objects.iter().map(|&o| o.to_owned()));
    let mut out = "%PDF-1.7\n".to_owned();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", all.len() + 1);
    for (i, o) in all.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", out.len());
        out += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let at = out.len();
    out += &format!("{table}trailer\n<</Size {}/Root 1 0 R{trailer}>>\nstartxref\n{at}\n%%EOF\n", all.len() + 1);
    Pdf::new(out.into_bytes()).expect("a sound file")
}

fn link(rest: &str) -> String { format!("<</Subtype/Link/Rect[10 20 30 40]{rest}>>") }

fn first_target(root: &str, annot: &str) -> Target {
    let pdf = file(root, &[&format!("/Annots[{}]", link(annot)), "/Rotate 90", "/CropBox[10 20 90 180]"], &[], "");
    Places::new(&pdf).links(0).unwrap().first().map_or(Target::Nothing, |l| l.target.clone())
}

fn to_page(page: usize, fit: Fit, x: Option<f32>, y: Option<f32>) -> Target { Target::Page(Destination { page, fit, x, y }) }

fn uri(s: &str) -> Target { Target::Uri(s.into()) }

fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect { Rect { x0, y0, x1, y1 } }

#[test]
fn a_link_says_where_it_is_and_where_it_goes() {
    let pdf = file("", &[&format!("/Rotate 90/Annots[{}]", link("/Dest[4 0 R/XYZ 10 150 2]")), ""], &[], "");
    let places = Places::new(&pdf);
    // Turned clockwise, the page's bottom is on the left and its left at the top.
    let target = to_page(1, Fit::Zoom(2.0), Some(10.0), Some(50.0));
    assert_eq!(places.links(0).unwrap(), [Link { areas: vec![rect(20.0, 10.0, 40.0, 30.0)], target }]);
    assert!(places.links(1).unwrap().is_empty() && places.links(2).is_none());
}

#[test]
fn each_kind_of_destination() {
    let to = |at: &str| first_target("", &format!("/Dest[{at}]"));
    assert_eq!(to("5 0 R/XYZ null 150 0"), to_page(2, Fit::Keep, None, Some(30.0)));
    assert_eq!(to("5 0 R/FitH 150"), to_page(2, Fit::Width, None, Some(30.0)));
    assert_eq!(to("5 0 R/FitV 30"), to_page(2, Fit::Height, Some(20.0), None));
    assert_eq!(to("5 0 R/Fit"), to_page(2, Fit::Page, None, None));
    assert_eq!(to("5 0 R/FitR 30 100 60 150"), to_page(2, Fit::Area(rect(20.0, 30.0, 50.0, 80.0)), Some(20.0), Some(30.0)));
    // On a page turned sideways the top edge is found from the left.
    assert_eq!(to("4 0 R/XYZ null 150 null"), to_page(1, Fit::Keep, Some(150.0), None));
    assert_eq!(to("1/Fit"), to_page(1, Fit::Page, None, None));
    assert_eq!([to("9 0 R/Fit"), to("7/Fit"), to("-1/Fit"), to("")], [const { Target::Nothing }; 4]);
}

#[test]
fn names_lead_through_the_name_tree_and_the_older_dictionary() {
    let tree = "/Names<</Dests<</Kids[<</Names[(a)[4 0 R/Fit](b)<</D[5 0 R/Fit]>>]>><</Names[(c)[3 0 R/Fit]]>>]>>>>";
    for (name, page) in [("a", 1), ("b", 2), ("c", 0)] {
        assert_eq!(first_target(tree, &format!("/A<</S/GoTo/D({name})>>")), to_page(page, Fit::Page, None, None));
    }
    assert_eq!(first_target(tree, "/Dest(d)"), Target::Nothing);
    assert_eq!(first_target("/Dests<</x[4 0 R/Fit]>>", "/Dest/x"), to_page(1, Fit::Page, None, None));
    // A tree that contains itself ends.
    let pdf = file("/Names<</Dests 4 0 R>>", &[&format!("/Annots[{}]", link("/Dest(a)"))], &["<</Kids[4 0 R 4 0 R]/Names[(a)[3 0 R/Fit]]>>"], "");
    assert_eq!(Places::new(&pdf).links(0).unwrap()[0].target, to_page(0, Fit::Page, None, None));
}

#[test]
fn addresses_other_files_and_named_steps() {
    let base = "/URI<</Base(https://a.b/)>>";
    assert_eq!(first_target(base, "/A<</S/URI/URI(c.html)>>"), uri("https://a.b/c.html"));
    assert_eq!(first_target(base, "/A<</S/URI/URI(mailto:c@d)>>"), uri("mailto:c@d"));
    let other = |path: &str, page| Target::File { path: path.into(), page };
    assert_eq!(first_target("", "/A<</S/GoToR/F<</UF<FEFF00E9>/F(e)>>/D[4/Fit]>>"), other("é", Some(4)));
    assert_eq!(first_target("", "/A<</S/Launch/F(x.txt)>>"), other("x.txt", None));
    assert_eq!(first_target("", "/A<</S/Named/N/NextPage>>"), to_page(1, Fit::Keep, None, None));
    assert_eq!(first_target("", "/A<</S/Named/N/LastPage>>"), to_page(2, Fit::Keep, None, None));
    assert_eq!(first_target("", "/A<</S/JavaScript/JS(1)>>"), Target::Nothing);
}

#[test]
fn where_the_document_asks_to_be_opened() {
    for (action, target) in [
        ("[4 0 R/Fit]", to_page(1, Fit::Page, None, None)),
        ("<</S/GoTo/D[4 0 R/FitH 150]>>", to_page(1, Fit::Width, None, Some(50.0))),
        ("<</S/URI/URI(x:y)>>", uri("x:y")),
        ("<</S/Named/N/NextPage>>", Target::Nothing),
    ] {
        let pdf = file(&format!("/OpenAction {action}"), &["", ""], &[], "");
        let root = pdf.xref().get::<Dict<'_>>(pdf.xref().root_id()).unwrap();
        assert_eq!(Places::new(&pdf).target(root.get::<Object<'_>>("OpenAction").unwrap()), target);
    }
}

#[test]
fn a_link_across_lines_has_an_area_for_each() {
    let quads = |q: &str| link(&format!("/A<</S/URI/URI(x:y)>>{q}"));
    let good = quads("/QuadPoints[10 40 30 40 10 32 30 32 10 28 20 28 10 20 20 20]");
    let (outside, hidden) = (quads("/QuadPoints[0 0 90 0 0 9 90 9]"), quads("/F 2"));
    let pdf = file("", &[&format!("/Annots[{good}{outside}{hidden}]")], &[], "");
    let areas: Vec<_> = Places::new(&pdf).links(0).unwrap().into_iter().map(|l| l.areas).collect();
    let whole = rect(10.0, 160.0, 30.0, 180.0);
    assert_eq!(areas, [vec![rect(10.0, 160.0, 30.0, 168.0), rect(10.0, 172.0, 20.0, 180.0)], vec![whole]]);
}

#[test]
fn the_outline_comes_in_reading_order_and_one_that_loops_ends() {
    let items = [
        "<</First 6 0 R>>",
        "<</Title( One\\r)/Next 8 0 R/First 7 0 R/Count 1/F 2/C[1 0 0]/Dest[4 0 R/Fit]>>",
        "<</Title<FEFFD83DDE00>/Next 6 0 R>>",
        "<</Title(\\200 two)/Next 6 0 R/First 9 0 R/Count -1>>",
        "<</Title(Deep)/F 1/A<</S/URI/URI(x:y)>>>>",
    ];
    let pdf = file("/Outlines 5 0 R", &["", ""], &items, "");
    let item = |title: &str, depth| OutlineItem { title: title.into(), depth, open: false, bold: false, italic: false, color: 0, target: Target::Nothing };
    let one = OutlineItem { open: true, bold: true, color: 0xff0000, target: to_page(1, Fit::Page, None, None), ..item("One", 0) };
    let deep = OutlineItem { italic: true, target: uri("x:y"), ..item("Deep", 1) };
    assert_eq!(Places::new(&pdf).outline(), [one, item("\u{1f600}", 1), item("\u{2022} two", 0), deep]);
}

#[test]
fn pages_have_the_names_the_document_gives_them() {
    let rules = "/PageLabels<</Kids[<</Nums[3<</S/D/P(A-)/St 7>>]>><</Nums[1<</S/r>>]>>]>>";
    assert_eq!(page_labels(&file(rules, &[""; 5], &[], "")), ["1", "i", "ii", "A-7", "A-8"]);
    assert!(page_labels(&file("", &[""], &[], "")).is_empty());
}

#[test]
fn what_a_document_says_about_itself() {
    let about = "<</Title<FEFF00E9000A>/Author( Me )/CreationDate(D:20240531093000+02'00')/ModDate(D:2024)>>";
    let said = info(&file("", &[""], &[about], "/Info 4 0 R"));
    assert_eq!((said.title.as_str(), said.author.as_str(), said.subject.as_str()), ("é", "Me", ""));
    assert_eq!((said.created.as_str(), said.modified.as_str()), ("2024-05-31T09:30:00+02:00", "2024-01-01T00:00:00"));
    assert_eq!(info(&file("", &[""], &[], "")), Info::default());
}
