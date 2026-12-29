//! Puts new files together from pages of made-up ones, and reads them back.
use blood_pdf_native::*;
use hayro_interpret::InterpreterSettings;
use hayro_interpret::hayro_syntax::Pdf;

fn file_of(objects: &[String]) -> Pdf {
    let mut out = "%PDF-1.7\n".to_owned();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for (i, o) in objects.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", out.len());
        out += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let at = out.len();
    out += &format!("{table}trailer\n<</Size {}/Root 1 0 R/ID[<41><42>]>>\nstartxref\n{at}\n%%EOF\n", objects.len() + 1);
    Pdf::new(out.into_bytes()).expect("a sound file")
}

/// Pages 100 points wide and 100, 101 and so on high, with these entries in the catalog and objects after them.
fn steps_with(count: usize, root: &str, more: &[&str]) -> Pdf {
    let kids: String = (0..count).map(|i| format!("{} 0 R ", i + 3)).collect();
    let mut objects = vec![format!("<</Type/Catalog/Pages 2 0 R{root}>>"), format!("<</Type/Pages/Kids[{kids}]/Count {count}>>")];
    objects.extend((0..count).map(|i| format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 {}]>>", 100 + i)));
    objects.extend(more.iter().map(|s| s.to_string()));
    file_of(&objects)
}

fn steps(count: usize) -> Pdf { steps_with(count, "", &[]) }

fn sizes(doc: &Pdf) -> Vec<(f32, f32)> { doc.pages().iter().map(|p| p.render_dimensions()).collect() }

fn open(bytes: Vec<u8>) -> Pdf { Pdf::new(bytes).expect("a sound file") }

#[test]
fn pages_of_documents_are_put_in_order() {
    let (a, b) = (steps(3), steps(2));
    let file = NewFile::new().page(&a, Pick { page: 2, turns: 1 }).all(&b).blank(50.0, 60.0).pages(&a, [0, 2]);
    let out = open(file.save().unwrap());
    assert_eq!(sizes(&out), [(102.0, 100.0), (100.0, 100.0), (100.0, 101.0), (50.0, 60.0), (100.0, 100.0), (100.0, 102.0)]);
    assert_eq!(NewFile::new().page(&a, 3).save(), Err(EditError::NoSuchPage));
    assert!(NewFile::new().save().is_err());
}

#[test]
fn a_new_file_gets_attachments_details_and_a_password() {
    let doc = steps(2);
    let new = NewFile::new().all(&doc).attach("a.txt", "text/plain", "Żółw", *b"words").attach("a.txt", "", "", *b"more").detail(Detail::Title, "New");
    let bytes = new.lock("user", "owner", 4).smaller().save().unwrap();
    assert!(Pdf::new(bytes.clone()).is_err());
    let as_user = Pdf::new_with_password(bytes.clone(), "user").unwrap();
    assert_eq!(permissions(&as_user) & (4 | 8 | 16 | 32 | 256 | 1024 | 2048), 4);
    let out = Pdf::new_with_password(bytes, "owner").unwrap();
    assert_eq!(permissions(&out), u32::MAX);
    assert_eq!(out.metadata().title.as_deref(), Some(&b"New"[..]));
    let files = attachments(&out);
    let first = Attachment { name: "a.txt".into(), description: "Żółw".into(), mime: "text/plain".into(), size: 5, ..Attachment::default() };
    assert_eq!((files.len(), &files[0], files[1].size), (2, &first, 4));
    assert_eq!(attachment(&out, 0).unwrap(), b"words");
    let printed = open(print_copy(&as_user).unwrap());
    assert_eq!((sizes(&printed), attachments(&printed).len()), (sizes(&doc), 2));
    let left = open(NewFile::new().all(&out).without_attachment(&out, 0).unlock().save().unwrap());
    assert_eq!(attachment(&left, 0).unwrap(), b"more");
}

#[test]
fn a_damaged_file_keeps_its_password() {
    let locked = NewFile::new().all(&steps(2)).lock("user", "owner", 0).save().unwrap();
    let at = locked.windows(9).rposition(|w| w == b"startxref").unwrap();
    let mark = Annotation { text: "Zoë".into(), ..Annotation::new(AnnotationKind::Rectangle, Rect { x0: 1.0, y0: 1.0, x1: 9.0, y1: 9.0 }) };
    for whole in [true, false] {
        let doc = Pdf::new_with_password(locked[..if whole { locked.len() } else { at }].to_vec(), "user").unwrap();
        let mut e = Edits::new(&doc, &InterpreterSettings::default()).unwrap();
        e.add_annotation(1, &mark).unwrap();
        let saved = e.save().unwrap();
        assert!(!saved.windows(4).any(|w| w == b"Zo\xeb)" || w == b"5a6f"));
        let again = Pdf::new_with_password(saved.clone(), "user").unwrap();
        for bytes in [saved, NewFile::new().all(&again).save().unwrap()] {
            assert!(Pdf::new(bytes.clone()).is_err());
            let again = Pdf::new_with_password(bytes, "user").unwrap();
            assert_ne!(permissions(&again), u32::MAX);
            assert_eq!((again.pages().len(), annotations(&again, 1).unwrap()[0].text.as_str()), (2, "Zoë"));
        }
    }
}

#[test]
fn what_belongs_to_a_deleted_page_goes_with_it() {
    let doc = steps_with(
        3,
        "/OpenAction[4 0 R/Fit]/PageLabels<</Nums[0<</S/r>>2<</P(A-)/S/D/St 7>>]>>/Outlines 6 0 R",
        &[
            "<</First 7 0 R/Last 8 0 R/Count 2>>",
            "<</Title(One)/Parent 6 0 R/Next 8 0 R/Dest[3 0 R/Fit]>>",
            "<</Title(SECRET)/Parent 6 0 R/Prev 7 0 R/Dest[4 0 R/Fit]>>",
        ],
    );
    let bytes = NewFile::new().pages(&doc, [0, 2]).save().unwrap();
    let text: String = open(bytes).objects().into_iter().map(|o| format!("{o}\n")).collect();
    assert!(text.contains("One") && text.contains("A-") && !text.contains("SECRET") && !text.contains("OpenAction"), "{text}");
}

#[test]
fn fields_of_one_name_stay_apart() {
    let field = "<</Type/Annot/Subtype/Widget/FT/Tx/T(name)/V(x)/Rect[1 1 50 20]>>";
    let mut objects = vec!["<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[4 0 R]>>>>".to_owned(), "<</Type/Pages/Kids[3 0 R]/Count 1>>".into()];
    objects.extend(["<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]/Annots[4 0 R]>>".to_owned(), field.into()]);
    let (a, b) = (file_of(&objects), file_of(&objects));
    let out = open(NewFile::new().all(&a).all(&b).save().unwrap());
    let names: Vec<String> = (0..2).map(|p| fields(&out, p).unwrap().swap_remove(0).name).collect();
    assert_eq!(names, ["name", "name 2"]);
}

#[test]
fn content_goes_on_pages() {
    let doc = steps(1);
    let mut new = NewFile::new().page(&doc, Pick { page: 0, turns: 0 });
    let form = new.object("/Type/XObject/Subtype/Form/BBox[0 0 100 100]", *b"0 0 100 100 re f");
    new.put_on(&doc, 0, false, true, *b"q 0.1 0 0 0.1 20 30 cm /X Do Q", &format!("/XObject<</X {form} 0 R>>"));
    let out = open(new.save().unwrap());
    let b = render(&out, 0, 1.0, &mut Cache::default(), &InterpreterSettings::default()).unwrap();
    let dark = |x: u32, y: u32| b.pixels[(y * b.width + x) as usize] == 0xff00_0000;
    assert!(dark(25, 35) && !dark(25, 45) && !dark(15, 35));
}

fn hex_stream(entries: &str, data: &[u8]) -> String {
    let hex: String = data.iter().map(|b| format!("{b:02x}")).collect();
    format!("<<{entries}/Filter/ASCIIHexDecode/Length {}>>stream\n{hex}>\nendstream", hex.len() + 1)
}

#[test]
fn pictures_get_as_fine_as_asked() {
    let pixels: Vec<u8> = (0..200 * 200).flat_map(|i| if i % 200 < 100 { [200, 0, 0] } else { [0, 0, 200] }).collect();
    let image = hex_stream("/Type/XObject/Subtype/Image/Width 200/Height 200/ColorSpace/DeviceRGB/BitsPerComponent 8", &pixels);
    let page = "<</Type/Page/Parent 2 0 R/MediaBox[0 0 72 72]/Resources<</XObject<</I 4 0 R>>>>/Contents 5 0 R>>";
    let content = "<</Length 22>>stream\n72 0 0 72 0 0 cm /I Do\nendstream";
    let doc = file_of(&["<</Type/Catalog/Pages 2 0 R>>", "<</Type/Pages/Kids[3 0 R]/Count 1>>", page, &image, content].map(str::to_owned));
    let widths = |dots: f64| -> Vec<i64> {
        let out = open(NewFile::new().all(&doc).smaller_pictures(dots, 80).save().unwrap());
        let b = render(&out, 0, 1.0, &mut Cache::default(), &InterpreterSettings::default()).unwrap();
        let near = |x: u32, want: [i32; 3]| b.pixels[(36 * 72 + x) as usize].to_le_bytes().iter().zip(want).all(|(v, w)| (i32::from(*v) - w).abs() < 12);
        assert!(near(10, [200, 0, 0]) && near(60, [0, 0, 200]));
        out.objects().into_iter().filter_map(|o| o.into_stream()).filter_map(|s| s.dict().get::<i32>("Width")).map(i64::from).collect()
    };
    assert_eq!((widths(50.0), widths(180.0), widths(0.0)), (vec![50], vec![200], vec![200]));
}

#[test]
fn fonts_keep_the_letters_that_show() {
    let program = hayro_interpret::font::StandardFont::TimesItalic.get_font_data().0;
    let program = (*program).as_ref();
    let font = "<</Type/Font/Subtype/Type1/BaseFont/Mine/Encoding/WinAnsiEncoding/FirstChar 65/LastChar 67/Widths[600 600 600]/FontDescriptor 6 0 R>>";
    let page = "<</Type/Page/Parent 2 0 R/MediaBox[0 0 72 72]/Resources<</Font<</F 4 0 R>>>>/Contents 5 0 R>>";
    let content = "<</Length 32>>stream\nBT /F 30 Tf 10 20 Td (AB) Tj ET  \nendstream";
    let about = "<</Type/FontDescriptor/FontName/Mine/Flags 32/CharSet(/A/B/C)/FontFile3 7 0 R>>";
    let file = hex_stream("/Subtype/Type1C", program);
    let doc = file_of(&["<</Type/Catalog/Pages 2 0 R>>", "<</Type/Pages/Kids[3 0 R]/Count 1>>", page, font, content, about, &file].map(str::to_owned));
    let draw = |doc: &Pdf| render(doc, 0, 2.0, &mut Cache::default(), &InterpreterSettings::default()).unwrap().pixels;
    let (all, less) = (NewFile::new().all(&doc).save().unwrap(), NewFile::new().all(&doc).smaller().save().unwrap());
    assert!(less.len() * 2 < all.len(), "{} of {}", less.len(), all.len());
    let less = open(less);
    assert!(draw(&doc) == draw(&less) && draw(&doc).iter().any(|p| *p == 0xff00_0000));
    let text: String = less.objects().into_iter().map(|o| format!("{o}\n")).collect();
    assert!(text.contains("+Mine") && !text.contains("CharSet"), "{text}");
}

#[test]
fn an_outline_can_be_replaced() {
    let place = |page| Target::Page(Destination { page, fit: Fit::Page, x: None, y: None });
    let item = |title: &str, depth, page| OutlineItem { title: title.into(), depth, open: page == 0, bold: depth == 0, italic: false, color: 0x00ff_0000, target: place(page) };
    let items = vec![item("Żółw", 0, 0), item("b", 1, 2), item("c", 0, 1)];
    let out = open(NewFile::new().all(&steps(3)).outline(items.clone()).save().unwrap());
    assert_eq!(Places::new(&out).outline(), items);
    // Taken over, with an entry gone that leads to a page left out.
    let out = open(NewFile::new().pages(&out, [2, 0]).save().unwrap());
    let kept: Vec<_> = Places::new(&out).outline().into_iter().map(|i| (i.title, i.depth, i.target)).collect();
    assert_eq!(kept, [("Żółw".to_owned(), 0, place(1)), ("b".to_owned(), 1, place(0))]);
}
