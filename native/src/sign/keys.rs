//! Reads the key and certificates to sign with: a `.p12` or `.pfx` file, or PEM with a key in any of the usual forms.
use super::Error;
use super::ber::{INTEGER, Node, OCTETS, OID, SEQUENCE, as_der, need, top};
use super::cert::{Cert, clean, dotted};
use super::cms::ID_DATA;
use super::crypto::{Cipher, Curve, Key, RsaKey, Secret, new_key, old_key, open};
use std::rc::Rc;

/// Someone who can sign: a key, its certificate, and those that vouch for it.
pub struct Signer {
    pub(super) secret: Secret,
    /// The signer's own first.
    pub(super) certs: Vec<Rc<Cert>>,
}

/// Enough for any file, and few enough not to hang.
const MAX_ROUNDS: usize = 10_000_000;

/// What identifiers of RSA, of passwords and of the old ciphers start with.
const PKCS5: &[u8] = b"\x2a\x86\x48\x86\xf7\x0d\x01\x05";
const PKCS12: &[u8] = b"\x2a\x86\x48\x86\xf7\x0d\x01\x0c\x01";

#[derive(Default)]
struct Found {
    secrets: Vec<Secret>,
    certs: Vec<Rc<Cert>>,
}

impl Signer {
    /// Reads a file that has the key and its certificate. `password` may be empty. `more` may hold certificates that are not in the file,
    /// as PEM.
    pub fn open(file: &[u8], more: &[u8], password: &str) -> Result<Self, Error> {
        let mut found = Found::default();
        let parts = pem_parts(file);
        for (kind, body) in &parts {
            found.take(kind, body, password)?;
        }
        if parts.is_empty() {
            let strict = as_der(file)?;
            let all = top(&strict)?;
            let list = all.kids()?;
            if need(&list, 0, INTEGER)?.small() == Ok(3) && list.get(1).is_some_and(|n| n.tag == SEQUENCE) {
                found.read_p12(&list[1], password)?;
            } else {
                found.secrets.push(secret_of(&all)?);
            }
        }
        for (_, body) in pem_parts(more).iter().filter(|p| p.0 == "CERTIFICATE") {
            found.certs.push(Rc::new(Cert::read(body)?));
        }
        let secret = found.secrets.pop().ok_or_else(|| Error::Unsupported("file without a private key".into()))?;
        // The certificate is the one whose key fits: what the secret signs, it verifies.
        let i = found.certs.iter().position(|c| fits(&secret, c));
        let own = found.certs.remove(i.ok_or_else(|| Error::Unsupported("file without the certificate of its key".into()))?);
        found.certs.retain(|c| c.der != own.der);
        found.certs.insert(0, own);
        Ok(Self { secret, certs: found.certs })
    }

    /// Whose certificate it is.
    pub fn name(&self) -> String { self.certs[0].holder() }

    pub fn issuer(&self) -> String { self.certs[0].issued_by() }

    /// When the certificate runs out, in seconds since 1970.
    pub fn until(&self) -> i64 { self.certs[0].until }
}

fn fits(secret: &Secret, c: &Cert) -> bool {
    if let Secret::Rsa(_, public) = secret {
        return matches!(&c.key, Key::Rsa(k) if k == public);
    }
    let sample = b"Does this key fit?";
    secret.sign(sample).and_then(|signature| c.key.verify(secret.scheme(), sample, &signature)) == Ok(true)
}

/// The parts of a PEM file, each with what it says it is.
pub fn pem_parts(mut s: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut out = vec![];
    let mut upto = |what: &[u8]| {
        let at = s.windows(what.len()).position(|w| w == what)?;
        let (before, after) = s.split_at(at);
        s = &after[what.len()..];
        Some(before)
    };
    while upto(b"-----BEGIN ").is_some() {
        let Some(kind) = upto(b"-----") else { break };
        let Some(body) = upto(b"-----END ") else { break };
        out.push((clean(&String::from_utf8_lossy(kind)), base64(body)));
    }
    out
}

