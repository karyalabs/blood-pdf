//! Checks every signature of a document and says in plain words what was found. Only a signature that passes every check is valid: one
//! that could not be made counts against it, and the result says which.
use super::ber::{SEQUENCE, made, time_of, time_text, top};
use super::cert::{Cert, Chain, ID_STAMPING, SHA1, clean, weakness};
use super::cms::{Envelope, Finding, Proofs, Stamp};
use super::crypto::{Hash, Scheme};
use super::found::{Found, Later, kept, signatures};
use super::keys::pem_parts;
use super::revoke::{Standing, standing_of};
use super::{Check, Error, Outcome, Report, Subject, Trust, Verdict};
use Outcome::{Failed, Passed, Unknown};
use hayro_interpret::hayro_syntax::Pdf;
use std::rc::Rc;

/// Clocks may differ by this much.
const DAY: i64 = 86400;

impl Trust {
    /// Nobody yet; `now` is in seconds since 1970.
    pub fn new(now: i64) -> Self { Self { roots: vec![], now } }

    /// Trusts all certificates of a PEM file, or those in DER, one after the other, and those they issue. Tells how many could be read.
    pub fn add(&mut self, mut file: &[u8]) -> usize {
        let before = self.roots.len();
        let mut add = |der: &[u8]| self.roots.extend(Cert::read(der).ok().map(Rc::new));
        for (kind, der) in pem_parts(file) {
            if matches!(&kind[..], "CERTIFICATE" | "TRUSTED CERTIFICATE" | "X509 CERTIFICATE") {
                add(&der);
            }
        }
        while let Some(n) = top(file).ok().filter(|n| n.tag == SEQUENCE) {
            add(n.whole);
            file = &file[n.whole.len()..];
        }
        self.roots.len() - before
    }
}

/// Checks all signatures of a file, in the order they were made. Nothing is asked over the network, so a signature is [`Verdict::Unsure`] when the file does not bring proof that its certificate was not revoked.
pub fn check(pdf: &Pdf, trust: &Trust) -> Vec<Report> {
    let all = signatures(pdf);
    if all.is_empty() {
        return vec![];
    }
    let (certs, proofs) = kept(pdf);
    let pool: Vec<_> = certs.iter().filter_map(|c| Cert::read(c).ok()).map(Rc::new).collect();
    all.iter().map(|f| Checked::new(f, trust, &proofs).run(pdf.data().as_ref(), pool.clone())).collect()
}

struct Checked<'a> {
    f: &'a Found,
    trust: &'a Trust,
    proofs: &'a Proofs,
    r: Report,
}

impl<'a> Checked<'a> {
    fn new(f: &'a Found, trust: &'a Trust, proofs: &'a Proofs) -> Self {
        let r = Report {
            field: clean(&f.name),
            verdict: Verdict::Unsure,
            summary: String::new(),
            signer: String::new(),
            signer_details: String::new(),
            issuer: String::new(),
            reason: clean(&f.reason),
            place: clean(&f.location),
            said_time: None,
            proven_time: None,
            is_timestamp: f.format == "ETSI.RFC3161",
            certifies: f.permits > 0,
            covers: f.parts[1].end as u64,
            checks: vec![],
        };
        Self { f, trust, proofs, r }
    }

    fn add(&mut self, subject: Subject, outcome: Outcome, text: impl Into<String>) { self.r.checks.push(Check { subject, outcome, text: text.into() }) }

    fn run(mut self, data: &[u8], pool: Vec<Rc<Cert>>) -> Report {
        if self.f.covers {
            let signed = self.f.parts.clone().map(|p| &data[p]).concat();
            match self.signature(&signed, pool) {
                Ok(()) => {}
                // Not knowing how is no sign that something is wrong. Not making sense is.
                Err(Error::Unsupported(what)) => self.add(Subject::Document, Unknown, format!("It uses {what}, which cannot be checked here.")),
                Err(_) => self.add(Subject::Document, Failed, "The signature is damaged."),
            }
            self.later();
        } else {
            self.add(Subject::Document, Failed, "The signature does not say in a sound way which part of the file it covers.");
        }
        let r = &mut self.r;
        let is = |o| r.checks.iter().any(|c| c.outcome == o);
        // All of them have to be there.
        let whole = Subject::ALL.iter().all(|s| r.checks.iter().any(|c| c.subject == *s));
        r.verdict = if is(Failed) {
            Verdict::Invalid
        } else if is(Unknown) || !whole {
            Verdict::Unsure
        } else {
            Verdict::Valid
        };
        r.summary = summary_of(r);
        self.r
    }

