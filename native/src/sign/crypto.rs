//! The arithmetic of signatures, by the RustCrypto project's crates. Here is what they leave to their caller: which keys to take, and the
//! paddings of RSA, since old signatures have keys and digests that those crates' own checks refuse.
use super::Error;
use aes::cipher::{BlockModeDecrypt, InnerIvInit, KeyIvInit, block_padding::Pkcs7};
use rsa::hazmat::{rsa_decrypt_and_check, rsa_encrypt};
use rsa::{BoxedUint, PrivateKey, PublicKey};
use sha2::Digest;

/// How a message was digested.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hash {
    Sha1,
    Sha256,
    Sha384,
    Sha512,
}

impl Hash {
    pub fn digest(self, data: &[u8]) -> Vec<u8> {
        match self {
            Self::Sha1 => sha1::Sha1::digest(data).to_vec(),
            Self::Sha256 => sha2::Sha256::digest(data).to_vec(),
            Self::Sha384 => sha2::Sha384::digest(data).to_vec(),
            Self::Sha512 => sha2::Sha512::digest(data).to_vec(),
        }
    }
}

/// How something was signed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Rsa(Hash),
    Pss { hash: Hash, mask: Hash, salt: usize },
    Ecdsa(Hash),
    Ed25519,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Curve {
    P256,
    P384,
    P521,
}

impl Curve {
    pub fn named(id: &[u8]) -> Option<Self> {
        match id {
            b"\x2a\x86\x48\xce\x3d\x03\x01\x07" => Some(Self::P256),
            b"\x2b\x81\x04\x00\x22" => Some(Self::P384),
            b"\x2b\x81\x04\x00\x23" => Some(Self::P521),
            _ => None,
        }
    }

