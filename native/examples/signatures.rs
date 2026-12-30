//! Checks the signatures of a file, or signs it, with the arguments of the command line program (`cli/signing.blood`):
//! `FILE PAGE signatures`, or `FILE PAGE sign OUT KEY [at=LEFT,TOP,RIGHT,BOTTOM] [field=NAME] [reason=TEXT] [place=TEXT] [permits=1|2|3] [certs=PEM]`.
//! `KARYA_PDF_TRUST` names files with certificates to trust, and `KARYA_PDF_KEY_PASSWORD` and `KARYA_PDF_PASSWORD` have the passwords. Unlike
//! that program it does not ask the system whom to trust.
use karya_pdf_native::Rect;
use karya_pdf_native::sign::{Outcome, Signer, Trust, Verdict, Wish, check, sign, time_text};
use hayro_interpret::hayro_syntax::Pdf;
use std::process::ExitCode;

fn variable(name: &str) -> String { std::env::var(name).unwrap_or_default() }

fn read(path: &str) -> Result<Vec<u8>, String> { std::fs::read(path).map_err(|_| format!("Cannot sign: no file {path}")) }

fn signed(args: &[String], now: i64) -> Result<(), String> {
    let [file, page, _, out, key, options @ ..] = args else { return Err("FILE PAGE sign OUT KEY".into()) };
    if std::path::Path::new(out).exists() {
        return Err(format!("Cannot sign: {out} is already there"));
    }
    let mut w = Wish { page: page.parse::<usize>().unwrap_or(1).max(1) - 1, ..Wish::default() };
    let mut more = vec![];
    for option in options {
        let odd = || format!("Cannot sign: option {option}");
        let (name, value) = option.split_once('=').ok_or_else(odd)?;
        match name {
            "field" => w.field = value.into(),
            "reason" => w.reason = value.into(),
            "place" => w.place = value.into(),
            "permits" => w.permits = value.parse().ok().filter(|p| (1..=3).contains(p)).ok_or_else(odd)?,
            "certs" => more = read(value)?,
            "at" => {
                let n: Vec<f32> = value.split(',').filter_map(|n| n.parse().ok()).collect();
                let [x0, y0, x1, y1] = n[..] else { return Err(odd()) };
                w.area = Some(Rect { x0, y0, x1, y1 });
            }
            _ => return Err(odd()),
        }
    }
    let refused = |e: karya_pdf_native::sign::Error| format!("Cannot sign: {}", e.refusal());
    let who = Signer::open(&read(key)?, &more, &variable("KARYA_PDF_KEY_PASSWORD")).map_err(refused)?;
    let pdf = Pdf::new_with_password(read(file)?, &variable("KARYA_PDF_PASSWORD")).map_err(|e| format!("Cannot sign: {e}"))?;
    let copy = sign(&pdf, &who, &w, now).map_err(refused)?;
    std::fs::write(out, copy).map_err(|_| format!("Cannot sign: cannot write {out}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    if args.get(2).is_some_and(|a| a == "sign") {
        return signed(&args, now).map_or_else(|why| (eprintln!("{why}"), ExitCode::FAILURE).1, |()| ExitCode::SUCCESS);
    }
    let Some(data) = args.first().and_then(|path| std::fs::read(path).ok()) else {
        eprintln!("FILE PAGE signatures");
        return ExitCode::FAILURE;
    };
    let size = data.len();
    let pdf = match Pdf::new_with_password(data, &variable("KARYA_PDF_PASSWORD")) {
        Ok(pdf) => pdf,
        Err(e) => return (eprintln!("{e}"), ExitCode::FAILURE).1,
    };
    let mut trust = Trust::new(now);
    for path in variable("KARYA_PDF_TRUST").split(':').filter(|p| !p.is_empty()) {
        trust.add(&std::fs::read(path).unwrap_or_default());
    }
    let all = check(&pdf, &trust);
    if all.is_empty() {
        println!("no signatures");
    }
    for r in &all {
        println!("{}: {}: {}", format!("{:?}", r.verdict).to_lowercase(), r.field, r.summary);
        if !r.signer_details.is_empty() {
            println!("  signer: {}; issued by {}", r.signer_details, r.issuer);
        }
        println!("  covers {} of {size} bytes; proven time: {}", r.covers, r.proven_time.map_or("none".into(), time_text));
        for c in &r.checks {
            let mark = match c.outcome {
                Outcome::Passed => "ok",
                Outcome::Failed => "FAILED",
                Outcome::Unknown => "not checked",
            };
            println!("  {mark}: {}", c.text);
        }
    }
    if all.iter().all(|r| r.verdict == Verdict::Valid) { ExitCode::SUCCESS } else { ExitCode::from(3) }
}
