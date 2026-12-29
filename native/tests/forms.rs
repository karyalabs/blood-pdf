//! Forms that work by themselves: totals, checks, formats and buttons. These are the tests of `render/work.blood` and `scripts.blood`.
use blood_pdf_native::*;
use hayro_interpret::InterpreterSettings;
use hayro_interpret::hayro_syntax::Pdf;

/// A page of 100 by 200 points whose annotations are objects 4 and up.
fn form(root: &str, fields: &[String]) -> Pdf {
    let list: String = (4..4 + fields.len()).map(|n| format!("{n} 0 R ")).collect();
    let mut objects = vec![
        format!("<</Type/Catalog/Pages 2 0 R{root}>>"),
        "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_owned(),
        format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 200]/Annots[{list}]>>"),
    ];
    objects.extend_from_slice(fields);
    let mut out = "%PDF-1.7\n".to_owned();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for (i, o) in objects.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", out.len());
        out += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let at = out.len();
    out += &format!("{table}trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{at}\n%%EOF\n", objects.len() + 1);
    open(out.into_bytes())
}

fn open(file: Vec<u8>) -> Pdf { Pdf::new(file).expect("a sound file") }

fn at(y: u32, entries: &str) -> String { format!("<</Subtype/Widget/Rect[10 {y} 90 {}]{entries}>>", y + 40) }

fn button(entries: &str) -> String { at(0, &format!("/FT/Btn/Ff 65536{entries}")) }

fn js(source: &str) -> String { format!("<</S/JavaScript/JS<{}>>>", source.bytes().map(|b| format!("{b:02x}")).collect::<String>()) }

fn worked(y: u32, name: &str, entries: &str, triggers: &str) -> String { at(y, &format!("/FT/Tx/T({name}){entries}/AA<<{triggers}>>")) }

fn id(pdf: &Pdf, name: &str) -> FieldId { fields(pdf, 0).unwrap().iter().find(|f| f.name == name).and_then(|f| f.id).expect("a field that changes") }

fn edits(pdf: &Pdf) -> Edits<'_> { Edits::with_scripts(pdf, &InterpreterSettings::default(), 1_766_646_000_000.0).unwrap() }

fn text(s: &str) -> FieldValue { FieldValue::Text(s.into()) }

/// The values of `names`, where `-` stands for a field that does not show.
fn values<const N: usize>(pdf: &Pdf, names: [&str; N]) -> [String; N] {
    let all = fields(pdf, 0).unwrap();
    names.map(|n| all.iter().find(|f| f.name == n).map_or("-".into(), |f| f.value.clone()))
}

fn pixels(pdf: &Pdf, color: u32) -> usize {
    render(pdf, 0, 1.0, &mut Cache::default(), &InterpreterSettings::default()).unwrap().pixels.iter().filter(|&&p| p == color).count()
}

const ORDER: &str = "/AcroForm<</DA(/Helv 10 Tf 0 g)/CO[6 0 R 7 0 R]>>";

fn invoice() -> Pdf {
    let number = js("AFNumber_Keystroke(2, 0, 0, 0, '$', true);");
    let money = js("AFNumber_Format(2, 0, 0, 0, '$', true);");
    form(
        ORDER,
        &[
            worked(160, "a", "/DV(1)", &format!("/K{number}/F{money}")),
            worked(120, "b", "", &format!("/K{number}/V{}", js("AFRange_Validate(true, 0, true, 5000);"))),
            // The total is read-only, and the one after it builds on it.
            worked(80, "total", "/Ff 1", &format!("/C{}/F{money}", js("AFSimple_Calculate('SUM', new Array('a', 'b'));"))),
            worked(40, "twice", "/Ff 1", &format!("/C{}", js("AFSimple_Calculate('SUM', ['total', 'total']);"))),
            button("/T(clear)/A<</S/ResetForm/Next<</S/Hide/T[(b)]/Next<</S/SubmitForm/F(https://example.com/x)/Flags 4>>>>>>"),
            button("/T(show)/A<</S/Hide/T 5 0 R/H false>>"),
        ],
    )
}

