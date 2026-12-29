//! Signatures as PDFs carry them (CMS, RFC 5652), and the timestamps in them (RFC 3161).
use super::Error;
use super::ber::{INTEGER, Node, OCTETS, OID, SEQUENCE, SET, as_der, need, time_of, top};
use super::cert::{Cert, SHA1, hash_named, scheme_named, weakness};
use super::crypto::Hash;
use std::rc::Rc;

pub const ID_SIGNED: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 7, 2];
pub const ID_DATA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 7, 1];
const ID_STAMP_INFO: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 9, 16, 1, 4];
/// What identifiers of attributes start with.
pub const ATTRIBUTES: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 9];
const ID_REVOCATION: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x2f, 1, 1, 8];

/// Lists of revoked certificates, and answers about single ones, as they came with the file.
#[derive(Default, Clone)]
pub struct Proofs {
    pub lists: Vec<Vec<u8>>,
    pub answers: Vec<Vec<u8>>,
}

/// What a signature holds, read but not checked.
pub struct Envelope {
    /// What kind of thing was signed, and that thing if it is inside.
    kind: Vec<u8>,
    pub content: Option<Vec<u8>>,
    pub certs: Vec<Rc<Cert>>,
    proofs: Proofs,
    /// The signer's part.
    signer: Vec<u8>,
}

/// What checking a signature's own arithmetic says.
#[derive(Default)]
pub struct Finding {
    /// The digest of the signed data is the one that was signed.
    pub intact: bool,
    /// The signature belongs to the certificate's key.
    pub genuine: bool,
    /// The signer's certificate; `None` when the signature does not have it.
    pub signer: Option<Rc<Cert>>,
    /// Why the method proves little today.
    pub weak: String,
    /// When the signer says it was.
    pub said: Option<i64>,
    /// A timestamp's envelope, and what it is over.
    pub stamp: Option<Vec<u8>>,
    pub value: Vec<u8>,
    pub proofs: Proofs,
}

impl Envelope {
    pub fn read(raw: &[u8]) -> Result<Self, Error> {
        let strict = as_der(raw)?;
        let outer = top(&strict)?.kids()?;
        if !need(&outer, 0, OID)?.is_id(ID_SIGNED) {
            return Err(Error::Unsupported("signature that is not CMS".into()));
        }
        let parts = need(&outer, 1, 0xa0)?.kid(0, SEQUENCE)?.kids()?;
        let inner = need(&parts, 2, SEQUENCE)?.kids()?;
        let content = if inner.len() > 1 { Some(need(&inner, 1, 0xa0)?.kid(0, OCTETS)?.body.to_vec()) } else { None };
        let (mut certs, mut proofs) = (vec![], Proofs::default());
        for part in &parts[3..] {
            match part.tag {
                // One that cannot be read may not matter. If it does, its signer is not found.
                0xa0 => certs.extend(part.kids()?.iter().filter_map(|n| Cert::read(n.whole).ok()).map(Rc::new)),
                0xa1 => {
                    for n in part.kids()? {
                        if n.tag == SEQUENCE {
                            proofs.lists.push(n.whole.to_vec());
                        } else if n.tag == 0xa1
                            && let [_, answer] = n.kids()?[..]
                        {
                            proofs.answers.push(answer.whole.to_vec());
                        }
                    }
                }
                _ => {}
            }
        }
        let signers = need(&parts, parts.len() - 1, SET)?.kids()?;
        // PDF allows only one. With more, it would not be clear whose result is shown.
        let [signer] = signers[..] else { return Err(Error::Unsupported(format!("signature by {} signers at once", signers.len()))) };
        Ok(Self { kind: need(&inner, 0, OID)?.body.to_vec(), content, certs, proofs, signer: signer.whole.to_vec() })
    }

    /// Checks the signature over `data`; over what it holds itself when that is `None`.
    pub fn check(&self, data: Option<&[u8]>) -> Result<Finding, Error> {
        let p = top(&self.signer)?.kids()?;
        need(&p, 0, INTEGER)?;
        if p.len() < 5 {
            return Err(Error::Malformed);
        }
        let hash = hash_named(&need(&p, 2, SEQUENCE)?)?;
        let told = Some(p[3]).filter(|n| n.tag == 0xa0);
        let i = if told.is_some() { 4 } else { 3 };
        let by = scheme_named(&need(&p, i, SEQUENCE)?, Some(hash))?;
        let value = need(&p, i + 1, OCTETS)?.body;
        let mut out = Finding {
            signer: self.certs.iter().find(|c| is_signer(&p[1], c)).cloned(),
            value: value.to_vec(),
            proofs: self.proofs.clone(),
            ..Finding::default()
        };
        let signed = data.or(self.content.as_deref()).ok_or(Error::Malformed)?;
        let mut as_set = vec![];
        if let Some(told) = told {
            if !self.read_told(&told, hash, signed, &mut out)? {
                return Ok(out);
            }
            // They are signed as a set, but written with another tag.
            as_set = told.whole.to_vec();
            as_set[0] = SET;
        } else {
            out.intact = true;
        }
        for part in p.iter().skip(i + 2).filter(|n| n.tag == 0xa1) {
            for a in part.kids()? {
                let two = a.kids()?;
                if let Some([16, 2, 14]) = need(&two, 0, OID)?.body.strip_prefix(ATTRIBUTES) {
                    out.stamp = need(&two, 1, SET)?.kids()?.first().map(|v| v.whole.to_vec());
                }
            }
        }
        if let Some(c) = &out.signer {
            out.genuine = c.key.verify(by, if told.is_some() { &as_set } else { signed }, value)?;
            out.weak = if hash == Hash::Sha1 { SHA1.into() } else { weakness(&c.key, by) };
            // Without a digest of its own, a change to the data shows here.
            out.intact &= told.is_some() || out.genuine;
        }
        Ok(out)
    }

