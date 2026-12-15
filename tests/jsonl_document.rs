//! Port of the web terminal's `test/jsonl-document.test.js`, case for case.

use std::collections::{HashMap, HashSet};

use lineleaf::jsonl::columns::Kind;
use lineleaf::jsonl::document::{
    Direction, Document, Place, Sort, cell_source, column_filter, parse_document, skipped_summary,
};

fn jsonl(rows: &[&str]) -> String {
    rows.iter().map(|row| format!("{row}\n")).collect()
}

fn ids(doc: &Document) -> Vec<u64> {
    doc.lines.iter().map(|line| line.id).collect()
}

#[test]
fn parsing_keeps_column_order_exact_values_and_unusable_lines() {
    let text = "{\"name\":\"Revenue\",\"2024\":1.50,\"2025\":1789012345678901234}\r\n\r\nnot json\n[1,2]\n\
                {\"__proto__\":\"a\",\"constructor\":{\"x\":[1,{\"y\":\"},\"}]},\"name\":\"q\\\"uo,te: \\u00e9\"}\n\"text\"";
    let doc = parse_document(text);
    assert_eq!(
        doc.columns,
        ["name", "2024", "2025", "__proto__", "constructor"]
    );
    assert_eq!(
        doc.row_lines().map(|line| line.id).collect::<Vec<_>>(),
        [0, 4]
    );
    assert_eq!(doc.skipped, [3, 4, 6]);
    assert_eq!(doc.cell(0, "2024").unwrap().text, "1.50");
    assert_eq!(doc.cell(0, "2025").unwrap().text, "1789012345678901234");
    assert_eq!(doc.cell(4, "__proto__").unwrap().text, "a");
    assert_eq!(
        doc.cell(4, "constructor").unwrap().source,
        r#"{"x":[1,{"y":"},"}]}"#
    );
    assert_eq!(doc.cell(4, "name").unwrap().text, "q\"uo,te: é");
    assert!(doc.cell(0, "constructor").is_none());
    assert_eq!(doc.serialize(), text);

    for unchanged in ["", "\n", "{}", "{}\n", " \n{ \"a\" : 1 }\n\n"] {
        assert_eq!(
            parse_document(unchanged).serialize(),
            unchanged,
            "{unchanged:?}"
        );
    }
    assert!(parse_document("").columns.is_empty());

    assert_eq!(skipped_summary(&[]), "");
    assert_eq!(
        skipped_summary(&[4]),
        "Line 4 is not a JSON object. It stays in the file but is not shown."
    );
    assert!(skipped_summary(&[4, 9, 12]).starts_with("Lines 4, 9, and 12 are not JSON objects."));
    assert!(
        skipped_summary(&[1, 2, 3, 4, 5, 6, 7])
            .starts_with("Lines 1, 2, 3, 4, 5, and 2 more are not")
    );
}

#[test]
fn editing_a_cell_rewrites_only_its_line_and_leaves_the_other_values_exact() {
    let text =
        "{\"id\":1789012345678901234, \"price\":1.50, \"note\":\"x\"}\r\nbroken\n{ \"id\": 2 }\n";
    let doc = parse_document(text);
    let edited = doc.set_cell(0, "note", "two\nlines").unwrap().unwrap();
    assert_eq!(
        edited.serialize(),
        "{\"id\":1789012345678901234,\"price\":1.50,\"note\":\"two\\nlines\"}\r\nbroken\n{ \"id\": 2 }\n"
    );
    assert_eq!(doc.serialize(), text);
    assert!(doc.set_cell(0, "note", "x").unwrap().is_none());
    assert!(doc.set_cell(2, "note", "").unwrap().is_none());
    assert_eq!(
        doc.set_cell(2, "note", "new")
            .unwrap()
            .unwrap()
            .serialize()
            .split('\n')
            .nth(2),
        Some("{\"id\":2,\"note\":\"new\"}")
    );
}

