//! The encoding that signatures and certificates come in. Certificates are always DER, its strict form. Signatures may use the looser
//! BER, so [`as_der`] puts those right first.
use super::Error;

pub const SEQUENCE: u8 = 0x30;
pub const SET: u8 = 0x31;
pub const INTEGER: u8 = 2;
pub const BITS: u8 = 3;
pub const OCTETS: u8 = 4;
pub const OID: u8 = 6;

/// One value: its content, and all of it with its tag and length.
#[derive(Clone, Copy)]
pub struct Node<'a> {
    pub tag: u8,
    pub body: &'a [u8],
    pub whole: &'a [u8],
}

/// The value that `s` starts with. What follows it is not looked at.
pub fn top(s: &[u8]) -> Result<Node<'_>, Error> {
    let [tag, first, ..] = *s else { return Err(Error::Malformed) };
    if tag & 31 == 31 {
        return Err(Error::Malformed);
    }
    let (from, len) = if first < 128 {
        (2, usize::from(first))
    } else {
        let count = usize::from(first & 127);
        let digits = s.get(2..2 + count).filter(|_| (1..=4).contains(&count)).ok_or(Error::Malformed)?;
        (2 + count, digits.iter().fold(0, |n, &d| (n << 8) | usize::from(d)))
    };
    let to = from.checked_add(len).filter(|&to| to <= s.len()).ok_or(Error::Malformed)?;
    Ok(Node { tag, body: &s[from..to], whole: &s[..to] })
}

/// The values in `s`, one after the other.
pub fn nodes(mut s: &[u8]) -> Result<Vec<Node<'_>>, Error> {
    let mut out = vec![];
    while !s.is_empty() {
        let one = top(s)?;
        out.push(one);
        s = &s[one.whole.len()..];
    }
    Ok(out)
}

/// Value `i` of `list`, which must have this tag.
pub fn need<'a>(list: &[Node<'a>], i: usize, tag: u8) -> Result<Node<'a>, Error> {
    list.get(i).copied().filter(|n| n.tag == tag).ok_or(Error::Malformed)
}

impl<'a> Node<'a> {
    pub fn kids(&self) -> Result<Vec<Node<'a>>, Error> { nodes(self.body) }

    /// Value `i` inside, which must have this tag.
    pub fn kid(&self, i: usize, tag: u8) -> Result<Node<'a>, Error> { need(&self.kids()?, i, tag) }

    /// The digits of a whole number that is not negative, without zeros in front.
    pub fn number(&self) -> &'a [u8] { &self.body[self.body.iter().take_while(|&&b| b == 0).count()..] }

    pub fn small(&self) -> Result<usize, Error> {
        let digits = self.number();
        if digits.len() > 7 {
            return Err(Error::Malformed);
        }
        usize::try_from(digits.iter().fold(0u64, |n, &d| (n << 8) | u64::from(d))).map_err(|_| Error::Malformed)
    }

    /// The bytes of a bit string that has whole bytes.
    pub fn bits(&self) -> Result<&'a [u8], Error> { self.body.strip_prefix(&[0]).filter(|_| self.tag == BITS).ok_or(Error::Malformed) }

    pub fn is_id(&self, id: &[u8]) -> bool { self.tag == OID && self.body == id }
}

/// `s` as DER as far as lengths go: none left open, and no string in pieces. Data that is so already comes back as it is, without what
/// follows its first value.
pub fn as_der(s: &[u8]) -> Result<Vec<u8>, Error> {
    let mut out = vec![];
    put_strict(&mut out, s, 0)?;
    Ok(out)
}

/// Writes the value that `s` starts with and tells how long it was.
fn put_strict(out: &mut Vec<u8>, s: &[u8], depth: usize) -> Result<usize, Error> {
    let [tag, first, ..] = *s else { return Err(Error::Malformed) };
    if depth > 40 {
        return Err(Error::Malformed);
    }
    if tag & 32 == 0 {
        let n = top(s)?;
        out.extend(n.whole);
        return Ok(n.whole.len());
    }
    let open = first == 128;
    let (from, to) = if open { (2, s.len()) } else { top(s).map(|n| (n.whole.len() - n.body.len(), n.whole.len()))? };
    let (mut body, mut p) = (vec![], from);
    loop {
        if open && s[p..to].starts_with(&[0, 0]) {
            p += 2;
            break;
        }
        if p >= to {
            if open {
                return Err(Error::Malformed);
            }
            break;
        }
        if tag == 0x24 {
            // A piece of a string: only its content counts.
            let mut piece = vec![];
            p += put_strict(&mut piece, &s[p..to], depth + 1)?;
            body.extend(need(&[top(&piece)?], 0, OCTETS)?.body);
        } else {
            p += put_strict(&mut body, &s[p..to], depth + 1)?;
        }
    }
    // What was right stays as it was, byte for byte, since it may be signed.
    if !open && tag != 0x24 && body == s[from..to] {
        out.extend(&s[..to]);
    } else {
        put(out, if tag == 0x24 { OCTETS } else { tag }, &body);
    }
    Ok(p)
}

