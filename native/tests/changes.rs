//! Changing what a page shows, through the interface that `rust/` calls. These are the tests of `render/page_pictures_tests.blood`.
#![cfg(feature = "data")]
use karya_pdf_native::Rect as Area;
use karya_pdf_native::engine::{Engine, NewPicture};
use hayro_interpret::kurbo::Rect;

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

/// A 100 by 100 page with `body`, where `/R` is a red image and `/G` a form that shows it.
fn pictures(body: &str) -> Vec<u8> {
    file_of(&[
        "<</Type/Catalog/Pages 2 0 R>>".into(),
        "<</Type/Pages/Kids[3 0 R]/Count 1/Resources<</XObject<</R 5 0 R/G 6 0 R>>/ExtGState<</H<</ca .5>>>>>>>>".into(),
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]/Contents 4 0 R>>".into(),
        stream("", body),
        stream("/Type/XObject/Subtype/Image/Width 1/Height 1/BitsPerComponent 8/ColorSpace/DeviceRGB/Filter/ASCIIHexDecode", "ff0000"),
        stream("/Type/XObject/Subtype/Form/BBox[0 0 1 1]/Resources<</XObject<</R 5 0 R>>>>", "/R Do"),
    ])
}

fn open(file: Vec<u8>) -> Engine { Engine::open(file, "").ok().expect("a sound file") }

fn boxes(e: &mut Engine) -> Vec<[i64; 4]> {
    let all = e.pictures(0).ok().unwrap();
    all.iter().map(|p| [p.area.x0, p.area.y0, p.area.x1, p.area.y1].map(|v| v.round() as i64)).collect()
}

/// The colors at these places as 0xRRGGBB.
fn dots(e: &mut Engine, at: &[(usize, usize)]) -> Vec<u32> {
    let mut px = vec![0u8; 40000];
    e.render(0, 1.0, 0, 0, 100, 100, &mut px).ok().unwrap();
    at.iter().map(|(x, y)| px[(y * 100 + x) * 4..][..3].iter().fold(0, |c, b| c << 8 | u32::from(*b))).collect()
}

fn rect(a: Area) -> Rect { Rect::new(a.x0.into(), a.y0.into(), a.x1.into(), a.y1.into()) }

fn change(e: &mut Engine, was: Rect, to: Option<[f64; 4]>, new: Option<NewPicture>) -> bool {
    e.change_picture(0, 0, was, to.map(|t| Rect::new(t[0], t[1], t[2], t[3])), new).is_ok()
}

fn first(e: &mut Engine) -> Rect { rect(e.pictures(0).ok().unwrap()[0].area) }

#[test]
fn a_picture_moves_gets_another_size_and_goes() {
    let file = pictures("0 0 1 rg q 20 0 0 10 10 80 cm /R Do Q 0 0 5 5 re f");
    let mut e = open(file.clone());
    assert_eq!(boxes(&mut e), [[10, 10, 30, 20]]);
    let was = first(&mut e);
    assert!(change(&mut e, was, Some([50.0, 50.0, 90.0, 60.0]), None));
    assert_eq!(boxes(&mut e), [[50, 50, 90, 60]]);
    assert_eq!(dots(&mut e, &[(20, 15), (51, 51), (89, 59), (91, 55), (2, 97)]), [0xffffff, 0xff0000, 0xff0000, 0xffffff, 0x0000ff]);
    // It is not there any more.
    assert!(!change(&mut e, was, None, None));
    assert!(e.change_picture(0, 1, was, None, None).is_err());
    let mut again = open(e.save().ok().unwrap());
    assert_eq!(boxes(&mut again), [[50, 50, 90, 60]]);
    let now = first(&mut e);
    assert!(change(&mut e, now, None, None));
    assert!(boxes(&mut e).is_empty() && dots(&mut e, &[(55, 55), (2, 97)]) == [0xffffff, 0x0000ff]);
    assert_eq!((e.undo(false), e.undo(false)), (Some(0), Some(0)));
    assert_eq!(boxes(&mut e), [[10, 10, 30, 20]]);
    assert!(e.save().ok().unwrap() == file);
}

