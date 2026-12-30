//! Takes content out of small files, and looks for it in what comes out. Most are the tests of `render/redact_tests.blood`.
use karya_pdf_native::*;
use hayro_interpret::InterpreterSettings;
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::object::{Dict, MaybeRef, Number, Object};

/// A file of pages of 100 by 200 points. The pages are objects 3 and up, and `objects` follow them.
fn file_of(root: &str, pages: &[&str], objects: &[String]) -> Vec<u8> {
    let kids: String = (0..pages.len()).map(|i| format!("{} 0 R ", i + 3)).collect();
    let mut parts = vec![format!("<</Type/Catalog/Pages 2 0 R{root}>>"), format!("<</Type/Pages/Kids[{kids}]/Count {}/MediaBox[0 0 100 200]>>", pages.len())];
    parts.extend(pages.iter().map(|p| format!("<</Type/Page/Parent 2 0 R{p}>>")));
    parts.extend(objects.iter().cloned());
    let mut out = "%PDF-1.7\n".to_owned();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", parts.len() + 1);
    for (i, o) in parts.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", out.len());
        out += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let start = out.len();
    out += &format!("{table}trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{start}\n%%EOF\n", parts.len() + 1);
    out.into_bytes()
}

fn stream(head: &str, body: &str) -> String { format!("<<{head}/Length {}>>\nstream\n{body}\nendstream", body.len()) }

fn area(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect { Rect { x0, y0, x1, y1 } }

/// From 50 to 150 of a page's 200 points from the top.
const MIDDLE: Rect = Rect { x0: 0.0, y0: 50.0, x1: 100.0, y1: 150.0 };
const COURIER: &str = "/Font<</F<</Type/Font/Subtype/Type1/BaseFont/Courier>>>>";
/// A font whose letters are squares of an em, objects 5 and 6.
const BLOCKS: &str = "/Font<</T<</Type/Font/Subtype/Type3/FontBBox[0 0 1000 1000]/FontMatrix[.001 0 0 .001 0 0]/FirstChar 65/LastChar 66/Widths[1000 1000]/Encoding<</Differences[65/A/B]>>/CharProcs<</A 5 0 R/B 6 0 R>>/Resources<<>>>>>>";

fn cleared(file: Vec<u8>, areas: &[Rect], color: Option<u32>) -> Vec<u8> { redact(&Pdf::new(file).unwrap(), 0, areas, color, &InterpreterSettings::default()).unwrap() }

/// Strings and names of `o`, and what its arrays and dictionaries hold.
fn lay_open(out: &mut Vec<u8>, o: &Object<'_>) {
    let dict = |out: &mut Vec<u8>, d: &Dict<'_>| {
        for (k, v) in d.entries() {
            out.push(b'/');
            out.extend(&k[..]);
            if let MaybeRef::NotRef(o) = v {
                lay_open(out, &o);
            }
        }
    };
    match o {
        Object::String(s) => out.extend([b"(", s.as_bytes(), b")"].concat()),
        Object::Name(n) => out.extend([b"/", &n[..]].concat()),
        Object::Array(a) => a.raw_iter().for_each(|v| {
            if let MaybeRef::NotRef(o) = v {
                lay_open(out, &o);
            }
        }),
        Object::Dict(d) => dict(out, d),
        Object::Stream(s) => {
            dict(out, s.dict());
            out.extend(s.decoded_data().unwrap().iter());
        }
        _ => {}
    }
}

/// What `file` holds in all of its objects, with every stream unpacked.
fn laid_open(file: &[u8]) -> Vec<u8> {
    let pdf = Pdf::new(file.to_vec()).unwrap();
    let mut out = vec![];
    for o in pdf.objects() {
        lay_open(&mut out, &o);
        out.push(b'\n');
    }
    out
}

fn holds(s: &[u8], word: &[u8]) -> bool { s.windows(word.len()).any(|w| w == word) }

/// Whether any of the forms text takes in a file says `word`.
fn speaks_of(s: &[u8], word: &str) -> bool {
    let hex: String = word.bytes().map(|b| format!("{b:02x}")).collect();
    let wide: Vec<u8> = word.bytes().flat_map(|b| [0, b]).collect();
    holds(s, word.as_bytes()) || holds(&s.to_ascii_lowercase(), hex.as_bytes()) || holds(s, &wide)
}