/// Writes a value with this content.
fn put(out: &mut Vec<u8>, tag: u8, body: &[u8]) {
    out.push(tag);
    if body.len() < 128 {
        out.push(body.len() as u8);
    } else {
        let digits = body.len().to_be_bytes();
        let digits = &digits[digits.iter().take_while(|&&d| d == 0).count()..];
        out.push(128 | digits.len() as u8);
        out.extend(digits);
    }
    out.extend(body);
}

pub fn made(tag: u8, parts: &[&[u8]]) -> Vec<u8> {
    let mut out = vec![];
    put(&mut out, tag, &parts.concat());
    out
}

/// Seconds since 1970 for a UTCTime or a GeneralizedTime.
pub fn time_of(n: &Node<'_>) -> Result<i64, Error> {
    let wide = match n.tag {
        0x17 => 2,
        0x18 => 4,
        _ => return Err(Error::Malformed),
    };
    let mut rest = n.body;
    let mut digits = |size: usize| -> Option<i64> {
        let (now, later) = rest.split_at_checked(size)?;
        let v = now.iter().try_fold(0, |v, c| c.is_ascii_digit().then(|| v * 10 + i64::from(c - b'0')))?;
        rest = later;
        Some(v)
    };
    let mut v = [0; 6];
    for (i, v) in v.iter_mut().enumerate() {
        match digits(if i == 0 { wide } else { 2 }) {
            Some(d) => *v = d,
            // Seconds may be left out in BER.
            None if i == 5 => {}
            None => return Err(Error::Malformed),
        }
    }
    if wide == 2 {
        v[0] += if v[0] < 50 { 2000 } else { 1900 };
    }
    // A fraction of a second makes no difference here.
    if let [b'.' | b',', fraction @ ..] = rest {
        rest = &fraction[fraction.iter().take_while(|c| c.is_ascii_digit()).count()..];
    }
    let shift = match rest {
        [b'Z', ..] => 0,
        [sign @ (b'+' | b'-'), zone @ ..] if zone.len() >= 4 && zone[..4].iter().all(u8::is_ascii_digit) => {
            let z = |i: usize| i64::from(zone[i] - b'0');
            let shift = (z(0) * 10 + z(1)) * 3600 + (z(2) * 10 + z(3)) * 60;
            if *sign == b'-' { -shift } else { shift }
        }
        _ => return Err(Error::Malformed),
    };
    let [_, month, day, hour, minute, second] = v;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return Err(Error::Malformed);
    }
    Ok(seconds_of(v) - shift)
}

/// Seconds since 1970 for year, month, day, hour, minute and second.
fn seconds_of([year, month, day, hour, minute, second]: [i64; 6]) -> i64 {
    // Counted from March, so that the leap day comes last.
    let (y, m) = if month <= 2 { (year - 1, month + 9) } else { (year, month - 3) };
    let days = y * 365 + y / 4 - y / 100 + y / 400 + (m * 153 + 2) / 5 + day - 1 - 719_468;
    days * 86400 + hour * 3600 + minute * 60 + second
}

/// Year, month, day, hour, minute and second.
pub fn parts_of(t: i64) -> [i64; 6] {
    let (days, rest) = (t.div_euclid(86400), t.rem_euclid(86400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    [yoe + era * 400 + i64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1, rest / 3600, rest / 60 % 60, rest % 60]
}

/// A time as `2024-05-31 09:30 UTC`.
pub fn time_text(t: i64) -> String {
    let [y, m, d, hour, minute, _] = parts_of(t);
    format!("{y}-{m:02}-{d:02} {hour:02}:{minute:02} UTC")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_left_open_and_strings_in_pieces_become_der() {
        let loose = b"\x30\x80\x24\x80\x04\x02ab\x04\x01c\x00\x00\x02\x01\x05\x00\x00rest";
        assert_eq!(as_der(loose).unwrap(), b"\x30\x08\x04\x03abc\x02\x01\x05");
        // What is right already stays as it is, even with a length written longer than needed: it may be signed.
        let odd = b"\x30\x81\x03\x02\x01\x05";
        assert_eq!(as_der(odd).unwrap(), odd);
    }

    #[test]
    fn damaged_data_is_refused() {
        for s in [&b"\x30\x05\x02\x01"[..], b"\x30\x80\x02\x01\x05", b"\x30\x84\xff\xff\xff\xff", b"\x30", b"\x1f\x01\x00", b"\x30\x80"] {
            assert!(as_der(s).is_err());
        }
        assert!(as_der(&b"\x30\x80".repeat(2000)).is_err());
    }

    #[test]
    fn times() {
        let shown = |s: &[u8]| time_text(time_of(&top(s).unwrap()).unwrap());
        assert_eq!(shown(b"\x17\x0d991231235959Z"), "1999-12-31 23:59 UTC");
        assert_eq!(shown(b"\x18\x1320240229093000+0530"), "2024-02-29 04:00 UTC");
        assert_eq!(time_text(-1), "1969-12-31 23:59 UTC");
        assert!(time_of(&top(b"\x17\x0d991331235959Z").unwrap()).is_err());
    }
}
