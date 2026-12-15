//! Dates are stored as YYYY-MM-DD, so their text sorts by time, and are shown and entered as
//! DD.MM.YYYY. Port of the web terminal's `public/js/jsonl-dates.mjs`.

use super::document::Cell;
use super::js;

fn all_digits(text: &str) -> bool {
    text.bytes().all(|b| b.is_ascii_digit())
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400) => {
            29
        }
        2 => 28,
        _ => 0,
    }
}

/// A valid calendar day written as YYYY-MM-DD.
pub fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let (year, month, day) = (&text[..4], &text[5..7], &text[8..]);
    if !(all_digits(year) && all_digits(month) && all_digits(day)) {
        return false;
    }
    let [year, month, day] = [year, month, day].map(|part| part.parse::<u32>().unwrap_or(0));
    day >= 1 && day <= days_in_month(year, month)
}

/// YYYY-MM-DD as DD.MM.YYYY.
pub fn date_text(date: &str) -> String {
    date.split('-').rev().collect::<Vec<_>>().join(".")
}

fn is_separator(c: char) -> bool {
    js::is_space(c) || matches!(c, '.' | ',' | '/' | '-')
}

/// Splits text into maximal runs of ASCII digits and of separators. None if anything else occurs.
fn runs(text: &str) -> Option<Vec<(bool, &str)>> {
    let mut out: Vec<(bool, &str)> = Vec::new();
    let mut start = 0;
    let mut current: Option<bool> = None;
    for (index, c) in text.char_indices() {
        let digit = c.is_ascii_digit();
        if !digit && !is_separator(c) {
            return None;
        }
        if current.is_some_and(|run| run != digit) {
            out.push((current.unwrap_or(digit), &text[start..index]));
            start = index;
        }
        current = Some(digit);
    }
    if let Some(digit) = current {
        out.push((digit, &text[start..]));
    }
    Some(out)
}

fn pad(part: &str, width: usize, fill: &str) -> String {
    if part.len() >= width {
        return part.to_owned();
    }
    let needed = width - part.len();
    let prefix: String = fill.chars().cycle().take(needed).collect();
    format!("{prefix}{part}")
}

/// The stored form of an entered date, or None when the text is not a date.
pub fn parse_date(text: &str) -> Option<String> {
    let entered = js::trim(text);
    if is_date(entered) {
        return Some(entered.to_owned());
    }
    let parts = match runs(entered)?.as_slice() {
        [
            (true, day),
            (false, _),
            (true, month),
            (false, _),
            (true, year),
        ] if (1..=2).contains(&day.len())
            && (1..=2).contains(&month.len())
            && matches!(year.len(), 2 | 4) =>
        {
            Some((*day, *month, *year))
        }
        [(true, all)] if all.len() == 8 => Some((&all[..2], &all[2..4], &all[4..])),
        _ => None,
    };
    let (day, month, year) = parts?;
    let date = format!(
        "{}-{}-{}",
        pad(year, 4, "20"),
        pad(month, 2, "0"),
        pad(day, 2, "0")
    );
    is_date(&date).then_some(date)
}

/// The date to store for text entered in a column. A column without values becomes a date
/// column only when the text is clearly a date.
pub fn entered_date(text: &str, kind: super::columns::Kind) -> Option<String> {
    use super::columns::Kind;
    match kind {
        Kind::Date => parse_date(text),
        Kind::Empty if is_dotted_date(js::trim(text)) => parse_date(text),
        _ => None,
    }
}

/// `/^\d{1,2}\.\d{1,2}\.\d{4}$/`.
fn is_dotted_date(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    matches!(parts.as_slice(), [day, month, year]
        if (1..=2).contains(&day.len()) && (1..=2).contains(&month.len()) && year.len() == 4
            && all_digits(day) && all_digits(month) && all_digits(year))
}

/// The start that all stored dates of a written day, month, or year share, or None.
pub fn date_prefix(text: &str) -> Option<String> {
    // /^\d{4}(?:-\d{2}){0,2}$/
    let mut parts = text.split('-');
    let year = parts.next().unwrap_or_default();
    let rest: Vec<&str> = parts.collect();
    if year.len() == 4
        && all_digits(year)
        && rest.len() <= 2
        && rest.iter().all(|part| part.len() == 2 && all_digits(part))
    {
        return Some(text.to_owned());
    }
    // /^(?:(?:(\d{1,2})\.)?(\d{1,2})\.)?(\d{4})$/
    let parts: Vec<&str> = text.split('.').collect();
    let short = |part: &&str| (1..=2).contains(&part.len()) && all_digits(part);
    let full = |part: &&str| part.len() == 4 && all_digits(part);
    let (day, month, year) = match parts.as_slice() {
        [year] if full(year) => (None, None, *year),
        [month, year] if short(month) && full(year) => (None, Some(*month), *year),
        [day, month, year] if short(day) && short(month) && full(year) => {
            (Some(*day), Some(*month), *year)
        }
        _ => return None,
    };
    Some(
        [Some(year), month, day]
            .into_iter()
            .flatten()
            .map(|part| pad(part, 2, "0"))
            .collect::<Vec<_>>()
            .join("-"),
    )
}

/// A cell's text as its column shows it.
pub fn shown_text(cell: Option<&Cell>, kind: Option<super::columns::Kind>) -> String {
    let Some(cell) = cell else {
        return String::new();
    };
    if kind == Some(super::columns::Kind::Date) && is_date(&cell.text) {
        date_text(&cell.text)
    } else {
        cell.text.clone()
    }
}