#[test]
fn the_cut_around_a_picture_goes_along_and_one_for_others_stays() {
    // The right half shows, half covered; what follows in the same cut stays.
    let body = "q 0 0 100 100 re W n q 20 80 10 10 re W* n q /H gs 20 0 0 10 10 80 cm /R Do Q 0 0 1 rg 20 80 2 10 re f Q Q 0 1 0 rg 60 0 5 100 re f";
    let mut e = open(pictures(body));
    assert_eq!(boxes(&mut e), [[20, 10, 30, 20]]);
    let was = first(&mut e);
    assert!(change(&mut e, was, Some([50.0, 40.0, 70.0, 60.0]), None));
    assert_eq!(boxes(&mut e), [[50, 40, 70, 60]]);
    let d = dots(&mut e, &[(21, 15), (28, 15), (45, 50), (55, 50), (62, 50), (68, 50)]);
    assert_eq!((d[0], d[1], d[2], d[4], d[5]), (0x0000ff, 0xffffff, 0xffffff, 0x00ff00, d[3]));
    assert!(d[3] >> 16 == 0xff && (0x71..0x90).contains(&(d[3] & 255)));
    // A cut for a column would hide it, so it comes after that ends, and before one that does not end.
    for body in ["q 0 50 50 50 re W n 20 0 0 10 10 80 cm /R Do Q", "0 50 50 50 re W n 20 0 0 10 10 80 cm /R Do"] {
        let mut e = open(pictures(body));
        let was = first(&mut e);
        assert!(change(&mut e, was, Some([70.0, 70.0, 90.0, 80.0]), None));
        assert_eq!(dots(&mut e, &[(15, 15), (71, 71), (89, 79)]), [0xffffff, 0xff0000, 0xff0000]);
    }
}

#[test]
fn another_picture_takes_the_place_of_one() {
    let mut e = open(pictures("0 1 0 rg 0 0 100 100 re f q 20 0 0 10 10 80 cm BI /W 1 /H 1 /BPC 8 /CS /G ID \x7f EI Q"));
    // Blue on the left, nothing on the right.
    let two = NewPicture::Pixels { width: 2, height: 1, rgba: vec![0, 0, 255, 255, 9, 9, 9, 0] };
    let was = first(&mut e);
    assert!(change(&mut e, was, Some([40.0, 40.0, 80.0, 60.0]), Some(two)));
    assert_eq!(dots(&mut e, &[(20, 15), (45, 50), (75, 50)]), [0x00ff00, 0x0000ff, 0x00ff00]);
    // Once more, and moved.
    let red = || NewPicture::Pixels { width: 1, height: 1, rgba: vec![255, 0, 0, 255] };
    let now = first(&mut e);
    assert!(change(&mut e, now, Some([now.x0, now.y0, now.x1, now.y1]), Some(red())));
    assert!(change(&mut e, now, Some([0.0, 0.0, 10.0, 10.0]), None));
    let saved = e.save().ok().unwrap();
    assert!(String::from_utf8_lossy(&saved).contains("/Added2 ") && !String::from_utf8_lossy(&saved).contains("/Added1 "));
    for e in [&mut e, &mut open(saved)] {
        assert_eq!(dots(e, &[(5, 5), (45, 50)]), [0xff0000, 0x00ff00]);
    }
    assert!(!change(&mut e, now, Some([0.0, 0.0, 9.0, 9.0]), Some(NewPicture::Jpeg(vec![255, 0]))));
}

#[test]
fn a_picture_in_a_form_is_told_apart_and_a_new_one_stays_upright() {
    let mut e = open(pictures("q 20 0 0 10 10 80 cm /G Do Q"));
    let p = e.pictures(0).ok().unwrap()[0];
    assert!(p.shared && !change(&mut e, rect(p.area), None, None));
    let mut e = open(pictures("q 20 0 0 10 10 80 cm /R Do Q"));
    e.turn_view(1);
    assert_eq!(boxes(&mut e), [[80, 10, 90, 30]]);
    let two = NewPicture::Pixels { width: 2, height: 1, rgba: vec![0, 0, 255, 255, 255, 0, 0, 255] };
    let was = first(&mut e);
    assert!(change(&mut e, was, Some([0.0, 0.0, 20.0, 10.0]), Some(two)));
    assert_eq!(dots(&mut e, &[(2, 5), (18, 5)]), [0x0000ff, 0xff0000]);
}
