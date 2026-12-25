//! Comments as a file: `comments export IN.pdf OUT.xfdf`, or `comments import IN.pdf IN.xfdf OUT.pdf`.

use blood_pdf::Document;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let read = |path: &str| std::fs::read(path).map_err(|e| e.to_string());
    let open = |path: &str| read(path).and_then(|b| Document::open(b).map_err(|e| e.to_string()));
    let done = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["export", from, to] => open(from).and_then(|doc| {
            let file = doc.export_comments("").map_err(|e| e.to_string())?;
            std::fs::write(to, &file.xfdf).map_err(|e| e.to_string())?;
            Ok(format!("{}\t{}", file.count, file.left_out))
        }),
        ["import", from, file, to] => open(from).and_then(|doc| {
            let added = doc.import_comments(&read(file)?).map_err(|e| e.to_string())?;
            std::fs::write(to, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            Ok(format!("{}\t{}", added.count, added.left_out))
        }),
        _ => return eprintln!("comments export IN.pdf OUT.xfdf | comments import IN.pdf IN.xfdf OUT.pdf"),
    };
    println!("{}", done.unwrap_or_else(|e| format!("closed\t{e}")));
}
