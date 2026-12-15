//! The JSONL document model. Port of the web terminal's `public/js/jsonl-document.mjs`.
//!
//! Every cell keeps the JSON text it was read from. Editing one cell therefore leaves the others
//! in its row exactly as written, including integers and decimals a double cannot represent, and
//! every line that is not changed is written back byte for byte.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use indexmap::IndexMap;
use serde_json::value::RawValue;

use super::collate;
use super::columns::Kind;
use super::dates::{self, date_prefix, is_date, shown_text};
use super::js;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CellType {
    String,
    Json,
    Null,
    Boolean,
    Number,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    /// The JSON text of the value.
    pub source: String,
    pub kind: CellType,
    /// What the cell shows: the decoded string, the JSON text, or nothing for null.
    pub text: String,
}

impl Cell {
    /// The cell for a JSON value. None if a string in it cannot be decoded.
    pub fn new(source: impl Into<String>) -> Option<Self> {
        let source = source.into();
        let (kind, text) = match source.as_bytes().first() {
            Some(b'"') => (
                CellType::String,
                serde_json::from_str::<String>(&source).ok()?,
            ),
            Some(b'{' | b'[') => (CellType::Json, source.clone()),
            Some(b'n') => (CellType::Null, String::new()),
            Some(b't' | b'f') => (CellType::Boolean, source.clone()),
            _ => (CellType::Number, source.clone()),
        };
        Some(Self { source, kind, text })
    }

    pub fn null() -> Self {
        Self {
            source: "null".into(),
            kind: CellType::Null,
            text: String::new(),
        }
    }
}

pub type Cells = IndexMap<String, Cell>;

/// One line of the file. `cells` is set when the line is a JSON object, which makes it a row.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub id: u64,
    pub raw: String,
    pub cells: Option<Cells>,
}

pub fn is_blank(cell: Option<&Cell>) -> bool {
    cell.is_none_or(|cell| cell.text.is_empty())
}

/// The members of a line that is a JSON object, in the order written. A repeated key keeps its
/// first position and its last value, as `JSON.parse` and `Map` do.
fn parse_cells(raw: &str) -> Option<Cells> {
    let members: IndexMap<String, Box<RawValue>> = serde_json::from_str(raw).ok()?;
    members
        .into_iter()
        .map(|(key, value)| Some((key, Cell::new(value.get())?)))
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Ascending,
    Descending,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sort {
    pub column: String,
    pub direction: Direction,
}

/// Where a new row or column goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place<T> {
    Before(T),
    After(T),
    End,
}

#[derive(Clone, Debug)]
pub struct Document {
    pub lines: Vec<Arc<Line>>,
    /// Lines that are rows, as indexes into `lines`.
    pub rows: Vec<usize>,
    pub columns: Vec<String>,
    /// Line numbers, counted from 1, of lines that are not JSON objects.
    pub skipped: Vec<usize>,
    pub trailing_newline: bool,
    pub next_id: u64,
    index: HashMap<u64, usize>,
}

impl PartialEq for Document {
    fn eq(&self, other: &Self) -> bool {
        self.lines == other.lines && self.trailing_newline == other.trailing_newline
    }
}

fn line_end(line: Option<&Arc<Line>>) -> &'static str {
    if line.is_some_and(|line| line.raw.ends_with('\r')) {
        "\r"
    } else {
        ""
    }
}

fn make_line(id: u64, cells: Cells, line_end: &str) -> Arc<Line> {
    let members: Vec<String> = cells
        .iter()
        .map(|(key, cell)| format!("{}:{}", js::stringify(key), cell.source))
        .collect();
    Arc::new(Line {
        id,
        raw: format!("{{{}}}{line_end}", members.join(",")),
        cells: Some(cells),
    })
}

pub fn parse_document(text: &str) -> Document {
    let mut raws: Vec<&str> = text.split('\n').collect();
    let trailing_newline = raws.last() == Some(&"");
    if trailing_newline {
        raws.pop();
    }
    let next_id = raws.len() as u64;
    let lines = raws
        .into_iter()
        .enumerate()
        .map(|(id, raw)| {
            Arc::new(Line {
                id: id as u64,
                raw: raw.to_owned(),
                cells: parse_cells(raw),
            })
        })
        .collect();
    Document::create(lines, trailing_newline, next_id)
}

