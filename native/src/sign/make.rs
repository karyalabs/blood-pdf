//! Signs a document by adding to its file, so that signatures it already has stay good.
use super::Error;
use super::ber::{OCTETS, OID, SEQUENCE, SET, made, parts_of, time_text};
use super::cert::clean;
use super::cms::{ATTRIBUTES, Envelope, ID_DATA, ID_SIGNED};
use super::crypto::{Hash, Scheme};
use super::found::{places, root, signatures};
use super::keys::Signer;
use crate::file::{EditError, Update, put_dict, put_hex, put_text, put_value, set, sound_box};
use crate::ops::Ops;
use hayro_interpret::TransformExt;
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::object::{Array, Dict, ObjRef};
use hayro_interpret::hayro_syntax::page::Rotation;
use hayro_interpret::kurbo::Rect;

/// What to say in a signature, and where.
#[derive(Debug, Clone, Default)]
pub struct Wish {
    /// The field to sign. One of this name that is not signed yet is used; without one it is added. Empty takes a new name.
    pub field: String,
    /// The page of a new field.
    pub page: usize,
    /// Where a new field shows, in points from the top left corner of the page; `None` for a signature that does not show.
    pub area: Option<crate::Rect>,
    pub reason: String,
    pub place: String,
    /// Certifies the document: 1 allows no change after it, 2 filling in forms, 3 also notes. 0 only signs.
    pub permits: u8,
}

/// Room for the three numbers of `ByteRange` that are not known yet.
const NUMBERS: usize = 40;

fn refused<T>(what: impl Into<String>) -> Result<T, Error> { Err(Error::Unsupported(what.into())) }

/// The file with a signature by `who` at `now`, in seconds since 1970. What was changed but not saved is not in it, so save first.
pub fn sign(pdf: &Pdf, who: &Signer, w: &Wish, now: i64) -> Result<Vec<u8>, Error> {
    let c = &who.certs[0];
    if c.until < now {
        return refused(format!("certificate that ran out on {}", time_text(c.until)));
    }
    if c.from > now {
        return refused(format!("certificate that is only good from {} on", time_text(c.from)));
    }
    if !c.may_sign() {
        return refused("certificate that is not for signing");
    }
    let room = 3000 + who.certs.iter().map(|c| c.der.len()).sum::<usize>();
    let mut file = with_room(pdf, who, w, now, room)?;
    // Both are found by their form, which nothing else that was added has: strings and streams are written in other ways.
    let old = pdf.data().as_ref().len().min(file.len());
    let find = |what: &[u8]| file[old..].windows(what.len()).rposition(|w| w == what).map(|i| old + i).ok_or(Error::Malformed);
    let numbers = find(&range_blank())? + 3;
    let from = find(&hole(room))?;
    let to = from + 2 * room + 2;
    let range = format!("{from} {to} {}", file.len() - to);
    if range.len() > NUMBERS {
        return refused("file this large");
    }
    file[numbers..numbers + range.len()].copy_from_slice(range.as_bytes());
    let signed = [&file[..from], &file[to..]].concat();
    let seal = seal_over(&signed, who)?;
    if seal.len() > room {
        return refused("signature this long");
    }
    // Read back before it leaves, as whoever gets the file will.
    let f = Envelope::read(&seal)?.check(Some(&signed))?;
    if !f.intact || !f.genuine {
        return Err(Error::Malformed);
    }
    let mut digits = vec![];
    put_hex(&mut digits, &seal);
    file[from + 1..from + 1 + digits.len()].copy_from_slice(&digits);
    Ok(file)
}

fn range_blank() -> Vec<u8> { [b"[0 ", &[b' '; NUMBERS][..], b"]"].concat() }

fn hole(room: usize) -> Vec<u8> { [b"<", &vec![b'0'; room * 2][..], b">"].concat() }

fn reference(r: ObjRef) -> Vec<u8> { format!("{} {} R", r.obj_number, r.gen_number).into_bytes() }

