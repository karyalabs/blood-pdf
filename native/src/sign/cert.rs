//! Certificates (X.509, RFC 5280): who a key belongs to, and who says so.
use super::Error;
use super::ber::{BITS, INTEGER, Node, OCTETS, OID, SEQUENCE, need, time_of, top};
use super::crypto::{Curve, Hash, Key, RsaKey, Scheme};
use std::rc::Rc;

#[derive(Debug)]
pub struct Cert {
    pub der: Vec<u8>,
    /// The part that is signed.
    told: Vec<u8>,
    /// Without zeros in front.
    pub serial: Vec<u8>,
    /// As the certificate has it.
    pub serial_whole: Vec<u8>,
    pub issuer: Vec<u8>,
    subject: Vec<u8>,
    pub from: i64,
    pub until: i64,
    pub key: Key,
    /// The bytes of the key, which some programs digest to name it.
    pub key_bits: Vec<u8>,
    /// How it was signed. One that is not known matters only once someone asks who vouches for it.
    alg: Result<Scheme, Error>,
    signature: Vec<u8>,
    ca: bool,
    /// How many more authorities may come below it.
    room: Option<usize>,
    /// What the key may be used for, highest bit first, unless it does not say.
    pub usage: Option<u8>,
    purposes: Vec<Vec<u8>>,
    pub key_name: Vec<u8>,
    /// It has a condition that is not known here.
    pub strange: bool,
}

const ID_COMMON: &[u8] = &[0x55, 4, 3];
const ID_ORGANIZATION: &[u8] = &[0x55, 4, 10];
const ID_UNIT: &[u8] = &[0x55, 4, 11];
const ID_COUNTRY: &[u8] = &[0x55, 4, 6];

pub const ID_STAMPING: &[u8] = &[0x2b, 6, 1, 5, 5, 7, 3, 8];
pub const ID_STATUS: &[u8] = &[0x2b, 6, 1, 5, 5, 7, 3, 9];

/// What identifiers of RSA start with.
const RSA: &[u8] = b"\x2a\x86\x48\x86\xf7\x0d\x01\x01";
const ID_EC: &[u8] = b"\x2a\x86\x48\xce\x3d\x02\x01";
const ID_ED25519: &[u8] = b"\x2b\x65\x70";

pub fn hash_named(alg: &Node<'_>) -> Result<Hash, Error> {
    let id = alg.kid(0, OID)?.body;
    Ok(match id {
        b"\x2b\x0e\x03\x02\x1a" => Hash::Sha1,
        b"\x60\x86\x48\x01\x65\x03\x04\x02\x01" => Hash::Sha256,
        b"\x60\x86\x48\x01\x65\x03\x04\x02\x02" => Hash::Sha384,
        b"\x60\x86\x48\x01\x65\x03\x04\x02\x03" => Hash::Sha512,
        // Some name the digest by the signature it is for.
        [family @ .., last] if family == RSA && rsa_hash(*last).is_some() => rsa_hash(*last).unwrap_or(Hash::Sha1),
        b"\x2a\x86\x48\x86\xf7\x0d\x02\x05" => return Err(Error::Unsupported("MD5".into())),
        _ => return Err(Error::Unsupported(format!("digest {}", dotted(id)))),
    })
}

fn rsa_hash(last: u8) -> Option<Hash> {
    match last {
        5 => Some(Hash::Sha1),
        11 => Some(Hash::Sha256),
        12 => Some(Hash::Sha384),
        13 => Some(Hash::Sha512),
        _ => None,
    }
}

/// The scheme that `alg` names. Where that is only the kind of key, `hash` is the digest.
pub fn scheme_named(alg: &Node<'_>, hash: Option<Hash>) -> Result<Scheme, Error> {
    let parts = alg.kids()?;
    let id = need(&parts, 0, OID)?.body;
    if let Some(&[last]) = id.strip_prefix(RSA) {
        if let Some(h) = rsa_hash(last).or(hash.filter(|_| last == 1)) {
            return Ok(Scheme::Rsa(h));
        }
        if last == 10 {
            return pss(parts.get(1));
        }
    }
    let ec = match id {
        ID_ED25519 => return Ok(Scheme::Ed25519),
        ID_EC => hash,
        b"\x2a\x86\x48\xce\x3d\x04\x01" => Some(Hash::Sha1),
        b"\x2a\x86\x48\xce\x3d\x04\x03\x02" => Some(Hash::Sha256),
        b"\x2a\x86\x48\xce\x3d\x04\x03\x03" => Some(Hash::Sha384),
        b"\x2a\x86\x48\xce\x3d\x04\x03\x04" => Some(Hash::Sha512),
        _ => None,
    };
    ec.map(Scheme::Ecdsa).ok_or_else(|| Error::Unsupported(format!("signature method {}", dotted(id))))
}

