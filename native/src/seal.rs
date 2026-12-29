//! Encrypting what is written into an encrypted file, or a file that gets a password.
use hayro_interpret::hayro_syntax::crypto::{Decryptor, sha256};
use hayro_interpret::hayro_syntax::object::ObjectIdentifier;

/// Random numbers from the system. `None` where it has none to give.
pub fn random() -> Option<[u8; 68]> {
    let mut out = [0u8; 68];
    #[cfg(unix)]
    {
        use std::io::Read;
        std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut out)).ok()?;
        Some(out)
    }
    #[cfg(windows)]
    {
        #[link(name = "bcryptprimitives", kind = "raw-dylib")]
        unsafe extern "system" {
            fn ProcessPrng(out: *mut u8, len: usize) -> i32;
        }
        // SAFETY: `out` is exclusively borrowed and as long as said.
        (unsafe { ProcessPrng(out.as_mut_ptr(), out.len()) } != 0).then_some(out)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = &mut out;
        None
    }
}

/// Encrypts the strings and streams of objects.
pub struct Seal {
    with: Decryptor,
    seed: Vec<u8>,
    count: u64,
}

impl Seal {
    /// `None` where the system has no random numbers to give.
    pub fn new(with: Decryptor) -> Option<Self> { Some(Self { with, seed: random()?.to_vec(), count: 0 }) }

    fn encrypt(&mut self, id: ObjectIdentifier, data: &[u8], is_string: bool) -> Vec<u8> {
        self.count += 1;
        let hash = sha256::calculate(&[&self.seed[..], &self.count.to_le_bytes()].concat());
        self.with.encrypt(id, data, is_string, *hash.first_chunk().expect("a hash is longer"))
    }

    /// Writes `text`, an object or the entries of one, with its strings encrypted. The bytes of a signature stay as they are.
    pub fn text(&mut self, out: &mut Vec<u8>, id: ObjectIdentifier, text: &[u8]) {
        let signature = has(text, b"/ByteRange");
        let (mut i, mut from, mut key) = (0, 0, &b""[..]);
        while i < text.len() {
            match text[i] {
                b'/' => {
                    let end = text[i + 1..].iter().position(|c| !is_regular(*c)).map_or(text.len(), |n| i + 1 + n);
                    key = &text[i + 1..end];
                    i = end;
                }
                b'<' if text.get(i + 1) == Some(&b'<') => i += 2,
                b'(' | b'<' => {
                    let (bytes, end) = if text[i] == b'(' { literal(text, i + 1) } else { hex(text, i + 1) };
                    if !(signature && key == b"Contents") {
                        out.extend(&text[from..i]);
                        out.push(b'<');
                        crate::file::put_hex(out, &self.encrypt(id, &bytes, true));
                        out.push(b'>');
                        from = end;
                    }
                    i = end;
                }
                _ => i += 1,
            }
        }
        out.extend(&text[from..]);
    }

    /// Whether a stream with these entries is the document's metadata, and stays in the clear.
    pub fn leaves(&self, entries: &[u8]) -> bool {
        self.with.plain_metadata() && (has(entries, b"/Type/Metadata") || has(entries, b"/Type /Metadata"))
    }

    /// The bytes of a stream with these entries.
    pub fn stream(&mut self, id: ObjectIdentifier, entries: &[u8], data: Vec<u8>) -> Vec<u8> {
        if entries.starts_with(b"/Type/XRef") || self.leaves(entries) {
            return data;
        }
        self.encrypt(id, &data, false)
    }
}

pub fn has(text: &[u8], what: &[u8]) -> bool { text.windows(what.len()).any(|w| w == what) }

fn is_regular(c: u8) -> bool { !c.is_ascii_whitespace() && c != 0 && !b"()<>[]{}/%".contains(&c) }

/// What the string in brackets says whose text starts at `i`, and where it ends.
fn literal(s: &[u8], mut i: usize) -> (Vec<u8>, usize) {
    let (mut out, mut depth) = (vec![], 1);
    while i < s.len() {
        let c = s[i];
        i += 1;
        match c {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            b'\\' => {
                let Some(&c) = s.get(i) else { break };
                i += 1;
                match c {
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'b' => out.push(8),
                    b'f' => out.push(12),
                    b'\n' => {}
                    b'\r' => i += usize::from(s.get(i) == Some(&b'\n')),
                    b'0'..=b'7' => {
                        let more = s[i..].iter().take(2).take_while(|c| (b'0'..=b'7').contains(c)).count();
                        out.push(s[i - 1..i + more].iter().fold(0u8, |v, c| v.wrapping_mul(8).wrapping_add(c - b'0')));
                        i += more;
                    }
                    _ => out.push(c),
                }
                continue;
            }
            _ => {}
        }
        out.push(c);
    }
    (out, i)
}

fn hex(s: &[u8], from: usize) -> (Vec<u8>, usize) {
    let end = s[from..].iter().position(|&c| c == b'>').map_or(s.len(), |n| from + n);
    let digits: Vec<u8> = s[from..end].iter().filter_map(|&c| char::from(c).to_digit(16)).map(|d| d as u8).collect();
    (digits.chunks(2).map(|p| p[0] << 4 | p.get(1).unwrap_or(&0)).collect(), (end + 1).min(s.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_are_read_as_they_were_written() {
        assert_eq!(literal(b"(a(b)\\)\\101\\n\\\r\nz)rest", 1), (b"a(b))A\nz".to_vec(), 18));
        assert_eq!(hex(b"<4 1424>/", 1), (b"AB@".to_vec(), 8));
    }

    #[test]
    fn only_strings_change() {
        let mut seal = Seal::new(Decryptor::aes256(&[7; 32])).unwrap();
        let id = ObjectIdentifier::new(1, 0);
        let mut out = vec![];
        seal.text(&mut out, id, b"<</A(x)/B[<41>/C#28 1 0 R]>>");
        let hex_len = 2 * 32;
        assert_eq!(out.len(), b"<</A<>/B[<>/C#28 1 0 R]>>".len() + 2 * hex_len);
        out.clear();
        let signed = b"<</ByteRange[0 1 2 3]/Contents<0000>>>";
        seal.text(&mut out, id, signed);
        assert_eq!(out, signed);
    }
}
