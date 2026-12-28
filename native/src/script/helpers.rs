//! The functions that Acrobat brings for the forms made with it. Nearly every form that works something out uses only these.
use super::World;
use super::date::{date_in, date_text};
use super::number::{fixed_text, grouped_text, loose_number, number_text, typed_number};

/// What goes into such a function, and what comes out.
#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    Nothing,
    Flag(bool),
    Num(f64),
    Text(String),
    List(Vec<String>),
}

const DATE_PATTERNS: [&str; 14] = [
    "m/d",
    "m/d/yy",
    "mm/dd/yy",
    "mm/yy",
    "d-mmm",
    "d-mmm-yy",
    "dd-mmm-yy",
    "yy-mm-dd",
    "mmm-yy",
    "mmmm-yy",
    "mmm d, yyyy",
    "mmmm d, yyyy",
    "m/d/yy h:MM tt",
    "m/d/yy HH:MM",
];
const TIME_PATTERNS: [&str; 4] = ["HH:MM", "h:MM tt", "HH:MM:ss", "h:MM:ss tt"];

impl Arg {
    fn number(&self) -> Option<f64> {
        match self {
            Self::Num(v) => Some(*v).filter(|v| !v.is_nan()),
            Self::Text(s) => loose_number(s),
            Self::Flag(b) => Some(f64::from(u8::from(*b))),
            _ => None,
        }
    }

    fn text(&self) -> String {
        match self {
            Self::Text(s) => s.clone(),
            Self::Num(v) => number_text(*v),
            Self::Flag(b) => b.to_string(),
            Self::List(l) => l.join(","),
            Self::Nothing => String::new(),
        }
    }

    fn is_true(&self) -> bool {
        match self {
            Self::Flag(b) => *b,
            Self::Num(v) => *v != 0.0 && !v.is_nan(),
            Self::Text(s) => !s.is_empty(),
            Self::List(_) => true,
            Self::Nothing => false,
        }
    }
}

/// The arguments of one call, read as the function needs them.
struct Args<'a>(&'a [Arg]);

impl Args<'_> {
    fn number(&self, i: usize) -> f64 { self.0.get(i).and_then(Arg::number).unwrap_or(0.0) }
    fn count(&self, i: usize) -> usize { self.number(i).clamp(0.0, 1000.0) as usize }
    fn text(&self, i: usize) -> String { self.0.get(i).map_or(String::new(), Arg::text) }
    fn flag(&self, i: usize) -> bool { self.0.get(i).is_some_and(Arg::is_true) }
}

/// Whether there is a standard function called `name`.
pub fn is_helper(name: &str) -> bool { call(&mut World::default(), name, &[]).is_some() }

/// Runs the standard function `name`. `None` when there is none of that name.
pub fn call(w: &mut World, name: &str, args: &[Arg]) -> Option<Arg> {
    let a = Args(args);
    match name.strip_prefix("AF")? {
        "Number_Format" => number_format(w, &a),
        "Number_Keystroke" => number_typed(w, a.count(1), &a.text(4)),
        "Percent_Format" => percent_format(w, &a),
        "Percent_Keystroke" => number_typed(w, a.count(1), "%"),
        "Date_Format" => date_format(w, DATE_PATTERNS[a.count(0).min(13)]),
        "Date_FormatEx" | "Time_FormatEx" => date_format(w, &a.text(0)),
        "Date_Keystroke" => date_typed(w, DATE_PATTERNS[a.count(0).min(13)]),
        "Date_KeystrokeEx" | "Time_KeystrokeEx" => date_typed(w, &a.text(0)),
        "Time_Format" => date_format(w, TIME_PATTERNS[a.count(0).min(3)]),
        "Time_Keystroke" => date_typed(w, "HH:MM:ss"),
        "Special_Format" => special_format(w, a.count(0)),
        "Special_Keystroke" => special_typed(w, a.count(0)),
        "Special_KeystrokeEx" => mask_typed(w, &a.text(0)),
        "Range_Validate" => range(w, &a),
        "Simple_Calculate" => {
            w.event.value = number_text(calculate(w, &a.text(0), &summed_names(args)));
        }
        "Simple" => return Some(Arg::Num(combine(&a.text(0), a.number(1), a.number(2)))),
        "MakeNumber" => {
            return Some(args.first().and_then(Arg::number).map_or(Arg::Nothing, Arg::Num));
        }
        "ExtractNums" => {
            let s = a.text(0);
            let s = if s.starts_with(['.', ',']) { format!("0{s}") } else { s };
            let out: Vec<String> = s.split(|c: char| !c.is_ascii_digit()).filter(|run| !run.is_empty()).map(str::to_owned).collect();
            return Some(if out.is_empty() { Arg::Nothing } else { Arg::List(out) });
        }
        "MergeChange" => return Some(Arg::Text(w.event.value.clone())),
        "ParseDateEx" => {
            return Some(date_in(&a.text(1), &a.text(0), w.now).map_or(Arg::Nothing, Arg::Num));
        }
        _ => return None,
    }
    Some(Arg::Nothing)
}