fn text_of(file: &[u8], page: usize) -> PageText { page_text(&Pdf::new(file.to_vec()).unwrap(), page, &mut Cache::default(), &InterpreterSettings::default()).unwrap() }

struct Shown(Bitmap);

impl Shown {
    fn of(file: &[u8]) -> Self {
        Shown(render(&Pdf::new(file.to_vec()).unwrap(), 0, 1.0, &mut Cache::default(), &InterpreterSettings::default()).unwrap())
    }

    /// Red, green and blue.
    fn at(&self, x: u32, y: u32) -> [u8; 3] {
        let [r, g, b, _] = self.0.pixels[(y * self.0.width + x) as usize].to_le_bytes();
        [r, g, b]
    }
}

#[test]
fn text_under_an_area_is_gone_and_the_rest_stays_where_it_was() {
    let file = file_of("", &[&format!("/Contents 4 0 R/Resources<<{COURIER}>>")], &[stream("", "BT /F 10 Tf 5 100 Td (AB SECRET CD) Tj 0 60 Td (above) Tj ET")]);
    // Each letter takes 6 points.
    let out = cleared(file.clone(), &[area(23.0, 90.0, 59.0, 104.0)], None);
    let plain = laid_open(&out);
    assert!(!speaks_of(&plain, "SEC") && !speaks_of(&plain, "RET"));
    let (now, was) = (text_of(&out, 0), text_of(&file, 0));
    assert!(["AB", "CD", "above"].iter().all(|w| now.text.contains(w)), "{}", now.text);
    // The last letter is where it was.
    let last = |t: &PageText| t.chars().last().unwrap().1.x0;
    assert!((last(&now) - last(&was)).abs() < 0.01);
}

