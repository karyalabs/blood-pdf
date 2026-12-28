//! Numbers as forms write and read them.

/// `v` as a script writes it.
pub fn number_text(v: f64) -> String {
    if !v.is_finite() {
        return if v.is_nan() {
            "NaN"
        } else if v > 0.0 {
            "Infinity"
        } else {
            "-Infinity"
        }
        .to_owned();
    }
    if v == 0.0 {
        return "0".to_owned();
    }
    let size = v.abs();
    let sign = if v < 0.0 { "-" } else { "" };
    if (1e-6..1e21).contains(&size) {
        return format!("{v}");
    }
    let shown = format!("{size:e}");
    let (digits, power) = shown.split_once('e').unwrap_or((&shown, "0"));
    format!("{sign}{digits}e{}{power}", if power.starts_with('-') { "" } else { "+" })
}

/// The size of `v` with `places` decimals, half rounded up as it reads in decimal, without a sign.
pub fn fixed_text(v: f64, places: usize) -> String {
    let size = v.abs();
    if !size.is_finite() {
        return number_text(size);
    }
    let k = places.min(20);
    let scaled = size * 10f64.powi(k as i32);
    if scaled >= 9e15 {
        return if size >= 1e21 { number_text(size) } else { format!("{size:.k$}") };
    }
    // Such as 1.005, which is stored a little below.
    let whole = format!("{:0>1$}", (scaled + 0.5 + scaled * 4e-16).floor() as u64, k + 1);
    let (a, b) = whole.split_at(whole.len() - k);
    if k == 0 { whole } else { format!("{a}.{b}") }
}

/// Like `fixed_text`, but rounded by the value as it is stored, as `toFixed` does.
#[cfg(feature = "scripts")]
pub fn exact_text(v: f64, places: usize) -> String {
    let size = v.abs();
    if size >= 1e21 || size.is_nan() {
        return number_text(size);
    }
    let near = format!("{size:.places$}");
    // Rust rounds a value just between two to the even one, scripts up. Such a value ends within 1,074 decimals.
    let all = format!("{size:.1080}");
    let rest = &all[all.find('.').map_or(all.len(), |dot| dot + 1 + places)..];
    if !(rest.starts_with('5') && rest[1..].bytes().all(|c| c == b'0')) {
        return near;
    }
    let mut out = all[..all.len() - rest.len()].trim_end_matches('.').as_bytes().to_vec();
    for i in (0..out.len()).rev() {
        match out[i] {
            b'.' => {}
            b'9' => out[i] = b'0',
            _ => {
                out[i] += 1;
                return String::from_utf8(out).unwrap_or(near);
            }
        }
    }
    out.insert(0, b'1');
    String::from_utf8(out).unwrap_or(near)
}

/// How styles 0 to 4 of the standard functions part thousands and decimals.
fn marks(style: usize) -> (&'static str, &'static str) {
    match style {
        0 => (",", "."),
        1 => ("", "."),
        2 => (".", ","),
        3 => ("", ","),
        _ => ("'", "."),
    }
}

/// The size of `v` with `places` decimals and the marks of `style`.
pub fn grouped_text(v: f64, places: usize, style: usize) -> String {
    let plain = fixed_text(v, places);
    let (group, point) = marks(style);
    let (whole, rest) = plain.split_once('.').map_or((&plain[..], None), |(a, b)| (a, Some(b)));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push_str(group);
        }
        out.push(c);
    }
    if let Some(rest) = rest {
        out.push_str(point);
        out.push_str(rest);
    }
    out
}

/// Whether `s` is digits with at most one point, and has a digit.
fn is_plain_number(s: &str) -> bool {
    let s = s.strip_prefix(['-', '+']).unwrap_or(s);
    s.bytes().all(|c| c.is_ascii_digit() || c == b'.') && s.bytes().any(|c| c.is_ascii_digit()) && s.matches('.').count() <= 1
}

/// What a reader typed, as a plain number, when it can be read as one in `style`. Takes the marks and the currency that the field itself
/// shows.
pub fn typed_number(text: &str, style: usize, currency: &str) -> Option<String> {
    let text = text.replace('\u{a0}', " ");
    let money = currency.trim();
    let text = if money.is_empty() { text } else { text.replace(money, "") };
    let mut s = text.trim();
    let mut minus = false;
    if let Some(inner) = s.strip_prefix('(').and_then(|s| s.strip_suffix(')')).filter(|s| !s.is_empty()) {
        (minus, s) = (true, inner.trim());
    }
    if let Some(rest) = s.strip_prefix('-') {
        (minus, s) = (!minus, rest.trim());
    } else if let Some(rest) = s.strip_prefix('+') {
        s = rest.trim();
    }
    let (group, point) = marks(style);
    let group = if !group.is_empty() {
        group
    } else if point == "." {
        ","
    } else { "." };
    let (whole, rest) = s.split_once(point).map_or((s, None), |(a, b)| (a, Some(b)));
    let (mut good, mut out) = (true, whole.to_owned());
    if whole.contains(group) || whole.contains(' ') {
        let even = whole.replace(' ', group);
        good = even.split(group).enumerate().all(|(i, part)| part.len() == 3 || (i == 0 && matches!(part.len(), 1 | 2)));
        out = even.replace(group, "");
    }
    if let Some(rest) = rest {
        out = format!("{out}.{rest}");
    }
    if !good || !is_plain_number(&out) {
        if !is_plain_number(s) {
            return None;
        }
        out = s.to_owned();
    }
    let zero = if out.starts_with('.') { "0" } else { "" };
    Some(format!("{}{zero}{}", if minus { "-" } else { "" }, out.strip_suffix('.').unwrap_or(&out)))
}

/// The number in `s`, however it is written; `None` when there is none.
pub fn loose_number(s: &str) -> Option<f64> {
    let t = s.trim();
    let (dot, comma) = (t.rfind('.').unwrap_or(0), t.rfind(',').unwrap_or(0));
    let commas = t.matches(',').count();
    let point = if dot > comma || (commas > 1 && !t.contains('.')) || commas == 0 { '.' } else { ',' };
    let mut minus = t.starts_with('(') && t.ends_with(')');
    let (mut out, mut digits, mut done) = (String::new(), false, false);
    for (i, c) in t.char_indices() {
        match c {
            '0'..='9' => {
                out.push(c);
                digits = true;
            }
            _ if c == point && !done => {
                out.push_str(if out.is_empty() { "0." } else { "." });
                done = true;
            }
            '-' if !digits => minus = true,
            'e' | 'E' if digits && is_plain_number(&t[i + 1..]) && !t[i + 1..].contains('.') => {
                out.push_str(&t[i..]);
                break;
            }
            _ => {}
        }
    }
    let v = out.parse::<f64>().unwrap_or(0.0);
    digits.then_some(if minus { -v } else { v })
}