fn is_blank(w: &World) -> bool { w.event.value.trim().is_empty() }

/// Whether `v` is below 0 once it is rounded: what rounds to nothing has no sign.
fn shows_minus(v: f64, places: usize) -> bool { v < 0.0 && loose_number(&fixed_text(v, places)).unwrap_or(0.0) != 0.0 }

fn number_format(w: &mut World, a: &Args<'_>) {
    if is_blank(w) {
        return;
    }
    let v = loose_number(&w.event.value).unwrap_or(0.0);
    let (look, money) = (a.count(2), a.text(4));
    let s = grouped_text(v, a.count(0), a.count(1));
    let s = if a.flag(5) { format!("{money}{s}") } else { format!("{s}{money}") };
    let below = shows_minus(v, a.count(0));
    w.event.red |= below && look % 2 == 1;
    w.event.value = match look {
        0 if below => format!("-{s}"),
        2.. if below => format!("({s})"),
        _ => s,
    };
}

fn percent_format(w: &mut World, a: &Args<'_>) {
    if is_blank(w) {
        return;
    }
    let v = loose_number(&w.event.value).unwrap_or(0.0) * 100.0;
    let s = grouped_text(v, a.count(0), a.count(1));
    let s = if shows_minus(v, a.count(0)) { format!("-{s}") } else { s };
    w.event.value = if a.flag(2) { format!("%{s}") } else { format!("{s}%") };
}

fn mismatch(w: &mut World, more: &str) {
    let why = format!("The value entered does not match the format of the field [ {} ]{more}", w.target_name());
    w.refuse(why);
}

/// Checks a number as it is entered, and keeps it without its marks.
fn number_typed(w: &mut World, style: usize, sign: &str) {
    if is_blank(w) || !w.event.commit {
        return;
    }
    let percent = sign == "%" && w.event.value.contains('%');
    match typed_number(&w.event.value, style, sign) {
        // 5% typed out means 0.05, as the field would show it.
        Some(plain) if percent => w.event.value = number_text(loose_number(&plain).unwrap_or(0.0) / 100.0),
        Some(plain) => w.event.value = plain,
        None => mismatch(w, ""),
    }
}

fn date_format(w: &mut World, pattern: &str) {
    if let Some(t) = date_in(pattern, &w.event.value, w.now) {
        w.event.value = date_text(pattern, t);
    }
}

fn date_typed(w: &mut World, pattern: &str) {
    if !w.event.commit || is_blank(w) || date_in(pattern, &w.event.value, w.now).is_some() {
        return;
    }
    let why = format!("Invalid date/time: please ensure that the date/time exists. Field [ {} ] should match format {pattern}", w.target_name());
    w.refuse(why);
}

fn digits_in(s: &str) -> String { s.chars().filter(char::is_ascii_digit).collect() }

/// Zip codes, phone numbers and social security numbers.
fn special_format(w: &mut World, kind: usize) {
    let d = digits_in(&w.event.value);
    let mask = match kind {
        0 => "99999",
        1 => "99999-9999",
        2 if d.len() >= 10 => "(999) 999-9999",
        2 => "999-9999",
        _ => "999-99-9999",
    };
    if let Some(s) = masked(mask, &d) {
        w.event.value = s;
    }
}

fn special_typed(w: &mut World, kind: usize) {
    if is_blank(w) || !w.event.commit {
        return;
    }
    let s = w.event.value.trim();
    let n = digits_in(s).len();
    let good = match kind {
        0 => n == 5,
        1 => n == 9 || n == 5,
        2 => n == 10 || n == 7,
        _ => n == 9,
    };
    let known = |c: char| c.is_ascii_digit() || matches!(c, '-' | ' ' | '.') || (kind == 2 && matches!(c, '(' | ')'));
    if !good || !s.chars().all(known) {
        mismatch(w, "");
    }
}

/// Whether `c` may stand where a mask has `mask`: 9 is a digit, A a letter, O either and X anything.
pub fn mask_takes(mask: char, c: char) -> bool {
    match mask {
        '9' => c.is_ascii_digit(),
        'A' => c.is_ascii_alphabetic(),
        'O' => c.is_ascii_alphanumeric(),
        _ => true,
    }
}

