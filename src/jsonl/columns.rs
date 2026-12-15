//! How a column is shown, edited, and filtered. The kind never changes what is stored. Port of
//! the web terminal's `public/js/jsonl-columns.mjs`.

use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;

use super::collate;
use super::dates::is_date;
use super::document::{Cell, CellType, is_blank};
use super::js;

const CHOICE_MAX_VALUES: usize = 12;
const CHOICE_MAX_LENGTH: usize = 24;
const CHOICE_MIN_CELLS: usize = 4;
pub const CHOICE_HUES: u32 = 6;
const MAX_DECIMALS: usize = 6;
pub const MIN_WIDTH: f32 = 72.0;
const BASE_WIDTH: f32 = 320.0;
const MAX_WIDTH: f32 = 960.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Empty,
    Mixed,
    Number,
    Boolean,
    List,
    Date,
    Choice,
    Text,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Empty => "empty",
            Kind::Mixed => "mixed",
            Kind::Number => "number",
            Kind::Boolean => "boolean",
            Kind::List => "list",
            Kind::Date => "date",
            Kind::Choice => "choice",
            Kind::Text => "text",
        }
    }
}

/// The items of a JSON array of strings, or None for any other cell.
pub fn list_items(cell: Option<&Cell>) -> Option<Vec<String>> {
    let cell = cell?;
    if cell.kind != CellType::Json || !cell.source.starts_with('[') {
        return None;
    }
    let items: Vec<serde_json::Value> = serde_json::from_str(&cell.source).ok()?;
    items
        .into_iter()
        .map(|item| match item {
            serde_json::Value::String(text) => Some(text),
            _ => None,
        })
        .collect()
}

fn is_choice(cells: &[&Cell]) -> bool {
    if cells.len() < CHOICE_MIN_CELLS {
        return false;
    }
    let mut values = HashSet::new();
    for cell in cells {
        if js::length(&cell.text) > CHOICE_MAX_LENGTH || cell.text.contains(['\r', '\n']) {
            return false;
        }
        values.insert(cell.text.as_str());
        if values.len() > CHOICE_MAX_VALUES {
            return false;
        }
    }
    values.len() >= 2
        && values.len() as f64 <= cells.len() as f64 / 2.0
        && !values.iter().any(|value| is_date(value))
}

pub fn column_kind(all: &[Option<&Cell>]) -> Kind {
    let cells: Vec<&Cell> = all
        .iter()
        .flatten()
        .copied()
        .filter(|cell| !cell.text.is_empty())
        .collect();
    let Some(first) = cells.first() else {
        return Kind::Empty;
    };
    let kind = first.kind;
    if cells.iter().any(|cell| cell.kind != kind) {
        return Kind::Mixed;
    }
    match kind {
        CellType::Number => Kind::Number,
        CellType::Boolean => Kind::Boolean,
        CellType::Json => {
            if cells.iter().all(|cell| list_items(Some(cell)).is_some()) {
                Kind::List
            } else {
                Kind::Mixed
            }
        }
        _ if cells.iter().all(|cell| is_date(&cell.text)) => Kind::Date,
        _ if is_choice(&cells) => Kind::Choice,
        _ => Kind::Text,
    }
}

/// The distinct values of a column with the number of cells holding each.
pub fn value_counts(cells: &[Option<&Cell>]) -> IndexMap<String, usize> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    let mut order: Vec<&str> = Vec::new();
    for cell in cells.iter().flatten() {
        if cell.text.is_empty() {
            continue;
        }
        let count = counts.entry(&cell.text).or_insert_with(|| {
            order.push(&cell.text);
            0
        });
        *count += 1;
    }
    order.sort_by(|a, b| collate::variant(a, b));
    order
        .into_iter()
        .map(|value| (value.to_owned(), counts[value]))
        .collect()
}

pub fn choice_hue(value: &str) -> u32 {
    value.chars().fold(0u32, |hash, character| {
        hash.wrapping_mul(31).wrapping_add(character as u32)
    }) % CHOICE_HUES
}