fn quoted(s: &str) -> Option<Vec<u8>> {
    let mut out = vec![];
    put_text(&mut out, s);
    Some(out)
}

/// `list` with a reference to `n` at its end.
fn list_with(list: Option<Array<'_>>, n: u32) -> Option<Vec<u8>> {
    let mut out = b"[".to_vec();
    for v in list.iter().flat_map(Array::raw_iter) {
        put_value(&mut out, &v, 0);
        out.push(b' ');
    }
    out.extend(format!("{n} 0 R]").as_bytes());
    Some(out)
}

/// The file with everything about the signature but its two holes filled.
fn with_room(pdf: &Pdf, who: &Signer, w: &Wish, now: i64, room: usize) -> Result<Vec<u8>, Error> {
    let before = signatures(pdf);
    if before.iter().any(|s| s.permits == 1) {
        return refused("signing a document that was certified as final");
    }
    if w.permits > 0 && !before.is_empty() {
        return refused("certifying a document that is already signed");
    }
    let page = pdf.pages().get(w.page).map_or_else(|| refused("no such page"), Ok)?;
    let when = time_text(now);
    let mut lines = vec![format!("Signed by {}", who.name()), when];
    lines.extend([("Reason", &w.reason), ("Place", &w.place)].into_iter().filter(|l| !l.1.is_empty()).map(|(label, text)| format!("{label}: {}", clean(text))));

    let mut update = Update::new(pdf);
    let value = update.new_number();
    let signed = Some(format!("{value} 0 R").into_bytes());
    let fields = places(pdf);
    if let Some(p) = fields.iter().find(|p| !w.field.is_empty() && p.name == w.field) {
        let Some(at) = p.at.filter(|_| !p.dict.contains_key("V")) else { return refused("signing a field that is already signed") };
        let shows = sound_box(&p.dict, "Rect").map(|b| shown(&mut update, b.width(), b.height(), Rotation::None, &lines));
        let entries = update.entries(at.obj_number, at.gen_number, Some(p.dict.clone()));
        set(entries, "V", signed.clone());
        if let Some(n) = shows {
            set(entries, "AP", Some(format!("<</N {n} 0 R>>").into_bytes()));
        }
    } else {
        let free = |name: &String| fields.iter().all(|p| p.name != *name);
        let name = if w.field.is_empty() { (1..).map(|i| format!("Signature{i}")).find(free).unwrap_or_default() } else { w.field.clone() };
        let n = update.new_number();
        let Some(id) = page.raw().obj_id() else { return refused("signing a page that is no object of its own") };
        let (mut rect, mut shows) = (Rect::ZERO, None);
        if let Some(a) = w.area {
            let a = Rect::new(a.x0.into(), a.y0.into(), a.x1.into(), a.y1.into()).abs();
            rect = page.initial_transform(true).to_kurbo().inverse().transform_rect_bbox(a);
            if !rect.is_finite() || a.is_zero_area() {
                return refused("place that is empty");
            }
            shows = Some(shown(&mut update, a.width(), a.height(), page.rotation(), &lines));
        }
        let mut corners = Ops::default();
        corners.list(&[rect.x0, rect.y0, rect.x1, rect.y1]);
        let entries = update.entries(n, 0, None);
        for (key, v) in [("Type", "/Annot"), ("Subtype", "/Widget"), ("FT", "/Sig"), ("F", "132")] {
            set(entries, key, Some(v.into()));
        }
        set(entries, "Rect", Some(corners.0));
        set(entries, "P", Some(reference(ObjRef::new(id.obj_number, id.gen_number))));
        set(entries, "V", signed.clone());
        set(entries, "T", quoted(&name));
        if let Some(k) = shows {
            set(entries, "AP", Some(format!("<</N {k} 0 R>>").into_bytes()));
        }
        set(update.entries(id.obj_number, id.gen_number, Some(page.raw().clone())), "Annots", list_with(page.raw().get("Annots"), n));
        add_to_form(&mut update, pdf, n);
    }
    let (id, top) = (pdf.xref().root_id(), root(pdf));
    let perms = top.get::<Dict<'_>>("Perms");
    if w.permits > 0 || perms.is_some_and(|p| !p.contains_key("DocMDP")) {
        // Rights that Adobe's programs added to the file end with a change to it.
        let certifies = (w.permits > 0).then(|| format!("<</DocMDP {value} 0 R>>").into_bytes());
        set(update.entries(id.obj_number, id.gen_number, Some(top)), "Perms", certifies);
    }

    let entries = update.entries(value, 0, None);
    for (key, v) in [("Type", "/Sig"), ("Filter", "/Adobe.PPKLite"), ("SubFilter", "/ETSI.CAdES.detached")] {
        set(entries, key, Some(v.into()));
    }
    let [y, m, d, hour, minute, second] = parts_of(now);
    let time = format!("D:{y}{m:02}{d:02}{hour:02}{minute:02}{second:02}Z");
    for (key, text) in [("Name", &who.name()), ("Reason", &w.reason), ("Location", &w.place), ("M", &time)] {
        if !text.is_empty() {
            set(entries, key, quoted(text));
        }
    }
    if w.permits > 0 {
        let how = format!("[<</Type/SigRef/TransformMethod/DocMDP/TransformParams<</Type/TransformParams/V/1.2/P {}>>>>]", w.permits.min(3));
        set(entries, "Reference", Some(how.into_bytes()));
    }
    set(entries, "ByteRange", Some(range_blank()));
    set(entries, "Contents", Some(hole(room)));
    let file = update.file().map_err(|e| {
        Error::Unsupported(match e {
            EditError::Damaged => "file: its end is damaged".into(),
            e => format!("file: {e:?}"),
        })
    })?;
    // They count from the start of the file.
    if !before.is_empty() && !file.starts_with(pdf.data().as_ref()) {
        return refused("signing a damaged file that is already signed");
    }
    Ok(file)
}

