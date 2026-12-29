//! Whether a certificate was taken back by its issuer: lists of revoked certificates (RFC 5280) and answers about single ones (OCSP,
//! RFC 6960) that came with the file. Nothing is asked over the network.
use super::Error;
use super::ber::{BITS, INTEGER, OCTETS, SEQUENCE, need, time_of, top};
use super::cert::{Cert, ID_STATUS, hash_named, scheme_named};
use super::cms::Proofs;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// Nothing that came with the file tells.
    Unknown,
    Good,
    /// Since when.
    Revoked(i64),
}

/// The standing of `c`, issued by `by`, at time `at`.
pub fn standing_of(c: &Cert, by: &Cert, at: i64, proofs: &[&Proofs]) -> Standing {
    let answers = proofs.iter().flat_map(|p| &p.answers).map(|a| answer_about(a, c, by, at));
    let lists = proofs.iter().flat_map(|p| &p.lists).map(|l| list_about(l, c, by, at));
    let mut found = Standing::Unknown;
    for one in answers.chain(lists) {
        match one {
            Ok(Standing::Revoked(since)) => return Standing::Revoked(since),
            Ok(Standing::Good) => found = Standing::Good,
            _ => {}
        }
    }
    found
}

fn list_about(s: &[u8], c: &Cert, by: &Cert, at: i64) -> Result<Standing, Error> {
    let all = top(s)?.kids()?;
    let told = need(&all, 0, SEQUENCE)?;
    let t = told.kids()?;
    let i = usize::from(t.first().is_some_and(|n| n.tag == INTEGER));
    if need(&t, i + 1, SEQUENCE)?.whole != c.issuer {
        return Ok(Standing::Unknown);
    }
    let made = time_of(t.get(i + 2).ok_or(Error::Malformed)?)?;
    let mut rest = t[i + 3..].iter().peekable();
    let next = rest.next_if(|n| matches!(n.tag, 0x17 | 0x18)).map(time_of).transpose()?;
    let rows = rest.next_if(|n| n.tag == SEQUENCE).map_or(Ok(vec![]), |n| n.kids())?;
    if let Some(more) = rest.next_if(|n| n.tag == 0xa0) {
        // A critical condition says that the list has only some of the certificates.
        for e in more.kid(0, SEQUENCE)?.kids()? {
            let p = e.kids()?;
            if p.len() == 3 && p[1].tag == 1 && p[1].body.first().is_some_and(|&b| b != 0) {
                return Ok(Standing::Unknown);
            }
        }
    }
    let scheme = scheme_named(&need(&all, 1, SEQUENCE)?, None)?;
    if by.usage.is_some_and(|u| u & 2 == 0) || !by.key.verify(scheme, told.whole, need(&all, 2, BITS)?.bits()?)? {
        return Ok(Standing::Unknown);
    }
    for r in rows {
        let p = r.kids()?;
        if need(&p, 0, INTEGER)?.number() == c.serial && p.len() > 1 {
            return Ok(Standing::Revoked(time_of(&p[1])?));
        }
    }
    Ok(if is_fresh(made, next, at) { Standing::Good } else { Standing::Unknown })
}

/// Whether what was said at `made`, to be renewed by `next`, holds at `at`.
fn is_fresh(made: i64, next: Option<i64>, at: i64) -> bool { made >= at || next.is_some_and(|n| n >= at) }

fn answer_about(s: &[u8], c: &Cert, by: &Cert, at: i64) -> Result<Standing, Error> {
    let outer = top(s)?;
    let parts = outer.kids()?;
    // Either a whole response, or only the answer in it.
    let raw = match parts.first() {
        Some(state) if state.tag == 0x0a => {
            if state.body != [0] {
                return Ok(Standing::Unknown);
            }
            top(need(&parts, 1, 0xa0)?.kid(0, SEQUENCE)?.kid(1, OCTETS)?.body)?
        }
        _ => outer,
    };
    let all = raw.kids()?;
    let told = need(&all, 0, SEQUENCE)?;
    let t = told.kids()?;
    let i = usize::from(t.first().is_some_and(|n| n.tag == 0xa0));
    let (mut out, mut told_at) = (Standing::Unknown, 0);
    for one in need(&t, i + 2, SEQUENCE)?.kids()? {
        let p = one.kids()?;
        let id = need(&p, 0, SEQUENCE)?.kids()?;
        let hash = hash_named(&need(&id, 0, SEQUENCE)?)?;
        let same = need(&id, 1, OCTETS)?.body == hash.digest(&c.issuer) && need(&id, 2, OCTETS)?.body == hash.digest(&by.key_bits);
        if !same || need(&id, 3, INTEGER)?.number() != c.serial || p.len() < 3 {
            continue;
        }
        told_at = time_of(&p[2])?;
        if p[1].tag == 0xa1 {
            out = Standing::Revoked(time_of(&p[1].kid(0, 0x18)?)?);
            break;
        }
        let next = p.get(3).filter(|n| n.tag == 0xa0).map(|n| time_of(&n.kid(0, 0x18)?)).transpose()?;
        if p[1].tag == 0x80 && is_fresh(told_at, next, at) {
            out = Standing::Good;
        }
    }
    if out == Standing::Unknown {
        return Ok(out);
    }
    let scheme = scheme_named(&need(&all, 1, SEQUENCE)?, None)?;
    let value = need(&all, 2, BITS)?.bits()?;
    let signed = |who: &Cert| who.key.verify(scheme, told.whole, value) == Ok(true);
    if signed(by) {
        return Ok(out);
    }
    // The issuer may have left it to someone else, whose certificate says so.
    let others = all.get(3).filter(|n| n.tag == 0xa0).map_or(Ok(vec![]), |n| n.kid(0, SEQUENCE)?.kids())?;
    let named = |r: &Cert| r.serves(ID_STATUS) && !r.strange && r.from <= told_at && r.until >= told_at && r.signed_by(by) == Ok(true);
    let good = others.iter().filter_map(|n| Cert::read(n.whole).ok()).any(|r| named(&r) && signed(&r));
    Ok(if good { out } else { Standing::Unknown })
}
