//! Checking signatures, and signing with a certificate. Only with the feature `signatures`, which adds the code for it to the library.

use crate::navigate::Reader;
use crate::{ffi, Document, Error, Rect};
use std::time::{SystemTime, UNIX_EPOCH};

/// The result for a signature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Verdict {
    /// Every check was made and passed.
    Valid,
    /// No check failed, but at least one could not be made or did not settle it. Don't show such a signature as valid.
    Unsure,
    Invalid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Outcome { Passed, Failed, NotChecked }

/// One thing that was checked, in a sentence for the reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub outcome: Outcome,
    pub text: String,
}

/// What was found out about a signature. Texts that the file does not have are empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature {
    pub verdict: Verdict,
    /// A timestamp for the whole document, and no person's signature.
    pub is_timestamp: bool,
    /// It certifies the document, and says what may still change.
    pub certifies: bool,
    /// The result in a sentence or two for the reader.
    pub summary: String,
    /// The name of its field.
    pub field: String,
    /// Who signed, by the certificate, with the rest that it says, and who issued it.
    pub signer: String,
    pub signer_details: String,
    pub issuer: String,
    pub reason: String,
    pub place: String,
    /// Seconds since 1970, by the signer's own clock.
    pub said_time: Option<u64>,
    /// Seconds since 1970, by a timestamp that was checked.
    pub proven_time: Option<u64>,
    /// How much of the file it covers, in bytes from the start.
    pub covers: u64,
    pub checks: Vec<Check>,
}

/// Whose word counts when a certificate is checked.
#[derive(Debug, Clone, Default)]
pub struct Trust(Vec<u8>);

impl Trust {
    /// Nobody, until some are added.
    pub fn nobody() -> Self { Self::default() }

    /// Those that this computer trusts. Reads the system's store, so keep the result.
    pub fn system() -> Self {
        let mut trust = Self::nobody();
        for cert in rustls_native_certs::load_native_certs().certs { trust.add(&cert); }
        trust
    }

    /// Adds a certificate in DER.
    pub fn add(&mut self, der: &[u8]) { self.0.extend_from_slice(der); }
}

/// What to say in a signature, and where to put it.
#[derive(Debug, Clone, Default)]
pub struct SignOptions {
    /// The signature field to sign; empty for a new one.
    pub field: String,
    pub reason: String,
    pub place: String,
    /// The page of a new field.
    pub page: usize,
    /// Where on the page it shows, in points from the top left corner. `None` signs without showing it.
    pub area: Option<Rect>,
    pub certify: Option<Permits>,
    /// More certificates, as PEM, for when the key's file does not have all of them.
    pub certificates: Vec<u8>,
}

/// What may still change in a document that a signature certifies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Permits { Nothing = 1, FillingIn = 2, FillingInAndNotes = 3 }

/// Why a document was not signed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignError {
    /// With the reason, which goes after "Cannot sign:".
    Refused(String),
    Document(Error),
}

impl std::fmt::Display for SignError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(why) => write!(f, "cannot sign: {why}"),
            Self::Document(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for SignError {}

impl From<Error> for SignError { fn from(e: Error) -> Self { Self::Document(e) } }

fn now() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) }

impl Document {
    /// Checks every signature of the file as it was opened. Nothing is asked over the network, so a signature is [`Verdict::Unsure`] when
    /// the file does not bring proof that its certificate was not revoked.
    pub fn signatures(&self, trust: &Trust) -> Result<Vec<Signature>, Error> {
        let (now, t) = (now(), &trust.0);
        // SAFETY: the document's bytes and those of `trust` are valid for the call and read-only.
        let bytes = self.record(|h, p, n| unsafe { ffi::pdfr_signatures(h, p, n, t.as_ptr(), t.len(), now) })?;
        Reader(&bytes).signatures().ok_or(Error::Internal)
    }

