//! Replays `tests/fixtures/compat.json`, which `tools/compat-fixtures.mjs` writes by running the
//! web terminal's own JavaScript over a corpus: tables, edits, filters, sorting, column kinds,
//! heading slugs and frontmatter must come out the same in LineLeaf.

use std::collections::HashMap;
use std::path::Path;

use lineleaf::jsonl::columns::{
    Kind, choice_hues, column_kind, column_stats, decimal_places, list_text, value_counts,
};
use lineleaf::jsonl::dates::shown_text;
use lineleaf::jsonl::document::{CellType, Direction, Document, Place, Sort, parse_document};
use lineleaf::markdown::frontmatter::{self, Cell, Frontmatter};
use lineleaf::markdown::slug::Slugger;
use serde_json::{Value, json};

fn fixtures() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/compat.json");
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn type_name(kind: CellType) -> &'static str {
    match kind {
        CellType::String => "string",
        CellType::Json => "json",
        CellType::Null => "null",
        CellType::Boolean => "boolean",
        CellType::Number => "number",
    }
}

fn snapshot(doc: &Document) -> Value {
    json!({
        "text": doc.serialize(),
        "columns": doc.columns,
        "skipped": doc.skipped,
        "rows": doc.row_lines().map(|line| json!({
            "id": line.id,
            "cells": line.cells.as_ref().unwrap().iter().map(|(key, cell)| {
                json!([key, cell.source, type_name(cell.kind), cell.text])
            }).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

fn kinds(doc: &Document) -> HashMap<String, Kind> {
    doc.columns
        .iter()
        .map(|column| (column.clone(), column_kind(&doc.column_cells(column))))
        .collect()
}

/// The same facts the fixture records with `describe`.
fn check_description(doc: &Document, expected: &Value, context: &str) {
    let kinds = kinds(doc);
    for (index, column) in doc.columns.iter().enumerate() {
        let want = &expected["perColumn"][index];
        let context = format!("{context}, column {column}");
        assert_eq!(want["column"], json!(column), "{context}");
        let cells = doc.column_cells(column);
        let kind = kinds[column];
        assert_eq!(want["kind"], json!(kind.name()), "{context}: kind");
        assert_eq!(
            want["textColumn"],
            json!(doc.column_is_text(column)),
            "{context}: text column"
        );
        let counts: Vec<Value> = value_counts(&cells)
            .into_iter()
            .map(|(value, count)| json!([value, count]))
            .collect();
        assert_eq!(want["counts"], json!(counts), "{context}: counts");
        let counted = value_counts(&cells);
        let mut hues: Vec<(String, u32)> = choice_hues(counted.keys().map(String::as_str))
            .into_iter()
            .collect();
        // The fixture sorts its pairs like JavaScript sorts arrays: by their text.
        hues.sort_by_key(|(value, hue)| {
            format!("{value},{hue}").encode_utf16().collect::<Vec<_>>()
        });
        let hues: Vec<Value> = hues
            .into_iter()
            .map(|(value, hue)| json!([value, hue]))
            .collect();
        assert_eq!(want["hues"], json!(hues), "{context}: hues");
        assert_eq!(
            want["places"],
            json!(decimal_places(&cells)),
            "{context}: places"
        );
        let stats = column_stats(&cells).map(|stats| (stats.count, stats.sum, stats.average));
        let expected = want["stats"].as_object().map(|stats| {
            let number = |key: &str| stats[key].as_f64().unwrap();
            (number("count") as usize, number("sum"), number("average"))
        });
        assert_eq!(stats, expected, "{context}: stats");
        let shown: Vec<String> = cells
            .iter()
            .map(|cell| shown_text(*cell, Some(kind)))
            .collect();
        assert_eq!(want["shown"], json!(shown), "{context}: shown");
        let lists: Vec<Option<String>> = cells.iter().map(|cell| list_text(*cell)).collect();
        assert_eq!(want["lists"], json!(lists), "{context}: lists");
    }
    for selection in expected["selections"].as_array().unwrap() {
        let filters: Vec<(String, String)> = selection["filters"]
            .as_array()
            .unwrap()
            .iter()
            .map(|pair| {
                (
                    pair[0].as_str().unwrap().into(),
                    pair[1].as_str().unwrap().into(),
                )
            })
            .collect();
        let search = selection["search"].as_str().unwrap();
        let ids = doc.select_rows(search, &filters, None, &kinds);
        assert_eq!(
            selection["ids"],
            json!(ids),
            "{context}: search {search:?} filters {filters:?}"
        );
    }
    for sort in expected["sorts"].as_array().unwrap() {
        let direction = match sort["direction"].as_str().unwrap() {
            "ascending" => Direction::Ascending,
            _ => Direction::Descending,
        };
        let column = sort["column"].as_str().unwrap();
        let order = Sort {
            column: column.into(),
            direction,
        };
        let ids = doc.select_rows("", &[], Some(&order), &kinds);
        assert_eq!(
            sort["ids"],
            json!(ids),
            "{context}: sort {column} {direction:?}"
        );
    }
}

fn place(value: &Value) -> Place<u64> {
    if let Some(id) = value["before"].as_u64() {
        Place::Before(id)
    } else if let Some(id) = value["after"].as_u64() {
        Place::After(id)
    } else {
        Place::End
    }
}

fn column_place(value: &Value) -> Place<&str> {
    if let Some(column) = value["before"].as_str() {
        Place::Before(column)
    } else if let Some(column) = value["after"].as_str() {
        Place::After(column)
    } else {
        Place::End
    }
}

/// Applies an operation as the web terminal names it. Ok(None) leaves the document unchanged.
fn apply(doc: &Document, op: &[Value]) -> Result<Option<Document>, String> {
    let text = |index: usize| op[index].as_str().unwrap();
    let id = || op[1].as_u64().unwrap();
    match text(0) {
        "setCell" => doc.set_cell(id(), text(2), text(3)),
        "setCellSource" => Ok(doc.set_cell_source(id(), text(2), text(3))),
        "addRow" => Ok(Some(doc.add_row(place(&op[1])))),
        "duplicateRow" => Ok(Some(doc.duplicate_row(id()))),
        "deleteRow" => Ok(Some(doc.delete_row(id()))),
        "addColumn" => Ok(Some(doc.add_column(text(1), column_place(&op[2])))),
        "renameColumn" => Ok(Some(doc.rename_column(text(1), text(2)))),
        "deleteColumn" => Ok(Some(doc.delete_column(text(1)))),
        other => panic!("unknown operation {other}"),
    }
}

#[test]
fn tables_read_change_filter_and_sort_like_the_web_terminal() {
    let fixtures = fixtures();
    for (index, table) in fixtures["tables"].as_array().unwrap().iter().enumerate() {
        let context = format!("table {index}");
        let mut doc = parse_document(table["text"].as_str().unwrap());
        let start = &table["start"];
        let snap = snapshot(&doc);
        for key in ["text", "columns", "skipped", "rows"] {
            assert_eq!(snap[key], start[key], "{context}: {key}");
        }
        check_description(&doc, start, &context);
        for (step, entry) in table["steps"].as_array().unwrap().iter().enumerate() {
            let op = entry["op"].as_array().unwrap();
            let context = format!("{context}, step {step} {op:?}");
            match apply(&doc, op) {
                Err(message) => assert_eq!(entry["result"]["error"], json!(message), "{context}"),
                Ok(next) => {
                    assert!(
                        entry["result"]["error"].is_null(),
                        "{context}: expected an error"
                    );
                    if let Some(next) = next {
                        doc = next;
                    }
                    assert_eq!(snapshot(&doc), entry["result"], "{context}");
                }
            }
        }
        check_description(&doc, &table["end"], &format!("{context}, after the edits"));
    }
}

#[test]
fn heading_slugs_match_github_slugger() {
    let fixtures = fixtures();
    let mut slugger = Slugger::default();
    for pair in fixtures["slugs"].as_array().unwrap() {
        let heading = pair[0].as_str().unwrap();
        assert_eq!(
            slugger.slug(heading),
            pair[1].as_str().unwrap(),
            "{heading:?}"
        );
    }
}

fn cell_value(cell: &Cell) -> Value {
    match cell {
        Cell::Text(text) => json!({ "text": text }),
        Cell::List(items) => json!({ "list": items.iter().map(cell_value).collect::<Vec<_>>() }),
        Cell::Map(entries) => json!({
            "map": entries.iter().map(|(key, value)| json!([key, cell_value(value)])).collect::<Vec<_>>()
        }),
    }
}

#[test]
fn frontmatter_reads_like_js_yaml() {
    let fixtures = fixtures();
    for pair in fixtures["frontmatters"].as_array().unwrap() {
        let source = pair[0].as_str().unwrap();
        let actual = match frontmatter::render(Some(source)) {
            None => Value::Null,
            Some(Frontmatter::Source(source)) => json!({ "source": source }),
            Some(Frontmatter::Table(rows)) => json!({
                "table": rows.iter().map(|(key, value)| json!([key, cell_value(value)])).collect::<Vec<_>>()
            }),
        };
        assert_eq!(actual, pair[1], "{source:?}");
    }
}
