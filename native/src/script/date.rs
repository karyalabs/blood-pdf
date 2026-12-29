//! Dates as forms write and read them. Times are milliseconds since 1970 on the reader's own clock.

const DAY: i64 = 86_400_000;
/// The furthest time from 1970 that scripts know.
const FURTHEST: f64 = 8.64e15;
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    pub year: i64,
    /// From 0.
    pub month: i64,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
    pub ms: i64,
    /// From 0 for Sunday.
    pub weekday: i64,
}

/// Days from 1970 to the first of a month, which may lie outside its year.
fn days_to(year: i64, month: i64) -> i64 {
    let (y, m) = (year + month.div_euclid(12), month.rem_euclid(12) + 1);
    let shifted = if m <= 2 { y - 1 } else { y };
    let era = shifted.div_euclid(400);
    let of_era = shifted - era * 400;
    let of_year = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// The time of year, month, day, hour, minute, second and millisecond, any of which may be out of its range.
pub fn time_of(v: [f64; 7]) -> f64 {
    if v.iter().any(|v| !v.is_finite() || v.abs() > 1e12) || v[0].abs() > 400_000.0 || v[1].abs() > 4e6 {
        return f64::NAN;
    }
    let v = v.map(f64::trunc);
    let days = days_to(v[0] as i64, v[1] as i64) as f64 + v[2] - 1.0;
    let t = days * DAY as f64 + v[3] * 3_600_000.0 + v[4] * 60_000.0 + v[5] * 1000.0 + v[6];
    if t.abs() <= FURTHEST { t } else { f64::NAN }
}

pub fn moment_of(time: f64) -> Moment {
    let t = if time.abs() <= FURTHEST { time.floor() as i64 } else { 0 };
    let (days, rest) = (t.div_euclid(DAY), t.rem_euclid(DAY));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 2 } else { mp - 10 };
    Moment {
        year: yoe + era * 400 + i64::from(month <= 1),
        month,
        day: doy - (153 * mp + 2) / 5 + 1,
        hour: rest / 3_600_000,
        minute: rest / 60_000 % 60,
        second: rest / 1000 % 60,
        ms: rest % 1000,
        weekday: (days + 4).rem_euclid(7),
    }
}

fn padded(n: i64, width: usize) -> String { format!("{}{:0width$}", if n < 0 { "-" } else { "" }, n.unsigned_abs()) }

/// Writes `time` as `pattern` says: `m d y` for the date, `H h M s t` for the time, more of them for longer forms.
pub fn date_text(pattern: &str, time: f64) -> String {
    let t = moment_of(time);
    let half = if t.hour % 12 == 0 { 12 } else { t.hour % 12 };
    let mut out = String::new();
    let mut rest = pattern.chars().peekable();
    while let Some(c) = rest.next() {
        let most = match c {
            '\\' => {
                out.push(rest.next().unwrap_or('\\'));
                continue;
            }
            'm' | 'd' | 'y' => 4,
            'H' | 'h' | 'M' | 's' | 't' => 2,
            _ => 1,
        };
        let mut n = 1;
        while n < most && rest.next_if_eq(&c).is_some() {
            n += 1;
        }
        let named = |all: &[&str], i: i64| all[i as usize][..if n == 3 { 3 } else { all[i as usize].len() }].to_owned();
        out += &match c {
            'm' if n > 2 => named(&MONTHS, t.month),
            'm' => padded(t.month + 1, n),
            'd' if n > 2 => named(&DAYS, t.weekday),
            'd' => padded(t.day, n),
            'y' if n == 4 => padded(t.year, 4),
            // Three make two and one that stands for itself.
            'y' if n >= 2 => padded(t.year % 100, 2) + &"y"[..n - 2],
            'H' => padded(t.hour, n),
            'h' => padded(half, n),
            'M' => padded(t.minute, n),
            's' => padded(t.second, n),
            't' => (if t.hour < 12 { "am" } else { "pm" })[..n].to_owned(),
            _ => c.to_string(),
        };
    }
    out
}

/// The month whose name starts with `word`, from 0.
fn month_named(word: &str) -> Option<i64> {
    let at = MONTHS.iter().position(|m| word.len() >= 3 && m.to_ascii_lowercase().starts_with(word));
    at.or((word == "sept").then_some(8)).map(|m| m as i64)
}