    /// What the signature itself holds, and its signer's and timestamp's certificates in `known`.
    fn finding(&mut self, signed: &[u8], known: &mut Vec<Rc<Cert>>) -> Result<Finding, Error> {
        let f = self.f;
        match &f.format[..] {
            "adbe.x509.rsa_sha1" => {
                let c = Rc::new(Cert::read(&f.cert)?);
                let good = c.key.verify(Scheme::Rsa(Hash::Sha1), signed, top(&f.contents)?.body)?;
                Ok(Finding { intact: good, genuine: good, weak: weakness(&c.key, Scheme::Rsa(Hash::Sha1)), signer: Some(c), ..Finding::default() })
            }
            "ETSI.RFC3161" => {
                let s = Stamp::read(&f.contents, signed)?;
                known.extend(s.certs);
                // What it proves is only so once its maker is known to be trusted.
                self.r.proven_time = Some(s.time);
                Ok(s.finding)
            }
            "adbe.pkcs7.detached" | "ETSI.CAdES.detached" => {
                let e = Envelope::read(&f.contents)?;
                known.extend(e.certs.iter().cloned());
                e.check(Some(signed))
            }
            "adbe.pkcs7.sha1" => {
                let e = Envelope::read(&f.contents)?;
                known.extend(e.certs.iter().cloned());
                let mut got = e.check(None)?;
                got.intact &= e.content == Some(Hash::Sha1.digest(signed));
                got.weak = SHA1.into();
                Ok(got)
            }
            "" => Err(Error::Unsupported("a format it does not name".into())),
            other => Err(Error::Unsupported(format!("the format {}", clean(other)))),
        }
    }

    fn signature(&mut self, signed: &[u8], mut known: Vec<Rc<Cert>>) -> Result<(), Error> {
        let finding = self.finding(signed, &mut known)?;
        let stamped = self.r.proven_time.take();
        let Some(signer) = finding.signer.clone() else {
            self.add(Subject::Signer, Failed, "The signature does not have the certificate of its signer.");
            return Ok(());
        };
        (self.r.signer, self.r.signer_details, self.r.issuer) = (signer.holder(), signer.about(), signer.issued_by());
        if !finding.intact {
            self.add(Subject::Document, Failed, "The signed part of the document was changed after it was signed.");
            return Ok(());
        }
        if !finding.genuine {
            self.add(Subject::Document, Failed, "The signature was not made with the signer's key.");
            return Ok(());
        }
        self.add(Subject::Document, Passed, "The signed part of the document is unchanged.");
        if finding.weak.is_empty() {
            self.add(Subject::Method, Passed, "The method of signing is sound.");
        } else {
            self.add(Subject::Method, Unknown, format!("It was signed with {}.", finding.weak));
        }
        self.r.said_time = finding.said.or_else(|| pdf_time(&self.f.time));
        // The time comes first: certificates have to be good at that time.
        let now = self.trust.now;
        let at = if let Some(t) = stamped {
            if !signer.serves(ID_STAMPING) {
                self.add(Subject::Signer, Failed, format!("{} may not make timestamps.", signer.holder()));
            }
            if t > now + DAY {
                self.add(Subject::Time, Failed, "The timestamp is in the future.");
                now
            } else {
                self.add(Subject::Time, Passed, format!("The timestamp says {}.", time_text(t)));
                t
            }
        } else if let Some(raw) = &finding.stamp {
            match self.stamp(raw, &finding.value, &known) {
                Some(t) => {
                    self.r.proven_time = Some(t);
                    t
                }
                None => now,
            }
        } else {
            match self.r.said_time {
                Some(t) if t > now + DAY => self.add(Subject::Time, Failed, format!("The signer's clock gives a time in the future, {}.", time_text(t))),
                Some(t) => self.add(Subject::Time, Passed, format!("The time, {}, is by the signer's own clock.", time_text(t))),
                None => self.add(Subject::Time, Passed, "The signature does not say when it was made."),
            }
            now
        };
        self.signer(&signer, &finding, &known, at);
        Ok(())
    }