fn pss(how: Option<&Node<'_>>) -> Result<Scheme, Error> {
    let (mut hash, mut mask, mut salt) = (Hash::Sha1, Hash::Sha1, 20);
    if let Some(how) = how {
        for p in need(&[*how], 0, SEQUENCE)?.kids()? {
            match p.tag {
                0xa0 => hash = hash_named(&p.kid(0, SEQUENCE)?)?,
                0xa1 => mask = hash_named(&p.kid(0, SEQUENCE)?.kid(1, SEQUENCE)?)?,
                0xa2 => salt = p.kid(0, INTEGER)?.small()?,
                0xa3 if p.kid(0, INTEGER)?.small()? == 1 => {}
                _ => return Err(Error::Malformed),
            }
        }
    }
    if salt > 512 { Err(Error::Malformed) } else { Ok(Scheme::Pss { hash, mask, salt }) }
}

/// An identifier as people write it.
pub fn dotted(id: &[u8]) -> String {
    let (mut out, mut v) = (String::new(), 0u64);
    for b in id {
        if v > 0xffff_ffff_ffff {
            return "unknown".into();
        }
        v = (v << 7) | u64::from(b & 127);
        if *b >= 128 {
            continue;
        }
        if out.is_empty() {
            let first = (v / 40).min(2);
            out = format!("{first}.{}", v - first * 40);
        } else {
            out += &format!(".{v}");
        }
        v = 0;
    }
    out
}

fn key_of(n: &Node<'_>) -> Result<Key, Error> {
    let parts = n.kids()?;
    let alg = need(&parts, 0, SEQUENCE)?.kids()?;
    let id = need(&alg, 0, OID)?;
    let body = need(&parts, 1, BITS)?.bits()?;
    // The same numbers serve keys that are only for PSS.
    if let Some([1 | 10]) = id.body.strip_prefix(RSA) {
        let two = top(body)?.kids()?;
        return Ok(Key::Rsa(RsaKey { n: need(&two, 0, INTEGER)?.number().to_vec(), e: need(&two, 1, INTEGER)?.number().to_vec() }));
    }
    if id.body == ID_EC {
        let curve = alg.get(1).ok_or(Error::Malformed)?.body;
        return Ok(Curve::named(curve).map_or_else(|| Key::Other(format!("elliptic curve {}", dotted(curve))), |c| Key::Ec(c, body.to_vec())));
    }
    Ok(match <[u8; 32]>::try_from(body) {
        Ok(k) if id.body == ID_ED25519 => Key::Ed25519(k),
        _ => Key::Other(format!("key {}", dotted(id.body))),
    })
}

/// Why a signature made this way proves little today; empty when it is sound.
pub fn weakness(key: &Key, by: Scheme) -> String {
    if matches!(by, Scheme::Rsa(Hash::Sha1) | Scheme::Pss { hash: Hash::Sha1, .. } | Scheme::Ecdsa(Hash::Sha1)) {
        return SHA1.into();
    }
    match key {
        Key::Rsa(k) if k.bits() < 2000 => format!("an RSA key of only {} bits", k.bits()),
        _ => String::new(),
    }
}

pub const SHA1: &str = "SHA-1, which can be forged";