/// The bytes in base64 text. Skips what does not belong there.
fn base64(s: &[u8]) -> Vec<u8> {
    let (mut out, mut held, mut count) = (vec![], 0u32, 0);
    for &c in s {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        held = (held << 6) | u32::from(v);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((held >> count) as u8);
        }
    }
    out
}

impl Found {
    fn take(&mut self, kind: &str, body: &[u8], password: &str) -> Result<(), Error> {
        match kind {
            "CERTIFICATE" => self.certs.push(Rc::new(Cert::read(body)?)),
            "PRIVATE KEY" | "RSA PRIVATE KEY" | "EC PRIVATE KEY" => {
                // The oldest form has its password in lines of text above the key.
                let odd = |_| Error::Unsupported("private key of this kind, or in the oldest form with a password".into());
                self.secrets.push(top(body).and_then(|n| secret_of(&n)).map_err(odd)?);
            }
            "ENCRYPTED PRIVATE KEY" => self.secrets.push(secret_of(&top(&open_key(&top(body)?, password)?)?)?),
            _ => {}
        }
        Ok(())
    }

    /// The keys and certificates of a PKCS #12 file (RFC 7292).
    fn read_p12(&mut self, safe: &Node<'_>, password: &str) -> Result<(), Error> {
        let outer = safe.kids()?;
        if !need(&outer, 0, OID)?.is_id(ID_DATA) {
            return Err(Error::Unsupported("key file that is signed itself".into()));
        }
        let safe = as_der(need(&outer, 1, 0xa0)?.kid(0, OCTETS)?.body)?;
        for part in top(&safe)?.kids()? {
            let two = part.kids()?;
            let inner = need(&two, 1, 0xa0)?;
            let bags = if need(&two, 0, OID)?.is_id(ID_DATA) {
                inner.kid(0, OCTETS)?.body.to_vec()
            } else {
                let sealed = inner.kid(0, SEQUENCE)?.kid(1, SEQUENCE)?.kids()?;
                // The content is tagged in place, and may be in pieces.
                let data = match sealed.last() {
                    Some(last) if last.tag == 0xa0 => last.kids()?.iter().flat_map(|n| n.body).copied().collect(),
                    _ => need(&sealed, 2, 0x80)?.body.to_vec(),
                };
                open_sealed(&need(&sealed, 1, SEQUENCE)?, &data, password)?
            };
            self.read_bags(&bags, password, 0)?;
        }
        Ok(())
    }

    fn read_bags(&mut self, raw: &[u8], password: &str, depth: usize) -> Result<(), Error> {
        if depth > 8 {
            return Err(Error::Malformed);
        }
        let strict = as_der(raw)?;
        for bag in top(&strict)?.kids()? {
            let p = bag.kids()?;
            let value = need(&p, 1, 0xa0)?.kid(0, SEQUENCE)?;
            match need(&p, 0, OID)?.body {
                [.., 1] => self.secrets.push(secret_of(&value)?),
                [.., 2] => self.secrets.push(secret_of(&top(&open_key(&value, password)?)?)?),
                [.., 3] => self.certs.push(Rc::new(Cert::read(value.kid(1, 0xa0)?.kid(0, OCTETS)?.body)?)),
                [.., 6] => self.read_bags(value.whole, password, depth + 1)?,
                _ => {}
            }
        }
        Ok(())
    }
}

/// A key in PKCS #8, PKCS #1 or SEC 1.
fn secret_of(n: &Node<'_>) -> Result<Secret, Error> {
    let p = n.kids()?;
    need(&p, 0, INTEGER)?;
    if p.len() >= 6 && p[1].tag == INTEGER {
        let part = |i| need(&p, i, INTEGER).map(|n| n.number());
        return Secret::rsa(RsaKey { n: part(1)?.to_vec(), e: part(2)?.to_vec() }, part(3)?, [part(4)?, part(5)?]);
    }
    if p.get(1).is_some_and(|n| n.tag == OCTETS) {
        let curve = p.iter().find(|n| n.tag == 0xa0).ok_or(Error::Malformed)?;
        return ec_secret(&curve.kid(0, OID)?, p[1].body);
    }
    let alg = need(&p, 1, SEQUENCE)?.kids()?;
    let id = need(&alg, 0, OID)?;
    let inner = top(need(&p, 2, OCTETS)?.body)?;
    if id.is_id(b"\x2a\x86\x48\x86\xf7\x0d\x01\x01\x01") && need(&inner.kids()?, 1, INTEGER).is_ok() {
        return secret_of(&inner);
    }
    if id.is_id(b"\x2a\x86\x48\xce\x3d\x02\x01") {
        return ec_secret(&need(&alg, 1, OID)?, inner.kid(1, OCTETS)?.body);
    }
    let seed = Some(inner.body).filter(|_| id.is_id(b"\x2b\x65\x70"));
    seed.and_then(Secret::ed25519).ok_or_else(|| Error::Unsupported(format!("private key {}", dotted(id.body))))
}