impl Document {
    fn create(lines: Vec<Arc<Line>>, trailing_newline: bool, next_id: u64) -> Self {
        let mut columns = Vec::new();
        let mut seen = HashSet::new();
        let mut rows = Vec::new();
        let mut skipped = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            if let Some(cells) = &line.cells {
                rows.push(index);
                for key in cells.keys() {
                    if seen.insert(key.clone()) {
                        columns.push(key.clone());
                    }
                }
            } else if !js::trim(&line.raw).is_empty() {
                skipped.push(index + 1);
            }
        }
        let index = lines
            .iter()
            .enumerate()
            .map(|(index, line)| (line.id, index))
            .collect();
        Self {
            lines,
            rows,
            columns,
            skipped,
            trailing_newline,
            next_id,
            index,
        }
    }

    pub fn serialize(&self) -> String {
        let mut out = self
            .lines
            .iter()
            .map(|line| line.raw.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        if self.trailing_newline && !self.lines.is_empty() {
            out.push('\n');
        }
        out
    }

    /// The position of a line in the file, counted from 0.
    pub fn position(&self, id: u64) -> Option<usize> {
        self.index.get(&id).copied()
    }

    pub fn line(&self, id: u64) -> Option<&Arc<Line>> {
        self.position(id).map(|index| &self.lines[index])
    }

    pub fn cell(&self, id: u64, column: &str) -> Option<&Cell> {
        self.line(id)?.cells.as_ref()?.get(column)
    }

    pub fn row_lines(&self) -> impl Iterator<Item = &Arc<Line>> {
        self.rows.iter().map(|&index| &self.lines[index])
    }

    /// The cells of a column, one per row, None where a row has no such key.
    pub fn column_cells(&self, column: &str) -> Vec<Option<&Cell>> {
        self.row_lines()
            .map(|line| line.cells.as_ref().and_then(|cells| cells.get(column)))
            .collect()
    }

    /// `change` returns the new cells of a row, or None to leave its line untouched.
    fn change_rows(&self, change: impl Fn(&Cells, &Line) -> Option<Cells>) -> Self {
        let lines = self
            .lines
            .iter()
            .map(|line| match &line.cells {
                Some(cells) => match change(cells, line) {
                    Some(cells) => make_line(line.id, cells, line_end(Some(line))),
                    None => line.clone(),
                },
                None => line.clone(),
            })
            .collect();
        Self::create(lines, self.trailing_newline, self.next_id)
    }

    fn insert_row(&self, columns: &[String], position: usize) -> Self {
        let cells = columns
            .iter()
            .map(|column| (column.clone(), Cell::null()))
            .collect();
        let neighbor = position
            .checked_sub(1)
            .and_then(|before| self.lines.get(before))
            .or_else(|| self.lines.get(position));
        let line = make_line(self.next_id, cells, line_end(neighbor));
        let mut lines = self.lines.clone();
        lines.insert(position, line);
        Self::create(
            lines,
            self.trailing_newline || position == self.lines.len(),
            self.next_id + 1,
        )
    }

    pub fn column_is_text(&self, column: &str) -> bool {
        let cells: Vec<&Cell> = self
            .column_cells(column)
            .into_iter()
            .flatten()
            .filter(|cell| !cell.text.is_empty())
            .collect();
        !cells.is_empty() && cells.iter().all(|cell| cell.kind == CellType::String)
    }

    /// Stores a cell's JSON text. None when the cell already holds it.
    pub fn set_cell_source(&self, id: u64, column: &str, source: &str) -> Option<Self> {
        if self.cell(id, column).map(|cell| cell.source.as_str()) == Some(source) {
            return None;
        }
        let cell = Cell::new(source)?;
        Some(self.change_rows(|cells, line| {
            (line.id == id).then(|| {
                let mut cells = cells.clone();
                cells.insert(column.to_owned(), cell.clone());
                cells
            })
        }))
    }

    /// Stores typed text. None when nothing changes; an error when the text is not valid for a
    /// JSON cell.
    pub fn set_cell(&self, id: u64, column: &str, text: &str) -> Result<Option<Self>, String> {
        let previous = self.cell(id, column);
        if text == previous.map_or("", |cell| cell.text.as_str()) {
            return Ok(None);
        }
        let source = cell_source(text, previous, self.column_is_text(column))?;
        Ok(self.set_cell_source(id, column, &source))
    }

    /// Adds an empty row before or after another one, or at the end.
    pub fn add_row(&self, place: Place<u64>) -> Self {
        let position = match place {
            Place::Before(id) => self.position(id).unwrap_or(self.lines.len()),
            Place::After(id) => self
                .position(id)
                .map_or(self.lines.len(), |index| index + 1),
            Place::End => self.lines.len(),
        };
        self.insert_row(&self.columns, position)
    }

    pub fn duplicate_row(&self, id: u64) -> Self {
        let Some(position) = self.position(id) else {
            return self.clone();
        };
        let mut copy = (*self.lines[position]).clone();
        copy.id = self.next_id;
        let mut lines = self.lines.clone();
        lines.insert(position + 1, Arc::new(copy));
        Self::create(lines, self.trailing_newline, self.next_id + 1)
    }

    pub fn delete_row(&self, id: u64) -> Self {
        let lines = self
            .lines
            .iter()
            .filter(|line| line.id != id)
            .cloned()
            .collect();
        Self::create(lines, self.trailing_newline, self.next_id)
    }

    pub fn column_name_error(&self, name: &str, current: Option<&str>) -> Option<&'static str> {
        if name.is_empty() {
            return Some("Enter a column name.");
        }
        (Some(name) != current && self.columns.iter().any(|column| column == name))
            .then_some("A column with this name already exists.")
    }

    /// Adds a column before or after another one, or at the end. A row without the neighboring
    /// key gets the new one where the column order puts it.
    pub fn add_column(&self, name: &str, place: Place<&str>) -> Self {
        if self.rows.is_empty() {
            return self.insert_row(&[name.to_owned()], self.lines.len());
        }
        let rank: HashMap<&str, usize> = self
            .columns
            .iter()
            .enumerate()
            .map(|(index, column)| (column.as_str(), index))
            .collect();
        let position = match place {
            Place::Before(column) => rank.get(column).copied(),
            Place::After(column) => rank.get(column).map(|index| index + 1),
            Place::End => None,
        }
        .unwrap_or(self.columns.len());
        self.change_rows(|cells, _| {
            let mut entries: Vec<(String, Cell)> = cells
                .iter()
                .map(|(key, cell)| (key.clone(), cell.clone()))
                .collect();
            let index = entries
                .iter()
                .position(|(key, _)| rank.get(key.as_str()).is_some_and(|&r| r >= position))
                .unwrap_or(entries.len());
            entries.insert(index, (name.to_owned(), Cell::null()));
            Some(entries.into_iter().collect())
        })
    }

    pub fn rename_column(&self, from: &str, to: &str) -> Self {
        self.change_rows(|cells, _| {
            cells.contains_key(from).then(|| {
                cells
                    .iter()
                    .map(|(key, cell)| {
                        (
                            if key == from {
                                to.to_owned()
                            } else {
                                key.clone()
                            },
                            cell.clone(),
                        )
                    })
                    .collect()
            })
        })
    }

    pub fn delete_column(&self, name: &str) -> Self {
        self.change_rows(|cells, _| {
            cells.contains_key(name).then(|| {
                let mut remaining = cells.clone();
                remaining.shift_remove(name);
                remaining
            })
        })
    }

    /// The ids of the rows that pass the search and the filters, in sort order. `kinds` holds the
    /// kind of each column, which decides how its cells read.
    pub fn select_rows(
        &self,
        search: &str,
        filters: &[(String, String)],
        sort: Option<&Sort>,
        kinds: &HashMap<String, Kind>,
    ) -> Vec<u64> {
        let needle = js::trim(search).to_lowercase();
        let tests: Vec<(&str, Filter)> = filters
            .iter()
            .filter_map(|(column, query)| {
                Some((
                    column.as_str(),
                    column_filter(query, kinds.get(column).copied())?,
                ))
            })
            .collect();
        let mut rows: Vec<&Arc<Line>> = self
            .row_lines()
            .filter(|line| {
                let cells = line.cells.as_ref().expect("rows have cells");
                tests
                    .iter()
                    .all(|(column, test)| test.matches(cells.get(*column)))
                    && (needle.is_empty()
                        || cells.iter().any(|(column, cell)| {
                            shown_text(Some(cell), kinds.get(column).copied())
                                .to_lowercase()
                                .contains(&needle)
                        }))
            })
            .collect();
        if let Some(sort) = sort {
            sort_rows(&mut rows, sort);
        }
        rows.into_iter().map(|line| line.id).collect()
    }
}