/// Reads a date that a reader typed, in the order that `pattern` has, or starting with a year of four digits. Parts that are left out are
/// today's, and the time of day is 0. `None` when there is no such date.
pub fn date_in(pattern: &str, text: &str, now: f64) -> Option<f64> {
    let mut order: Vec<u8> = vec![];
    let p = pattern.as_bytes();
    let mut i = 0;
    while i < p.len() {
        if p[i] == b'\\' {
            i += 2;
            continue;
        }
        let n = p[i..].iter().take_while(|&&c| c == p[i]).count();
        let part = if p[i] == b'h' { b'H' } else { p[i] };
        if b"mdyHMs".contains(&part) && !(part == b'd' && n > 2) && !order.contains(&part) {
            order.push(part);
        }
        i += n;
    }
    let mut numbers: Vec<(i64, usize)> = vec![];
    let (mut month, mut am, mut pm) = (None, false, false);
    let t = text.as_bytes();
    i = 0;
    while i < t.len() {
        let run = |good: fn(&u8) -> bool| t[i..].iter().take_while(|&c| good(c)).count();
        if t[i].is_ascii_digit() {
            let n = run(u8::is_ascii_digit);
            numbers.push((t[i..i + n.min(9)].iter().fold(0, |v, c| v * 10 + i64::from(c - b'0')), n));
            i += n;
        } else if t[i].is_ascii_alphabetic() {
            let n = run(u8::is_ascii_alphabetic);
            let word = text[i..i + n].to_ascii_lowercase();
            match &word[..] {
                "am" | "a" => am = true,
                "pm" | "p" => pm = true,
                "th" | "st" | "nd" | "rd" | "t" | "z" => {}
                _ if month_named(&word).is_some() => month = month_named(&word),
                _ if word.len() >= 3 && DAYS.iter().any(|d| d.to_ascii_lowercase().starts_with(&word)) => {}
                _ => return None,
            }
            i += n;
        } else {
            i += 1;
        }
    }
    let first = *numbers.first()?;
    let has_date = order.iter().any(|c| b"mdy".contains(c));
    // Digits run together, such as 12252026.
    if numbers.len() == 1 && order.len() >= 3 && has_date && matches!(first.1, 6 | 8) && month.is_none() {
        let digits = padded(first.0, first.1);
        numbers.clear();
        let mut at = 0;
        for &c in &order[..3] {
            let n = if c == b'y' { first.1 - 4 } else { 2 };
            numbers.push((digits.get(at..at + n)?.parse().unwrap_or(0), n));
            at += n;
        }
    }
    if has_date && numbers[0].1 == 4 && numbers.len() >= 2 && order[0] != b'y' && !(numbers.len() == 2 && month.is_none() && order.len() == 2) {
        order.retain(|c| !b"ymd".contains(c));
        order.splice(0..0, *b"ymd");
    }
    let mut parts = Moment { hour: 0, minute: 0, second: 0, ms: 0, ..moment_of(now) };
    let (mut has_day, mut left) = (false, numbers.into_iter());
    for c in &order {
        if *c == b'm' && month.is_some() {
            continue;
        }
        let Some((v, wide)) = left.next() else { break };
        match c {
            b'm' => month = Some(v - 1),
            b'd' => (parts.day, has_day) = (v, true),
            b'y' => {
                parts.year = if wide > 2 {
                    v
                } else if v < 50 {
                    2000 + v
                } else {
                    1900 + v
                }
            }
            b'H' => parts.hour = v,
            b'M' => parts.minute = v,
            _ => parts.second = v,
        }
    }
    // A time after a date whose pattern has none.
    if !order.contains(&b'H') && has_date {
        for part in [&mut parts.hour, &mut parts.minute, &mut parts.second] {
            let Some((v, _)) = left.next() else { break };
            *part = v;
        }
    }
    if left.next().is_some() {
        return None;
    }
    parts.month = month.unwrap_or(parts.month);
    if has_date && !has_day {
        parts.day = 1;
    }
    if (am || pm) && (parts.hour < 1 || (parts.hour > 12 && !pm)) {
        return None;
    }
    if pm && parts.hour < 12 {
        parts.hour += 12;
    }
    if am && parts.hour == 12 {
        parts.hour = 0;
    }
    let in_year = (0..12).contains(&parts.month);
    if !in_year || !(1..=days_to(parts.year, parts.month + 1) - days_to(parts.year, parts.month)).contains(&parts.day) {
        return None;
    }
    if parts.hour > 23 || parts.minute > 59 || parts.second > 59 {
        return None;
    }
    Some(time_of([parts.year, parts.month, parts.day, parts.hour, parts.minute, parts.second, 0].map(|v| v as f64)))
}
