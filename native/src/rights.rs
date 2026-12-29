//! What a document's author allows, and passwords for new files.
use crate::attached::attachments;
use crate::copier::{is_locked, lock_of, lock_text};
use crate::file::{EditError, file_id, name, number, put_hex};
use crate::newfile::NewFile;
use crate::seal::{Seal, random};
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::crypto::{Decryptor, aes::AES256Cipher, hash_rev56};

const PRINT: u32 = 4;
const CHANGE: u32 = 8;
const COPY: u32 = 16;
const ANNOTATE: u32 = 32;
const FILL_IN: u32 = 256;
const ASSEMBLE: u32 = 1024;
const PRINT_WELL: u32 = 2048;
const ALL: u32 = PRINT | CHANGE | COPY | ANNOTATE | FILL_IN | ASSEMBLE | PRINT_WELL;

/// What the reader may do, by the password the document was opened with: 4 print, 8 change, 16 copy, 32 comment, 256 fill in, 1024 put pages in
/// another order, 2048 print so well that the paper is as good as the file. All bits are set when the document has no password or was
/// opened with its owner's. Nothing here holds anyone to it.
pub fn permissions(pdf: &Pdf) -> u32 {
    let Some(lock) = lock_of(pdf) else { return u32::MAX };
    let mut rights = number(&lock, "P").unwrap_or(0.0) as i64 as u32;
    let mut known = PRINT | CHANGE | COPY | ANNOTATE;
    // The first kind of encryption has one bit for what others tell apart.
    if number(&lock, "R").unwrap_or(0.0) < 3.0 {
        for (one, more) in [(PRINT, PRINT_WELL), (ANNOTATE, FILL_IN), (CHANGE, ASSEMBLE)] {
            rights = if rights & one != 0 { rights | more } else { rights & !more };
        }
    } else {
        known = ALL;
    }
    let id = pdf.xref().trailer().and_then(|t| file_id(&t)).unwrap_or_default();
    if rights & known == known || Decryptor::is_owner(&lock, &id, pdf.xref().password()) { u32::MAX } else { rights }
}

/// The document without encryption, for a program that prints: printing systems open no encrypted ones. Ask [`permissions`] first, and do not
/// keep the copy.
pub fn print_copy(pdf: &Pdf) -> Result<Vec<u8>, EditError> {
    if pdf.xref().decryptor().is_none() {
        return Ok(pdf.data().as_ref().to_vec());
    }
    let new = NewFile::new().all(pdf).unlock();
    // Attachments that stay locked are not for the printer.
    let locked = if is_locked(pdf) { attachments(pdf).len() } else { 0 };
    (0..locked).fold(new, |n, i| n.without_attachment(pdf, i)).save()
}

/// Encryption, its dictionary, and the first half of the file's identifier when it goes into the key.
pub type Lock = (Seal, Vec<u8>, Option<Vec<u8>>);

/// The encryption that `pdf` has.
pub fn same(pdf: &Pdf) -> Result<Option<Lock>, EditError> {
    let (Some(lock), Some(with)) = (lock_of(pdf), pdf.xref().decryptor()) else { return Ok(None) };
    if name(&lock, "Filter") != b"Standard" {
        return Err(EditError::Damaged);
    }
    let id = pdf.xref().trailer().and_then(|t| file_id(&t));
    Ok(Some((Seal::new(with.clone()).ok_or(EditError::NoRandom)?, lock_text(pdf, &lock), id)))
}

/// New encryption: AES with a key of 256 bits, as PDF 2.0 has it (revision 6).
pub fn fresh(user: &str, owner: &str, rights: u32) -> Result<Lock, EditError> {
    let random = random().ok_or(EditError::NoRandom)?;
    let short = |s: &str| s.as_bytes()[..s.len().min(127)].to_vec();
    let (user, owner) = (short(user), short(if owner.is_empty() { user } else { owner }));
    let key = &random[..32];
    let cbc = |key: &[u8], data: &[u8]| {
        let mut out = AES256Cipher::new(key).expect("a key of 32 bytes").encrypt_cbc(data, &[0; 16]);
        out.truncate(data.len());
        out
    };
    let hash = |password: &[u8], salt: &[u8], more: &[u8]| hash_rev56(password, salt, more, 6).map_err(|_| EditError::Damaged);
    // Hashes with salts of eight bytes each, one to check the password and one to hide the key with.
    let u = [&hash(&user, &random[32..40], &[])?[..], &random[32..48]].concat();
    let ue = cbc(&hash(&user, &random[40..48], &[])?, key);
    let o = [&hash(&owner, &random[48..56], &u)?[..], &random[48..64]].concat();
    let oe = cbc(&hash(&owner, &random[56..64], &u)?, key);
    // Reserved bits are ones, and so is the one for screen readers.
    let bits = (rights & ALL) | 0xffff_f0c0 | 512;
    let check = [&bits.to_le_bytes()[..], &[255; 4], b"Tadb", &random[64..68]].concat();
    let mut out = format!(
        "<</Filter/Standard/V 5/R 6/Length 256/P {}/CF<</StdCF<</CFM/AESV3/AuthEvent/DocOpen/Length 32>>>>/StmF/StdCF/StrF/StdCF",
        bits as i32
    )
    .into_bytes();
    for (name, value) in [("U", u), ("UE", ue), ("O", o), ("OE", oe), ("Perms", cbc(key, &check))] {
        out.extend(format!("/{name}<").as_bytes());
        put_hex(&mut out, &value);
        out.push(b'>');
    }
    out.extend(b">>");
    Ok((Seal::new(Decryptor::aes256(key)).ok_or(EditError::NoRandom)?, out, None))
}
