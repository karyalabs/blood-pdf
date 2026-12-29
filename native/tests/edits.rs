//! Fills in a small form and comments on it, saves, and reads the copy.
use blood_pdf_native::*;
use hayro_interpret::InterpreterSettings;
use hayro_interpret::hayro_syntax::Pdf;

/// A page of 200 by 100 points with a text field, a check box and two radio buttons, and a table that is right.
fn sample(more: &str) -> Vec<u8> {
    let field = |rest: &str| format!("<</Type/Annot/Subtype/Widget/F 4{rest}>>");
    let objects = [
        format!("<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[4 0 R 5 0 R 6 0 R]/DA(/Helv 0 Tf 0 g){more}>>>>"),
        "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_owned(),
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 100]/Annots[4 0 R 5 0 R 7 0 R 8 0 R]>>".to_owned(),
        field("/FT/Tx/T(name)/MaxLen 5/Rect[10 70 90 90]"),
        field("/FT/Btn/T(box)/AS/Off/AP<</N<</On 9 0 R>>>>/Rect[10 40 20 50]"),
        "<</FT/Btn/Ff 32768/T(pick)/Kids[7 0 R 8 0 R]>>".to_owned(),
        field("/Parent 6 0 R/AS/A/AP<</N<</A 9 0 R>>>>/Rect[40 40 50 50]"),
        field("/Parent 6 0 R/AS/Off/AP<</N<</B 9 0 R>>>>/Rect[60 40 70 50]"),
        "<</Type/XObject/Subtype/Form/BBox[0 0 1 1]/Length 12>>\nstream\n0 0 1 1 re f\nendstream".to_owned(),
    ];
    let mut out = "%PDF-1.7\n".to_owned();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for (i, o) in objects.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", out.len());
        out += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let at = out.len();
    out += &format!("{table}trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{at}\n%%EOF\n", objects.len() + 1);
    out.into_bytes()
}

fn open(file: Vec<u8>) -> Pdf { Pdf::new(file).expect("a sound file") }

fn field(pdf: &Pdf, i: usize) -> Field { fields(pdf, 0).unwrap().swap_remove(i) }

/// Whether anything but white is drawn in a box of the page.
fn inked(pdf: &Pdf, x: u32, y: u32, w: u32, h: u32) -> bool {
    let b = render(pdf, 0, 1.0, &mut Cache::default(), &InterpreterSettings::default()).unwrap();
    (y..y + h).any(|y| (x..x + w).any(|x| b.pixels[(y * b.width + x) as usize] != u32::MAX))
}

#[test]
fn fields_are_filled_in_and_the_original_stays() {
    let file = sample("");
    let pdf = open(file.clone());
    assert!(!inked(&pdf, 10, 10, 80, 20) && !inked(&pdf, 60, 50, 10, 10));
    let mut e = Edits::new(&pdf, &InterpreterSettings::default()).unwrap();
    e.set_field(field(&pdf, 0).id.unwrap(), &FieldValue::Text("Zoë and more".into())).unwrap();
    e.set_field(field(&pdf, 1).id.unwrap(), &FieldValue::On(true)).unwrap();
    e.set_field(field(&pdf, 3).id.unwrap(), &FieldValue::On(true)).unwrap();
    assert_eq!(e.set_field(field(&pdf, 0).id.unwrap(), &FieldValue::On(true)), Err(EditError::Refused));
    let saved = e.save().unwrap();
    assert!(saved.starts_with(&file));
    let pdf = open(saved);
    let all = fields(&pdf, 0).unwrap();
    assert_eq!(all[0].value, "Zoë a");
    assert_eq!(all.iter().map(|f| (f.name.as_str(), f.on)).collect::<Vec<_>>(), [("name", false), ("box", true), ("pick", false), ("pick", true)]);
    assert!(inked(&pdf, 10, 10, 80, 20) && inked(&pdf, 60, 50, 10, 10) && !inked(&pdf, 40, 50, 10, 10));
}

#[test]
fn a_form_that_asks_for_drawings_gets_them() {
    let filled = String::from_utf8(sample("/NeedAppearances true")).unwrap().replace("/MaxLen 5", "/V (Hi) ");
    assert!(inked(&open(filled.into_bytes()), 10, 10, 80, 20));
}