    /// Signs the file as it was opened, by adding to it, and returns the signed file. Signatures it already has stay valid. `key` is a
    /// `.p12` or PEM file with a private key and its certificate, `password` opens it. To sign what was filled in or added since the file
    /// was opened, open what [`Document::save`] returns and sign that.
    pub fn sign(&self, key: &[u8], password: &str, options: &SignOptions) -> Result<Vec<u8>, SignError> {
        let words = [&options.field, &options.reason, &options.place].map(|s| s.replace('\0', "")).join("\0");
        let area: Vec<f64> = options.area.map_or(Vec::new(), |r| [r.x0, r.y0, r.x1, r.y1].map(f64::from).to_vec());
        let (certs, now, permits) = (&options.certificates, now(), options.certify.map_or(0, |p| p as u64));
        let mut refused = false;
        let bytes = self.record(|h, p, n| {
            // SAFETY: every slice is valid for the call and read-only.
            let code = unsafe {
                ffi::pdfr_sign(
                    h, p, n, key.as_ptr(), key.len(), password.as_ptr(), password.len(), certs.as_ptr(), certs.len(),
                    words.as_ptr(), words.len(), options.page as u64, area.as_ptr(), area.len(), permits, now,
                )
            };
            refused = code == REFUSED;
            // SAFETY: as above.
            if refused { unsafe { ffi::pdfr_refusal(h, p, n) } } else { code }
        })?;
        if refused { return Err(SignError::Refused(String::from_utf8_lossy(&bytes).into_owned())); }
        Ok(bytes)
    }
}

/// What `pdfr_sign` answers when it keeps a reason.
const REFUSED: i64 = -10;

impl Reader<'_> {
    /// As `reports_record` in `signlib/signatures.blood` lays them out.
    fn signatures(&mut self) -> Option<Vec<Signature>> {
        self.list(|r| {
            let verdict = *[Verdict::Valid, Verdict::Unsure, Verdict::Invalid].get(r.u8()? as usize)?;
            let time = |v: u64| (v != u64::MAX).then_some(v);
            Some(Signature {
                verdict,
                is_timestamp: r.u8()? != 0,
                certifies: r.u8()? != 0,
                summary: r.string()?,
                field: r.string()?,
                signer: r.string()?,
                signer_details: r.string()?,
                issuer: r.string()?,
                reason: r.string()?,
                place: r.string()?,
                said_time: time(r.u64()?),
                proven_time: time(r.u64()?),
                covers: r.u64()?,
                checks: r.list(|r| {
                    let outcome = *[Outcome::Passed, Outcome::Failed, Outcome::NotChecked].get(r.u8()? as usize)?;
                    Some(Check { outcome, text: r.string()? })
                })?,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    /// A throwaway key and certificate, made by the `openssl` command.
    fn throwaway(name: &str) -> Vec<u8> {
        let out = Command::new("openssl")
            .args(["req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256", "-nodes", "-days", "2", "-keyout", "-", "-subj"])
            .arg(format!("/CN={name}"))
            .output()
            .expect("this test needs the openssl command");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        out.stdout
    }

    #[test]
    fn signs_and_checks() {
        let doc = Document::open(crate::tests::sample()).unwrap();
        assert_eq!(doc.signatures(&Trust::nobody()), Ok(vec![]));
        let options = SignOptions {
            reason: "Größe".into(),
            area: Some(Rect { x0: 10.0, y0: 10.0, x1: 90.0, y1: 40.0 }),
            ..Default::default()
        };
        let one = doc.sign(&throwaway("Asha"), "", &options).unwrap();
        assert!(one.starts_with(&crate::tests::sample()));
        let two = Document::open(one).unwrap().sign(&throwaway("Ben"), "", &SignOptions::default()).unwrap();
        let found = Document::open(two.clone()).unwrap().signatures(&Trust::nobody()).unwrap();
        let brief: Vec<_> = found.iter().map(|s| (s.signer.as_str(), s.reason.as_str(), s.verdict)).collect();
        // Nobody vouches for either, so neither counts as valid.
        assert_eq!(brief, [("Asha", "Größe", Verdict::Unsure), ("Ben", "", Verdict::Unsure)]);
        assert!(found.iter().all(|s| s.checks[0].outcome == Outcome::Passed && s.said_time.is_some() && s.proven_time.is_none()));
        assert_eq!(found[1].covers, two.len() as u64);
        let mut bad = two;
        let at = bad.windows(9).position(|w| w == b"/MediaBox").unwrap();
        bad[at + 1] = b'N';
        if let Ok(d) = Document::open(bad) {
            assert!(d.signatures(&Trust::nobody()).unwrap().iter().all(|s| s.verdict == Verdict::Invalid));
        }
        assert!(matches!(doc.sign(b"nothing", "", &options), Err(SignError::Refused(_))));
    }

    #[test]
    fn the_system_has_certificates() { assert!(!Trust::system().0.is_empty()); }
}