    /// Reads the attributes that are signed instead of the data. False when the digest among them is not that of the data.
    fn read_told(&self, told: &Node<'_>, hash: Hash, signed: &[u8], out: &mut Finding) -> Result<bool, Error> {
        let mut kind_said = false;
        for a in told.kids()? {
            let two = a.kids()?;
            let id = need(&two, 0, OID)?.body;
            let values = need(&two, 1, SET)?.kids()?;
            let Some(first) = values.first() else { continue };
            if id == ID_REVOCATION {
                adobe_answers(out, first);
                continue;
            }
            match id.strip_prefix(ATTRIBUTES) {
                Some([3]) => {
                    kind_said = first.body == self.kind;
                    if !kind_said {
                        return Ok(false);
                    }
                }
                Some([4]) => {
                    // A second one could say something else.
                    if values.len() != 1 || out.intact {
                        return Err(Error::Malformed);
                    }
                    out.intact = first.body == hash.digest(signed);
                    if !out.intact {
                        return Ok(false);
                    }
                }
                Some([5]) => out.said = time_of(first).ok(),
                // The certificate that the signer meant, so that nobody can put another with the same key in its place.
                Some([16, 2, which @ (12 | 47)]) => {
                    if let Some(c) = &out.signer
                        && !names_cert(first, *which == 12, c)?
                    {
                        out.signer = None;
                    }
                }
                _ => {}
            }
        }
        if out.intact && !kind_said {
            return Err(Error::Malformed);
        }
        Ok(out.intact)
    }
}

/// Whether `sid`, by issuer and number or by the key's name, means `c`.
fn is_signer(sid: &Node<'_>, c: &Cert) -> bool {
    if sid.tag == 0x80 {
        return !c.key_name.is_empty() && sid.body == c.key_name;
    }
    sid.kids().is_ok_and(|two| two.len() == 2 && two[0].whole == c.issuer && two[1].number() == c.serial)
}

fn names_cert(value: &Node<'_>, old: bool, c: &Cert) -> Result<bool, Error> {
    let parts = value.kid(0, SEQUENCE)?.kid(0, SEQUENCE)?.kids()?;
    let (hash, i) = match parts.first() {
        Some(n) if n.tag == SEQUENCE => (hash_named(n)?, 1),
        _ => (if old { Hash::Sha1 } else { Hash::Sha256 }, 0),
    };
    Ok(need(&parts, i, OCTETS)?.body == hash.digest(&c.der))
}

/// Adobe's own place for what tells whether a certificate was revoked.
fn adobe_answers(out: &mut Finding, value: &Node<'_>) {
    for p in value.kids().unwrap_or_default() {
        let to = match p.tag {
            0xa0 => &mut out.proofs.lists,
            0xa1 => &mut out.proofs.answers,
            _ => continue,
        };
        for list in p.kids().unwrap_or_default() {
            to.extend(list.kids().unwrap_or_default().iter().map(|one| one.whole.to_vec()));
        }
    }
}

/// What a timestamp says: that something existed at a time.
pub struct Stamp {
    pub time: i64,
    pub finding: Finding,
    pub certs: Vec<Rc<Cert>>,
}

impl Stamp {
    /// Reads a timestamp and checks that it is over `data`. The one who made it is still to be checked.
    pub fn read(raw: &[u8], data: &[u8]) -> Result<Self, Error> {
        let e = Envelope::read(raw)?;
        let content = e.content.as_ref().filter(|_| e.kind == ID_STAMP_INFO).ok_or(Error::Malformed)?;
        let parts = top(content)?.kids()?;
        let print = need(&parts, 2, SEQUENCE)?.kids()?;
        let hash = hash_named(&need(&print, 0, SEQUENCE)?)?;
        let mut finding = e.check(None)?;
        finding.intact &= need(&print, 1, OCTETS)?.body == hash.digest(data);
        if hash == Hash::Sha1 {
            finding.weak = SHA1.into();
        }
        Ok(Self { time: time_of(&need(&parts, 4, 0x18)?)?, finding, certs: e.certs })
    }
}