#[test]
fn totals_follow_in_the_order_the_form_gives() {
    let pdf = invoice();
    let mut e = edits(&pdf);
    e.set_field(id(&pdf, "a"), &text("$1,234.50")).unwrap();
    e.set_field(id(&pdf, "b"), &text("0.5")).unwrap();
    // What a field refuses leaves everything as it was, and the form says why.
    for (bad, why) in [("x", "format of the field [ b ]"), ("5001", "less than or equal to 5000")] {
        assert_eq!(e.set_field(id(&pdf, "b"), &text(bad)), Err(EditError::Refused));
        assert!(matches!(&e.take_requests()[..], [Request::Alert(s)] if s.contains(why)));
    }
    assert_eq!(values(&open(e.save().unwrap()), ["a", "b", "total", "twice"]), ["1234.50", "0.5", "1235", "2470"]);
    // Without scripts only the value changes.
    let mut e = Edits::new(&pdf, &InterpreterSettings::default()).unwrap();
    e.set_field(id(&pdf, "b"), &text("5001")).unwrap();
    assert_eq!(values(&open(e.save().unwrap()), ["b", "total"]), ["5001", ""]);
}

#[test]
fn buttons_clear_hide_and_show_fields_and_only_ask_to_send() {
    let pdf = invoice();
    for show in [false, true] {
        let mut e = edits(&pdf);
        e.set_field(id(&pdf, "a"), &text("20")).unwrap();
        e.set_field(id(&pdf, "b"), &text("30")).unwrap();
        e.press(id(&pdf, "clear")).unwrap();
        let asked = e.take_requests();
        assert!(
            matches!(&asked[..], [Request::Submit(s)] if s.url == "https://example.com/x" && s.format == SubmitFormat::Html && s.fields.len() == 4)
        );
        if show {
            e.press(id(&pdf, "show")).unwrap();
        }
        assert_eq!(values(&open(e.save().unwrap()), ["a", "b", "total"]), ["1", if show { "" } else { "-" }, "1"]);
    }
}

#[test]
fn a_field_shows_its_value_by_its_format() {
    let red = js("AFNumber_Format(2, 0, 1, 0, '', true);");
    let pdf = form("/AcroForm<</DA(/Helv 20 Tf 0 g)>>", &[worked(100, "a", "/V(-7)", &format!("/F{red}"))]);
    assert!(pixels(&pdf, 0xff00_00ff) > 10);
    let mut e = edits(&pdf);
    e.set_field(id(&pdf, "a"), &text("-8")).unwrap();
    let saved = open(e.save().unwrap());
    assert!(pixels(&saved, 0xff00_00ff) > 10 && values(&saved, ["a"]) == ["-8"]);
}

#[test]
fn the_data_of_a_form_in_each_format() {
    let pdf = form(ORDER, &[at(100, "/FT/Tx/T(x)/V(a & b)/Parent<</T(top)>>"), at(50, "/FT/Btn/T(c)/V/Yes/AS/Yes"), at(0, "/FT/Tx/T(empty)")]);
    let mut e = Edits::new(&pdf, &InterpreterSettings::default()).unwrap();
    let mut data = |format, empty| {
        let fields = ["top.x", "c", "empty"].map(str::to_owned).to_vec();
        e.submission(&Submit { url: String::new(), format, fields, empty }).map(|b| String::from_utf8(b).unwrap())
    };
    assert_eq!(data(SubmitFormat::Html, false).unwrap(), "top.x=a+%26+b&c=Yes");
    let xml = "<field name=\"top\"><field name=\"x\"><value>a &amp; b</value></field></field><field name=\"c\"><value>Yes</value></field><field name=\"empty\">";
    assert!(data(SubmitFormat::Xfdf, true).unwrap().contains(xml));
    assert!(data(SubmitFormat::Fdf, false).unwrap().to_lowercase().contains("<</t<746f70>/kids[<</t<78>/v<612026"));
    assert_eq!(data(SubmitFormat::Pdf, false), None);
}