#[test]
fn nothing_repeats_what_was_taken_out() {
    let spoken = "/Outlines<</First<</Title(On SECRET)/Dest[3 0 R/Fit]/Next 16 0 R>>>>/Metadata 8 0 R/StructTreeRoot<</K<</S/P/Alt(SECRET)/Pg 3 0 R>>>>/Names<</EmbeddedFiles<</Names[(a)<</F(SECRET)/EF<</F 8 0 R>>>>]>>/JavaScript<</Names[(j)<</S/JavaScript/JS(SECRET)>>]>>/Dests<</Names[(SECRET.1)[3 0 R/Fit]]>>>>/Signers<</1(SECRET)>>/PieceInfo<</X<</Private(SECRET)>>>>/OCProperties<</OCGs[14 0 R]/D<</OFF[14 0 R]>>>>";
    let page = format!("/Remarks(SECRET)/Contents 4 0 R/Resources<<{COURIER}/XObject<</Used 5 0 R/Unused 6 0 R/Inner 7 0 R>>/ExtGState<</M<</SMask<</S/Alpha/G 5 0 R>>>>>>/Pattern<</P 15 0 R>>/Properties<</L 14 0 R/Q<</ActualText(SECRET)>>>>>>/Annots[10 0 R 11 0 R 12 0 R 13 0 R]/Metadata 8 0 R/Thumb 8 0 R/PieceInfo<</X<</Private(SECRET)>>>>");
    let form = format!("/Type/XObject/Subtype/Form/BBox[0 0 100 200]/Metadata 8 0 R/Resources<<{COURIER}>>");
    let content = "% SECRET\nBT /F 10 Tf 3 Tr 5 100 Td (SECRET) Tj 0 Tr <534543524554> Tj ET /Span<</ActualText(SECRET)>>BDC EMC /Span/Q BDC EMC /X<</Y(SECRET)>>DP \
        /OC/L BDC BT /F 10 Tf 5 90 Td (SECRET) Tj ET EMC /Used Do /Inner Do q /M gs 0 0 5 5 re f Q (SECRET) nonsense /Pattern cs /P scn 0 60 90 60 re f \
        q 60 0 0 1 5 80 cm BI /W 6 /H 1 /BPC 8 /CS /G ID SECRET EI Q BT /F 10 Tf 5 180 Td (stays) Tj ET (SECRET)";
    let parts = [
        stream("", content),
        stream(&form, "BT /F 10 Tf 5 70 Td [(SE)-20(CRET)] TJ ET"),
        stream(&form, "BT /F 10 Tf 5 170 Td (SECRET) Tj ET"),
        stream(&form, "BT /F 10 Tf 5 80 Td (SECRET) Tj ET"),
        stream("", "SECRET"),
        stream("", "BT /F 10 Tf 5 100 Td (other) Tj ET"),
        "<</Subtype/FreeText/Rect[10 90 50 110]/Contents(SECRET)/Popup 11 0 R>>".to_owned(),
        "<</Subtype/Popup/Rect[0 0 9 9]/Parent 10 0 R/Contents(SECRET)>>".to_owned(),
        "<</Subtype/Text/Rect[0 0 9 9]/IRT 10 0 R/Contents(SECRET)>>".to_owned(),
        "<</Subtype/Link/Rect[0 0 9 9]/A<</S/URI/URI(https://a.b)>>>>".to_owned(),
        "<</Type/OCG/Name(L)>>".to_owned(),
        stream(&format!("/PatternType 1/PaintType 1/TilingType 1/BBox[0 0 100 200]/XStep 100/YStep 200/Resources<<{COURIER}>>"), "BT /F 10 Tf 5 95 Td (SECRET) Tj ET"),
        "<</Title(Kept)/Dest(SECRET.1)>>".to_owned(),
    ];
    let whole = file_of(spoken, &[&page], &parts);
    assert!(speaks_of(&laid_open(&whole), "SECRET"));
    let out = cleared(whole, &[MIDDLE], Some(0x102030));
    let plain = laid_open(&out);
    assert!(!speaks_of(&plain, "SECRET") && !speaks_of(&plain, "CRET") && !speaks_of(&out, "SECRET"), "{}", String::from_utf8_lossy(&plain));
    assert!(holds(&plain, b"https://a.b") && holds(&plain, b"(...)") && holds(&plain, b"(Kept)"));
    let pdf = Pdf::new(out.clone()).unwrap();
    let kept = pdf.objects().into_iter().filter_map(Object::into_dict).find(|d| d.get::<hayro_interpret::hayro_syntax::object::String<'_>>("Title").is_some_and(|t| t.as_bytes() == b"Kept"));
    // The name of a place went, and the place stays.
    assert!(kept.unwrap().contains_key("Dest"));
    assert!(text_of(&out, 0).text.contains("stays"));
    // The area has the color.
    assert_eq!(Shown::of(&out).at(50, 100), [0x10, 0x20, 0x30]);
}

#[test]
fn pixels_under_an_area_are_white_in_the_image_and_its_mask() {
    let veil = "40c0".repeat(8);
    let about = "/Type/XObject/Subtype/Image/Width 4/Height 4/BitsPerComponent 8/Interpolate true/Filter/ASCIIHexDecode";
    let file = file_of(
        "",
        &["/Contents 4 0 R/Resources<</XObject<</I 5 0 R>>>>"],
        &[stream("", "q 80 0 0 80 10 60 cm /I Do Q"), stream(&format!("{about}/ColorSpace/DeviceRGB/SMask 6 0 R"), &"4182c3".repeat(16)), stream(&format!("{about}/ColorSpace/DeviceGray"), &veil)],
    );
    // The image is from 60 to 140 from the top; this has its two middle lines, less their edges.
    let out = Pdf::new(cleared(file, &[area(10.0, 91.0, 90.0, 109.0)], None)).unwrap();
    let (mut color, mut mask) = (vec![], vec![]);
    for s in out.objects().into_iter().filter_map(Object::into_stream) {
        if s.dict().get::<Number>("Width").is_none() {
            continue;
        }
        let data = s.decoded_data().unwrap().into_owned();
        if data.len() == 48 { color = data } else { mask = data }
    }
    assert_eq!((color.len(), mask.len()), (48, 16));
    for i in 0..16 {
        let inside = (4..12).contains(&i);
        assert_eq!((color[i * 3], color[i * 3 + 2]), if inside { (255, 255) } else { (0x41, 0xc3) });
        assert_eq!(mask[i], if inside { 255 } else if i % 2 == 0 { 0x40 } else { 0xc0 });
    }
}

#[test]
fn drawings_are_cut_at_the_edge_of_an_area() {
    let file = file_of("", &["/Contents 4 0 R/Resources<<>>"], &[stream("", "0 0 1 rg 10.125 10 20 180 re f 1 0 0 RG 4 w 60 10 m 60 190 l S 2 w 80 90 m 80 110 l S")]);
    let out = cleared(file, &[MIDDLE], None);
    let plain = laid_open(&out);
    // The short line was all inside.
    assert!(!holds(&plain, b"80 90") && !holds(&plain, b"80 110"));
    let c = Shown::of(&out);
    for y in 0..200 {
        for x in [20, 60, 80] {
            let clear = c.at(x, y)[1] == 255;
            assert!(clear || y <= 51 || y >= 148, "{x} {y}");
            assert!(!clear || x == 80 || !((13..46).contains(&y) || (155..188).contains(&y)), "{x} {y}");
        }
    }
}

#[test]
fn earlier_versions_of_the_file_do_not_matter() {
    let mut all = file_of("", &[&format!("/Contents 4 0 R/Resources<<{COURIER}>>")], &[stream("", "BT /F 10 Tf 5 100 Td (SECRET) Tj ET")]);
    let before = String::from_utf8_lossy(&all).split("startxref\n").nth(1).unwrap().lines().next().unwrap().to_owned();
    // Now the page says something else, further up.
    let at = all.len();
    all.extend(format!("4 0 obj\n{}\nendobj\n", stream("", "BT /F 10 Tf 5 180 Td (public) Tj ET")).bytes());
    let table = all.len();
    all.extend(format!("xref\n4 1\n{at:010} 00000 n \ntrailer\n<</Size 5/Root 1 0 R/Prev {before}>>\nstartxref\n{table}\n%%EOF\n").bytes());
    assert!(text_of(&all, 0).text.contains("public") && speaks_of(&all, "SECRET"));
    let out = cleared(all, &[MIDDLE], None);
    assert!(!speaks_of(&out, "SECRET") && !speaks_of(&laid_open(&out), "SECRET") && text_of(&out, 0).text.contains("public"));
}

#[test]
fn a_page_turned_on_its_side_is_cleared_where_it_shows() {
    let page = format!("/Rotate 90/Contents 4 0 R/Resources<<{COURIER}>>");
    let file = file_of("", &[&page], &[stream("", "BT /F 10 Tf 5 100 Td (SECRET) Tj 0 80 Td (stays) Tj ET")]);
    // Turned clockwise, height above the page's bottom is the distance from the left.
    let out = cleared(file, &[area(95.0, 0.0, 110.0, 100.0)], Some(0xff0000));
    assert!(!speaks_of(&laid_open(&out), "SECRET") && text_of(&out, 0).text.contains("stays"));
    let c = Shown::of(&out);
    assert_eq!((c.at(100, 50), c.at(90, 50), c.at(115, 50)), ([255, 0, 0], [255; 3], [255; 3]));
}

#[test]
fn areas_must_be_sound() {
    let pdf = Pdf::new(file_of("", &["/Contents 4 0 R"], &[stream("", "0 0 9 9 re f")])).unwrap();
    assert_eq!(redact(&pdf, 7, &[MIDDLE], None, &InterpreterSettings::default()).err(), Some(EditError::NoSuchPage));
    assert_eq!(redact(&pdf, 0, &[area(0.0, 0.0, f32::INFINITY, 9.0)], None, &InterpreterSettings::default()).err(), Some(EditError::Refused));
}

#[test]
fn without_its_letters_a_clip_made_of_text_lets_nothing_through() {
    let content = "q BT /F 40 Tf 7 Tr 5 90 Td (AB) Tj ET 1 0 0 rg 0 0 100 200 re f Q";
    let file = file_of("", &[&format!("/Contents 4 0 R/Resources<<{COURIER}>>")], &[stream("", content)]);
    let c = Shown::of(&cleared(file, &[MIDDLE], None));
    assert!((0..100).all(|x| c.at(x, 20)[1] == 255));
}

#[test]
fn a_pattern_stays_around_an_area_cell_by_cell() {
    // Cells of 50 by 50 points, each with a square of 30 in it.
    let cell = stream("/PatternType 1/PaintType 1/TilingType 1/BBox[0 0 50 50]/XStep 50/YStep 50/Resources<<>>", "0 0 1 rg 10 10 30 30 re f");
    let file = file_of("", &["/Contents 4 0 R/Resources<</Pattern<</P 5 0 R>>>>"], &[stream("", "/Pattern cs /P scn 0 0 100 200 re f"), cell]);
    let c = Shown::of(&cleared(file, &[area(0.0, 50.0, 50.0, 100.0)], None));
    for y in 0..4 {
        for x in 0..2 {
            assert_eq!(c.at(x * 50 + 25, y * 50 + 25)[0] == 255, x == 0 && y == 1, "{x} {y}");
        }
    }
}

#[test]
fn a_page_cut_in_two_by_cropping_does_not_keep_what_the_other_part_lost() {
    let text = stream("", "BT /F 10 Tf 5 150 Td (SECRET) Tj 0 -100 Td (lower) Tj ET q 100 0 0 100 0 100 cm /I Do Q");
    let picture = stream("/Type/XObject/Subtype/Image/Width 1/Height 1/BitsPerComponent 8/ColorSpace/DeviceGray/Filter/ASCIIHexDecode", "41");
    let res = format!("/Resources<<{COURIER}/XObject<</I 7 0 R>>>>");
    let file = file_of("", &[&format!("/CropBox[0 100 100 200]/Contents 5 0 R{res}"), &format!("/CropBox[0 0 100 110]/Contents 6 0 R{res}")], &[text.clone(), text, picture]);
    let out = cleared(file, &[area(0.0, 30.0, 100.0, 60.0)], None);
    assert!(!speaks_of(&laid_open(&out), "SECRET") && text_of(&out, 1).text.contains("lower"));
}

#[test]
fn a_mesh_and_what_is_painted_with_one_stays_around_an_area() {
    // Two triangles that fill 100 by 200 points with one gray.
    let mesh = stream(
        "/ShadingType 4/ColorSpace/DeviceGray/BitsPerCoordinate 8/BitsPerComponent 8/BitsPerFlag 8/Decode[0 255 0 255 0 1]/Filter/ASCIIHexDecode",
        "00000040 00640040 0000c840 00640040 0064c840 0000c840",
    );
    let page = format!("/Contents 4 0 R/Resources<<{BLOCKS}/Shading<</M 7 0 R>>/Pattern<</P<</PatternType 2/Shading 7 0 R>>>>>>");
    let letter = stream("", "1000 0 0 0 1000 1000 d1 0 0 1000 1000 re f");
    for (content, x, y) in [
        ("/M sh", 20, 100),
        ("/Pattern cs /P scn 0 0 100 200 re f", 20, 100),
        ("/Pattern CS /P SCN 40 w 0 100 m 100 100 l S", 10, 100),
        // The letter at 10 stays, and the next stands under the area.
        ("/Pattern cs /P scn BT /T 20 Tf 10 100 Td 10 TL (A) Tj (B) Tj T* (A) Tj ET", 20, 105),
    ] {
        let out = cleared(file_of("", &[&page], &[stream("", content), letter.clone(), letter.clone(), mesh.clone()]), &[area(40.0, 0.0, 100.0, 200.0)], None);
        assert!(!holds(&laid_open(&out), b"ShadingType"), "{content}");
        let c = Shown::of(&out);
        assert!((0x3e..=0x42).contains(&c.at(x, y)[0]), "{content}: {:?}", c.at(x, y));
        assert!((0..200).all(|y| (40..100).all(|x| c.at(x, y)[0] == 255)), "{content}");
    }
}

#[test]
fn cells_drawn_one_by_one_do_not_take_on_the_state_around_them() {
    let cell = stream("/PatternType 1/PaintType 2/TilingType 1/BBox[0 0 100 100]/XStep 100/YStep 100/Resources<<>>/Matrix[1 0 0 1 0 0]", "4 w 0 50 m 100 50 l S");
    let page = "/Contents 4 0 R/Resources<</Pattern<</P 5 0 R>>/ColorSpace<</C[/Pattern/DeviceRGB]>>>>";
    let file = file_of("", &[page], &[stream("", "/C cs 0 0 1 /P scn 30 w 1 0 0 RG 0 0 100 200 re f"), cell]);
    let c = Shown::of(&cleared(file, &[area(0.0, 0.0, 50.0, 60.0)], None));
    for (x, y, blue) in [(20, 50, false), (80, 50, true), (20, 150, true), (80, 40, false), (80, 160, false)] {
        assert_eq!((c.at(x, y)[0] == 0, c.at(x, y)[2]), (blue, 255), "{x} {y}");
    }
}

#[test]
fn pixels_as_large_as_letters_are_split_at_the_edge_of_an_area() {
    let picture = stream("/Type/XObject/Subtype/Image/Width 1/Height 1/BitsPerComponent 8/ColorSpace/DeviceGray/Filter/ASCIIHexDecode", "41");
    let file = file_of("", &["/Contents 4 0 R/Resources<</XObject<</I 5 0 R>>>>"], &[stream("", "q 100 0 0 200 0 0 cm /I Do Q"), picture]);
    let c = Shown::of(&cleared(file, &[area(0.0, 0.0, 50.0, 100.0)], None));
    for (x, y, stays) in [(25, 50, false), (49, 99, false), (53, 50, true), (25, 103, true), (75, 150, true)] {
        assert_eq!(c.at(x, y)[0] == 0x41, stays, "{x} {y}");
    }
}

#[test]
fn a_field_goes_with_the_last_place_it_shows_in() {
    let form = "/AcroForm<</Fields[4 0 R 5 0 R]/DA(/Helv 0 Tf 0 g)>>";
    let both = "/Annots[4 0 R 6 0 R 7 0 R]";
    let parts = [
        "<</Type/Annot/Subtype/Widget/FT/Tx/T(one)/V(SECRET)/Rect[10 90 50 110]>>".to_owned(),
        "<</FT/Tx/T(two)/V(public)/Kids[6 0 R 7 0 R]>>".to_owned(),
        "<</Type/Annot/Subtype/Widget/Parent 5 0 R/Rect[60 90 90 110]>>".to_owned(),
        "<</Type/Annot/Subtype/Widget/Parent 5 0 R/Rect[60 10 90 30]>>".to_owned(),
    ];
    let out = cleared(file_of(form, &[both], &parts), &[MIDDLE], None);
    assert!(!speaks_of(&laid_open(&out), "SECRET") && speaks_of(&laid_open(&out), "public"));
    let pdf = Pdf::new(out).unwrap();
    assert_eq!(fields(&pdf, 0).unwrap().len(), 1);
}

#[test]
fn a_password_stays_and_so_does_what_is_not_marked() {
    let page = format!("/Contents 5 0 R/Resources<<{COURIER}>>/Annots[6 0 R]");
    let parts = [stream("", "BT /F 10 Tf 5 100 Td (SECRET) Tj 0 60 Td (public) Tj ET"), "<</Subtype/Link/Rect[0 0 9 9]/A<</S/URI/URI(https://a.b)>>>>".to_owned()];
    let open = Pdf::new(file_of("", &[&page, &page], &parts)).unwrap();
    let locked = Pdf::new_with_password(NewFile::new().all(&open).lock("u", "o", 0).save().unwrap(), "u").unwrap();
    let settings = InterpreterSettings::default();
    // Another page shows the same content, and nobody marked that one.
    let out = locked.reopen(redact(&locked, 1, &[MIDDLE], None, &settings).unwrap()).unwrap();
    let text = |pdf: &Pdf, page: usize| page_text(pdf, page, &mut Cache::default(), &settings).unwrap().text;
    assert!(text(&out, 0).contains("SECRET") && !text(&out, 1).contains("SECRET") && text(&out, 1).contains("public"));
    // Two areas on both pages, and one of the pages twice.
    let both = NewFile::new().pages(&locked, [0, 1, 0]).redact(&locked, 0, &[MIDDLE, area(0.0, 0.0, 9.0, 9.0)], Some(0), &settings).redact(&locked, 1, &[MIDDLE], None, &settings);
    let plain = both.unlock().save().unwrap();
    assert!(!speaks_of(&laid_open(&plain), "SECRET"));
    let pdf = Pdf::new(plain).unwrap();
    assert!((0..3).all(|p| text(&pdf, p).contains("public") && pdf.pages()[p].raw().get::<hayro_interpret::hayro_syntax::object::Array<'_>>("Annots").unwrap().iter::<Dict<'_>>().count() == 1));
}