#[test]
fn typed_values_keep_the_type_of_text_cells_and_are_read_like_spreadsheet_cells_otherwise() {
    let doc = parse_document(&jsonl(&[
        r#"{"phone":"0043","amount":1,"empty":null,"mixed":"a","meta":{"a":1}}"#,
        r#"{"phone":null,"amount":null,"empty":"","mixed":2}"#,
    ]));
    assert!(doc.column_is_text("phone"));
    assert!(!doc.column_is_text("mixed"));
    assert!(!doc.column_is_text("empty"));

    let first = |column| doc.cell(0, column);
    let second = |column| doc.cell(1, column);
    assert_eq!(cell_source("12", first("phone"), true).unwrap(), "\"12\"");
    assert_eq!(cell_source("12", second("phone"), true).unwrap(), "\"12\"");
    assert_eq!(cell_source("12", None, true).unwrap(), "\"12\"");
    assert_eq!(cell_source("", first("phone"), true).unwrap(), "null");
    assert_eq!(cell_source("12", first("empty"), false).unwrap(), "12");
    for (typed, source) in [
        (" 1.50 ", "1.50"),
        ("-3e5", "-3e5"),
        ("9007199254740993", "9007199254740993"),
        ("007", "\"007\""),
        ("1,5", "\"1,5\""),
        ("true", "true"),
        ("True", "\"True\""),
        ("null", "\"null\""),
        ("[1, 2]", "[1, 2]"),
        ("{\"a\":\n1}", "{\"a\": 1}"),
        ("{broken", "\"{broken\""),
        (" padded ", "\" padded \""),
        ("2026-12-01", "\"2026-12-01\""),
    ] {
        assert_eq!(
            cell_source(typed, first("amount"), false).unwrap(),
            source,
            "{typed}"
        );
    }
    assert_eq!(
        cell_source("{\"a\":2}", first("meta"), false).unwrap(),
        "{\"a\":2}"
    );
    assert_eq!(
        cell_source("{\"a\":", first("meta"), false).unwrap_err(),
        "Enter valid JSON."
    );
    assert_eq!(
        cell_source("2", first("meta"), false).unwrap_err(),
        "Enter valid JSON."
    );
}

#[test]
fn rows_and_columns_are_added_renamed_and_deleted() {
    let table = parse_document("{\"a\":1,\"b\":\"x\"}\nbroken\n{\"b\":\"y\"}");

    let added = table.add_row(Place::End);
    assert_eq!(
        added.serialize(),
        "{\"a\":1,\"b\":\"x\"}\nbroken\n{\"b\":\"y\"}\n{\"a\":null,\"b\":null}\n"
    );
    assert_ne!(
        added.lines.last().unwrap().id,
        table.lines.last().unwrap().id
    );
    assert_eq!(
        parse_document("{\"a\":1}\r\n")
            .add_row(Place::End)
            .serialize(),
        "{\"a\":1}\r\n{\"a\":null}\r\n"
    );
    assert_eq!(table.delete_row(0).serialize(), "broken\n{\"b\":\"y\"}");
    assert_eq!(parse_document("{\"a\":1}\n").delete_row(0).serialize(), "");
    let readded = added.delete_row(3).add_row(Place::End);
    assert_eq!(
        ids(&readded).into_iter().collect::<HashSet<_>>().len(),
        readded.lines.len()
    );

    assert_eq!(
        table.add_column("c \"d\"", Place::End).serialize(),
        "{\"a\":1,\"b\":\"x\",\"c \\\"d\\\"\":null}\nbroken\n{\"b\":\"y\",\"c \\\"d\\\"\":null}"
    );
    assert_eq!(
        parse_document("")
            .add_column("name", Place::End)
            .serialize(),
        "{\"name\":null}\n"
    );
    let renamed = table.rename_column("a", "amount");
    assert_eq!(
        renamed.serialize(),
        "{\"amount\":1,\"b\":\"x\"}\nbroken\n{\"b\":\"y\"}"
    );
    assert_eq!(renamed.columns, ["amount", "b"]);
    assert_eq!(
        table.delete_column("b").serialize(),
        "{\"a\":1}\nbroken\n{}"
    );

    // Rows and columns go beside a neighbor, and a row without the neighboring key follows the order.
    assert_eq!(
        table.add_row(Place::Before(0)).serialize(),
        "{\"a\":null,\"b\":null}\n{\"a\":1,\"b\":\"x\"}\nbroken\n{\"b\":\"y\"}"
    );
    assert_eq!(
        table.add_row(Place::After(0)).serialize(),
        "{\"a\":1,\"b\":\"x\"}\n{\"a\":null,\"b\":null}\nbroken\n{\"b\":\"y\"}"
    );
    assert_eq!(
        table.add_row(Place::After(2)).serialize(),
        "{\"a\":1,\"b\":\"x\"}\nbroken\n{\"b\":\"y\"}\n{\"a\":null,\"b\":null}\n"
    );
    assert_eq!(
        parse_document("{\"a\":1}\r\n{\"a\":2}\r\n")
            .add_row(Place::Before(1))
            .serialize(),
        "{\"a\":1}\r\n{\"a\":null}\r\n{\"a\":2}\r\n"
    );
    let spaced = parse_document("{ \"a\" : 1.50 }\n{\"a\":2}\n");
    let duplicated = spaced.duplicate_row(0);
    assert_eq!(
        duplicated.serialize(),
        "{ \"a\" : 1.50 }\n{ \"a\" : 1.50 }\n{\"a\":2}\n"
    );
    assert_eq!(
        ids(&duplicated).into_iter().collect::<HashSet<_>>().len(),
        3
    );
    let wide = parse_document("{\"a\":1,\"b\":2,\"2024\":3}\n{\"2024\":4}\n{\"b\":5}\n");
    assert_eq!(
        wide.add_column("n", Place::Before("b")).serialize(),
        "{\"a\":1,\"n\":null,\"b\":2,\"2024\":3}\n{\"n\":null,\"2024\":4}\n{\"n\":null,\"b\":5}\n"
    );
    assert_eq!(
        wide.add_column("n", Place::After("b")).serialize(),
        "{\"a\":1,\"b\":2,\"n\":null,\"2024\":3}\n{\"n\":null,\"2024\":4}\n{\"b\":5,\"n\":null}\n"
    );
    assert_eq!(
        wide.add_column("n", Place::After("2024")).columns,
        ["a", "b", "2024", "n"]
    );

    assert_eq!(
        spaced.set_cell_source(0, "a", "true").unwrap().serialize(),
        "{\"a\":true}\n{\"a\":2}\n"
    );
    assert!(spaced.set_cell_source(0, "a", "1.50").is_none());
    assert!(spaced.set_cell(0, "a", "1.50").unwrap().is_none());

    assert_eq!(
        table.column_name_error("", None),
        Some("Enter a column name.")
    );
    assert_eq!(
        table.column_name_error("a", None),
        Some("A column with this name already exists.")
    );
    assert_eq!(table.column_name_error("a", Some("a")), None);
    assert_eq!(table.column_name_error("c", None), None);
}