#[cfg(feature = "scripts")]
mod scripts {
    use super::*;

    fn scripted() -> Pdf {
        let library = js("var greeting = 'AB'; function twice(x) { return 2 * x; }");
        let opens = js("getField('note').value = greeting;");
        let leave = js("getField('note').value = this.before + '-' + event.target.value;");
        let enter = js("this.before = event.target.value;");
        let total = js("event.value = getField('a').value == '' ? '' : twice(getField('a').value.length);");
        let click = js("if (this.was == 'Yes') getField('note').value = 'was on';");
        form(
            &format!("/AcroForm<</DA(/Helv 10 Tf 0 g)/CO[6 0 R]>>/OpenAction{opens}/Names<</JavaScript<</Names[(one){library}]>>>>"),
            &[
                worked(160, "a", "", &format!("/K{}/Fo{enter}/Bl{leave}", js("event.change = event.change.toUpperCase();"))),
                worked(120, "note", "", ""),
                worked(80, "total", "/F 2/Ff 1", &format!("/C{total}/V{}", js("event.target.hidden = event.value == '';"))),
                at(0, &format!("/FT/Btn/T(box)/AS/Off/A{click}/AA<</D{}>>", js("this.was = event.target.value;"))),
                button(&format!("/T(loop)/A{}", js("getField('note').value = 'lost'; while (true);"))),
                button(&format!("/T(lock)/A{}", js("getField('a').readonly = true;"))),
            ],
        )
    }

    #[test]
    fn scripts_of_the_document_serve_the_fields() {
        let pdf = scripted();
        assert_eq!(values(&open(edits(&pdf).save().unwrap()), ["note", "total"]), ["AB", "-"]);
        let mut e = edits(&pdf);
        e.set_field(id(&pdf, "a"), &text("ba")).unwrap();
        assert!(e.take_messages().is_empty() && e.take_requests().is_empty());
        e.press(id(&pdf, "lock")).unwrap();
        assert_eq!(e.set_field(id(&pdf, "a"), &text("AAA")), Err(EditError::Refused));
        assert_eq!(values(&open(e.save().unwrap()), ["a", "note", "total"]), ["BA", "-BA", "4"]);
    }

    #[test]
    fn a_box_knows_its_value_from_before_the_click() {
        let pdf = scripted();
        for (clicks, note) in [(1, "AB"), (2, "was on")] {
            let mut e = edits(&pdf);
            (0..clicks).for_each(|n| e.set_field(id(&pdf, "box"), &FieldValue::On(n == 0)).unwrap());
            assert_eq!(values(&open(e.save().unwrap()), ["note"]), [note]);
        }
    }

    #[test]
    fn a_script_that_does_not_end_is_stopped_and_the_form_goes_on() {
        let pdf = scripted();
        let mut e = edits(&pdf);
        e.press(id(&pdf, "loop")).unwrap();
        assert_eq!(e.take_messages().len(), 1);
        e.set_field(id(&pdf, "a"), &text("a")).unwrap();
        assert_eq!(values(&open(e.save().unwrap()), ["total"]), ["2"]);
    }

    #[test]
    fn a_script_colors_a_field() {
        let check = js("event.target.fillColor = event.value == 'B' ? color.green : color.transparent; event.target.textColor = color.white;");
        let pdf = form("/AcroForm<</DA(/Helv 10 Tf 0 g)>>", &[worked(100, "a", "/V(A)", &format!("/V{check}"))]);
        assert_eq!(pixels(&pdf, 0xff00_ff00), 0);
        let mut e = edits(&pdf);
        e.set_field(id(&pdf, "a"), &text("B")).unwrap();
        assert!(pixels(&open(e.save().unwrap()), 0xff00_ff00) > 100);
    }
}
