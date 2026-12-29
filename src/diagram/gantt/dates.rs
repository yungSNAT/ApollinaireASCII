// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Dates, lengths and axis labels for Gantt charts, in milliseconds since 1970.

use crate::Result;

pub(super) const SECOND: i64 = 1_000;
pub(super) const MINUTE: i64 = 60 * SECOND;
pub(super) const HOUR: i64 = 60 * MINUTE;
pub(super) const DAY: i64 = 24 * HOUR;
/// The longest task: 100 years.
pub(super) const MAX_SPAN: i64 = 36_525 * DAY;

pub(super) const WEEKDAYS: [&str; 7] = [
    "sunday",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
];
pub(super) const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// Days since 1970-01-01 of a proleptic Gregorian date.
pub(super) fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The year, month and day of a day count since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

fn days_in_month(year: i64, month: i64) -> i64 {
    days_from_civil(year + i64::from(month == 12), month % 12 + 1, 1)
        - days_from_civil(year, month, 1)
}

/// The fields of a `dateFormat`, longest first where one starts another.
const FIELDS: [&str; 17] = [
    "YYYY", "MMMM", "MMM", "SSS", "YY", "MM", "DD", "HH", "mm", "ss", "SS", "M", "D", "H", "m",
    "s", "S",
];

/// Whether a `dateFormat` names a date, not only a time or a count since 1970. `None` when it
/// names neither, has a field twice or one this does not read, or has a day or month with no year, which
/// Mermaid takes from today.
pub(super) fn names_date(format: &str) -> Option<bool> {
    if let "X" | "x" = format {
        return Some(false);
    }
    let rest = (FIELDS.iter()).fold(format.to_owned(), |rest, field| rest.replacen(field, "", 1));
    let unread = |c: char| c == '[' || c.is_ascii_alphabetic() && c != 'T';
    let [year, month, day] = ["YY", "M", "D"].map(|field| format.contains(field));
    if rest == format || rest.contains(unread) || (day && !month) {
        return None;
    }
    (year || !month).then_some(year)
}

/// Read `text` as a date in a `dateFormat`, as milliseconds since 1970: a count of seconds (`X`)
/// or milliseconds (`x`), or fields such as `YYYY`, `MMM`, `DD`, `H` and `SSS` and literal
/// characters. A field of 1 letter takes 1 or 2 digits. A day or month left out is the first, and a time alone is on 1 January 1970.
pub(super) fn parse_date(format: &str, text: &str) -> Option<i64> {
    if let "X" | "x" = format {
        let unit = if format == "X" { SECOND } else { 1 };
        let digits = text.bytes().all(|b| b.is_ascii_digit()).then_some(text)?;
        // The last moment Mermaid's dates hold.
        return (digits.parse::<i64>().ok()?.checked_mul(unit))
            .filter(|at| *at <= 100_000_000 * DAY);
    }
    let (mut f, mut t) = (format, text);
    let (mut year, mut month, mut day, mut time) = (1970, 1, 1, 0);
    while !f.is_empty() {
        let token = FIELDS.into_iter().find(|token| f.starts_with(token));
        let Some(token) = token else {
            t = t.strip_prefix(f.chars().next()?)?;
            f = &f[1..];
            continue;
        };
        f = &f[token.len()..];
        if token.starts_with("MMM") {
            // A month's name, whole or its first 3 letters.
            let named = |name: &str| {
                let name = if token == "MMM" { &name[..3] } else { name };
                let head = t.get(..name.len())?;
                head.eq_ignore_ascii_case(name).then_some(name.len())
            };
            let found = (1..)
                .zip(MONTHS)
                .find_map(|(at, name)| Some((at, named(name)?)));
            let (at, length) = found?;
            month = at;
            t = &t[length..];
            continue;
        }
        let digits = t.bytes().take_while(u8::is_ascii_digit).count();
        let (least, most) = match token {
            "S" => (1, 1),
            _ if token.len() == 1 => (1, 2),
            _ => (token.len(), token.len()),
        };
        if digits < least {
            return None;
        }
        let (digits, after) = t.split_at(digits.min(most));
        t = after;
        let value: i64 = digits.parse().ok()?;
        let (unit, most) = match token {
            "HH" | "H" => (HOUR, 23),
            "mm" | "m" => (MINUTE, 59),
            "ss" | "s" => (SECOND, 59),
            "SSS" => (1, 999),
            "SS" => (10, 99),
            "S" => (100, 9),
            _ => (0, 9999),
        };
        match token {
            "YYYY" => year = value,
            // As Mermaid's date library reads 2 digits.
            "YY" => year = value + if value > 68 { 1900 } else { 2000 },
            "MM" | "M" => month = value,
            "DD" | "D" => day = value,
            _ => time += value * unit,
        }
        if value > most {
            return None;
        }
    }
    if !t.is_empty()
        || !(1..=12).contains(&month)
        || !(1..=days_in_month(year, month)).contains(&day)
    {
        return None;
    }
    Some(days_from_civil(year, month, day) * DAY + time)
}