fn select(
    doc: &Document,
    filters: &[(&str, &str)],
    search: &str,
    kinds: &HashMap<String, Kind>,
) -> Vec<u64> {
    let filters: Vec<(String, String)> = filters
        .iter()
        .map(|(column, query)| (column.to_string(), query.to_string()))
        .collect();
    doc.select_rows(search, &filters, None, kinds)
}

fn sorted(
    doc: &Document,
    column: &str,
    direction: Direction,
    kinds: &HashMap<String, Kind>,
) -> Vec<u64> {
    let sort = Sort {
        column: column.into(),
        direction,
    };
    doc.select_rows("", &[], Some(&sort), kinds)
}

#[test]
fn sorting_compares_by_type_and_keeps_blank_cells_last() {
    let doc = parse_document(&jsonl(&[
        r#"{"v":10}"#,
        r#"{"v":null}"#,
        r#"{"v":"b10"}"#,
        r#"{"v":9}"#,
        "{}",
        r#"{"v":"B2"}"#,
        r#"{"v":true}"#,
        r#"{"v":""}"#,
        r#"{"v":[1]}"#,
        r#"{"v":9007199254740993}"#,
        r#"{"v":9007199254740992}"#,
        r#"{"v":9.0}"#,
    ]));
    let kinds = HashMap::new();
    assert_eq!(
        sorted(&doc, "v", Direction::Ascending, &kinds),
        [3, 11, 0, 10, 9, 5, 2, 6, 8, 1, 4, 7]
    );
    assert_eq!(
        sorted(&doc, "v", Direction::Descending, &kinds),
        [8, 6, 2, 5, 9, 10, 0, 3, 11, 1, 4, 7]
    );
    assert_eq!(
        select(&doc, &[], "", &kinds),
        doc.row_lines().map(|line| line.id).collect::<Vec<_>>()
    );
}