/// `s` laid into `mask`, whose fixed characters may be left out.
fn masked(mask: &str, s: &str) -> Option<String> {
    let mut given = s.chars().peekable();
    let mut out = String::new();
    for m in mask.chars() {
        if matches!(m, '9' | 'A' | 'O' | 'X') {
            out.push(given.next().filter(|&c| mask_takes(m, c))?);
        } else {
            out.push(m);
            given.next_if_eq(&m);
        }
    }
    given.next().is_none().then_some(out)
}

fn mask_typed(w: &mut World, mask: &str) {
    if mask.is_empty() || w.event.value.is_empty() || !w.event.commit {
        return;
    }
    match masked(mask, &w.event.value) {
        Some(s) => w.event.value = s,
        None => mismatch(w, &format!(". It should look like {mask}")),
    }
}

fn range(w: &mut World, a: &Args<'_>) {
    if is_blank(w) {
        return;
    }
    let (low, high, least, most) = (a.flag(0), a.flag(2), a.number(1), a.number(3));
    let v = loose_number(&w.event.value).unwrap_or(0.0);
    if (!low || v >= least) && (!high || v <= most) {
        return;
    }
    let from = low.then(|| format!("greater than or equal to {}", number_text(least)));
    let to = high.then(|| format!("less than or equal to {}", number_text(most)));
    let both: Vec<String> = from.into_iter().chain(to).collect();
    w.refuse(format!("Invalid value: must be {}.", both.join(" and ")));
}

fn combine(how: &str, a: f64, b: f64) -> f64 {
    match how {
        "AVG" | "SUM" => a + b,
        "PRD" => a * b,
        "MIN" => a.min(b),
        "MAX" => a.max(b),
        _ => 0.0,
    }
}

/// The fields that `AFSimple_Calculate` is given, as a list or as text with commas.
pub fn summed_names(args: &[Arg]) -> Vec<String> {
    match args.get(1) {
        Some(Arg::List(l)) => l.clone(),
        Some(other) => other.text().split(',').map(|s| s.trim().to_owned()).collect(),
        None => vec![],
    }
}

/// A sum, average, product, least or most over fields. An empty one counts as 0.
fn calculate(w: &World, how: &str, names: &[String]) -> f64 {
    let all = names.iter().flat_map(|name| w.under(name)).map(|i| loose_number(&w.items[i].value).unwrap_or(0.0));
    let count = all.clone().count();
    let mut total = all.reduce(|a, b| combine(how, a, b)).unwrap_or(if how == "PRD" { 1.0 } else { 0.0 });
    if !matches!(how, "AVG" | "SUM" | "PRD" | "MIN" | "MAX") {
        total = 0.0;
    }
    if how == "AVG" && count > 0 {
        total /= count as f64;
    }
    if !total.is_finite() {
        return 0.0;
    }
    // 0.1 and 0.2 make 0.3.
    if total.abs() < 1e9 { (total * 1e6).round() / 1e6 } else { total }
}

#[cfg(test)]
mod tests {
    use super::super::date::{moment_of, time_of};
    use super::super::{Event, Item, World, plain};
    use super::*;
    use crate::fields::FieldKind;

    fn after(value: &str, source: &str) -> String {
        let mut w = World { now: time_of([2026.0, 11.0, 25.0, 0.0, 0.0, 0.0, 0.0]), ..World::default() };
        for (name, value) in [("a.x", "0.1"), ("a.y", "0.2"), ("b", ""), ("c", "1.234,5")] {
            w.add(name, || Item { value: value.into(), ..Item::new(name.into(), FieldKind::Text) });
        }
        w.event = Event::new("Format", Some(2), value.into());
        if !plain::run(&mut w, source) {
            return "not plain".into();
        }
        if w.event.ok { w.event.value } else { "refused".into() }
    }

    #[test]
    fn numbers_are_written_the_way_scripts_write_them() {
        let all = [
            (1.0, "1"),
            (-0.5, "-0.5"),
            (1e21, "1e+21"),
            (1e20, "100000000000000000000"),
            (1e-7, "1e-7"),
            (0.000001, "0.000001"),
            (0.00012, "0.00012"),
            (123456.789, "123456.789"),
            (1.5e300, "1.5e+300"),
            (-1.25e-9, "-1.25e-9"),
            (0.0, "0"),
        ];
        for (v, s) in all {
            assert_eq!(number_text(v), s);
        }
        for (v, places, s) in [(1.005, 2, "1.01"), (0.05, 1, "0.1"), (2.5, 0, "3"), (1e18, 2, "1000000000000000000.00")] {
            assert_eq!(fixed_text(v, places), s);
        }
    }