/// A task's length: milliseconds, or calendar months.
#[derive(Clone, Copy)]
pub(super) enum Length {
    Fixed(i64),
    Months(i64),
}

/// A length as Mermaid writes one: a number (`3`, `1.5`) and `ms`, `s`, `m`, `h`, `d`, `w`, `M`
/// (calendar months) or `y` (12 months). As in Mermaid, days are rounded to whole days, and
/// months and years are cut to whole ones. A length over 100
/// years is kept just over, so the task is refused for its length.
pub(super) fn parse_length(text: &str) -> Option<Length> {
    let split = text.find(|c: char| !c.is_ascii_digit() && c != '.')?;
    let (number, unit) = text.split_at(split);
    let (whole, fraction) = number.split_once('.').unwrap_or((number, "0"));
    if whole.is_empty() || fraction.is_empty() || fraction.contains('.') {
        return None;
    }
    let unit = match unit {
        "ms" => 1,
        "s" => SECOND,
        "m" => MINUTE,
        "h" => HOUR,
        "d" => DAY,
        "w" => 7 * DAY,
        "M" | "y" => {
            let per = if unit == "y" { 12 } else { 1 };
            let count = whole.parse::<i64>().unwrap_or(i64::MAX).min(1201);
            return Some(Length::Months((count * per).min(1201)));
        }
        _ => return None,
    };
    let number: f64 = number.parse().ok()?;
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    let whole = |number: f64| number.round().min((MAX_SPAN + DAY) as f64) as i64;
    // A week is 7 days, rounded together.
    Some(Length::Fixed(if unit >= DAY {
        whole(number * (unit / DAY) as f64)
            .saturating_mul(DAY)
            .min(MAX_SPAN + DAY)
    } else {
        whole(number * unit as f64)
    }))
}

/// `at` plus `months` calendar months, the day held to the new month's last day as Mermaid's
/// date library does.
pub(super) fn add_months(at: i64, months: i64) -> i64 {
    let (year, month, day) = civil_from_days(at.div_euclid(DAY));
    let total = year * 12 + month - 1 + months;
    let (year, month) = (total.div_euclid(12), total.rem_euclid(12) + 1);
    days_from_civil(year, month, day.min(days_in_month(year, month))) * DAY + at.rem_euclid(DAY)
}