/// Values keep their hue when others are added, except where two of them would share one.
pub fn choice_hues<'a>(values: impl IntoIterator<Item = &'a str>) -> HashMap<String, u32> {
    let mut sorted: Vec<&str> = values.into_iter().collect();
    sorted.sort_by(|a, b| js::compare_utf16(a, b));
    let mut hues = HashMap::new();
    let mut used = HashSet::new();
    for value in sorted {
        let mut hue = choice_hue(value);
        if used.len() < CHOICE_HUES as usize {
            while used.contains(&hue) {
                hue = (hue + 1) % CHOICE_HUES;
            }
        }
        used.insert(hue);
        hues.insert(value.to_owned(), hue);
    }
    hues
}

pub fn decimal_places(cells: &[Option<&Cell>]) -> usize {
    cells
        .iter()
        .flatten()
        .filter(|cell| cell.kind == CellType::Number)
        .filter_map(|cell| js::plain_decimal(&cell.text))
        .map(str::len)
        .max()
        .unwrap_or(0)
        .min(MAX_DECIMALS)
}

/// The invisible digits that align a number's decimal point with the rest of its column.
pub fn decimal_pad(text: &str, places: usize) -> String {
    let Some(fraction) = js::plain_decimal(text) else {
        return String::new();
    };
    if places == 0 {
        return String::new();
    }
    let missing = places.saturating_sub(fraction.len());
    format!(
        "{}{}",
        if fraction.is_empty() { "." } else { "" },
        "0".repeat(missing)
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    pub count: usize,
    pub sum: f64,
    pub average: f64,
}

pub fn column_stats(all: &[Option<&Cell>]) -> Option<Stats> {
    let cells: Vec<Option<&Cell>> = all
        .iter()
        .copied()
        .filter(|cell| cell.is_some_and(|cell| cell.kind == CellType::Number))
        .collect();
    let values: Vec<f64> = cells
        .iter()
        .flatten()
        .map(|cell| js::number(&cell.text))
        .collect();
    const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;
    if values.is_empty()
        || values
            .iter()
            .any(|value| !value.is_finite() || value.abs() > MAX_SAFE_INTEGER)
    {
        return None;
    }
    let places = decimal_places(&cells);
    let total: f64 = values.iter().sum();
    Some(Stats {
        count: values.len(),
        sum: js::to_fixed(total, places),
        average: js::to_fixed(total / values.len() as f64, places + 2),
    })
}

/// A list as comma-separated text, or None when that text could not be read back.
pub fn list_text(cell: Option<&Cell>) -> Option<String> {
    let items = list_items(cell)?;
    if items
        .iter()
        .any(|item| item.is_empty() || item.contains([',', '\r', '\n']) || item != js::trim(item))
    {
        return None;
    }
    Some(items.join(", "))
}

pub fn list_source(text: &str) -> String {
    let items: Vec<&str> = text
        .split([',', '\r', '\n'])
        .map(js::trim)
        .filter(|item| !item.is_empty())
        .collect();
    serde_json::to_string(&items).expect("strings always serialize")
}

/// A column's measured content width and the width the user dragged it to.
#[derive(Clone, Copy, Debug)]
pub struct WidthRequest {
    pub natural: f32,
    pub resized: Option<f32>,
}

/// Columns first get the width of their content up to a limit. Spare room goes to the columns
/// whose content needs more, and what is left is for the trailing filler.
pub fn column_widths(columns: &[WidthRequest], available: f32) -> Vec<f32> {
    let base: Vec<f32> = columns
        .iter()
        .map(|column| {
            column
                .resized
                .unwrap_or_else(|| column.natural.clamp(MIN_WIDTH, BASE_WIDTH))
        })
        .collect();
    let wanted: Vec<f32> = columns
        .iter()
        .zip(&base)
        .map(|(column, base)| match column.resized {
            None => (column.natural.min(MAX_WIDTH) - base).max(0.0),
            Some(_) => 0.0,
        })
        .collect();
    let spare = (available - base.iter().sum::<f32>()).max(0.0);
    let total_wanted: f32 = wanted.iter().sum();
    let share = (spare
        / if total_wanted == 0.0 {
            1.0
        } else {
            total_wanted
        })
    .min(1.0);
    base.iter()
        .zip(&wanted)
        .map(|(base, wanted)| base + (wanted * share).floor())
        .collect()
}

pub fn fitted_width(natural: f32) -> f32 {
    natural.clamp(MIN_WIDTH, MAX_WIDTH)
}

/// Whether a column holds no value yet.
pub fn is_empty_column(cells: &[Option<&Cell>]) -> bool {
    cells.iter().all(|cell| is_blank(*cell))
}