fn is_json_container(text: &str) -> bool {
    text.starts_with(['{', '[']) && serde_json::from_str::<serde::de::IgnoredAny>(text).is_ok()
}

/// The JSON text for a typed value. Strings stay strings; everything else is read like a
/// spreadsheet cell.
pub fn cell_source(
    text: &str,
    previous: Option<&Cell>,
    text_column: bool,
) -> Result<String, String> {
    if text.is_empty() {
        return Ok("null".into());
    }
    let trimmed = js::trim(text);
    // A JSON text can span lines only as whitespace, and every row must stay on one line.
    let container = is_json_container(trimmed).then(|| {
        let mut out = String::with_capacity(trimmed.len());
        let mut in_break = false;
        for c in trimmed.chars() {
            if c == '\r' || c == '\n' {
                if !in_break {
                    out.push(' ');
                }
                in_break = true;
            } else {
                out.push(c);
                in_break = false;
            }
        }
        out
    });
    if previous.is_some_and(|cell| cell.kind == CellType::Json) {
        return container.ok_or_else(|| "Enter valid JSON.".to_owned());
    }
    if previous.is_some_and(|cell| cell.kind == CellType::String)
        || (is_blank(previous) && text_column)
    {
        return Ok(js::stringify(text));
    }
    if js::is_number(trimmed) || trimmed == "true" || trimmed == "false" {
        return Ok(trimmed.to_owned());
    }
    Ok(container.unwrap_or_else(|| js::stringify(text)))
}

