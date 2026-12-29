//! Checking digital signatures, and signing with a certificate, as `sign/` does in Blood: the same checks in the same words. Nothing here
//! asks the system or the network for anything but random numbers: the caller says whom to trust and what time it is.
mod ber;
mod cert;
mod check;
mod cms;
mod crypto;
mod found;
mod keys;
mod make;
mod revoke;

pub use ber::time_text;
pub use check::check;
pub use keys::Signer;
pub use make::{Wish, sign};
use std::rc::Rc;

/// What is wrong with a signature, a certificate or a key, or why a file was not signed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The data ends early or does not make sense.
    Malformed,
    /// Sound, but something that is not known or not allowed here.
    Unsupported(String),
    /// The password does not open the key, or the key needs one.
    Password,
}

impl Error {
    fn why(&self) -> &str {
        match self {
            Self::Malformed => "a form that makes no sense",
            Self::Unsupported(what) => what,
            Self::Password => "a password",
        }
    }

    /// Why a file was not signed, which goes after "Cannot sign:".
    pub fn refusal(&self) -> &str {
        match self {
            Self::Malformed => "the certificate file is damaged, or not one",
            Self::Password => "the certificate file needs its password",
            Self::Unsupported(what) => what,
        }
    }
}

/// The result for a signature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Every check was made and passed.
    Valid,
    /// No check failed, but at least one could not be made or did not settle it. Don't show such a signature as valid.
    Unsure,
    Invalid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Passed,
    Failed,
    Unknown,
}

/// What a check is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject {
    /// Whether the signed part is as it was.
    Document,
    /// What was added after.
    Later,
    /// Whether the method is still good.
    Method,
    /// Who signed, and whether someone trusted vouches for that.
    Signer,
    /// When.
    Time,
    /// Whether the certificate was taken back.
    Revocation,
}

impl Subject {
    const ALL: [Self; 6] = [Self::Document, Self::Later, Self::Method, Self::Signer, Self::Time, Self::Revocation];
}

/// One thing that was checked, in a sentence for the reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub subject: Subject,
    pub outcome: Outcome,
    pub text: String,
}

/// What was found out about a signature. Texts that the file does not have are empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// The field's name.
    pub field: String,
    pub verdict: Verdict,
    /// The result in a sentence or two for the reader.
    pub summary: String,
    /// Who signed, by the certificate, with the rest that it says, and who issued it.
    pub signer: String,
    pub signer_details: String,
    pub issuer: String,
    /// What the signer wrote.
    pub reason: String,
    pub place: String,
    /// Seconds since 1970: by the signer's clock, and by a timestamp that was checked.
    pub said_time: Option<i64>,
    pub proven_time: Option<i64>,
    /// A timestamp for the whole document, and no person's signature.
    pub is_timestamp: bool,
    /// It certifies the document, and says what may still change.
    pub certifies: bool,
    /// How much of the file it covers, in bytes from the start.
    pub covers: u64,
    pub checks: Vec<Check>,
}

/// Whom to trust, and the time now.
pub struct Trust {
    roots: Vec<Rc<cert::Cert>>,
    now: i64,
}

/// Reports as bytes, laid out as `reports_record` in `signlib/signatures.blood` says, for `rust/src/sign.rs` to read.
pub fn record(all: &[Report]) -> Vec<u8> {
    let mut out = (all.len() as u32).to_le_bytes().to_vec();
    let text = |out: &mut Vec<u8>, s: &str| {
        out.extend((s.len() as u32).to_le_bytes());
        out.extend(s.as_bytes());
    };
    for r in all {
        out.extend([r.verdict as u8, r.is_timestamp.into(), r.certifies.into()]);
        for s in [&r.summary, &r.field, &r.signer, &r.signer_details, &r.issuer, &r.reason, &r.place] {
            text(&mut out, s);
        }
        for t in [r.said_time, r.proven_time] {
            out.extend(t.and_then(|t| u64::try_from(t).ok()).unwrap_or(u64::MAX).to_le_bytes());
        }
        out.extend(r.covers.to_le_bytes());
        out.extend((r.checks.len() as u32).to_le_bytes());
        for c in &r.checks {
            out.push(c.outcome as u8);
            text(&mut out, &c.text);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigate::Reader;

    #[test]
    fn records_are_read_as_the_rust_crate_does() {
        let checks = vec![Check { subject: Subject::Later, outcome: Outcome::Unknown, text: "Größe".into() }];
        let texts = ["summary", "field", "signer", "details", "issuer", "reason", "place"].map(String::from);
        let [summary, field, signer, signer_details, issuer, reason, place] = texts.clone();
        let times = (Some(7), None);
        let r = Report {
            field, verdict: Verdict::Unsure, summary, signer, signer_details, issuer, reason, place, said_time: times.0, proven_time: times.1,
            is_timestamp: false, certifies: true, covers: 9, checks,
        };
        let bytes = record(&[r]);
        let mut left = Reader(&bytes);
        let all = left.list(|r| {
            assert_eq!([r.u8()?, r.u8()?, r.u8()?], [1, 0, 1]);
            assert_eq!([(); 7].map(|()| r.string().unwrap()), texts);
            assert_eq!([r.u64()?, r.u64()?, r.u64()?], [7, u64::MAX, 9]);
            r.list(|r| Some((r.u8()?, r.string()?)))
        });
        assert_eq!(all, Some(vec![vec![(2, "Größe".into())]]));
        assert!(left.0.is_empty());
    }
}