    /// The bytes of a number of this curve.
    fn size(self) -> usize {
        match self {
            Self::P256 => 32,
            Self::P384 => 48,
            Self::P521 => 66,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Key {
    Rsa(RsaKey),
    Ec(Curve, Vec<u8>),
    Ed25519([u8; 32]),
    /// One that is not known here.
    Other(String),
}

impl Key {
    /// Whether `signature` over `message` was made with the private half of this key.
    pub fn verify(&self, by: Scheme, message: &[u8], signature: &[u8]) -> Result<bool, Error> {
        Ok(match (self, by) {
            (Self::Rsa(k), Scheme::Rsa(h)) => k.verify(h, &h.digest(message), signature)?,
            (Self::Rsa(k), Scheme::Pss { hash, mask, salt }) => k.verify_pss(hash, mask, salt, &hash.digest(message), signature)?,
            (Self::Ec(curve, point), Scheme::Ecdsa(h)) => ec_verify(*curve, point, &h.digest(message), signature),
            (Self::Ed25519(k), Scheme::Ed25519) => {
                let key = ed25519_dalek::VerifyingKey::from_bytes(k);
                let signature = ed25519_dalek::Signature::from_slice(signature);
                key.and_then(|k| k.verify_strict(message, &signature?)).is_ok()
            }
            (Self::Other(what), _) => return Err(Error::Unsupported(what.clone())),
            _ => false,
        })
    }
}

/// `hashed` with zeros in front.
fn filled(hashed: &[u8], size: usize) -> Vec<u8> { [&vec![0; size.saturating_sub(hashed.len())], hashed].concat() }

fn ec_verify(curve: Curve, point: &[u8], hashed: &[u8], signature: &[u8]) -> bool {
    // The crates refuse a digest that is much shorter than the numbers of the curve, and cut one that has more bits, as 66 bytes would.
    let hashed = filled(hashed, curve.size().min(64));
    macro_rules! verify {
        ($c:ident) => {{
            use $c::ecdsa::{Signature, VerifyingKey, signature::hazmat::PrehashVerifier};
            let good = |k: VerifyingKey| k.verify_prehash(&hashed, &Signature::from_der(signature)?);
            VerifyingKey::from_sec1_bytes(point).and_then(good).is_ok()
        }};
    }
    match curve {
        Curve::P256 => verify!(p256),
        Curve::P384 => verify!(p384),
        Curve::P521 => verify!(p521),
    }
}

/// A public key: both numbers without zeros in front.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RsaKey {
    pub n: Vec<u8>,
    pub e: Vec<u8>,
}

fn whole(digits: &[u8], bytes: usize) -> Result<BoxedUint, Error> { BoxedUint::from_be_slice(digits, bytes as u32 * 8).map_err(|_| Error::Malformed) }

/// `v` as `size` bytes, which is as many as it has or more.
fn bytes_of(v: &BoxedUint, size: usize) -> Vec<u8> {
    let all = v.to_be_bytes();
    let digits = &all[all.iter().take_while(|&&b| b == 0).count()..];
    filled(digits, size)
}

impl RsaKey {
    pub fn bits(&self) -> usize { self.n.first().map_or(0, |b| self.n.len() * 8 - b.leading_zeros() as usize) }

    /// What `signature` was made from, as many bytes as the key has.
    fn opened(&self, signature: &[u8]) -> Result<Option<Vec<u8>>, Error> {
        if signature.len() != self.n.len() || signature >= &self.n[..] {
            return Ok(None);
        }
        // No key in use has a longer exponent, and it would take long.
        let odd = |v: &[u8]| v.last().is_some_and(|b| b & 1 == 1);
        if !odd(&self.n) || !odd(&self.e) || self.e.len() > 8 || self.e == [1] || !(512..=16384).contains(&self.bits()) {
            return Err(Error::Unsupported(format!("RSA key of {} bits", self.bits())));
        }
        let size = self.n.len();
        let key = PublicKey::new_unchecked(whole(&self.n, size)?, whole(&self.e, 8)?);
        let out = rsa_encrypt(&key, &whole(signature, size)?).map_err(|_| Error::Malformed)?;
        Ok(Some(bytes_of(&out, size)))
    }

    /// Whether `signature` is over `hashed`. The whole block is compared, so nothing can hide in the padding.
    fn verify(&self, h: Hash, hashed: &[u8], signature: &[u8]) -> Result<bool, Error> {
        let got = self.opened(signature)?;
        Ok(got.is_some() && got == block_of(h, hashed, self.n.len()))
    }

    /// The same for the newer padding, PSS, with `mask` for its mask and `salt` bytes of salt.
    fn verify_pss(&self, h: Hash, mask: Hash, salt: usize, hashed: &[u8], signature: &[u8]) -> Result<bool, Error> {
        let Some(all) = self.opened(signature)? else { return Ok(false) };
        let bits = self.bits() - 1;
        let size = bits.div_ceil(8);
        let (skipped, em) = all.split_at(all.len() - size);
        let hl = hashed.len();
        if skipped.iter().any(|&b| b != 0) || size < hl + salt + 2 || em[size - 1] != 0xbc {
            return Ok(false);
        }
        let (masked, seed) = em[..size - 1].split_at(size - hl - 1);
        let keep = 0xff >> (8 * size - bits);
        if masked[0] & !keep != 0 {
            return Ok(false);
        }
        let stream = (0u32..).flat_map(|i| mask.digest(&[seed, &i.to_be_bytes()].concat()));
        let mut db: Vec<u8> = masked.iter().zip(stream).map(|(a, b)| a ^ b).collect();
        db[0] &= keep;
        let (pad, salt) = db.split_at(db.len() - salt);
        let Some((1, zeros)) = pad.split_last() else { return Ok(false) };
        Ok(zeros.iter().all(|&b| b == 0) && h.digest(&[&[0; 8], hashed, salt].concat()) == seed)
    }
}

/// The block that is signed in the older padding: the digest and its name, filled up in front.
fn block_of(h: Hash, hashed: &[u8], size: usize) -> Option<Vec<u8>> {
    let id: &[u8] = match h {
        Hash::Sha1 => b"\x30\x21\x30\x09\x06\x05\x2b\x0e\x03\x02\x1a\x05\x00\x04\x14",
        Hash::Sha256 => b"\x30\x31\x30\x0d\x06\x09\x60\x86\x48\x01\x65\x03\x04\x02\x01\x05\x00\x04\x20",
        Hash::Sha384 => b"\x30\x41\x30\x0d\x06\x09\x60\x86\x48\x01\x65\x03\x04\x02\x02\x05\x00\x04\x30",
        Hash::Sha512 => b"\x30\x51\x30\x0d\x06\x09\x60\x86\x48\x01\x65\x03\x04\x02\x03\x05\x00\x04\x40",
    };
    let fill = size.checked_sub(id.len() + hashed.len() + 3).filter(|&n| n >= 8)?;
    Some([&[0, 1], &vec![255; fill][..], &[0], id, hashed].concat())
}

/// A key to sign with.
pub enum Secret {
    Rsa(Box<PrivateKey>, RsaKey),
    P256(p256::ecdsa::SigningKey),
    P384(p384::ecdsa::SigningKey),
    P521(p521::ecdsa::SigningKey),
    Ed25519(ed25519_dalek::SigningKey),
}

impl Secret {
    /// From both public numbers, the private one, and the two primes.
    pub fn rsa(public: RsaKey, d: &[u8], primes: [&[u8]; 2]) -> Result<Self, Error> {
        let size = public.n.len();
        let primes = primes.map(|p| whole(p, size.div_ceil(2).max(p.len())));
        let [p, q] = primes;
        let key = PrivateKey::from_components(whole(&public.n, size)?, whole(&public.e, 8)?, whole(d, size)?, vec![p?, q?]);
        Ok(Self::Rsa(Box::new(key.map_err(|_| Error::Malformed)?), public))
    }

    pub fn ec(curve: Curve, d: &[u8]) -> Result<Self, Error> {
        if d.len() > curve.size() {
            return Err(Error::Malformed);
        }
        let d = filled(d, curve.size());
        match curve {
            Curve::P256 => p256::ecdsa::SigningKey::from_slice(&d).map(Self::P256),
            Curve::P384 => p384::ecdsa::SigningKey::from_slice(&d).map(Self::P384),
            Curve::P521 => p521::ecdsa::SigningKey::from_slice(&d).map(Self::P521),
        }
        .map_err(|_| Error::Malformed)
    }

    pub fn ed25519(seed: &[u8]) -> Option<Self> { Some(Self::Ed25519(ed25519_dalek::SigningKey::from_bytes(seed.try_into().ok()?))) }

    /// How it signs.
    pub fn scheme(&self) -> Scheme {
        match self {
            Self::Rsa(..) => Scheme::Rsa(Hash::Sha256),
            Self::P256(_) => Scheme::Ecdsa(Hash::Sha256),
            Self::P384(_) => Scheme::Ecdsa(Hash::Sha384),
            Self::P521(_) => Scheme::Ecdsa(Hash::Sha512),
            Self::Ed25519(_) => Scheme::Ed25519,
        }
    }

    pub fn sign(&self, message: &[u8]) -> Result<Vec<u8>, Error> {
        macro_rules! sign {
            ($c:ident, $key:expr, $hash:expr) => {{
                use $c::ecdsa::{Signature, signature::hazmat::PrehashSigner};
                let made: Result<Signature, _> = $key.sign_prehash(&$hash.digest(message));
                made.map_err(|_| Error::Malformed)?.to_der().as_bytes().to_vec()
            }};
        }
        Ok(match self {
            Self::Rsa(key, public) => {
                let size = public.n.len();
                let small = || Error::Unsupported(format!("RSA key of {} bits", public.bits()));
                let block = block_of(Hash::Sha256, &Hash::Sha256.digest(message), size).ok_or_else(small)?;
                // Blinded, and checked with the public key before it leaves.
                let made = rsa_decrypt_and_check(&**key, Some(&mut getrandom::SysRng), &whole(&block, size)?);
                bytes_of(&made.map_err(|_| Error::Malformed)?, size)
            }
            Self::P256(key) => sign!(p256, key, Hash::Sha256),
            Self::P384(key) => sign!(p384, key, Hash::Sha384),
            Self::P521(key) => sign!(p521, key, Hash::Sha512),
            Self::Ed25519(key) => {
                use ed25519_dalek::Signer;
                key.sign(message).to_bytes().to_vec()
            }
        })
    }
}

/// What private keys are kept under.
#[derive(Clone, Copy)]
pub enum Cipher {
    /// By the size of its key in bytes.
    Aes,
    TripleDes,
    /// By the bits of its key that count.
    Rc2(usize),
}

/// Opens a CBC message; `None` when its padding is false.
pub fn open(cipher: Cipher, key: &[u8], start: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    macro_rules! open {
        ($c:ty) => {
            cbc::Decryptor::<$c>::new_from_slices(key, start).ok()?.decrypt_padded_vec::<Pkcs7>(data).ok()
        };
    }
    match (cipher, key.len()) {
        (Cipher::Aes, 16) => open!(aes::Aes128),
        (Cipher::Aes, 32) => open!(aes::Aes256),
        (Cipher::TripleDes, 24) => open!(des::TdesEde3),
        (Cipher::Rc2(bits), 1..=128) => {
            let inner = rc2::Rc2::new_with_eff_key_len(key, bits);
            cbc::Decryptor::inner_iv_slice_init(inner, start).ok()?.decrypt_padded_vec::<Pkcs7>(data).ok()
        }
        _ => None,
    }
}

/// `size` bytes from a password, after PBKDF2; `hash` is the last number of the digest's identifier.
pub fn new_key(password: &str, salt: &[u8], rounds: u32, hash: u8, size: usize) -> Option<Vec<u8>> {
    let mut out = vec![0; size];
    match hash {
        7 => pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password.as_bytes(), salt, rounds, &mut out),
        9 => pbkdf2::pbkdf2_hmac::<sha2::Sha256>(password.as_bytes(), salt, rounds, &mut out),
        10 => pbkdf2::pbkdf2_hmac::<sha2::Sha384>(password.as_bytes(), salt, rounds, &mut out),
        11 => pbkdf2::pbkdf2_hmac::<sha2::Sha512>(password.as_bytes(), salt, rounds, &mut out),
        _ => return None,
    }
    Some(out)
}

/// The same for the older files, as PKCS #12 (RFC 7292, appendix B) says, for the use `id`: 1 a key, 2 a starting block.
pub fn old_key(password: &str, salt: &[u8], rounds: usize, id: u8, size: usize) -> Vec<u8> {
    let p: Vec<u8> = password.encode_utf16().chain([0]).flat_map(u16::to_be_bytes).collect();
    let fill = |part: &[u8]| -> Vec<u8> { part.iter().copied().cycle().take(part.len().div_ceil(64) * 64).collect() };
    let mut input = [fill(salt), fill(&p)].concat();
    let mut out = vec![];
    while out.len() < size {
        let mut a = Hash::Sha1.digest(&[&[id; 64], &input[..]].concat());
        for _ in 1..rounds {
            a = Hash::Sha1.digest(&a);
        }
        out.extend(&a);
        // Each block of the input grows by the digest, repeated, and one.
        for block in input.chunks_exact_mut(64) {
            let mut carry = 1;
            for k in (0..64).rev() {
                carry += u32::from(block[k]) + u32::from(a[k % 20]);
                block[k] = carry as u8;
                carry >>= 8;
            }
        }
    }
    out.truncate(size);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(s: &str) -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap()).collect() }

    #[test]
    fn the_old_ciphers_give_the_published_results() {
        // RFC 2268 with a key of 128 bits. A whole block of padding follows the message.
        let cipher = rc2::Rc2::new_with_eff_key_len(&bytes("88bca90e90875a7f0f79c384627bafb2"), 128);
        let mut block = bytes("2269552ab0f85ca6");
        aes::cipher::BlockCipherDecrypt::decrypt_block(&cipher, (&mut block[..]).try_into().unwrap());
        assert_eq!(block, [0; 8]);
        // A wrong key is noticed by the padding.
        assert_eq!(open(Cipher::TripleDes, &[1; 24], &[0; 8], &[7; 16]), None);
        assert_eq!(open(Cipher::Rc2(40), &[1; 5], &[0; 7], &[7; 16]), None);
    }

    #[test]
    fn digests_of_any_size_go_with_any_curve() {
        for (secret, curve) in [32, 48, 66].into_iter().zip([Curve::P256, Curve::P384, Curve::P521]) {
            let secret = Secret::ec(curve, &vec![1; secret - 1]).unwrap();
            let point = match &secret {
                Secret::P256(k) => k.verifying_key().to_sec1_point(false).as_bytes().to_vec(),
                Secret::P384(k) => k.verifying_key().to_sec1_point(false).as_bytes().to_vec(),
                Secret::P521(k) => k.verifying_key().to_sec1_point(false).as_bytes().to_vec(),
                _ => unreachable!(),
            };
            let (key, signature) = (Key::Ec(curve, point), secret.sign(b"message").unwrap());
            assert_eq!(key.verify(secret.scheme(), b"message", &signature), Ok(true));
            assert_eq!(key.verify(secret.scheme(), b"massage", &signature), Ok(false));
            // Not genuine, but no error either.
            assert_eq!(key.verify(Scheme::Ecdsa(Hash::Sha1), b"message", &signature), Ok(false));
        }
    }

    /// `tools/wycheproof.py native` runs this, with the vectors in the file that `WYCHEPROOF` names.
    #[test]
    #[ignore = "needs the vectors"]
    fn wycheproof() {
        let hash = |s: &str| match s {
            "Sha1" => Hash::Sha1,
            "Sha256" => Hash::Sha256,
            "Sha384" => Hash::Sha384,
            _ => Hash::Sha512,
        };
        let (mut key, mut by, mut count) = (Key::Other(String::new()), Scheme::Ed25519, 0);
        for line in std::fs::read_to_string(std::env::var("WYCHEPROOF").unwrap()).unwrap().lines() {
            match line.split(',').collect::<Vec<_>>()[..] {
                [n, e, h, mask, salt] => {
                    key = Key::Rsa(RsaKey { n: bytes(n), e: bytes(e) });
                    by = if salt == "-" { Scheme::Rsa(hash(h)) } else { Scheme::Pss { hash: hash(h), mask: hash(mask), salt: salt.parse().unwrap() } };
                }
                [message, signature, good, which] => {
                    assert_eq!(key.verify(by, &bytes(message), &bytes(signature)) == Ok(true), good == "1", "{which}");
                    count += 1;
                }
                _ => panic!("{line}"),
            }
        }
        println!("{count} vectors hold");
        assert!(count > 1000);
    }
}
