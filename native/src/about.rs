//! What a document says about itself: its title and the like, and what it calls its pages. This is `render/about.blood` in Rust.
use crate::file::{follow, line, name, number, text};
use crate::marks::iso_date;
use crate::navigate::Info;
use crate::places::{catalog, pairs};
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::object::{Dict, MaybeRef, Object};

pub fn info(pdf: &Pdf) -> Info {
    let Some(d) = pdf.xref().trailer().and_then(|t| t.get::<Dict<'_>>("Info")) else { return Info::default() };
    let said = |key| line(&d, key);
    Info {
        title: said("Title"),
        author: said("Author"),
        subject: said("Subject"),
        keywords: said("Keywords"),
        creator: said("Creator"),
        producer: said("Producer"),
        created: iso_date(&said("CreationDate")),
        modified: iso_date(&said("ModDate")),
    }
}

/// What the document calls each of its pages, such as `iv` or `A-3`. Empty when it does not say; pages then go by their number.
pub fn page_labels(pdf: &Pdf) -> Vec<String> {
    let Some(top) = catalog(pdf).and_then(|root| root.get::<Dict<'_>>("PageLabels")) else { return vec![] };
    // Pages from `first` on are numbered in one way.
    let numbering = |(first, rule): (Object<'_>, MaybeRef<Object<'_>>)| {
        let first = first.into_number()?.as_f64();
        let rule = match rule {
            MaybeRef::Ref(r) => follow(pdf, r)?,
            MaybeRef::NotRef(o) => o.into_dict()?,
        };
        let start = number(&rule, "St").unwrap_or(1.0).max(1.0) as usize;
        (first >= 0.0).then(|| (first as usize, name(&rule, "S"), text(&rule, "P").unwrap_or_default(), start))
    };
    let mut ranges: Vec<_> = pairs(pdf, top, "Nums").into_iter().filter_map(numbering).collect();
    ranges.sort_by_key(|r| r.0);
    if ranges.is_empty() {
        return vec![];
    }
    let label = |i: usize| match ranges.partition_point(|r| r.0 <= i).checked_sub(1) {
        Some(r) => {
            let (first, style, prefix, start) = &ranges[r];
            format!("{prefix}{}", numeral(style, start.saturating_add(i - first)))
        }
        None => (i + 1).to_string(),
    };
    (0..pdf.pages().len()).map(label).collect()
}

/// Page number `n` in style `D` (1, 2), `R` or `r` (Roman), `A` or `a` (A to Z, then AA to ZZ). Other styles show only their prefix.
fn numeral(style: &[u8], n: usize) -> String {
    match style {
        b"D" => n.to_string(),
        b"R" => roman(n),
        b"r" => roman(n).to_ascii_lowercase(),
        b"A" => lettered(n),
        b"a" => lettered(n).to_ascii_lowercase(),
        _ => String::new(),
    }
}

fn roman(n: usize) -> String {
    const SIGNS: [(usize, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    // Past this, Roman numerals are only a row of Ms.
    if n >= 10000 {
        return n.to_string();
    }
    let (mut out, mut left) = (String::new(), n);
    for (value, sign) in SIGNS {
        out += &sign.repeat(left / value);
        left %= value;
    }
    out
}

fn lettered(n: usize) -> String {
    let count = (n - 1) / 26 + 1;
    if count > 100 { n.to_string() } else { char::from(b'A' + ((n - 1) % 26) as u8).to_string().repeat(count) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_numbers_in_each_style() {
        assert_eq!([4, 9, 1994, 10000].map(roman), ["IV", "IX", "MCMXCIV", "10000"]);
        assert_eq!([1, 26, 27, 53].map(lettered), ["A", "Z", "AA", "AAA"]);
        assert_eq!((numeral(b"r", 14), numeral(b"a", 28), numeral(b"", 3)), ("xiv".into(), "bb".into(), String::new()));
    }
}
