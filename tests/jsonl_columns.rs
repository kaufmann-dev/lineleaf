//! Port of the web terminal's `test/jsonl-columns.test.js`, case for case.

use std::collections::HashSet;

use lineleaf::jsonl::columns::{
    Kind, Stats, WidthRequest, choice_hue, choice_hues, column_kind, column_stats, column_widths,
    decimal_pad, decimal_places, fitted_width, list_items, list_source, list_text, value_counts,
};
use lineleaf::jsonl::dates::{date_text, entered_date, parse_date, shown_text};
use lineleaf::jsonl::document::{Cell, parse_document};

/// The cells of column `v` for the given JSON values, one row each.
fn cells_of(values: &[&str]) -> Vec<Option<Cell>> {
    let text: Vec<String> = values
        .iter()
        .map(|value| format!("{{\"v\":{value}}}"))
        .collect();
    let doc = parse_document(&text.join("\n"));
    doc.row_lines()
        .map(|line| line.cells.as_ref().unwrap().get("v").cloned())
        .collect()
}

fn refs(cells: &[Option<Cell>]) -> Vec<Option<&Cell>> {
    cells.iter().map(Option::as_ref).collect()
}

fn kind(values: &[&str]) -> Kind {
    column_kind(&refs(&cells_of(values)))
}

fn text(value: &str) -> String {
    serde_json::to_string(value).unwrap()
}

#[test]
fn column_kinds_follow_their_values() {
    assert_eq!(kind(&["null", "\"\""]), Kind::Empty);
    assert_eq!(column_kind(&[None]), Kind::Empty);
    assert_eq!(kind(&["1", "null", "2.5"]), Kind::Number);
    assert_eq!(kind(&["true", "null", "false"]), Kind::Boolean);
    assert_eq!(
        kind(&["\"2026-12-01\"", "null", "\"2028-02-29\""]),
        Kind::Date
    );
    assert_eq!(kind(&["[\"a\"]", "[]", "null"]), Kind::List);
    assert_eq!(
        kind(&["\"open\"", "\"paid\"", "\"open\"", "\"paid\"", "null"]),
        Kind::Choice
    );

    assert_eq!(kind(&["\"2026-12-01\"", "\"2026-02-30\""]), Kind::Text);
    assert_eq!(
        kind(&["\"2026-12-01\"", "\"2026-12-01T10:00:00Z\""]),
        Kind::Text
    );
    let mut dates = vec!["\"2026-12-01\""; 6];
    dates.extend(["\"later\""; 6]);
    assert_eq!(kind(&dates), Kind::Text);
    assert_eq!(kind(&["1", "\"1\""]), Kind::Mixed);
    assert_eq!(kind(&["true", "1"]), Kind::Mixed);
    assert_eq!(kind(&["[\"a\"]", "[1]"]), Kind::Mixed);
    assert_eq!(kind(&["{\"a\":1}"]), Kind::Mixed);
    // Too few values, one value, unique values, long values, and several lines are not choices.
    assert_eq!(kind(&["\"a\"", "\"b\"", "\"a\""]), Kind::Text);
    assert_eq!(kind(&["\"a\""; 4]), Kind::Text);
    assert_eq!(
        kind(&["\"a\"", "\"b\"", "\"c\"", "\"d\"", "\"a\""]),
        Kind::Text
    );
    let long = text(&"x".repeat(25));
    let mut values = vec![long.as_str(); 8];
    values.extend(["\"a\""; 8]);
    assert_eq!(kind(&values), Kind::Text);
    let mut values = vec!["\"a\\nb\""; 4];
    values.extend(["\"c\""; 4]);
    assert_eq!(kind(&values), Kind::Text);
    let thirteen: Vec<String> = (0..13).map(|index| text(&format!("v{index}"))).collect();
    let thirteen: Vec<&str> = thirteen.iter().map(String::as_str).collect();
    assert_eq!(
        kind(&[thirteen.clone(), thirteen.clone(), thirteen.clone()].concat()),
        Kind::Text
    );
    assert_eq!(
        kind(&[&thirteen[1..], &thirteen[1..]].concat()),
        Kind::Choice
    );
}

#[test]
fn dates_are_entered_day_first_and_stored_year_first() {
    assert_eq!(date_text("2026-12-31"), "31.12.2026");
    for entered in [
        "31.3.2027",
        "31.03.27",
        " 31. 03. 2027 ",
        "31/3/2027",
        "31-03-2027",
        "31,3,2027",
        "31032027",
        "2027-03-31",
    ] {
        assert_eq!(
            parse_date(entered).as_deref(),
            Some("2027-03-31"),
            "{entered}"
        );
    }
    for entered in [
        "",
        "31.3.",
        "03/31/2027",
        "30.2.2027",
        "0.1.2027",
        "31.3.202",
        "310327",
        "2027-02-30",
        "soon",
    ] {
        assert_eq!(parse_date(entered), None, "{entered}");
    }
    assert_eq!(
        entered_date("1.2.27", Kind::Date).as_deref(),
        Some("2027-02-01")
    );
    assert_eq!(
        entered_date("1.2.2027", Kind::Empty).as_deref(),
        Some("2027-02-01")
    );
    for entered in ["1.2.27", "01022027", "1-2-2027", "30.2.2027"] {
        assert_eq!(entered_date(entered, Kind::Empty), None, "{entered}");
    }
    assert_eq!(entered_date("1.2.2027", Kind::Text), None);
    let cells = cells_of(&["\"2026-12-31\"", "\"later\""]);
    let (date, other) = (cells[0].as_ref(), cells[1].as_ref());
    assert_eq!(shown_text(date, Some(column_kind(&[date]))), "31.12.2026");
    assert_eq!(shown_text(date, Some(Kind::Text)), "2026-12-31");
    assert_eq!(shown_text(other, Some(Kind::Date)), "later");
    assert_eq!(shown_text(None, Some(Kind::Date)), "");
}

