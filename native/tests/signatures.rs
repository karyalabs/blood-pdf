//! Signs a small file, reads it back, and breaks it. `tools/check_signatures.py` compares with other programs. Needs the `openssl` command.
#![cfg(feature = "signatures")]
use karya_pdf_native::sign::*;
use karya_pdf_native::{Cache, Edits, FieldValue, Rect, fields, render};
use hayro_interpret::InterpreterSettings;
use hayro_interpret::hayro_syntax::Pdf;
use std::process::Command;

fn now() -> i64 { std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() as i64 }

/// A throwaway key and certificate.
fn throwaway(name: &str) -> Vec<u8> {
    let subject = format!("/CN={name}");
    let args = ["req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256", "-nodes", "-days", "2", "-keyout", "-", "-subj", &subject];
    let out = Command::new("openssl").args(args).output().expect("the openssl command");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    out.stdout
}

fn sample() -> Vec<u8> {
    let objects = [
        "<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[5 0 R]/DA(/Helv 0 Tf 0 g)>>>>",
        "<</Type/Pages/Count 1/Kids[3 0 R]>>",
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]/Contents 4 0 R/Annots[5 0 R]>>",
        "<</Length 23>>\nstream\n1 0 0 rg 9 9 50 50 re f\nendstream",
        "<</Type/Annot/Subtype/Widget/F 4/FT/Tx/T(name)/Rect[10 70 90 90]>>",
    ];
    let (mut out, mut table) = ("%PDF-1.7\n".to_owned(), "xref\n0 6\n0000000000 65535 f \n".to_owned());
    for (i, o) in objects.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", out.len());
        out += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let at = out.len();
    out += &format!("{table}trailer\n<</Size 6/Root 1 0 R>>\nstartxref\n{at}\n%%EOF\n");
    out.into_bytes()
}

fn signed(file: &[u8], key: &[u8], w: &Wish) -> Result<Vec<u8>, Error> { sign(&Pdf::new(file.to_vec()).unwrap(), &Signer::open(key, b"", "")?, w, now()) }

fn reports(file: &[u8], trusted: &[u8]) -> Vec<Report> {
    let mut trust = Trust::new(now());
    trust.add(trusted);
    check(&Pdf::new(file.to_vec()).unwrap(), &trust)
}

fn filled(file: &[u8]) -> Vec<u8> {
    let pdf = Pdf::new(file.to_vec()).unwrap();
    let mut e = Edits::new(&pdf, &InterpreterSettings::default()).unwrap();
    e.set_field(fields(&pdf, 0).unwrap()[0].id.unwrap(), &FieldValue::Text("Hi".into())).unwrap();
    e.save().unwrap()
}

#[test]
fn a_signature_holds_another_keeps_it_and_a_changed_byte_breaks_it() {
    let (asha, ben) = (throwaway("Asha"), throwaway("Ben"));
    let area = Some(Rect { x0: 100.0, y0: 10.0, x1: 190.0, y1: 40.0 });
    let one = signed(&sample(), &asha, &Wish { reason: "Größe".into(), area, ..Wish::default() }).unwrap();
    assert!(one.starts_with(&sample()));
    let pdf = Pdf::new(one.clone()).unwrap();
    let drawn = render(&pdf, 0, 1.0, &mut Cache::default(), &InterpreterSettings::default()).unwrap();
    assert!((10..40).any(|y| drawn.pixels[y * 200 + 100..y * 200 + 190].iter().any(|&p| p != u32::MAX)));
    // Who trusts the certificate itself needs nobody's word on it.
    let first = &reports(&one, &asha)[0];
    assert_eq!((first.verdict, &first.signer[..], &first.reason[..], first.covers), (Verdict::Valid, "Asha", "Größe", one.len() as u64));
    assert_eq!(reports(&one, b"")[0].verdict, Verdict::Unsure);

    let two = signed(&one, &ben, &Wish::default()).unwrap();
    assert!(two.starts_with(&one));
    let both = reports(&two, &[asha.clone(), ben.clone()].concat());
    assert_eq!(both.iter().map(|r| (&r.field[..], r.verdict)).collect::<Vec<_>>(), [("Signature1", Verdict::Valid), ("Signature2", Verdict::Valid)]);

    let mut bad = two;
    let at = sample().windows(8).position(|w| w == b"9 9 50 5").unwrap();
    bad[at] = b'8';
    assert!(reports(&bad, &asha).iter().all(|r| r.verdict == Verdict::Invalid));
}

#[test]
fn what_was_added_later_is_told() {
    let key = throwaway("Asha");
    let later = |file: &[u8]| reports(file, &key)[0].checks.iter().find(|c| c.subject == Subject::Later).unwrap().outcome;
    let one = signed(&sample(), &key, &Wish::default()).unwrap();
    assert_eq!((later(&one), later(&filled(&one))), (Outcome::Passed, Outcome::Unknown));
    // Other content for the page, with the rest as it was.
    let end = one.len();
    let before = String::from_utf8_lossy(&one).rsplit_once("startxref\n").unwrap().1.lines().next().unwrap().to_owned();
    let more = format!("4 0 obj\n<</Length 23>>\nstream\n0 1 0 rg 9 9 50 50 re f\nendstream\nendobj\nxref\n4 1\n{end:010} 00000 n \ntrailer\n<</Size 9/Root 1 0 R/Prev {before}>>\nstartxref\n{}\n%%EOF\n", end + 71);
    let changed = [&one[..], more.as_bytes()].concat();
    assert_eq!(&changed[end + 71..end + 75], b"xref");
    assert_eq!((later(&changed), reports(&changed, &key)[0].verdict), (Outcome::Failed, Verdict::Invalid));

    // A certified document says what may change.
    let certified = |permits| signed(&sample(), &key, &Wish { permits, ..Wish::default() }).unwrap();
    assert_eq!((later(&filled(&certified(1))), later(&filled(&certified(2)))), (Outcome::Failed, Outcome::Passed));
    assert!(matches!(signed(&certified(1), &key, &Wish::default()), Err(Error::Unsupported(_))));
    assert!(reports(&certified(2), &key)[0].certifies);
}

#[test]
fn a_file_that_is_no_key_is_refused() {
    assert_eq!(signed(&sample(), b"nothing", &Wish::default()), Err(Error::Malformed));
    // A key with a certificate of someone else, and a certificate without a key.
    let [asha, ben] = ["Asha", "Ben"].map(|name| String::from_utf8(throwaway(name)).unwrap());
    let split = |s: &str| s.split_at(s.find("-----BEGIN CERT").unwrap()).0.to_owned();
    let certificate = ben.replace(&split(&ben), "");
    assert!(Signer::open((split(&asha) + &certificate).as_bytes(), b"", "").is_err() && Signer::open(certificate.as_bytes(), b"", "").is_err());
}