/// Adds field `n` to the form, and a form to a document without one.
fn add_to_form<'a>(update: &mut Update<'a>, pdf: &'a Pdf, n: u32) {
    let (id, top) = (pdf.xref().root_id(), root(pdf));
    let form = top.get::<Dict<'a>>("AcroForm");
    let fields = list_with(form.as_ref().and_then(|f| f.get("Fields")), n);
    let entries = vec![("SigFlags", Some(b"3".to_vec())), ("Fields", fields)];
    match top.get_ref("AcroForm").filter(|_| form.is_some()) {
        Some(r) => {
            let had = update.entries(r.obj_number, r.gen_number, form);
            entries.into_iter().for_each(|(key, v)| set(had, key, v));
        }
        None => {
            let mut out = vec![];
            put_dict(&mut out, form.as_ref(), &entries, 0);
            set(update.entries(id.obj_number, id.gen_number, Some(top)), "AcroForm", Some(out));
        }
    }
}

/// Adds what a field of this size shows: a thin frame and the lines, as large as they fit.
fn shown(update: &mut Update<'_>, w: f64, h: f64, turned: Rotation, lines: &[String]) -> u32 {
    let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(1).max(1) as f64;
    let rows = lines.len() as f64;
    // Letters of Helvetica are about half as wide as they are high.
    let size = ((h - 6.0) / (rows * 1.2)).min((w - 8.0) / (longest * 0.52)).clamp(2.0, 14.0);
    let mut o = Ops::default();
    o.say("q 0.35 0.45 0.65 RG 0.75 w ");
    o.put(&[0.5, 0.5, w - 1.0, h - 1.0], "re S Q BT 0.1 0.1 0.15 rg /Helv");
    o.put(&[size], "Tf");
    o.put(&[4.0, h / 2.0 + rows * size * 0.6 - size * 0.95], "Td");
    o.put(&[size * 1.2], "TL");
    for l in lines {
        o.say("<");
        put_hex(&mut o.0, &l.chars().map(|c| u8::try_from(c).unwrap_or(b'?')).collect::<Vec<_>>());
        o.say("> Tj T*\n");
    }
    o.say("ET");
    let matrix = match turned {
        Rotation::None => "1 0 0 1 0 0",
        Rotation::Horizontal => "0 1 -1 0 0 0",
        Rotation::Flipped => "-1 0 0 -1 0 0",
        Rotation::FlippedHorizontal => "0 -1 1 0 0 0",
    };
    let mut head = Ops::default();
    head.say("/Type/XObject/Subtype/Form/BBox");
    head.list(&[0.0, 0.0, w, h]);
    head.say(&format!("/Matrix[{matrix}]/Resources<</Font<</Helv<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>>>>>"));
    update.add_stream(head.0, o.0)
}