impl Cert {
    pub fn read(der: &[u8]) -> Result<Self, Error> {
        let outer = top(der)?;
        let all = outer.kids()?;
        let told = need(&all, 0, SEQUENCE)?;
        let t = told.kids()?;
        let i = usize::from(t.first().is_some_and(|n| n.tag == 0xa0));
        // The method stands inside and outside. If they differ, someone changed the one outside.
        let alg = need(&all, 1, SEQUENCE)?;
        let times = need(&t, i + 3, SEQUENCE)?.kids()?;
        if need(&t, i + 1, SEQUENCE)?.whole != alg.whole || times.len() != 2 {
            return Err(Error::Malformed);
        }
        let spki = need(&t, i + 5, SEQUENCE)?;
        let serial = need(&t, i, INTEGER)?;
        let mut c = Self {
            der: outer.whole.to_vec(),
            told: told.whole.to_vec(),
            serial: serial.number().to_vec(),
            serial_whole: serial.whole.to_vec(),
            issuer: need(&t, i + 2, SEQUENCE)?.whole.to_vec(),
            subject: need(&t, i + 4, SEQUENCE)?.whole.to_vec(),
            from: time_of(&times[0])?,
            until: time_of(&times[1])?,
            key: key_of(&spki)?,
            key_bits: spki.kid(1, BITS)?.bits()?.to_vec(),
            alg: scheme_named(&alg, None),
            signature: need(&all, 2, BITS)?.bits()?.to_vec(),
            ca: false,
            room: None,
            usage: None,
            purposes: vec![],
            key_name: vec![],
            strange: false,
        };
        for more in t.iter().skip(i + 6).filter(|n| n.tag == 0xa3) {
            for e in more.kid(0, SEQUENCE)?.kids()? {
                c.extension(&e)?;
            }
        }
        Ok(c)
    }

    fn extension(&mut self, e: &Node<'_>) -> Result<(), Error> {
        let parts = e.kids()?;
        let id = need(&parts, 0, OID)?.body;
        let is_true = |n: &Node<'_>| n.tag == 1 && n.body.first().is_some_and(|&b| b != 0);
        let v = need(&parts, parts.len() - 1, OCTETS)?.body;
        match id {
            [0x55, 0x1d, 14] => self.key_name = top(v)?.body.to_vec(),
            [0x55, 0x1d, 15] => {
                let n = need(&[top(v)?], 0, BITS)?;
                self.usage = Some(n.body.split_first().ok_or(Error::Malformed)?.1.first().copied().unwrap_or(0));
            }
            [0x55, 0x1d, 19] => {
                let list = top(v)?.kids()?;
                self.ca = list.first().is_some_and(is_true);
                for n in list.iter().filter(|n| n.tag == INTEGER) {
                    self.room = Some(n.small()?);
                }
            }
            [0x55, 0x1d, 37] => self.purposes.extend(top(v)?.kids()?.iter().map(|n| n.body.to_vec())),
            // Limits on names, which are not checked here, count even when they are not marked as critical.
            [0x55, 0x1d, 30] => self.strange = true,
            // Other names, where revocations are listed, and policies: nothing here depends on them.
            [0x55, 0x1d, 17 | 18 | 31 | 32 | 35] => {}
            _ => self.strange |= parts.len() == 3 && is_true(&parts[1]),
        }
        Ok(())
    }

    pub fn holder(&self) -> String { name_text(&self.subject) }

    pub fn issued_by(&self) -> String { name_text(&self.issuer) }

    /// Name, unit, organization and country, as far as the certificate has them.
    pub fn about(&self) -> String {
        let parts = [ID_COMMON, ID_UNIT, ID_ORGANIZATION, ID_COUNTRY].map(|id| name_part(&self.subject, id));
        parts.into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ")
    }

    /// Whether its name says that it issued itself.
    pub fn is_own(&self) -> bool { self.issuer == self.subject }

    pub fn serves(&self, purpose: &[u8]) -> bool { self.purposes.iter().any(|p| p == purpose) }

    /// Whether a certificate that names its purposes names one that fits.
    pub fn is_for_documents(&self) -> bool {
        // Anything, mail, documents, a person's sign-in, and what Adobe and Microsoft call documents.
        let fit: [&[u8]; 6] = [
            b"\x55\x1d\x25\x00",
            b"\x2b\x06\x01\x05\x05\x07\x03\x04",
            b"\x2b\x06\x01\x05\x05\x07\x03\x24",
            b"\x2b\x06\x01\x05\x05\x07\x03\x02",
            b"\x2a\x86\x48\x86\xf7\x2f\x01\x01\x05",
            b"\x2b\x06\x01\x04\x01\x82\x37\x0a\x03\x0c",
        ];
        self.purposes.is_empty() || fit.iter().any(|p| self.serves(p))
    }

    /// Whether the key may sign documents.
    pub fn may_sign(&self) -> bool { self.usage.is_none_or(|u| u & 0xc0 != 0) }

    /// Whether `by`'s key signed it.
    pub fn signed_by(&self, by: &Self) -> Result<bool, Error> { by.key.verify(self.alg.clone()?, &self.told, &self.signature) }
}

