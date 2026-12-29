//! Lists the form fields and the comments of a file, or fills in a field and saves a copy: `form FILE [NAME VALUE COPY]`. For a check box
//! or radio button the value is `on` or `off`.
use blood_pdf_native::{Edits, FieldKind, FieldValue, annotations, fields};
use hayro_interpret::InterpreterSettings;
use hayro_interpret::hayro_syntax::Pdf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let file = args.first().expect("form FILE [NAME VALUE COPY]");
    let pdf = Pdf::new(std::fs::read(file).expect("a file")).expect("a PDF");
    let pages = 0..pdf.pages().len();
    if let [_, name, value, copy] = &args[..] {
        let found = pages.flat_map(|p| fields(&pdf, p).unwrap_or_default()).find(|f| f.name == *name).expect("a field with that name");
        let value = match found.kind {
            FieldKind::Check | FieldKind::Radio => FieldValue::On(value == "on"),
            _ => FieldValue::Text(value.clone()),
        };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0);
        let mut edits = Edits::with_scripts(&pdf, &InterpreterSettings::default(), now).expect("a file that can be added to");
        edits.set_field(found.id.expect("a field that can change"), &value).expect("a value the field takes");
        edits.take_requests().iter().for_each(|r| println!("The form asks: {r:?}"));
        edits.take_messages().iter().for_each(|m| println!("A script says: {m}"));
        std::fs::write(copy, edits.save().expect("a copy")).expect("room for the copy");
        return;
    }
    for p in pages {
        for f in fields(&pdf, p).unwrap_or_default() {
            println!("page {}: {:?} {:?} = {:?}{}", p + 1, f.kind, f.name, f.value, if f.read_only { ", read-only" } else { "" });
        }
        for a in annotations(&pdf, p).unwrap_or_default() {
            println!("page {}: {:?} by {:?}: {:?}", p + 1, a.kind, a.author, a.text);
        }
    }
}
