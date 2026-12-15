//! JavaScript string and number behavior that the table must reproduce exactly, so that a file
//! reads and changes the same way in the web terminal and in LineLeaf.

use std::cmp::Ordering;

/// `\s` and `String.prototype.trim` in JavaScript: WhiteSpace and LineTerminator.
pub fn is_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// `String.prototype.trim`.
pub fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// The length of a string as JavaScript counts it, in UTF-16 code units.
pub fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The default order of `Array.prototype.sort`, which compares UTF-16 code units.
pub fn compare_utf16(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// `JSON.stringify` for a string.
pub fn stringify(text: &str) -> String {
    serde_json::to_string(text).expect("a string always serializes")
}

fn digits(bytes: &[u8]) -> usize {
    bytes.iter().take_while(|b| b.is_ascii_digit()).count()
}

/// `/^-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?$/`: a JSON number.
pub fn is_number(text: &str) -> bool {
    let mut rest = text.as_bytes();
    if let [b'-', tail @ ..] = rest {
        rest = tail;
    }
    match rest {
        [b'0', tail @ ..] => rest = tail,
        [b'1'..=b'9', ..] => rest = &rest[digits(rest)..],
        _ => return false,
    }
    if let [b'.', tail @ ..] = rest {
        let count = digits(tail);
        if count == 0 {
            return false;
        }
        rest = &tail[count..];
    }
    if let [b'e' | b'E', tail @ ..] = rest {
        let tail = match tail {
            [b'+' | b'-', more @ ..] => more,
            _ => tail,
        };
        let count = digits(tail);
        if count == 0 {
            return false;
        }
        rest = &tail[count..];
    }
    rest.is_empty()
}

/// `/^-?\d+$/`.
pub fn is_integer(text: &str) -> bool {
    let rest = text.strip_prefix('-').unwrap_or(text);
    !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit())
}

/// `/^-?\d+(?:\.(\d+))?$/`: returns the digits after the point, empty without a point, or None.
pub fn plain_decimal(text: &str) -> Option<&str> {
    let rest = text.strip_prefix('-').unwrap_or(text);
    let whole = digits(rest.as_bytes());
    if whole == 0 {
        return None;
    }
    match &rest[whole..] {
        "" => Some(""),
        tail => {
            let fraction = tail.strip_prefix('.')?;
            (!fraction.is_empty() && fraction.bytes().all(|b| b.is_ascii_digit()))
                .then_some(fraction)
        }
    }
}

/// `Number(text)` for text that is a JSON number.
pub fn number(text: &str) -> f64 {
    text.parse().unwrap_or(f64::NAN)
}

/// Compares two integers written in decimal, like JavaScript's `BigInt`.
pub fn compare_integers(a: &str, b: &str) -> Ordering {
    fn parse(text: &str) -> (bool, &str) {
        let (negative, digits) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let digits = digits.trim_start_matches('0');
        (negative && !digits.is_empty(), digits)
    }
    let (a_negative, a_digits) = parse(a);
    let (b_negative, b_digits) = parse(b);
    let magnitude = a_digits
        .len()
        .cmp(&b_digits.len())
        .then_with(|| a_digits.cmp(b_digits));
    match (a_negative, b_negative) {
        (false, false) => magnitude,
        (true, true) => magnitude.reverse(),
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
    }
}

/// `Number(value.toFixed(places))`: rounds the exact decimal value, with ties away from zero.
pub fn to_fixed(value: f64, places: usize) -> f64 {
    if !value.is_finite() || value.abs() >= 1e21 {
        return value;
    }
    // Every finite double has an exact decimal expansion of at most 1074 fraction digits.
    let exact = format!("{:.1100}", value.abs());
    let (whole, fraction) = exact.split_once('.').expect("a fixed-point number");
    let mut digits: Vec<u8> = whole.bytes().chain(fraction.bytes().take(places)).collect();
    if fraction.as_bytes()[places] >= b'5' {
        let mut index = digits.len();
        loop {
            if index == 0 {
                digits.insert(0, b'1');
                break;
            }
            index -= 1;
            if digits[index] == b'9' {
                digits[index] = b'0';
            } else {
                digits[index] += 1;
                break;
            }
        }
    }
    let point = digits.len() - places;
    let text = format!(
        "{}{}.{}",
        if value < 0.0 { "-" } else { "" },
        std::str::from_utf8(&digits[..point]).expect("ASCII digits"),
        std::str::from_utf8(&digits[point..]).expect("ASCII digits"),
    );
    text.parse().unwrap_or(value)
}

/// `Intl.ListFormat('en')` for a conjunction: `a`, `a and b`, `a, b, and c`.
pub fn list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => format!("{a} and {b}"),
        [head @ .., last] => format!("{}, and {last}", head.join(", ")),
    }
}

/// `count.toLocaleString()` in English: digits grouped by thousands.
pub fn grouped(count: usize) -> String {
    let digits = count.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// `value.toLocaleString(undefined, { maximumFractionDigits: 8 })` in English.
pub fn decimal(value: f64) -> String {
    let rounded = to_fixed(value, 8);
    let text = format!("{}", rounded.abs());
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let whole = whole
        .parse::<usize>()
        .map(grouped)
        .unwrap_or_else(|_| whole.to_owned());
    let sign = if rounded < 0.0 { "-" } else { "" };
    if fraction.is_empty() {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole}.{fraction}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_follow_the_json_grammar() {
        for good in ["0", "-0", "1.50", "-3e5", "1E+2", "9007199254740993", "0.0"] {
            assert!(is_number(good), "{good}");
        }
        for bad in ["007", "1,5", "", "-", "1.", ".5", "1e", "+1", "1 ", "0x1"] {
            assert!(!is_number(bad), "{bad}");
        }
    }

    #[test]
    fn to_fixed_rounds_ties_away_from_zero() {
        assert_eq!(to_fixed(0.125, 2), 0.13);
        assert_eq!(to_fixed(-0.125, 2), -0.13);
        assert_eq!(to_fixed(1.005, 2), 1.0);
        assert_eq!(to_fixed(9.995, 2), 9.99);
        assert_eq!(to_fixed(99.5, 0), 100.0);
        assert_eq!(to_fixed(0.1 + 0.2, 1), 0.3);
    }

    #[test]
    fn integers_compare_like_bigint() {
        assert_eq!(compare_integers("-0", "0"), Ordering::Equal);
        assert_eq!(
            compare_integers("9007199254740993", "9007199254740992"),
            Ordering::Greater
        );
        assert_eq!(compare_integers("-10", "-9"), Ordering::Less);
    }

    #[test]
    fn trim_and_lists_match_javascript() {
        assert_eq!(trim("\u{FEFF} a\u{A0}"), "a");
        assert_eq!(trim("\u{85}a"), "\u{85}a");
        assert_eq!(list(&["1".into(), "2".into(), "3".into()]), "1, 2, and 3");
        assert_eq!(grouped(1234567), "1,234,567");
        assert_eq!(decimal(1234.5), "1,234.5");
    }
}