fn type_order(kind: CellType) -> u8 {
    match kind {
        CellType::Number => 0,
        CellType::String => 1,
        CellType::Boolean => 2,
        CellType::Json | CellType::Null => 3,
    }
}

fn compare_numbers(a: &str, b: &str) -> Ordering {
    let result = js::number(a)
        .partial_cmp(&js::number(b))
        .unwrap_or(Ordering::Equal);
    if result == Ordering::Equal && js::is_integer(a) && js::is_integer(b) {
        js::compare_integers(a, b)
    } else {
        result
    }
}

fn compare_cells(a: &Cell, b: &Cell) -> Ordering {
    if a.kind != b.kind {
        return type_order(a.kind).cmp(&type_order(b.kind));
    }
    if a.kind == CellType::Number {
        compare_numbers(&a.text, &b.text)
    } else {
        collate::base(&a.text, &b.text)
    }
}

fn sort_rows(rows: &mut [&Arc<Line>], sort: &Sort) {
    fn cell<'a>(line: &'a Line, column: &str) -> Option<&'a Cell> {
        line.cells.as_ref().and_then(|cells| cells.get(column))
    }
    rows.sort_by(|left, right| {
        let (a, b) = (cell(left, &sort.column), cell(right, &sort.column));
        // Blank cells stay last in both directions.
        let (a_blank, b_blank) = (is_blank(a), is_blank(b));
        if a_blank || b_blank {
            return a_blank.cmp(&b_blank);
        }
        let (Some(a), Some(b)) = (a, b) else {
            return Ordering::Equal;
        };
        let order = compare_cells(a, b);
        match sort.direction {
            Direction::Ascending => order,
            Direction::Descending => order.reverse(),
        }
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operator {
    Equal,
    NotEqual,
    Greater,
    GreaterOrEqual,
    Less,
    LessOrEqual,
}

/// A test for one column's cells. Port of `columnFilter`.
pub struct Filter {
    operator: Option<Operator>,
    value: String,
    kind: Option<Kind>,
    date: Option<String>,
    number: bool,
}

/// Returns the test for a column filter, or None when the query filters nothing.
pub fn column_filter(query: &str, kind: Option<Kind>) -> Option<Filter> {
    let query = js::trim(query);
    let (operator, operand) = [
        ("!=", Operator::NotEqual),
        (">=", Operator::GreaterOrEqual),
        ("<=", Operator::LessOrEqual),
        ("=", Operator::Equal),
        (">", Operator::Greater),
        ("<", Operator::Less),
    ]
    .into_iter()
    .find_map(|(prefix, operator)| {
        query
            .strip_prefix(prefix)
            .map(|rest| (Some(operator), rest))
    })
    .unwrap_or((None, query));
    let value = operand.trim_start_matches(js::is_space).to_lowercase();
    let date = if kind == Some(Kind::Date) {
        date_prefix(&value)
    } else {
        None
    };
    let number = js::is_number(&value);
    let filter = Filter {
        operator,
        value,
        kind,
        date,
        number,
    };
    match operator {
        None if filter.value.is_empty() => None,
        Some(
            Operator::Greater | Operator::GreaterOrEqual | Operator::Less | Operator::LessOrEqual,
        ) if filter.value.is_empty() => None,
        _ => Some(filter),
    }
}

impl Filter {
    fn shown(&self, cell: Option<&Cell>) -> String {
        shown_text(cell, self.kind).to_lowercase()
    }

    fn compare_date(&self, cell: &Cell, date: &str) -> Ordering {
        let start: String = cell.text.chars().take(date.chars().count()).collect();
        js::compare_utf16(&start, date)
    }

    fn equals(&self, cell: Option<&Cell>) -> bool {
        if self.value.is_empty() {
            return is_blank(cell);
        }
        let Some(cell) = cell.filter(|cell| !cell.text.is_empty()) else {
            return false;
        };
        if let Some(date) = self.date.as_deref().filter(|date| !date.is_empty())
            && is_date(&cell.text)
        {
            return self.compare_date(cell, date) == Ordering::Equal;
        }
        if self.number && js::is_number(&cell.text) {
            compare_numbers(&cell.text, &self.value) == Ordering::Equal
        } else {
            self.shown(Some(cell)) == self.value
        }
    }

    pub fn matches(&self, cell: Option<&Cell>) -> bool {
        let Some(operator) = self.operator else {
            return cell.is_some_and(|cell| {
                self.shown(Some(cell)).contains(&self.value)
                    || Some(cell.text.as_str()) == self.date.as_deref()
            });
        };
        let accept = |order: Ordering| match operator {
            Operator::Greater => order == Ordering::Greater,
            Operator::GreaterOrEqual => order != Ordering::Less,
            Operator::Less => order == Ordering::Less,
            Operator::LessOrEqual => order != Ordering::Greater,
            Operator::Equal | Operator::NotEqual => unreachable!("handled before"),
        };
        match operator {
            Operator::Equal => self.equals(cell),
            Operator::NotEqual => !self.equals(cell),
            _ => {
                let Some(cell) = cell.filter(|cell| !cell.text.is_empty()) else {
                    return false;
                };
                if self.kind == Some(Kind::Date) && is_date(&cell.text) {
                    return self
                        .date
                        .as_deref()
                        .is_some_and(|date| accept(self.compare_date(cell, date)));
                }
                if self.number && js::is_number(&cell.text) {
                    return accept(compare_numbers(&cell.text, &self.value));
                }
                // Compares text, but never a number with a word.
                let digit = |text: &str| text.starts_with(|c: char| c.is_ascii_digit());
                digit(&cell.text) == digit(&self.value)
                    && accept(collate::base(&cell.text, &self.value))
            }
        }
    }
}

pub fn skipped_summary(skipped: &[usize]) -> String {
    if skipped.is_empty() {
        return String::new();
    }
    let shown = &skipped[..skipped.len().min(5)];
    let rest = skipped.len() - shown.len();
    let mut items: Vec<String> = shown.iter().map(|line| line.to_string()).collect();
    if rest > 0 {
        items.push(format!("{rest} more"));
    }
    let numbers = js::list(&items);
    if skipped.len() == 1 {
        format!("Line {numbers} is not a JSON object. It stays in the file but is not shown.")
    } else {
        format!("Lines {numbers} are not JSON objects. They stay in the file but are not shown.")
    }
}

/// The text of a date as shown, used by callers that only have the stored text.
pub fn shown_date(text: &str) -> String {
    if is_date(text) {
        dates::date_text(text)
    } else {
        text.to_owned()
    }
}