    /// Checks the timestamp in a signature with this `value`, and gives its time when it holds.
    fn stamp(&mut self, raw: &[u8], value: &[u8], known: &[Rc<Cert>]) -> Option<i64> {
        let (outcome, text) = match Stamp::read(raw, value) {
            Ok(Stamp { time, finding, certs }) => {
                let when = time_text(time);
                match &finding.signer {
                    None => (Unknown, "The timestamp does not have the certificate of its maker.".into()),
                    Some(_) if !finding.intact || !finding.genuine => (Failed, "The timestamp does not belong to this signature.".into()),
                    Some(maker) if !maker.serves(ID_STAMPING) => (Failed, format!("{} may not make timestamps.", maker.holder())),
                    Some(maker) => {
                        let who = maker.holder();
                        let chain = Chain::new(maker, &[known, &certs].concat(), &self.trust.roots);
                        if !chain.trusted || !chain.all_good(time) {
                            (Unknown, format!("A timestamp says {when}, but {who}, who made it, is not trusted on this computer."))
                        } else if !finding.weak.is_empty() {
                            (Unknown, format!("The timestamp uses {}.", finding.weak))
                        } else if time > self.trust.now + DAY {
                            (Failed, "The timestamp is in the future.".into())
                        } else {
                            self.add(Subject::Time, Passed, format!("A timestamp by {who} says {when}."));
                            return Some(time);
                        }
                    }
                }
            }
            Err(e) => (Unknown, format!("The timestamp cannot be checked: it uses {}.", e.why())),
        };
        self.add(Subject::Time, outcome, text);
        None
    }

    /// Whether the certificate was, at the time `at`, one that someone trusted vouches for.
    fn signer(&mut self, signer: &Rc<Cert>, finding: &Finding, known: &[Rc<Cert>], at: i64) {
        let who = signer.holder();
        let chain = Chain::new(signer, known, &self.trust.roots);
        let (outcome, text) = match signer_said(signer, &who, &chain, at, self.r.is_timestamp) {
            Some(said) => said,
            None => {
                if self.r.is_timestamp {
                    self.r.proven_time = Some(at);
                }
                let weak = chain.weakness();
                if !weak.is_empty() {
                    (Unknown, format!("A certificate that vouches for {who} was signed with {weak}."))
                } else if let [_, .., end] = &chain.path[..] {
                    (Passed, format!("{} vouches for {who}, and this computer trusts {}.", signer.issued_by(), end.holder()))
                } else {
                    (Passed, format!("You trust the certificate of {who}."))
                }
            }
        };
        self.add(Subject::Signer, outcome, text);
        let mut unknown = !chain.trusted;
        for two in chain.path.windows(2) {
            match standing_of(&two[0], &two[1], at, &[&finding.proofs, self.proofs]) {
                Standing::Good => {}
                Standing::Unknown => unknown = true,
                // Taken back later than the proven time of signing, it was good then.
                Standing::Revoked(since) if since > at => {}
                Standing::Revoked(since) => {
                    let text = format!("The certificate of {} was revoked on {}.", two[0].holder(), time_text(since));
                    return self.add(Subject::Revocation, Failed, text);
                }
            }
        }
        if unknown {
            let text = "Whether the certificate was revoked could not be checked: the file does not say, and nothing was asked over the network.";
            self.add(Subject::Revocation, Unknown, text);
        } else if chain.path.len() == 1 {
            self.add(Subject::Revocation, Passed, "A certificate that you trust yourself is not revoked by anyone else.");
        } else {
            self.add(Subject::Revocation, Passed, "The certificate was not revoked, by what came with the file.");
        }
    }