fn ec_secret(id: &Node<'_>, d: &[u8]) -> Result<Secret, Error> {
    Secret::ec(Curve::named(id.body).ok_or_else(|| Error::Unsupported(format!("elliptic curve {}", dotted(id.body))))?, d)
}

/// The key in a PKCS #8 file with a password.
fn open_key(n: &Node<'_>, password: &str) -> Result<Vec<u8>, Error> { open_sealed(&n.kid(0, SEQUENCE)?, n.kid(1, OCTETS)?.body, password) }

/// Opens what the method `alg` keeps under a password.
fn open_sealed(alg: &Node<'_>, data: &[u8], password: &str) -> Result<Vec<u8>, Error> {
    let odd = |what: &str, id: &[u8]| Error::Unsupported(format!("{what} {}", dotted(id)));
    let id = alg.kid(0, OID)?.body;
    let params = alg.kid(1, SEQUENCE)?.kids()?;
    let opened = if let Some(&[method]) = id.strip_prefix(PKCS12) {
        let (salt, rounds) = salt_and_rounds(&params)?;
        let (cipher, size) = match method {
            3 => (Cipher::TripleDes, 24),
            5 => (Cipher::Rc2(128), 16),
            6 => (Cipher::Rc2(40), 5),
            _ => return Err(odd("password method", id)),
        };
        open(cipher, &old_key(password, salt, rounds, 1, size), &old_key(password, salt, rounds, 2, 8), data)
    } else if id.strip_prefix(PKCS5) == Some(&[13]) {
        let how = need(&params, 0, SEQUENCE)?;
        let method = how.kid(0, OID)?.body;
        if method.strip_prefix(PKCS5) != Some(&[12]) {
            return Err(odd("password method", method));
        }
        let made_with = how.kid(1, SEQUENCE)?.kids()?;
        let (salt, rounds) = salt_and_rounds(&made_with)?;
        let hash = made_with.iter().find(|n| n.tag == SEQUENCE).map_or(Ok(7), |n| n.kid(0, OID).map(|h| h.body.last().copied().unwrap_or(0)))?;
        let cipher = need(&params, 1, SEQUENCE)?;
        let name = cipher.kid(0, OID)?.body;
        let (kind, size) = match name {
            b"\x60\x86\x48\x01\x65\x03\x04\x01\x02" => (Cipher::Aes, 16),
            b"\x60\x86\x48\x01\x65\x03\x04\x01\x2a" => (Cipher::Aes, 32),
            b"\x2a\x86\x48\x86\xf7\x0d\x03\x07" => (Cipher::TripleDes, 24),
            _ => return Err(odd("cipher", name)),
        };
        let key = new_key(password, salt, rounds as u32, hash, size).ok_or_else(|| Error::Unsupported("password method".into()))?;
        open(kind, &key, cipher.kid(1, OCTETS)?.body, data)
    } else {
        return Err(odd("password method", id));
    };
    // One wrong password in 256 leaves padding that looks right, but not data that does.
    opened.filter(|out| top(out).is_ok()).ok_or(Error::Password)
}

fn salt_and_rounds<'a>(params: &[Node<'a>]) -> Result<(&'a [u8], usize), Error> {
    let rounds = need(params, 1, INTEGER)?.small()?;
    if (1..=MAX_ROUNDS).contains(&rounds) { Ok((need(params, 0, OCTETS)?.body, rounds)) } else { Err(Error::Malformed) }
}