    #[test]
    fn standard_functions_do_what_the_blood_engine_does() {
        let us = "AFNumber_Keystroke(2, 0, 0, 0, \"$\", true);";
        let de = "AFNumber_Keystroke(2, 3, 0, 0, '', true);";
        let day = "AFDate_FormatEx(\"mm/dd/yyyy\");";
        let check = "AFDate_KeystrokeEx('m/d/yyyy')";
        let most = "AFRange_Validate(true, 0, true, 10)";
        let all = [
            ("1234.5", "AFNumber_Format(2, 0, 0, 0, \"$\", true);", "$1,234.50"),
            ("-1234.5", "AFNumber_Format(2, 0, 0, 0, \"$\", true);", "-$1,234.50"),
            ("-1234567.891", "AFNumber_Format(2, 2, 2, 0, \" €\", false)", "(1.234.567,89 €)"),
            ("-3", "AFNumber_Format(0, 1, 1, 0, '', false)", "3"),
            ("1234.5", "AFNumber_Format(1, 4, 0, 0, '', false)", "1'234.5"),
            ("-0.001", "AFNumber_Format(2, 0, 0, 0, '', false)", "0.00"),
            ("", "AFNumber_Format(2, 0, 0, 0, '', false)", ""),
            ("0.125", "AFPercent_Format(1, 0)", "12.5%"),
            ("$1,234.50", us, "1234.50"),
            ("-.5", us, "-0.5"),
            ("(7)", us, "-7"),
            ("12a", us, "refused"),
            ("1,2", us, "refused"),
            ("1234,5", de, "1234.5"),
            ("1.234,5", de, "1234.5"),
            ("12.5", de, "12.5"),
            ("1,2,3", de, "refused"),
            ("5%", "AFPercent_Keystroke(2, 0)", "0.05"),
            ("", "AFSimple_Calculate(\"SUM\", new Array (\"a.x\", \"a.y\"));", "0.3"),
            ("", "AFSimple_Calculate('SUM', ['a', 'b', 'missing']) ;", "0.3"),
            ("", "AFSimple_Calculate('AVG', 'a, b')", "0.1"),
            ("", "AFSimple_Calculate('PRD', ['a'])", "0.02"),
            ("", "AFSimple_Calculate('MAX', ['c', 'a'])", "1234.5"),
            ("", "/* calc */ AFSimple_Calculate('MIN', ['c', 'a.y']) // done", "0.2"),
            ("1/2/26", day, "01/02/2026"),
            ("Jan 2, 1999", day, "01/02/1999"),
            ("2026-03-04", day, "03/04/2026"),
            ("12252026", day, "12/25/2026"),
            ("3/4", day, "03/04/2026"),
            ("4.3.2026", "AFDate_FormatEx('dddd, d mmmm yyyy')", "Wednesday, 4 March 2026"),
            ("2/30/2026", check, "refused"),
            ("hello 1", check, "refused"),
            ("2/29/2024", check, "2/29/2024"),
            ("1:05 pm", "AFTime_Format(0)", "13:05"),
            ("13:05", "AFTime_Format(1)", "1:05 pm"),
            ("25:00", "AFTime_Keystroke(0)", "refused"),
            ("5551234567", "AFSpecial_Format(2)", "(555) 123-4567"),
            ("123456789", "AFSpecial_Format(3)", "123-45-6789"),
            ("12", "AFSpecial_Format(0)", "12"),
            ("123", "AFSpecial_Keystroke(0)", "refused"),
            ("(555) 123-4567", "AFSpecial_Keystroke(2)", "(555) 123-4567"),
            ("ab12", "AFSpecial_KeystrokeEx('AA-99')", "ab-12"),
            ("a112", "AFSpecial_KeystrokeEx('AA-99')", "refused"),
            ("5", most, "5"),
            ("11", most, "refused"),
        ];
        for (value, source, wanted) in all {
            assert_eq!(after(value, source), wanted, "{source} of {value:?}");
        }
        for s in ["event.value = 1", "AFSimple_Calculate('SUM', x)", "AFNumber_Format(1", "AFUnknown()", "AFMakeNumber(\"a\\n\")"] {
            assert_eq!(after("", s), "not plain", "{s}");
        }
    }

    #[test]
    fn times_and_dates_match_both_ways() {
        for t in [0.0, -1.0, 951_782_400_000.0, 4_102_444_799_999.0, -62_135_596_800_000.0] {
            let m = moment_of(t);
            assert_eq!(time_of([m.year, m.month, m.day, m.hour, m.minute, m.second, m.ms].map(|v| v as f64)), t);
        }
        assert_eq!(moment_of(0.0).weekday, 4);
    }
}