/// The text of the last part of a name with this identifier.
fn name_part(name: &[u8], id: &[u8]) -> String {
    let mut out = String::new();
    for set in top(name).and_then(|n| n.kids()).unwrap_or_default() {
        for two in set.kids().unwrap_or_default().iter().filter_map(|p| p.kids().ok()) {
            if let [kind, said] = two[..]
                && kind.is_id(id)
            {
                out = text_of(said.tag, said.body);
            }
        }
    }
    out
}

fn text_of(tag: u8, b: &[u8]) -> String {
    if tag == 0x1e {
        return clean(&b.chunks_exact(2).filter_map(|p| char::from_u32(u32::from(p[0]) << 8 | u32::from(p[1]))).collect::<String>());
    }
    match std::str::from_utf8(b) {
        Ok(s) => clean(s),
        Err(_) => clean(&b.iter().map(|&c| char::from(c)).collect::<String>()),
    }
}

/// `s` on one line. Names come from the file, and must not be able to look like something this program says.
pub fn clean(s: &str) -> String {
    // Control characters, and those that turn the direction of text around or do not show.
    let hidden = |c| {
        matches!(c, '\0'..=' ' | '\u{7f}'..='\u{9f}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    s.replace(hidden, " ").trim().to_owned()
}

fn name_text(name: &[u8]) -> String {
    let parts = [ID_COMMON, ID_ORGANIZATION, ID_UNIT].map(|id| name_part(name, id));
    parts.into_iter().find(|t| !t.is_empty()).unwrap_or_else(|| "someone without a name".into())
}

/// The way from a certificate up to one that is trusted.
pub struct Chain {
    /// The certificate, those above it, and the trusted one last if the way was found. Otherwise the longest way.
    pub path: Vec<Rc<Cert>>,
    pub trusted: bool,
    /// Why it was not found; empty when nobody who is trusted is at its end.
    pub trouble: String,
    steps: usize,
}

const MAX_STEPS: usize = 200;

impl Chain {
    /// Looks for the way in `pool` and `roots`; the latter are trusted.
    pub fn new(c: &Rc<Cert>, pool: &[Rc<Cert>], roots: &[Rc<Cert>]) -> Self {
        let mut out = Self { path: vec![], trusted: false, trouble: String::new(), steps: 0 };
        out.climb(&mut vec![c.clone()], pool, roots);
        out
    }

    fn climb(&mut self, path: &mut Vec<Rc<Cert>>, pool: &[Rc<Cert>], roots: &[Rc<Cert>]) {
        if path.len() > self.path.len() {
            self.path.clone_from(path);
        }
        let c = path[path.len() - 1].clone();
        if roots.iter().any(|r| r.der == c.der) {
            self.trusted = true;
            self.path.clone_from(path);
            return;
        }
        if c.is_own() || path.len() > 8 {
            return;
        }
        for above in roots.iter().chain(pool) {
            if above.subject != c.issuer || path.iter().any(|p| p.der == above.der) {
                continue;
            }
            self.steps += 1;
            if self.steps > MAX_STEPS {
                return;
            }
            match c.signed_by(above) {
                Ok(true) => {}
                Err(Error::Unsupported(what)) => {
                    self.trouble = format!("its certificates use {what}, which cannot be checked here");
                    continue;
                }
                _ => continue,
            }
            // Between it and the first one are `path.len() - 1` other authorities.
            if !above.ca || above.usage.is_some_and(|u| u & 4 == 0) || above.room.is_some_and(|n| n + 1 < path.len()) {
                self.trouble = format!("{} may not issue certificates like this one", above.holder());
                continue;
            }
            path.push(above.clone());
            self.climb(path, pool, roots);
            if self.trusted {
                return;
            }
            path.pop();
        }
    }

    pub fn all_good(&self, at: i64) -> bool { self.expired(at).is_none() && self.path.iter().all(|c| !c.strange) }

    /// The first that was not good at that time.
    pub fn expired(&self, at: i64) -> Option<&Cert> { self.path.iter().map(|c| &**c).find(|c| c.from > at || c.until < at) }

    /// Why what the certificates were signed with proves little. The trusted one's own signature proves nothing, so it does not count.
    pub fn weakness(&self) -> String {
        let each = self.path.windows(2).map(|two| match &two[0].alg {
            Ok(by) => weakness(&two[1].key, *by),
            Err(_) => "a method that is not known here".into(),
        });
        each.into_iter().find(|w| !w.is_empty()).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn names_cannot_pass_for_something_else() { assert_eq!(super::clean("Asha\u{202e}\n\u{200b}: valid"), "Asha   : valid"); }
}