#[test]
fn comments_are_added_changed_and_deleted() {
    let settings = InterpreterSettings::default();
    let pdf = open(sample(""));
    let mut e = Edits::new(&pdf, &settings).unwrap();
    let place = Rect { x0: 100.0, y0: 10.0, x1: 140.0, y1: 30.0 };
    let mark = Annotation { text: "Привет".into(), modified: "2024-05-31T09:30:00Z".into(), ..Annotation::mark(AnnotationKind::Highlight, &[place], 0xffff00) };
    let id = e.add_annotation(0, &mark).unwrap();
    let answer = Annotation { reply_to: Some(id), text: "Yes".into(), ..Annotation::new(AnnotationKind::Note, Rect { x0: 150.0, y0: 10.0, x1: 170.0, y1: 30.0 }) };
    e.add_annotation(0, &answer).unwrap();
    assert_eq!(e.add_annotation(0, &Annotation::new(AnnotationKind::Line, place)), Err(EditError::Refused));
    let pdf = open(e.save().unwrap());
    let all = annotations(&pdf, 0).unwrap();
    assert_eq!((all.len(), all[0].text.as_str(), all[0].color, all[1].reply_to), (2, "Привет", Some(0xffff00), all[0].id));
    assert_eq!((all[0].points.as_slice(), all[0].modified.as_str()), (mark.points.as_slice(), mark.modified.as_str()));
    assert!(inked(&pdf, 110, 15, 10, 10));

    let mut e = Edits::new(&pdf, &settings).unwrap();
    let mut moved = all[0].clone();
    (moved.area.y0, moved.area.y1) = (moved.area.y0 + 50.0, moved.area.y1 + 50.0);
    e.change_annotation(&moved).unwrap();
    let after = open(e.save().unwrap());
    assert!(!inked(&after, 110, 15, 10, 10) && inked(&after, 110, 65, 10, 10));
    assert_eq!(annotations(&after, 0).unwrap()[0].points[0][0], (100.0, 60.0));

    // The answer goes with what it answers.
    let mut e = Edits::new(&pdf, &settings).unwrap();
    e.delete_annotation(all[0].id.unwrap()).unwrap();
    let after = open(e.save().unwrap());
    assert!(annotations(&after, 0).unwrap().is_empty());
    assert_eq!(fields(&after, 0).unwrap().len(), 4);
}

#[test]
fn a_drawing_that_was_just_added_grows_with_its_area() {
    let pdf = open(sample(""));
    let mut e = Edits::new(&pdf, &InterpreterSettings::default()).unwrap();
    let place = Rect { x0: 100.0, y0: 10.0, x1: 140.0, y1: 30.0 };
    let mark = Annotation { points: vec![vec![(100.0, 10.0), (140.0, 30.0)]], width: 2.0, ..Annotation::new(AnnotationKind::Ink, place) };
    let id = e.add_annotation(0, &mark).unwrap();
    let now = |e: &Edits<'_>| annotations(&open(e.save().unwrap()), 0).unwrap().remove(0);
    let was = now(&e).area;
    assert_eq!((was.x0, was.x1), (97.0, 143.0));
    e.change_annotation(&Annotation { id: Some(id), area: Rect { x1: 189.0, ..was }, ..now(&e) }).unwrap();
    let to = now(&e);
    assert_eq!((to.area.x0, to.area.x1, to.points[0][0], to.points[0][1]), (97.0, 189.0, (103.0, 10.0), (183.0, 30.0)));
    // Another color moves nothing.
    e.change_annotation(&Annotation { id: Some(id), color: Some(0xff0000), ..to.clone() }).unwrap();
    assert_eq!((now(&e).points, now(&e).color), (to.points, Some(0xff0000)));
}

#[test]
fn a_file_without_changes_is_saved_as_it_is() {
    let pdf = open(sample(""));
    assert_eq!(Edits::new(&pdf, &InterpreterSettings::default()).unwrap().save().unwrap(), sample(""));
}

#[test]
fn a_file_with_a_damaged_end_can_change() {
    let file = sample("");
    let cut = file.windows(4).rposition(|w| w == b"xref").unwrap() - 6;
    for (before, data) in [("", &file[..cut]), ("junk\n", &file[..cut]), ("junk\n", &file[..])] {
        let pdf = open([before.as_bytes(), data].concat());
        assert!(pdf.xref().is_repaired());
        let mut e = Edits::new(&pdf, &InterpreterSettings::default()).unwrap();
        e.set_field(field(&pdf, 0).id.unwrap(), &FieldValue::Text("Ada".into())).unwrap();
        let saved = e.save().unwrap();
        assert!(saved.starts_with(data));
        assert_eq!(saved, e.save().unwrap());
        let pdf = open(saved);
        assert!(!pdf.xref().is_repaired());
        assert_eq!(field(&pdf, 0).value, "Ada");
    }
}