/// A CMS signature over `data`, which is not inside, in the form that PAdES asks for.
fn seal_over(data: &[u8], who: &Signer) -> Result<Vec<u8>, Error> {
    let c = &who.certs[0];
    let (hash, method): (Hash, &[u8]) = match who.secret.scheme() {
        Scheme::Rsa(h) | Scheme::Pss { hash: h, .. } => (h, b"\x06\x09\x2a\x86\x48\x86\xf7\x0d\x01\x01\x0b\x05\x00"),
        Scheme::Ecdsa(Hash::Sha384) => (Hash::Sha384, b"\x06\x08\x2a\x86\x48\xce\x3d\x04\x03\x03"),
        Scheme::Ecdsa(Hash::Sha512) => (Hash::Sha512, b"\x06\x08\x2a\x86\x48\xce\x3d\x04\x03\x04"),
        Scheme::Ecdsa(h) => (h, b"\x06\x08\x2a\x86\x48\xce\x3d\x04\x03\x02"),
        Scheme::Ed25519 => (Hash::Sha512, b"\x06\x03\x2b\x65\x70"),
    };
    let which = match hash {
        Hash::Sha384 => 2,
        Hash::Sha512 => 3,
        _ => 1,
    };
    let hash_alg = made(SEQUENCE, &[&made(OID, &[b"\x60\x86\x48\x01\x65\x03\x04\x02", &[which]])]);
    // The certificate's digest is signed along, so that no other can take its place.
    let cert_id = made(SEQUENCE, &[&hash_alg, &made(OCTETS, &[&hash.digest(&c.der)])]);
    let certs_said = made(SEQUENCE, &[&made(SEQUENCE, &[&cert_id])]);
    let attribute = |id: &[u8], value: &[u8]| made(SEQUENCE, &[&made(OID, &[ATTRIBUTES, id]), &made(SET, &[value])]);
    let mut told = [
        attribute(&[3], &made(OID, &[ID_DATA])),
        attribute(&[4], &made(OCTETS, &[&hash.digest(data)])),
        attribute(&[16, 2, 47], &certs_said),
    ];
    // DER sorts the members of a set.
    told.sort();
    let told = told.concat();
    let value = who.secret.sign(&made(SET, &[&told]))?;
    let id = made(SEQUENCE, &[&c.issuer, &c.serial_whole]);
    let signer = made(SEQUENCE, &[b"\x02\x01\x01", &id, &hash_alg, &made(0xa0, &[&told]), &made(SEQUENCE, &[method]), &made(OCTETS, &[&value])]);
    let mut certs: Vec<&[u8]> = who.certs.iter().map(|c| &c.der[..]).collect();
    certs.sort();
    let content = made(SEQUENCE, &[&made(OID, &[ID_DATA])]);
    let all = made(SEQUENCE, &[b"\x02\x01\x01", &made(SET, &[&hash_alg]), &content, &made(0xa0, &certs), &made(SET, &[&signer])]);
    Ok(made(SEQUENCE, &[&made(OID, &[ID_SIGNED]), &made(0xa0, &[&all])]))
}