/// `at` written in a d3-style `axisFormat`.
pub(super) fn format_axis(line: usize, format: &str, at: i64) -> Result<String> {
    let days = at.div_euclid(DAY);
    let (year, month, day) = civil_from_days(days);
    let time = at.rem_euclid(DAY);
    // Days since Sunday and since Monday, and since 1 January.
    let [sunday, monday] = [4, 3].map(|first| (days + first).rem_euclid(7));
    let of_year = days - days_from_civil(year, 1, 1);
    // The Thursday of the ISO week, which is in the week's year.
    let thursday = days - monday + 3;
    let iso_year = civil_from_days(thursday).0;
    let capital = |name: &str| name[..1].to_ascii_uppercase() + &name[1..];
    let weekday = capital(WEEKDAYS[sunday as usize]);
    let month_name = MONTHS[month as usize - 1];
    let (hour, half) = (time / HOUR, if time < 12 * HOUR { "AM" } else { "PM" });
    let mut out = String::new();
    let mut chars = format.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let pad = chars.next_if(|c| matches!(c, '-' | '_' | '0'));
        // As in Mermaid, a % at the end writes nothing.
        let Some(field) = chars.next() else {
            break;
        };
        let (value, width) = match field {
            'Y' => (year, 4),
            'y' => (year.rem_euclid(100), 2),
            'G' => (iso_year, 4),
            'g' => (iso_year.rem_euclid(100), 2),
            'm' => (month, 2),
            'd' | 'e' => (day, 2),
            'j' => (of_year + 1, 3),
            'U' => ((of_year + 7 - sunday) / 7, 2),
            'W' => ((of_year + 7 - monday) / 7, 2),
            'V' => ((thursday - days_from_civil(iso_year, 1, 1)) / 7 + 1, 2),
            'u' => (monday + 1, 1),
            'w' => (sunday, 1),
            'q' => ((month + 2) / 3, 1),
            'H' => (hour, 2),
            'I' => ((hour + 11) % 12 + 1, 2),
            'M' => (time / MINUTE % 60, 2),
            'S' => (time / SECOND % 60, 2),
            'L' => (time % SECOND, 3),
            'f' => (time % SECOND * 1000, 6),
            's' => (at.div_euclid(SECOND), 1),
            'Q' => (at, 1),
            _ => {
                match field {
                    'b' => out.push_str(&month_name[..3]),
                    'B' => out.push_str(month_name),
                    'a' => out.push_str(&weekday[..3]),
                    'A' => out.push_str(&weekday),
                    'p' => out.push_str(half),
                    'c' => out.push_str(&format_axis(line, "%x, %X", at)?),
                    'x' => out.push_str(&format_axis(line, "%-m/%-d/%Y", at)?),
                    'X' => out.push_str(&format_axis(line, "%-I:%M:%S %p", at)?),
                    '%' => out.push('%'),
                    _ => {
                        return Err(format!(
                            "Line {line}: axisFormat %{field} is not drawn; %Y, %m, %d, %b, %a, %H and %M are common ones"
                        ));
                    }
                }
                continue;
            }
        };
        out.push_str(&match pad {
            Some('-') => value.to_string(),
            Some('_') => format!("{value:width$}"),
            None if field == 'e' => format!("{value:width$}"),
            _ => format!("{value:0width$}"),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{DAY, add_months, days_from_civil, format_axis, parse_date};

    #[test]
    fn adds_calendar_months_holding_the_day_to_the_month_end() {
        let at = |y, m, d| days_from_civil(y, m, d) * DAY + 5;
        assert_eq!(add_months(at(2024, 2, 29), 12), at(2025, 2, 28));
        assert_eq!(add_months(at(2026, 1, 31), 1), at(2026, 2, 28));
        assert_eq!(add_months(at(2026, 11, 15), 3), at(2027, 2, 15));
        assert_eq!(add_months(at(1969, 12, 31), 2), at(1970, 2, 28));
    }

    #[test]
    fn a_field_takes_as_many_digits_as_its_letters() {
        let clock = |time: i64| Some(days_from_civil(2026, 12, 15) * DAY + time);
        for (format, text, at) in [
            ("D/M/YYYY", "15/12/2026", clock(0)),
            ("DD/M/YYYY", "5/12/2026", None),
            ("YYYYMMDD s.S", "20261215 5.7", clock(5700)),
            ("YYYYMMDD s.S", "20261215 5.72", None),
            ("YYYYMMDD s.SS", "20261215 5.72", clock(5720)),
            ("YYYYMMDD s.SSS", "20261215 5.721", clock(5721)),
        ] {
            assert_eq!(parse_date(format, text), at, "{format} {text}");
        }
    }

    #[test]
    fn an_axis_writes_weeks_and_halves_of_the_day() {
        for (day, time, written) in [
            ((2026, 1, 4), 43_199, "2026 01 01 00 004 7 0 11 AM"),
            ((2027, 1, 1), 43_200, "2026 53 00 00 001 5 5 12 PM"),
            ((2024, 12, 31), 300, "2025 01 52 53 366 2 2 12 AM"),
            ((2026, 3, 11), 46_800, "2026 11 10 10 070 3 3 01 PM"),
        ] {
            let at = days_from_civil(day.0, day.1, day.2) * DAY + time * 1000;
            let axis = format_axis(1, "%G %V %U %W %j %u %w %I %p", at);
            assert_eq!(axis.as_deref(), Ok(written));
        }
    }
}