    fn later(&mut self) {
        let f = self.f;
        let kept = match f.later {
            Later::Nothing | Later::Proofs | Later::Unknown => 0,
            Later::Signatures | Later::Fields => 2,
            Later::Notes => 3,
            Later::Content => 4,
        };
        if f.permits > 0 && kept > f.permits {
            return self.add(Subject::Later, Failed, "The document was changed after it was certified, in a way that the signer did not allow.");
        }
        let (outcome, as_allowed) = if f.permits > 0 && !f.locks { (Passed, ", as the signer allowed") } else { (Unknown, "") };
        let (outcome, text) = match f.later {
            Later::Nothing => (Passed, "Nothing was added after it was signed.".into()),
            Later::Proofs => (Passed, "Only data for checking signatures was added later.".into()),
            Later::Signatures => (Passed, "Only other signatures were added later.".into()),
            Later::Fields => (outcome, format!("Form fields were filled in after it was signed{as_allowed}.")),
            Later::Notes => (outcome, format!("Notes or other marks were added after it was signed{as_allowed}.")),
            Later::Content => (Failed, "The document was changed after it was signed.".into()),
            Later::Unknown => (Unknown, "Something was added after it was signed, and it could not be told what.".into()),
        };
        self.add(Subject::Later, outcome, text);
    }
}

fn summary_of(r: &Report) -> String {
    let who = if r.signer.is_empty() { "someone unknown" } else { &r.signer };
    let what = if r.is_timestamp {
        "Timestamp by"
    } else if r.certifies {
        "Certified by"
    } else {
        "Signed by"
    };
    let first = |o| r.checks.iter().find(|c| c.outcome == o).map_or("", |c| &c.text);
    match r.verdict {
        Verdict::Valid => format!("{what} {who}. The signature is valid."),
        Verdict::Invalid => format!("{what} {who}, but the signature is not valid. {}", first(Failed)),
        Verdict::Unsure => format!("{what} {who}, but not everything could be checked. {}", first(Unknown)),
    }
}

/// What speaks against the way from the signer's certificate to a trusted one.
fn signer_said(signer: &Cert, who: &str, chain: &Chain, at: i64, is_stamp: bool) -> Option<(Outcome, String)> {
    let unsure = |why: String| Some((Unknown, format!("It is not certain that this is {who}: {why}.")));
    if !chain.trusted {
        return unsure(if !chain.trouble.is_empty() {
            chain.trouble.clone()
        } else if signer.is_own() {
            "they vouch for themselves, and this computer does not trust that".into()
        } else {
            format!("this computer does not trust {}, who vouches for that", chain.path[chain.path.len() - 1].issued_by())
        });
    }
    if let Some(c) = chain.expired(at) {
        let when = if c.until < at { format!("ran out on {}", time_text(c.until)) } else { format!("is only good from {} on", time_text(c.from)) };
        return Some((Unknown, format!("The certificate of {} {when}, and nothing proves that the signature was made while it was good.", c.holder())));
    }
    if chain.path.iter().any(|c| c.strange) {
        return Some((Unknown, "A certificate has conditions that cannot be checked here.".into()));
    }
    if !signer.may_sign() {
        return Some((Failed, format!("The certificate of {who} is not for signing.")));
    }
    (!is_stamp && !signer.is_for_documents()).then(|| (Unknown, format!("The certificate of {who} is meant for something other than documents.")))
}

/// Seconds since 1970 for a time as PDFs write it, such as `D:20240531093000+02'00'`.
fn pdf_time(t: &str) -> Option<i64> {
    let t = t.strip_prefix("D:").unwrap_or(t);
    let (digits, zone) = t.split_at(t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len()));
    let mut zone = if zone.starts_with(['+', '-']) { zone.replace('\'', "") } else { "Z".into() };
    if zone.len() == 3 {
        zone += "00";
    }
    let n = made(0x18, &[digits.as_bytes(), zone.as_bytes()]);
    if matches!(digits.len(), 12 | 14) { time_of(&top(&n).ok()?).ok() } else { None }
}

#[cfg(test)]
mod tests {
    use super::pdf_time;

    #[test]
    fn times_of_pdfs() {
        assert_eq!(pdf_time("D:20240531093000+02'00'"), pdf_time("D:20240531073000Z"));
        assert!(pdf_time("D:20240531093000+02'00'").is_some() && pdf_time("yesterday").is_none());
    }
}