#[test]
fn search_and_column_filters_select_rows() {
    let doc = parse_document(&jsonl(&[
        r#"{"name":"Hosting","status":"open","amount":120,"due":"2026-12-15"}"#,
        r#"{"name":"Insurance","status":"Open","amount":99.5,"due":"2027-01-31"}"#,
        r#"{"name":"Rent","status":"paid","amount":"n/a","due":null}"#,
        r#"{"name":"Re-opened","status":"","amount":-5}"#,
    ]));
    let kinds = HashMap::new();
    let ids = |filters: &[(&str, &str)], search: &str| select(&doc, filters, search, &kinds);
    assert_eq!(ids(&[("status", " OPEN ")], ""), [0, 1]);
    assert_eq!(ids(&[], "open"), [0, 1, 3]);
    assert_eq!(ids(&[("amount", ">=99.5")], ""), [0, 1]);
    assert_eq!(ids(&[("amount", "< 99.5")], ""), [3]);
    assert_eq!(ids(&[("amount", "<=99.50")], ""), [1, 3]);
    assert_eq!(ids(&[("amount", ">0")], ""), [0, 1]);
    assert_eq!(ids(&[("amount", "=120.0")], ""), [0]);
    assert_eq!(ids(&[("due", "<2027")], ""), [0]);
    assert_eq!(ids(&[("due", ">=2026-12-15")], ""), [0, 1]);
    assert_eq!(ids(&[("status", "=open")], ""), [0, 1]);
    assert_eq!(ids(&[("status", "!=open")], ""), [2, 3]);
    assert_eq!(ids(&[("due", "=")], ""), [2, 3]);
    assert_eq!(ids(&[("due", "!=")], ""), [0, 1]);
    assert_eq!(ids(&[("name", ">m")], ""), [2, 3]);
    assert_eq!(ids(&[("status", "open"), ("amount", ">100")], "host"), [0]);
    assert!(ids(&[("missing", "x")], "").is_empty());
    for incomplete in ["", "  ", ">", "<= "] {
        assert!(column_filter(incomplete, None).is_none(), "{incomplete:?}");
    }
}

#[test]
fn date_columns_are_searched_as_shown_and_sorted_by_time() {
    let doc = parse_document(&jsonl(&[
        r#"{"due":"2026-12-31"}"#,
        r#"{"due":"2027-03-31"}"#,
        r#"{"due":"2027-01-05"}"#,
        r#"{"due":null}"#,
        r#"{"due":"later"}"#,
    ]));
    let kinds = HashMap::from([("due".to_string(), Kind::Date)]);
    let ids = |query: &str, search: &str| select(&doc, &[("due", query)], search, &kinds);
    assert_eq!(ids("31.", ""), [0, 1]);
    assert_eq!(ids("5.1.2027", ""), [2]);
    assert_eq!(ids("2027-01-05", ""), [2]);
    assert_eq!(ids("2027", ""), [1, 2]);
    assert_eq!(ids("", "31.03.2027"), [1]);
    assert_eq!(ids(">=5.1.2027", ""), [1, 2]);
    assert_eq!(ids(">2026-12-31", ""), [1, 2]);
    assert_eq!(ids("<=01.2027", ""), [0, 2]);
    assert_eq!(ids("<2027", ""), [0]);
    assert_eq!(ids("=1.2027", ""), [2]);
    assert_eq!(ids("=31.12.2026", ""), [0]);
    assert_eq!(ids("!=31.12.2026", ""), [1, 2, 3, 4]);
    assert_eq!(ids("=", ""), [3]);
    assert!(ids(">31.1", "").is_empty());
    assert_eq!(
        sorted(&doc, "due", Direction::Ascending, &kinds),
        [0, 2, 1, 4, 3]
    );
    assert_eq!(
        sorted(&doc, "due", Direction::Descending, &kinds),
        [4, 1, 2, 0, 3]
    );
}

#[test]
fn lines_javascript_accepts_but_rust_cannot_decode_stay_unchanged() {
    // A lone surrogate is shown as a skipped line and written back as is. Deep nesting is read
    // like JavaScript reads it.
    let deep = format!("{{\"a\":{}1{}}}", "[".repeat(200), "]".repeat(200));
    let text = format!("{{\"a\":\"\\ud800\"}}\n{deep}\n{{\"a\":1}}\n");
    let doc = parse_document(&text);
    assert_eq!(doc.skipped, [1]);
    assert_eq!(doc.cell(1, "a").unwrap().source, deep[5..deep.len() - 1]);
    let edited = doc.set_cell(2, "a", "2").unwrap().unwrap();
    assert_eq!(
        edited.serialize(),
        format!("{{\"a\":\"\\ud800\"}}\n{deep}\n{{\"a\":2}}\n")
    );
}