fn natural(widths: &[f32]) -> Vec<WidthRequest> {
    widths
        .iter()
        .map(|&natural| WidthRequest {
            natural,
            resized: None,
        })
        .collect()
}

#[test]
fn column_widths_follow_content_fill_spare_room_and_keep_user_widths() {
    assert_eq!(
        column_widths(&natural(&[40.0, 100.0]), 1000.0),
        [72.0, 100.0]
    );
    // Only columns whose content needs more than the base width grow.
    assert_eq!(
        column_widths(&natural(&[100.0, 620.0]), 1000.0),
        [100.0, 620.0]
    );
    assert_eq!(
        column_widths(&natural(&[520.0, 420.0]), 790.0),
        [420.0, 370.0]
    );
    assert_eq!(column_widths(&natural(&[5000.0]), 3000.0), [960.0]);
    assert_eq!(
        column_widths(&natural(&[900.0, 900.0]), 300.0),
        [320.0, 320.0]
    );
    let resized = [
        WidthRequest {
            natural: 900.0,
            resized: Some(50.0),
        },
        WidthRequest {
            natural: 400.0,
            resized: None,
        },
    ];
    assert_eq!(column_widths(&resized, 600.0), [50.0, 400.0]);
    assert!(column_widths(&[], 100.0).is_empty());
    assert_eq!(
        [10.0, 500.0, 5000.0].map(fitted_width),
        [72.0, 500.0, 960.0]
    );
}

#[test]
fn choice_values_are_counted_and_keep_distinct_stable_hues() {
    let cells = cells_of(&[
        "\"open\"", "\"paid\"", "null", "\"open\"", "\"\"", "\"late\"",
    ]);
    let counts: Vec<(String, usize)> = value_counts(&refs(&cells)).into_iter().collect();
    assert_eq!(
        counts,
        [("late".into(), 1), ("open".into(), 2), ("paid".into(), 1)]
    );
    let hues = choice_hues(["paid", "open", "late"]);
    assert_eq!(hues.values().collect::<HashSet<_>>().len(), 3);
    assert_eq!(hues, choice_hues(["late", "paid", "open"]));
    // A value whose own hue is free does not move when another value with a different hue is added.
    let free = "abcdefghij"
        .chars()
        .map(String::from)
        .find(|value| !hues.values().any(|&hue| hue == choice_hue(value)))
        .unwrap();
    let extended = choice_hues(["paid", "open", "late", free.as_str()]);
    for (value, hue) in &hues {
        assert_eq!(extended[value], *hue, "{value}");
    }
    let letters: Vec<String> = "abcdefghijkl".chars().map(String::from).collect();
    for hue in choice_hues(letters.iter().map(String::as_str)).values() {
        assert!(*hue < 6);
    }
}

#[test]
fn decimals_align_and_numbers_are_summarized() {
    assert_eq!(
        decimal_places(&refs(&cells_of(&["1.5", "20", "3.125", "1e3", "null"]))),
        3
    );
    assert_eq!(decimal_places(&refs(&cells_of(&["0.123456789"]))), 6);
    assert_eq!(decimal_pad("940", 2), ".00");
    assert_eq!(decimal_pad("-1.5", 2), "0");
    assert_eq!(decimal_pad("1.25", 2), "");
    assert_eq!(decimal_pad("940", 0), "");
    assert_eq!(decimal_pad("1e3", 2), "");
    let stats = |values: &[&str]| column_stats(&refs(&cells_of(values)));
    assert_eq!(
        stats(&["0.1", "0.2", "null", "\"text\""]),
        Some(Stats {
            count: 2,
            sum: 0.3,
            average: 0.15
        })
    );
    assert_eq!(
        stats(&["1", "1", "2"]),
        Some(Stats {
            count: 3,
            sum: 4.0,
            average: 1.33
        })
    );
    assert_eq!(stats(&["null"]), None);
    assert_eq!(stats(&["1", "1789012345678901234"]), None);
    assert_eq!(stats(&["1", "1e999"]), None);
}

#[test]
fn lists_are_edited_as_comma_separated_text_when_it_reads_back_unchanged() {
    let cells = cells_of(&[
        "[\"a\",\"b c\"]",
        "[]",
        "[\"a,b\"]",
        "[\" a\"]",
        "[\"\"]",
        "[1]",
        "{\"a\":1}",
        "\"[]\"",
    ]);
    let [plain, empty, comma, padded, blank, numbers, object, string] =
        <[Option<Cell>; 8]>::try_from(cells).unwrap();
    assert_eq!(
        list_items(plain.as_ref()),
        Some(vec!["a".to_string(), "b c".to_string()])
    );
    assert_eq!(list_text(plain.as_ref()).as_deref(), Some("a, b c"));
    assert_eq!(
        list_source(&list_text(plain.as_ref()).unwrap()),
        plain.as_ref().unwrap().source
    );
    assert_eq!(list_text(empty.as_ref()).as_deref(), Some(""));
    for cell in [&comma, &padded, &blank, &numbers, &object, &string, &None] {
        assert_eq!(list_text(cell.as_ref()), None);
    }
    for cell in [&numbers, &object, &string, &None] {
        assert_eq!(list_items(cell.as_ref()), None);
    }
    assert_eq!(list_source(" a ,, b\nc "), "[\"a\",\"b\",\"c\"]");
    assert_eq!(list_source(""), "[]");
}
