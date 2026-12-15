//! The JSONL table: a virtualized grid with sorting, filters, search, cell editors, undo, and
//! saving after every change. It behaves like the web terminal's `public/js/jsonl-table.mjs`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat, TextWrapping};
use egui::{
    Align, Align2, Color32, Event, FontId, Galley, Id, Key, KeyboardShortcut, Layout, Margin,
    Modifiers, Painter, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2,
    vec2,
};
use indexmap::IndexMap;

use super::columns::{
    self, Kind, WidthRequest, choice_hue, choice_hues, column_kind, column_stats, column_widths,
    decimal_pad, decimal_places, fitted_width, list_items, list_source, list_text, value_counts,
};
use super::dates::{date_text, entered_date, is_date, parse_date, shown_text};
use super::document::{
    Cell, CellType, Direction, Document, Place, Sort, is_blank, parse_document, skipped_summary,
};
use super::js;
use crate::files::{self, Format, LoadError, SaveError, SaveOutcome, Saver, Stamp, Version};
use crate::settings::Store;
use crate::theme;
use crate::ui::{self, Icon, Kind as ButtonKind, Severity};

const MAX_COLUMNS: usize = 200;
const MAX_UNDO: usize = 100;
const MEASURED_ROWS: usize = 500;
const MAX_MEASURED_CELLS: usize = 20_000;
const MAX_MEASURED_TEXT: usize = 200;
const MAX_CELL_TEXT: usize = 500;
const MAX_TITLE: usize = 2000;
const MIN_RESIZED_WIDTH: f32 = 48.0;
const FILLER_WIDTH: f32 = 40.0;
const HEADER_SPACE: f32 = 68.0;
const CELL_SPACE: f32 = 26.0;
const CHIP_SPACE: f32 = 16.0;
const CHIP_GAP: f32 = 4.0;
const ROW_HEIGHT: f32 = 30.0;
const HEAD_HEIGHT: f32 = 34.0;
const FILTER_HEIGHT: f32 = 32.0;
const ADD_ROW_HEIGHT: f32 = 34.0;
const WRAP_LINES: usize = 12;
const PAD_X: f32 = 12.0;
const CHECK_INTERVAL: Duration = Duration::from_secs(2);

fn text_font() -> FontId {
    FontId::proportional(13.0)
}
fn chip_font() -> FontId {
    FontId::proportional(12.0)
}
fn header_font() -> FontId {
    FontId::new(12.0, theme::semibold())
}
fn mono_font() -> FontId {
    FontId::monospace(12.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableMode {
    Read,
    Edit,
}

/// How a column is shown. It is kept while editing so that a column does not change its look.
#[derive(Clone, Debug)]
struct ColumnLayout {
    kind: Kind,
    places: usize,
    hues: HashMap<String, u32>,
    natural: f32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Position {
    id: u64,
    column: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Move {
    Stay,
    Down,
    Right,
    Left,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AlertAction {
    Retry,
    LoadCurrent,
    RetryLoad,
}

/// What an editor stores: typed text, or a JSON value.
#[derive(Clone, Debug, PartialEq)]
enum Change {
    Text(String),
    Source(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextChange {
    Typed,
    JsonString,
    List,
}

enum Control {
    Text {
        text: String,
        initial: String,
        change: TextChange,
    },
    Date {
        text: String,
        current: String,
        calendar: Option<(i32, u32)>,
    },
    Choice {
        choices: Vec<String>,
        current: String,
        highlighted: usize,
    },
}

struct CellEditor {
    position: Position,
    control: Control,
    error: Option<String>,
    focus: bool,
    select_all: bool,
}

impl CellEditor {
    /// The change the editor holds, None when nothing changed, or an error.
    fn read(&self) -> Result<Option<Change>, String> {
        match &self.control {
            Control::Text {
                text,
                initial,
                change,
            } => {
                if text == initial {
                    return Ok(None);
                }
                Ok(Some(match change {
                    TextChange::Typed => Change::Text(text.clone()),
                    TextChange::JsonString => Change::Source(js::stringify(text)),
                    TextChange::List => Change::Source(list_source(text)),
                }))
            }
            Control::Date { text, current, .. } => {
                let entered = js::trim(text);
                let date = if entered.is_empty() {
                    String::new()
                } else {
                    parse_date(entered)
                        .ok_or_else(|| "Enter a date such as 31.12.2026.".to_owned())?
                };
                if &date == current {
                    return Ok(None);
                }
                Ok(Some(Change::Source(if date.is_empty() {
                    "null".into()
                } else {
                    js::stringify(&date)
                })))
            }
            Control::Choice { .. } => Ok(None),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum ColumnTask {
    Add(Place<String>),
    Rename(String),
}

struct ColumnDialog {
    task: ColumnTask,
    name: String,
    error: Option<&'static str>,
    focus: bool,
}

enum MenuTarget {
    Column(String),
    Row(u64),
    Cell(Position),
}

pub struct TableView {
    pub path: PathBuf,
    store: Option<Store>,
    doc: Document,
    bom: bool,
    version: Version,
    stamp: Option<Stamp>,
    writable: bool,
    saver: Saver,
    revision: u64,
    saved_revision: u64,
    conflict: bool,
    alert: Option<(String, &'static str, AlertAction)>,
    status: String,
    change_note: Option<&'static str>,
    undo: Vec<Document>,
    redo: Vec<Document>,
    view: Vec<u64>,
    search: String,
    filters: IndexMap<String, String>,
    sort: Option<Sort>,
    layouts: HashMap<String, ColumnLayout>,
    widths: HashMap<String, f32>,
    selected: Option<Position>,
    editor: Option<CellEditor>,
    column_dialog: Option<ColumnDialog>,
    pub show_filters: bool,
    pub wrap: bool,
    pub mode: TableMode,
    heights: HashMap<u64, f32>,
    heights_for: Vec<f32>,
    last_check: Instant,
    reveal: bool,
    focus_grid: bool,
    menu: Option<(MenuTarget, Pos2)>,
    resizing: Option<(String, f32, f32)>,
}

fn plural(count: usize, noun: &str) -> String {
    format!(
        "{} {noun}{}",
        js::grouped(count),
        if count == 1 { "" } else { "s" }
    )
}

impl TableView {
    pub fn new(
        path: PathBuf,
        loaded: files::Loaded,
        store: Option<Store>,
        repaint: Option<egui::Context>,
    ) -> Self {
        let widths = store
            .as_ref()
            .map(|store| store.widths(&path))
            .unwrap_or_default();
        let saver = Saver::new(path.clone(), loaded.version, repaint);
        let mut view = Self {
            doc: parse_document(&loaded.text),
            bom: loaded.bom,
            version: loaded.version,
            stamp: loaded.stamp,
            writable: loaded.writable,
            path,
            store,
            saver,
            revision: 0,
            saved_revision: 0,
            conflict: false,
            alert: None,
            status: String::new(),
            change_note: None,
            undo: Vec::new(),
            redo: Vec::new(),
            view: Vec::new(),
            search: String::new(),
            filters: IndexMap::new(),
            sort: None,
            layouts: HashMap::new(),
            widths,
            selected: None,
            editor: None,
            column_dialog: None,
            show_filters: true,
            wrap: false,
            mode: if loaded.writable {
                TableMode::Edit
            } else {
                TableMode::Read
            },
            heights: HashMap::new(),
            heights_for: Vec::new(),
            last_check: Instant::now(),
            reveal: false,
            focus_grid: false,
            menu: None,
            resizing: None,
        };
        view.compute_view();
        view
    }

    pub fn document(&self) -> &Document {
        &self.doc
    }

    /// Selects a cell, as a click does.
    pub fn select_cell(&mut self, id: u64, column: &str) {
        if self.finish_editing(false) {
            self.select(id, column.to_owned());
        }
    }

    /// The ids of the rows on screen, in their order.
    pub fn visible_rows(&self) -> &[u64] {
        &self.view
    }

    pub fn set_search(&mut self, search: &str) {
        self.search = search.to_owned();
        self.update_view();
    }

    pub fn alert(&self) -> Option<&str> {
        self.alert.as_ref().map(|(text, ..)| text.as_str())
    }

    pub fn status_text(&self) -> &str {
        &self.status
    }

    pub fn is_dirty(&self) -> bool {
        self.revision != self.saved_revision
    }

    pub fn is_editing(&self) -> bool {
        self.editor.is_some()
    }

    pub fn writable(&self) -> bool {
        self.writable
    }

    fn locked(&self) -> bool {
        self.conflict || self.mode == TableMode::Read || !self.writable
    }

    fn columns(&self) -> &[String] {
        &self.doc.columns[..self.doc.columns.len().min(MAX_COLUMNS)]
    }

    fn kinds(&self) -> HashMap<String, Kind> {
        self.layouts
            .iter()
            .map(|(column, layout)| (column.clone(), layout.kind))
            .collect()
    }

    fn kind(&self, column: &str) -> Kind {
        self.layouts
            .get(column)
            .map_or(Kind::Empty, |layout| layout.kind)
    }

    fn is_filtered(&self) -> bool {
        !js::trim(&self.search).is_empty()
            || self
                .filters
                .values()
                .any(|query| !js::trim(query).is_empty())
    }

    /// Describes new columns and forgets removed ones. Widths need fonts, so they are measured
    /// when the table is drawn.
    fn sync_layouts(&mut self) {
        let names: HashSet<String> = self.columns().iter().cloned().collect();
        self.layouts.retain(|column, _| names.contains(column));
        for column in self.columns().to_vec() {
            if !self.layouts.contains_key(&column) {
                let cells = self.doc.column_cells(&column);
                let kind = column_kind(&cells);
                let layout = ColumnLayout {
                    kind,
                    places: if kind == Kind::Number {
                        decimal_places(&cells)
                    } else {
                        0
                    },
                    hues: if kind == Kind::Choice {
                        choice_hues(value_counts(&cells).keys().map(String::as_str))
                    } else {
                        HashMap::new()
                    },
                    natural: f32::NAN,
                };
                self.layouts.insert(column, layout);
            }
        }
    }

    fn compute_view(&mut self) {
        self.sync_layouts();
        let kinds = self.kinds();
        let filters: Vec<(String, String)> = self
            .filters
            .iter()
            .map(|(column, query)| (column.clone(), query.clone()))
            .collect();
        self.view = self
            .doc
            .select_rows(&self.search, &filters, self.sort.as_ref(), &kinds);
    }

    fn update_view(&mut self) {
        self.finish_editing(true);
        self.compute_view();
    }

    fn set_status(&mut self, text: impl Into<String>) {
        self.status = text.into();
    }

    // Changes

    fn apply(&mut self, next: Document, note: Option<&'static str>) {
        self.undo.push(std::mem::replace(&mut self.doc, next));
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.change_note = note;
        self.revision += 1;
        self.heights.clear();
        self.save();
    }

    fn save(&mut self) {
        if self.conflict {
            return;
        }
        self.set_status("Saving…");
        self.saver.save(
            self.revision,
            files::encode(&self.doc.serialize(), self.bom),
        );
    }

    /// Takes the outcomes of saves and looks for changes made elsewhere.
    pub fn poll(&mut self, focused_now: bool) {
        for outcome in self.saver.poll() {
            match outcome {
                SaveOutcome::Saved { revision, version } => {
                    self.saved_revision = self.saved_revision.max(revision);
                    self.version = version;
                    self.stamp = files::stamp(&self.path);
                    if !self.is_dirty() {
                        self.status = match self.change_note {
                            Some(note) => format!("{note}. Saved"),
                            None => "Saved".into(),
                        };
                        self.alert = None;
                    }
                }
                SaveOutcome::Failed { error, .. } => match error {
                    SaveError::Conflict => {
                        self.conflict = true;
                        self.finish_editing(true);
                        self.editor = None;
                        self.set_status("");
                        self.alert = Some((
                            "This file changed on disk. Your last change was not saved.".into(),
                            "Load current version",
                            AlertAction::LoadCurrent,
                        ));
                    }
                    error => {
                        self.set_status("Not saved");
                        self.alert =
                            Some((format!("Not saved. {error}"), "Retry", AlertAction::Retry));
                    }
                },
            }
        }
        if focused_now || self.last_check.elapsed() >= CHECK_INTERVAL {
            self.last_check = Instant::now();
            self.reload(false);
        }
    }

    /// Loads the file again when it changed on disk. Unsaved changes and open editors are never
    /// replaced unless `force` is set after a conflict.
    pub fn reload(&mut self, force: bool) {
        if !force
            && (self.editor.is_some()
                || self.column_dialog.is_some()
                || self.is_dirty()
                || self.conflict)
        {
            return;
        }
        if !force && files::stamp(&self.path) == self.stamp && self.alert.is_none() {
            return;
        }
        let loaded = match files::load(&self.path, Format::Jsonl) {
            Ok(loaded) => loaded,
            Err(error) => {
                if force || !matches!(error, LoadError::Unavailable) || self.alert.is_none() {
                    self.alert = Some((error.to_string(), "Retry", AlertAction::RetryLoad));
                }
                self.stamp = files::stamp(&self.path);
                return;
            }
        };
        self.stamp = loaded.stamp;
        self.writable = loaded.writable;
        if !force && loaded.version == self.version {
            self.alert = None;
            return;
        }
        // Parsed lines are numbered from zero, so the selection follows its line number.
        let line = self
            .selected
            .as_ref()
            .and_then(|position| self.doc.position(position.id));
        self.doc = parse_document(&loaded.text);
        self.bom = loaded.bom;
        self.version = loaded.version;
        self.saver.reset(loaded.version);
        self.saved_revision = self.revision;
        self.conflict = false;
        self.undo.clear();
        self.redo.clear();
        self.layouts.clear();
        self.heights.clear();
        let columns = self.doc.columns.clone();
        self.filters.retain(|column, _| columns.contains(column));
        if self
            .sort
            .as_ref()
            .is_some_and(|sort| !columns.contains(&sort.column))
        {
            self.sort = None;
        }
        if let (Some(position), Some(line)) = (&mut self.selected, line) {
            position.id = line as u64;
            if !columns.contains(&position.column) {
                self.selected = None;
            }
        }
        self.alert = None;
        self.set_status("Updated from disk");
        self.compute_view();
    }

    fn run_alert(&mut self, action: AlertAction) {
        match action {
            AlertAction::Retry => {
                self.alert = None;
                self.save();
            }
            AlertAction::LoadCurrent => self.reload(true),
            AlertAction::RetryLoad => {
                self.alert = None;
                self.reload(true);
            }
        }
    }

    pub fn undo(&mut self) {
        self.restore(true);
    }

    pub fn redo(&mut self) {
        self.restore(false);
    }

    fn restore(&mut self, undo: bool) {
        if self.locked() || !self.finish_editing(false) {
            return;
        }
        let (from, to) = if undo {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        let Some(previous) = from.pop() else { return };
        to.push(std::mem::replace(&mut self.doc, previous));
        self.change_note = None;
        self.revision += 1;
        self.layouts.clear();
        self.heights.clear();
        self.compute_view();
        if let Some(position) = &self.selected
            && (self.doc.line(position.id).is_none()
                || !self.doc.columns.contains(&position.column))
        {
            self.selected = None;
        }
        self.save();
    }

    fn enter_text(&self, id: u64, column: &str, text: &str) -> Result<Option<Document>, String> {
        match entered_date(text, self.kind(column)) {
            Some(date) => Ok(self.doc.set_cell_source(id, column, &js::stringify(&date))),
            None => self.doc.set_cell(id, column, text),
        }
    }

    /// Shows a changed cell. The first value decides how an empty column is shown.
    fn refresh_cell(&mut self, column: &str) {
        if self.kind(column) == Kind::Empty
            && self
                .selected
                .as_ref()
                .is_some_and(|position| !is_blank(self.doc.cell(position.id, column)))
        {
            self.layouts.remove(column);
            self.sync_layouts();
        }
    }

    fn change_selected(&mut self, change: impl FnOnce(&Self, &Position) -> Option<Document>) {
        if self.locked() || !self.finish_editing(false) {
            return;
        }
        let Some(position) = self.selected.clone() else {
            return;
        };
        if let Some(next) = change(self, &position) {
            self.apply(next, None);
            self.refresh_cell(&position.column);
        }
    }

    fn toggle_selected(&mut self) {
        self.change_selected(|table, position| {
            let cell = table.doc.cell(position.id, &position.column);
            let next = if cell.is_some_and(|cell| cell.text == "true") {
                "false"
            } else {
                "true"
            };
            table
                .doc
                .set_cell_source(position.id, &position.column, next)
        });
    }

    fn clear_selected(&mut self) {
        self.change_selected(|table, position| {
            let cell = table.doc.cell(position.id, &position.column);
            if is_blank(cell) {
                return None;
            }
            let source = if table.kind(&position.column) == Kind::List
                && cell.is_some_and(|cell| cell.kind == CellType::Json)
            {
                "[]"
            } else {
                "null"
            };
            table
                .doc
                .set_cell_source(position.id, &position.column, source)
        });
    }

    fn paste_selected(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let text = text.strip_suffix('\n').unwrap_or(&text).to_owned();
        let mut failure = None;
        self.change_selected(|table, position| {
            let cell = table.doc.cell(position.id, &position.column);
            let list = table.kind(&position.column) == Kind::List
                && !text
                    .trim_start_matches(js::is_space)
                    .starts_with(['[', '{'])
                && (is_blank(cell) || cell.is_some_and(|cell| cell.kind == CellType::Json));
            if list {
                return table.doc.set_cell_source(
                    position.id,
                    &position.column,
                    &list_source(&text),
                );
            }
            match table.enter_text(position.id, &position.column, &text) {
                Ok(next) => next,
                Err(error) => {
                    failure = Some(error);
                    None
                }
            }
        });
        if let Some(error) = failure {
            self.set_status(format!("Not pasted. {error}"));
        }
    }

    fn selected_text(&self) -> Option<String> {
        let position = self.selected.as_ref()?;
        Some(shown_text(
            self.doc.cell(position.id, &position.column),
            Some(self.kind(&position.column)),
        ))
    }

    /// Adds a row beside another one, or at the end, and starts editing its first cell.
    fn insert_row(&mut self, place: Place<u64>) {
        if self.locked() || !self.finish_editing(false) {
            return;
        }
        let id = self.doc.next_id;
        let (neighbor, before) = match place {
            Place::Before(neighbor) => (Some(neighbor), true),
            Place::After(neighbor) => (Some(neighbor), false),
            Place::End => (None, false),
        };
        let next = self.doc.add_row(place);
        self.apply(next, None);
        self.sync_layouts();
        self.place_row(id, neighbor, before);
        if let Some(column) = self.columns().first().cloned() {
            self.select(id, column);
            self.start_editing(None);
        }
    }

    fn place_row(&mut self, id: u64, neighbor: Option<u64>, before: bool) {
        let index = neighbor.and_then(|neighbor| self.view.iter().position(|&row| row == neighbor));
        let position = match index {
            Some(index) => index + usize::from(!before),
            None => self.view.len(),
        };
        self.view.insert(position, id);
    }

    fn copy_row(&mut self, id: u64) {
        if self.locked() || !self.finish_editing(false) {
            return;
        }
        let copy = self.doc.next_id;
        let next = self.doc.duplicate_row(id);
        self.apply(next, None);
        self.place_row(copy, Some(id), false);
        let column = self
            .selected
            .as_ref()
            .map(|position| position.column.clone())
            .or_else(|| self.columns().first().cloned());
        if let Some(column) = column {
            self.select(copy, column);
        }
    }

    fn remove_row(&mut self, id: u64) {
        if self.locked() || !self.finish_editing(false) {
            return;
        }
        let column = self
            .selected
            .as_ref()
            .map(|position| position.column.clone())
            .or_else(|| self.columns().first().cloned());
        let position = self.view.iter().position(|&row| row == id);
        let next = self.doc.delete_row(id);
        self.apply(next, Some("Row deleted"));
        if let Some(position) = position {
            self.view.remove(position);
            let next = self
                .view
                .get(position.min(self.view.len().saturating_sub(1)))
                .copied();
            self.selected = match (next, column) {
                (Some(id), Some(column)) if self.doc.columns.contains(&column) => {
                    Some(Position { id, column })
                }
                _ => None,
            };
        }
        self.sync_layouts();
    }

    fn remove_column(&mut self, column: &str) {
        if self.locked() || !self.finish_editing(false) {
            return;
        }
        let position = self.columns().iter().position(|name| name == column);
        let next = self.doc.delete_column(column);
        self.apply(next, Some("Column deleted"));
        let filtered = self.filters.shift_remove(column).is_some();
        let sorted = self.sort.as_ref().is_some_and(|sort| sort.column == column);
        if sorted {
            self.sort = None;
        }
        self.widths.remove(column);
        self.sync_layouts();
        let remaining = self.columns().to_vec();
        if let Some(selected) = &mut self.selected {
            match (remaining.is_empty(), position) {
                (false, Some(position)) => {
                    selected.column = remaining[position.min(remaining.len() - 1)].clone()
                }
                _ => self.selected = None,
            }
        }
        if filtered || sorted {
            self.compute_view();
        }
    }

    fn open_column_dialog(&mut self, task: ColumnTask) {
        if self.locked() || !self.finish_editing(false) {
            return;
        }
        let name = match &task {
            ColumnTask::Rename(column) => column.clone(),
            ColumnTask::Add(_) => String::new(),
        };
        self.column_dialog = Some(ColumnDialog {
            task,
            name,
            error: None,
            focus: true,
        });
    }

    fn save_column(&mut self) {
        let Some(dialog) = &mut self.column_dialog else {
            return;
        };
        let name = js::trim(&dialog.name).to_owned();
        let current = match &dialog.task {
            ColumnTask::Rename(column) => Some(column.as_str()),
            ColumnTask::Add(_) => None,
        };
        if let Some(error) = self.doc.column_name_error(&name, current) {
            dialog.error = Some(error);
            dialog.focus = true;
            return;
        }
        let dialog = self.column_dialog.take().expect("open");
        match dialog.task {
            ColumnTask::Rename(column) if column == name => {}
            ColumnTask::Rename(column) => {
                let next = self.doc.rename_column(&column, &name);
                self.apply(next, None);
                let renamed = |key: String| if key == column { name.clone() } else { key };
                self.filters = std::mem::take(&mut self.filters)
                    .into_iter()
                    .map(|(key, query)| (renamed(key), query))
                    .collect();
                self.layouts = std::mem::take(&mut self.layouts)
                    .into_iter()
                    .map(|(key, layout)| (renamed(key), layout))
                    .collect();
                self.widths = std::mem::take(&mut self.widths)
                    .into_iter()
                    .map(|(key, width)| (renamed(key), width))
                    .collect();
                self.save_widths();
                if let Some(sort) = &mut self.sort
                    && sort.column == column
                {
                    sort.column = name.clone();
                }
                if let Some(selected) = &mut self.selected
                    && selected.column == column
                {
                    selected.column = name.clone();
                }
            }
            ColumnTask::Add(place) => {
                let first_row = self.doc.rows.is_empty();
                let place = match &place {
                    Place::Before(column) => Place::Before(column.as_str()),
                    Place::After(column) => Place::After(column.as_str()),
                    Place::End => Place::End,
                };
                let next = self.doc.add_column(&name, place);
                self.apply(next, None);
                if first_row {
                    self.compute_view();
                }
                self.sync_layouts();
                if !self.view.is_empty() {
                    let id = self
                        .selected
                        .as_ref()
                        .map(|position| position.id)
                        .filter(|id| self.view.contains(id))
                        .unwrap_or(self.view[0]);
                    self.select(id, name);
                }
            }
        }
        self.focus_grid = true;
    }

    fn save_widths(&self) {
        if let Some(store) = &self.store {
            store.save_widths(&self.path, &self.widths);
        }
    }

    fn cycle_sort(&mut self, column: &str) {
        let direction = match &self.sort {
            Some(sort) if sort.column == column => match sort.direction {
                Direction::Ascending => Some(Direction::Descending),
                Direction::Descending => None,
            },
            _ => Some(Direction::Ascending),
        };
        self.set_sort(direction.map(|direction| Sort {
            column: column.to_owned(),
            direction,
        }));
    }

    fn set_sort(&mut self, sort: Option<Sort>) {
        self.sort = sort;
        self.update_view();
    }

    pub fn clear_filters(&mut self) {
        self.search.clear();
        self.filters.clear();
        self.update_view();
    }

    // Selection and editing

    fn select(&mut self, id: u64, column: String) {
        self.selected = Some(Position { id, column });
        self.reveal = true;
        self.focus_grid = true;
    }

    fn move_selection(&mut self, rows: isize, columns: isize) {
        let Some(position) = self.selected.clone() else {
            if let (Some(&id), Some(column)) = (self.view.first(), self.columns().first()) {
                let column = column.clone();
                self.select(id, column);
            }
            return;
        };
        let names = self.columns();
        let row = self
            .view
            .iter()
            .position(|&id| id == position.id)
            .unwrap_or(0) as isize;
        let column = names
            .iter()
            .position(|name| *name == position.column)
            .unwrap_or(0) as isize;
        let clamp = |value: isize, length: usize| value.clamp(0, length.saturating_sub(1) as isize);
        let row = clamp(row.saturating_add(rows), self.view.len());
        let column = clamp(column.saturating_add(columns), names.len());
        if let (Some(&id), Some(column)) = (self.view.get(row as usize), names.get(column as usize))
        {
            let column = column.clone();
            self.select(id, column);
        }
    }

    fn start_editing(&mut self, typed: Option<String>) {
        if self.locked() || !self.finish_editing(false) {
            return;
        }
        let Some(position) = self.selected.clone() else {
            return;
        };
        if self.doc.line(position.id).is_none() {
            return;
        }
        let kind = self.kind(&position.column);
        let cell = self.doc.cell(position.id, &position.column).cloned();
        let cell = cell.as_ref();
        if kind == Kind::Boolean
            && (is_blank(cell) || cell.is_some_and(|c| c.kind == CellType::Boolean))
        {
            if typed.is_none() {
                self.toggle_selected();
            }
            return;
        }
        let current = cell.map_or(String::new(), |cell| cell.text.clone());
        let control = if kind == Kind::Choice
            && (cell.is_none_or(|cell| cell.kind == CellType::String) || is_blank(cell))
        {
            let mut choices: Vec<String> = value_counts(&self.doc.column_cells(&position.column))
                .into_keys()
                .collect();
            if !current.is_empty() && !choices.contains(&current) {
                choices.insert(0, current.clone());
            }
            let pick = typed
                .as_deref()
                .and_then(|typed| {
                    let typed = typed.to_lowercase();
                    choices
                        .iter()
                        .position(|value| value.to_lowercase().starts_with(&typed))
                })
                .or_else(|| choices.iter().position(|value| *value == current));
            Control::Choice {
                choices,
                current,
                highlighted: pick.map_or(0, |index| index + 1),
            }
        } else if kind == Kind::Date && (is_blank(cell) || is_date(&current)) {
            Control::Date {
                text: typed.clone().unwrap_or_else(|| {
                    if current.is_empty() {
                        String::new()
                    } else {
                        date_text(&current)
                    }
                }),
                current,
                calendar: None,
            }
        } else if kind == Kind::List && (is_blank(cell) || list_text(cell).is_some()) {
            let initial = if cell.is_some_and(|cell| cell.kind == CellType::Json) {
                list_text(cell).unwrap_or_default()
            } else {
                String::new()
            };
            Control::Text {
                text: typed.clone().unwrap_or_else(|| initial.clone()),
                initial,
                change: TextChange::List,
            }
        } else {
            Control::Text {
                text: typed.clone().unwrap_or_else(|| current.clone()),
                initial: current,
                change: TextChange::Typed,
            }
        };
        self.editor = Some(CellEditor {
            position,
            control,
            error: None,
            focus: true,
            select_all: typed.is_none() && matches!(kind, Kind::Date),
        });
        self.reveal = true;
    }

    /// Stores what the editor holds and closes it. Returns false while it stays open because its
    /// value is invalid, unless `discard_invalid` drops the invalid value.
    fn finish_editing(&mut self, discard_invalid: bool) -> bool {
        self.finish_with(Move::Stay, discard_invalid, false)
    }

    fn finish_with(&mut self, movement: Move, discard_invalid: bool, refocus: bool) -> bool {
        let Some(editor) = &self.editor else {
            return true;
        };
        let position = editor.position.clone();
        let result = editor.read().and_then(|change| match change {
            None => Ok(None),
            Some(Change::Text(text)) => self.enter_text(position.id, &position.column, &text),
            Some(Change::Source(source)) => {
                Ok(self
                    .doc
                    .set_cell_source(position.id, &position.column, &source))
            }
        });
        match result {
            Ok(next) => {
                self.editor = None;
                if let Some(next) = next {
                    self.apply(next, None);
                    self.refresh_cell(&position.column);
                }
            }
            Err(error) => {
                if !discard_invalid {
                    let editor = self.editor.as_mut().expect("open");
                    editor.error = Some(error);
                    editor.focus = true;
                    return false;
                }
                self.editor = None;
            }
        }
        self.selected = Some(position);
        match movement {
            Move::Stay => {}
            Move::Down => self.move_selection(1, 0),
            Move::Right => self.move_selection(0, 1),
            Move::Left => self.move_selection(0, -1),
        }
        if refocus {
            self.focus_grid = true;
            self.reveal = true;
        }
        true
    }

    fn cancel_editing(&mut self) {
        if let Some(editor) = self.editor.take() {
            self.selected = Some(editor.position);
            self.focus_grid = true;
        }
    }

    fn pick_choice(&mut self, value: Option<&str>) {
        let Some(editor) = self.editor.take() else {
            return;
        };
        let position = editor.position.clone();
        let current = self
            .doc
            .cell(position.id, &position.column)
            .map(|cell| cell.text.clone())
            .unwrap_or_default();
        let value = value.unwrap_or_default();
        if value != current {
            let source = if value.is_empty() {
                "null".to_owned()
            } else {
                js::stringify(value)
            };
            if let Some(next) = self
                .doc
                .set_cell_source(position.id, &position.column, &source)
            {
                self.apply(next, None);
                self.refresh_cell(&position.column);
            }
        }
        self.selected = Some(position);
        self.focus_grid = true;
    }

    // Toolbar, inspector and status

    /// The table's controls in the app's toolbar.
    pub fn toolbar(&mut self, ui: &mut Ui) {
        let search = ui::text_field(ui, &mut self.search, "Search all columns", 190.0);
        if search.changed() {
            self.update_view();
        }
        if self.is_filtered() && ui::action_button(ui, None, "Clear filters", false, None).clicked()
        {
            self.clear_filters();
        }
        ui::separator(ui);
        let locked = self.locked();
        ui.add_enabled_ui(!locked && !self.undo.is_empty(), |ui| {
            if ui::icon_button(ui, Icon::Undo, "Undo", false, "Undo (Ctrl+Z)").clicked() {
                self.undo();
            }
        });
        ui.add_enabled_ui(!locked && !self.redo.is_empty(), |ui| {
            if ui::icon_button(ui, Icon::Redo, "Redo", false, "Redo (Ctrl+Shift+Z)").clicked() {
                self.redo();
            }
        });
        let active = self
            .filters
            .values()
            .filter(|query| !js::trim(query).is_empty())
            .count();
        let label = if active > 0 {
            format!("Filters {active}")
        } else {
            "Filters".to_owned()
        };
        if ui::action_button(ui, Some(Icon::Funnel), &label, self.show_filters, None)
            .on_hover_text("Show or hide the filter row")
            .clicked()
        {
            self.show_filters = !self.show_filters;
        }
        if ui::action_button(ui, Some(Icon::Wrap), "Wrap text", self.wrap, None)
            .on_hover_text("Show long text on several lines")
            .clicked()
        {
            self.wrap = !self.wrap;
            self.heights.clear();
        }
    }

    pub fn status(&mut self, ui: &mut Ui) {
        let total = self.doc.rows.len();
        let count = if self.is_filtered() {
            format!(
                "{} of {}",
                js::grouped(self.view.len()),
                plural(total, "row")
            )
        } else {
            plural(total, "row")
        };
        ui.label(
            RichText::new(count)
                .font(FontId::monospace(11.5))
                .color(theme::TEXT_SECONDARY),
        );
        let mut parts = Vec::new();
        let mut details = Vec::new();
        if !self.doc.skipped.is_empty() {
            parts.push(plural(self.doc.skipped.len(), "line"));
            details.push(skipped_summary(&self.doc.skipped));
        }
        let extra = self.doc.columns.len().saturating_sub(MAX_COLUMNS);
        if extra > 0 {
            parts.push(plural(extra, "column"));
            details.push(format!("Only the first {MAX_COLUMNS} columns are shown."));
        }
        if !parts.is_empty() {
            ui::status_pill(
                ui,
                Severity::Warning,
                &format!("{} not shown", parts.join(" and ")),
            )
            .on_hover_text(details.join(" "));
        }
        if let Some(stats) = self.selected_stats() {
            let column = self
                .selected
                .as_ref()
                .map(|position| position.column.clone());
            ui.label(
                RichText::new(format!(
                    "{}  ·  Sum {}  ·  Average {}  ·  {}",
                    column.unwrap_or_default(),
                    js::decimal(stats.sum),
                    js::decimal(stats.average),
                    plural(stats.count, "value")
                ))
                .font(FontId::monospace(11.5))
                .color(theme::MUTED),
            );
        }
        if !self.status.is_empty() {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(&self.status).size(11.5).color(theme::MUTED));
            });
        }
    }

    fn selected_stats(&self) -> Option<columns::Stats> {
        let position = self.selected.as_ref()?;
        if self.kind(&position.column) != Kind::Number {
            return None;
        }
        let cells: Vec<Option<&Cell>> = self
            .view
            .iter()
            .map(|&id| self.doc.cell(id, &position.column))
            .collect();
        column_stats(&cells)
    }

    pub fn inspector(&mut self, ui: &mut Ui) {
        let selected = self
            .selected
            .as_ref()
            .map(|position| position.column.clone());
        if let Some(column) = selected.filter(|column| self.doc.columns.contains(column)) {
            let kind = self.kind(&column);
            let cells = self.doc.column_cells(&column);
            let mut action = None;
            ui::inspector_section(
                ui,
                "COLUMN",
                |_| {},
                |ui| {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&column)
                                    .font(header_font())
                                    .color(theme::TEXT),
                            )
                            .truncate(),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui::format_badge(ui, kind.name());
                        });
                    });
                    let filled = cells.iter().filter(|cell| !is_blank(**cell)).count();
                    ui::info_row(ui, "Values", &js::grouped(filled));
                    ui::info_row(ui, "Empty", &js::grouped(cells.len() - filled));
                    if let Some(stats) = self.selected_stats() {
                        ui::info_row(ui, "Sum", &js::decimal(stats.sum));
                        ui::info_row(ui, "Average", &js::decimal(stats.average));
                    }
                    let sort = match &self.sort {
                        Some(sort) if sort.column == column => match sort.direction {
                            Direction::Ascending => "Ascending",
                            Direction::Descending => "Descending",
                        },
                        _ => "None",
                    };
                    ui::info_row(ui, "Sort", sort);
                },
            );
            if kind == Kind::Choice || kind == Kind::Boolean {
                ui.add_space(theme::SPACING);
                ui::inspector_section(
                    ui,
                    "VALUES",
                    |_| {},
                    |ui| {
                        let hues = self.layouts.get(&column).map(|layout| layout.hues.clone());
                        for (value, count) in value_counts(&cells) {
                            ui.horizontal(|ui| {
                                if kind == Kind::Choice {
                                    let hue = hues
                                        .as_ref()
                                        .and_then(|hues| hues.get(&value).copied())
                                        .unwrap_or_else(|| choice_hue(&value));
                                    let (fill, text) = theme::choice_colors(hue);
                                    chip_widget(ui, &value, fill, text);
                                } else {
                                    ui.label(RichText::new(&value).size(12.0));
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(js::grouped(count))
                                            .font(FontId::monospace(11.5))
                                            .color(theme::MUTED),
                                    );
                                });
                            });
                        }
                    },
                );
            }
            if !self.locked() {
                ui.add_space(theme::SPACING);
                ui::inspector_section(
                    ui,
                    "ACTIONS",
                    |_| {},
                    |ui| {
                        for (label, task) in [
                            ("Rename…", 0),
                            ("Insert left…", 1),
                            ("Insert right…", 2),
                            ("Fit to content", 3),
                        ] {
                            if ui::action_button(ui, None, label, false, None).clicked() {
                                action = Some(task);
                            }
                        }
                        if ui::Button::new("Delete column", ButtonKind::Danger)
                            .show(ui)
                            .clicked()
                        {
                            action = Some(4);
                        }
                    },
                );
            }
            match action {
                Some(0) => self.open_column_dialog(ColumnTask::Rename(column)),
                Some(1) => self.open_column_dialog(ColumnTask::Add(Place::Before(column))),
                Some(2) => self.open_column_dialog(ColumnTask::Add(Place::After(column))),
                Some(3) => self.fit_column(&column, ui.painter()),
                Some(4) => self.remove_column(&column),
                _ => {}
            }
            ui.add_space(theme::SPACING);
        }
        ui::inspector_section(
            ui,
            "FILE",
            |_| {},
            |ui| {
                ui::info_row(ui, "Rows", &js::grouped(self.doc.rows.len()));
                ui::info_row(ui, "Columns", &js::grouped(self.doc.columns.len()));
                ui::info_row(ui, "Lines", &js::grouped(self.doc.lines.len()));
                if !self.doc.skipped.is_empty() {
                    ui::info_row(ui, "Not shown", &plural(self.doc.skipped.len(), "line"));
                }
                if !self.writable {
                    ui::info_row(ui, "Access", "Read only");
                }
            },
        );
    }

    fn fit_column(&mut self, column: &str, painter: &Painter) {
        if let Some(layout) = self.layouts.get_mut(column) {
            layout.natural = f32::NAN;
        }
        self.measure(painter);
        let natural = self
            .layouts
            .get(column)
            .map_or(columns::MIN_WIDTH, |layout| layout.natural);
        self.widths
            .insert(column.to_owned(), fitted_width(natural).round());
        self.heights.clear();
        self.save_widths();
    }

    // Drawing

    /// Measures the content width of columns that were not measured yet.
    fn measure(&mut self, painter: &Painter) {
        let names = self.columns().to_vec();
        let measured = (MAX_MEASURED_CELLS / names.len().max(1)).clamp(50, MEASURED_ROWS);
        for column in &names {
            let Some(layout) = self.layouts.get(column) else {
                continue;
            };
            if !layout.natural.is_nan() {
                continue;
            }
            let cells = self.doc.column_cells(column);
            let cells = &cells[..cells.len().min(measured)];
            let natural = natural_width(painter, column, cells, layout);
            if let Some(layout) = self.layouts.get_mut(column) {
                layout.natural = natural;
            }
        }
    }

    fn gutter(&self) -> f32 {
        (self.doc.lines.len().to_string().len() as f32 * 8.0 + 28.0).max(48.0)
    }

    fn layout_widths(&self, available: f32) -> Vec<f32> {
        let requests: Vec<WidthRequest> = self
            .columns()
            .iter()
            .map(|column| WidthRequest {
                natural: self
                    .layouts
                    .get(column)
                    .map_or(columns::MIN_WIDTH, |layout| layout.natural),
                resized: self.widths.get(column).copied(),
            })
            .collect();
        column_widths(&requests, available - self.gutter() - FILLER_WIDTH)
    }

    /// The table, its alert and its empty states.
    pub fn show(&mut self, ui: &mut Ui) {
        self.handle_keys(ui);
        if let Some((text, label, action)) = self.alert.clone() {
            egui::Frame::new()
                .fill(if action == AlertAction::LoadCurrent {
                    theme::WARNING_BG
                } else {
                    theme::ERROR_BG
                })
                .inner_margin(Margin::symmetric(12, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let severity = if action == AlertAction::LoadCurrent {
                            Severity::Warning
                        } else {
                            Severity::Error
                        };
                        ui::status_pill(ui, severity, &text);
                        if ui::action_button(ui, None, label, false, None).clicked() {
                            self.run_alert(action);
                        }
                    });
                });
            ui::hairline(ui);
        }
        self.sync_layouts();
        self.measure(ui.painter());
        if self.doc.columns.is_empty() {
            self.empty_state(ui, "This table is empty.", "Add column");
            return;
        }
        self.grid(ui);
        self.menus(ui);
    }

    fn empty_state(&mut self, ui: &mut Ui, text: &str, action: &str) {
        let area = ui.available_rect_before_wrap();
        let card = Align2::CENTER_CENTER.align_size_within_rect(vec2(320.0, 120.0), area);
        ui.scope_builder(UiBuilder::new().max_rect(card), |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(24.0);
                ui.label(RichText::new(text).size(15.0).color(theme::TEXT_SECONDARY));
                ui.add_space(10.0);
                let enabled = action != "Add column" || !self.locked();
                ui.add_enabled_ui(enabled, |ui| {
                    if ui::action_button(ui, None, action, false, None).clicked() {
                        if action == "Add column" {
                            self.open_column_dialog(ColumnTask::Add(Place::End));
                        } else {
                            self.clear_filters();
                        }
                    }
                });
            });
        });
    }

    fn handle_keys(&mut self, ui: &mut Ui) {
        let grid_id = grid_id(&self.path);
        let focused = ui.memory(|memory| memory.focused());
        let grid_focused = focused == Some(grid_id);
        if self.column_dialog.is_some() || self.editor.is_some() {
            return;
        }
        // Undo and redo when no text field has the focus.
        if focused.is_none() || grid_focused {
            let (redo, undo) = ui.input_mut(|input| {
                let redo = input.consume_shortcut(&KeyboardShortcut::new(
                    Modifiers::COMMAND | Modifiers::SHIFT,
                    Key::Z,
                )) || input
                    .consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Y));
                let undo =
                    input.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Z));
                (redo, undo)
            });
            if redo {
                self.redo();
            } else if undo {
                self.undo();
            }
        }
        if !grid_focused || self.selected.is_none() {
            return;
        }
        let kind = self
            .selected
            .as_ref()
            .map_or(Kind::Empty, |position| self.kind(&position.column));
        let events = ui.input(|input| input.events.clone());
        let mut consumed = Vec::new();
        for event in events {
            match event {
                Event::Copy | Event::Cut => {
                    if let Some(text) = self.selected_text() {
                        ui.ctx().copy_text(text);
                        if event == Event::Cut {
                            self.clear_selected();
                        }
                    }
                }
                Event::Paste(text) => self.paste_selected(&text),
                Event::Text(text) if text != " " && !text.is_empty() => {
                    self.start_editing(Some(text));
                    break;
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } if !modifiers.ctrl && !modifiers.command && !modifiers.alt => {
                    match key {
                        Key::ArrowUp => self.move_selection(-1, 0),
                        Key::ArrowDown => self.move_selection(1, 0),
                        Key::ArrowLeft => self.move_selection(0, -1),
                        Key::ArrowRight => self.move_selection(0, 1),
                        Key::Home => self.move_selection(0, isize::MIN / 2),
                        Key::End => self.move_selection(0, isize::MAX / 2),
                        Key::PageUp => self.move_selection(-20, 0),
                        Key::PageDown => self.move_selection(20, 0),
                        Key::Enter | Key::F2 => self.start_editing(None),
                        Key::Space if kind == Kind::Boolean => self.start_editing(None),
                        Key::Delete | Key::Backspace => self.clear_selected(),
                        Key::F10 if modifiers.shift => self.open_selected_menu(ui),
                        _ => continue,
                    };
                    consumed.push((key, modifiers));
                }
                _ => {}
            }
        }
        ui.input_mut(|input| {
            for (key, modifiers) in consumed {
                input.consume_key(modifiers, key);
            }
        });
    }

    fn open_selected_menu(&mut self, ui: &Ui) {
        if let Some(position) = self.selected.clone() {
            let anchor = ui.ctx().content_rect().center();
            self.menu = Some((MenuTarget::Cell(position), anchor));
        }
    }

    fn row_height(&self, id: u64) -> f32 {
        if self.wrap {
            self.heights.get(&id).copied().unwrap_or(ROW_HEIGHT)
        } else {
            ROW_HEIGHT
        }
    }

    fn grid(&mut self, ui: &mut Ui) {
        let grid_id = grid_id(&self.path);
        let available = ui.available_width();
        let widths = self.layout_widths(available);
        if self.wrap && self.heights_for != widths {
            self.heights.clear();
            self.heights_for = widths.clone();
        }
        let gutter = self.gutter();
        let names: Vec<String> = self.columns().to_vec();
        let mut lefts = Vec::with_capacity(names.len());
        let mut x = gutter;
        for width in &widths {
            lefts.push(x);
            x += width;
        }
        let content_width = (x + FILLER_WIDTH).max(available);
        let head = HEAD_HEIGHT
            + if self.show_filters {
                FILTER_HEIGHT
            } else {
                0.0
            };
        let mut offsets = Vec::with_capacity(self.view.len() + 1);
        let mut y = 0.0;
        for &id in &self.view {
            offsets.push(y);
            y += self.row_height(id);
        }
        offsets.push(y);
        let body_height = y;
        let editable = !self.locked();
        let content_height = head + body_height + if editable { ADD_ROW_HEIGHT } else { 0.0 };

        let reveal = std::mem::take(&mut self.reveal);
        let selected_row = self
            .selected
            .as_ref()
            .and_then(|position| self.view.iter().position(|&id| id == position.id));
        let selected_column = self
            .selected
            .as_ref()
            .and_then(|position| names.iter().position(|name| *name == position.column));

        let mut actions: Vec<GridAction> = Vec::new();
        let mut new_heights: Vec<(u64, f32)> = Vec::new();
        let output = egui::ScrollArea::both()
            .id_salt(("table", self.path.as_path()))
            .auto_shrink(false)
            .show_viewport(ui, |ui, viewport| {
                let (content, _) = ui.allocate_exact_size(
                    vec2(content_width, content_height.max(viewport.height())),
                    Sense::hover(),
                );
                let origin = content.min;
                let visible = Rect::from_min_size(origin + viewport.min.to_vec2(), viewport.size());
                let background = ui.interact(visible, grid_id, Sense::click());
                if background.clicked() {
                    actions.push(GridAction::Focus);
                }
                if self.focus_grid {
                    ui.memory_mut(|memory| memory.request_focus(grid_id));
                    self.focus_grid = false;
                }
                let body_clip = Rect::from_min_max(
                    pos2(visible.left() + gutter, visible.top() + head),
                    visible.max,
                );
                let body_top = origin.y + head;

                // Scroll the selection into view, clear of the sticky head and line numbers.
                if reveal && let (Some(row), Some(column)) = (selected_row, selected_column) {
                    let rect = Rect::from_min_size(
                        pos2(origin.x + lefts[column], body_top + offsets[row]),
                        vec2(widths[column], offsets[row + 1] - offsets[row]),
                    );
                    let padded = Rect::from_min_max(
                        rect.min - vec2(gutter, head),
                        rect.max + vec2(0.0, 2.0),
                    );
                    ui.scroll_to_rect(padded, None);
                }

                // Body rows that intersect the viewport.
                let first = offsets
                    .partition_point(|&top| top + body_top < visible.top() + head - 1.0)
                    .saturating_sub(1);
                let search = js::trim(&self.search).to_lowercase();
                for (row, &id) in self.view.iter().enumerate().skip(first) {
                    let top = body_top + offsets[row];
                    if top > visible.bottom() {
                        break;
                    }
                    let height = offsets[row + 1] - offsets[row];
                    let mut wanted = ROW_HEIGHT;
                    let is_current_row = selected_row == Some(row);
                    for (index, column) in names.iter().enumerate() {
                        let rect = Rect::from_min_size(
                            pos2(origin.x + lefts[index], top),
                            vec2(widths[index], height),
                        );
                        if rect.right() < body_clip.left() || rect.left() > body_clip.right() {
                            continue;
                        }
                        let selected = is_current_row && selected_column == Some(index);
                        let editing = self.editor.as_ref().is_some_and(|editor| {
                            editor.position.id == id && editor.position.column == *column
                        });
                        let clip = rect.intersect(body_clip);
                        let response = ui.interact(clip, grid_id.with((id, index)), Sense::click());
                        let painter = ui.painter().with_clip_rect(body_clip);
                        let fill = if selected {
                            theme::RAISED
                        } else if response.hovered() {
                            Color32::from_rgb(23, 27, 33)
                        } else {
                            theme::BACKGROUND
                        };
                        painter.rect_filled(rect, 0.0, fill);
                        painter.hline(
                            rect.x_range(),
                            rect.bottom() - 0.5,
                            Stroke::new(1.0, theme::BORDER_SUBTLE),
                        );
                        painter.vline(
                            rect.right() - 0.5,
                            rect.y_range(),
                            Stroke::new(1.0, theme::BORDER_SUBTLE),
                        );
                        if !editing {
                            let layout = self.layouts.get(column);
                            let cell = self.doc.cell(id, column);
                            let drawn = paint_cell(
                                &painter.with_clip_rect(clip.shrink(1.0)),
                                rect,
                                cell,
                                layout,
                                &search,
                                self.wrap,
                            );
                            wanted = wanted.max(drawn.height);
                            let response = if drawn.clipped {
                                let text = shown_text(cell, layout.map(|layout| layout.kind));
                                let text: String = text.chars().take(MAX_TITLE).collect();
                                response.on_hover_text(text)
                            } else {
                                response
                            };
                            if response.clicked() {
                                let toggles = layout
                                    .is_some_and(|layout| layout.kind == Kind::Boolean)
                                    && cell.is_some_and(|cell| cell.kind == CellType::Boolean);
                                if toggles
                                    && drawn.checkbox.is_some_and(|check| {
                                        response
                                            .interact_pointer_pos()
                                            .is_some_and(|at| check.contains(at))
                                    })
                                {
                                    actions.push(GridAction::Toggle(id, column.clone()));
                                } else if selected && !toggles {
                                    actions.push(GridAction::Edit(id, column.clone()));
                                } else {
                                    actions.push(GridAction::Select(id, column.clone()));
                                }
                            }
                            if response.double_clicked() {
                                actions.push(GridAction::Edit(id, column.clone()));
                            }
                            if response.secondary_clicked() {
                                actions.push(GridAction::Menu(
                                    MenuTarget::Cell(Position {
                                        id,
                                        column: column.clone(),
                                    }),
                                    response.interact_pointer_pos().unwrap_or(rect.center()),
                                ));
                            }
                        }
                        if selected {
                            painter.rect_stroke(
                                rect.shrink(1.0),
                                0.0,
                                Stroke::new(2.0, theme::LINK),
                                StrokeKind::Inside,
                            );
                        }
                    }
                    if self.wrap && (wanted - height).abs() > 0.5 {
                        new_heights.push((id, wanted));
                    }
                    // The sticky line number with its row menu.
                    let number_rect =
                        Rect::from_min_size(pos2(visible.left(), top), vec2(gutter, height));
                    let gutter_clip = Rect::from_min_max(
                        pos2(visible.left(), visible.top() + head),
                        pos2(visible.left() + gutter, visible.bottom()),
                    );
                    if number_rect.intersects(gutter_clip) {
                        let painter = ui.painter().with_clip_rect(gutter_clip);
                        let response = ui.interact(
                            number_rect.intersect(gutter_clip),
                            grid_id.with(("row", id)),
                            Sense::click(),
                        );
                        painter.rect_filled(
                            number_rect,
                            0.0,
                            if is_current_row {
                                theme::RAISED
                            } else {
                                theme::BACKGROUND
                            },
                        );
                        painter.hline(
                            number_rect.x_range(),
                            number_rect.bottom() - 0.5,
                            Stroke::new(1.0, theme::BORDER_SUBTLE),
                        );
                        painter.vline(
                            number_rect.right() - 0.5,
                            number_rect.y_range(),
                            Stroke::new(1.0, theme::BORDER),
                        );
                        let line = self.doc.position(id).map_or(0, |index| index + 1);
                        let color = if is_current_row || response.hovered() {
                            theme::TEXT
                        } else {
                            theme::MUTED
                        };
                        painter.text(
                            pos2(
                                number_rect.left() + 8.0,
                                number_rect.top() + ROW_HEIGHT * 0.5,
                            ),
                            Align2::LEFT_CENTER,
                            line.to_string(),
                            FontId::monospace(11.5),
                            color,
                        );
                        if response.hovered() || is_current_row {
                            ui::paint_icon(
                                &painter,
                                Rect::from_center_size(
                                    pos2(
                                        number_rect.right() - 12.0,
                                        number_rect.top() + ROW_HEIGHT * 0.5,
                                    ),
                                    vec2(12.0, 12.0),
                                ),
                                Icon::More,
                                color,
                            );
                        }
                        let response = response.on_hover_text(format!("Line {line}, row actions"));
                        if response.clicked() || response.secondary_clicked() {
                            if let Some(column) = self
                                .selected
                                .as_ref()
                                .map(|p| p.column.clone())
                                .or_else(|| names.first().cloned())
                            {
                                actions.push(GridAction::Select(id, column));
                            }
                            actions.push(GridAction::Menu(
                                MenuTarget::Row(id),
                                response
                                    .interact_pointer_pos()
                                    .unwrap_or(number_rect.right_center()),
                            ));
                        }
                    }
                }

                // The add-row line after the last row.
                if editable {
                    let rect = Rect::from_min_size(
                        pos2(visible.left(), body_top + body_height),
                        vec2(visible.width(), ADD_ROW_HEIGHT),
                    );
                    if rect.intersects(visible) {
                        let clip = rect.intersect(Rect::from_min_max(
                            pos2(visible.left(), visible.top() + head),
                            visible.max,
                        ));
                        let response = ui.interact(clip, grid_id.with("add-row"), Sense::click());
                        let painter = ui.painter().with_clip_rect(clip);
                        painter.rect_filled(
                            rect,
                            0.0,
                            if response.hovered() {
                                theme::RAISED
                            } else {
                                theme::BACKGROUND
                            },
                        );
                        let color = if response.hovered() {
                            theme::TEXT
                        } else {
                            theme::MUTED
                        };
                        ui::paint_icon(
                            &painter,
                            Rect::from_center_size(
                                pos2(rect.left() + 20.0, rect.center().y),
                                vec2(13.0, 13.0),
                            ),
                            Icon::Plus,
                            color,
                        );
                        painter.text(
                            pos2(rect.left() + 34.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            "Add row",
                            FontId::proportional(12.5),
                            color,
                        );
                        if response.clicked() {
                            actions.push(GridAction::AddRow);
                        }
                    }
                }

                // The cell editor over its cell.
                if let Some(editor) = &self.editor
                    && let Some(row) = self.view.iter().position(|&id| id == editor.position.id)
                    && let Some(index) = names
                        .iter()
                        .position(|name| *name == editor.position.column)
                {
                    let rect = Rect::from_min_size(
                        pos2(origin.x + lefts[index], body_top + offsets[row]),
                        vec2(
                            widths[index].max(160.0),
                            (offsets[row + 1] - offsets[row]).max(ROW_HEIGHT),
                        ),
                    );
                    actions.extend(self.show_editor(ui, rect));
                }

                // The sticky head: names with sort and menus, then the filter row.
                let head_rect = Rect::from_min_size(visible.min, vec2(visible.width(), head));
                let head_painter = ui.painter().with_clip_rect(head_rect);
                head_painter.rect_filled(head_rect, 0.0, theme::BACKGROUND);
                for (index, column) in names.iter().enumerate() {
                    let rect = Rect::from_min_size(
                        pos2(origin.x + lefts[index], visible.top()),
                        vec2(widths[index], HEAD_HEIGHT),
                    );
                    let clip = rect.intersect(Rect::from_min_max(
                        pos2(visible.left() + gutter, visible.top()),
                        pos2(visible.right(), visible.top() + head),
                    ));
                    if clip.width() <= 0.0 {
                        continue;
                    }
                    actions.extend(self.show_header(
                        ui,
                        grid_id,
                        index,
                        column,
                        rect,
                        clip,
                        selected_column == Some(index),
                    ));
                    if self.show_filters {
                        let filter_rect = Rect::from_min_size(
                            pos2(rect.left(), rect.bottom()),
                            vec2(rect.width(), FILTER_HEIGHT),
                        );
                        let filter_clip = filter_rect.intersect(clip.union(filter_rect.intersect(
                            Rect::from_min_max(
                                pos2(visible.left() + gutter, visible.top()),
                                pos2(visible.right(), visible.top() + head),
                            ),
                        )));
                        if self.show_filter(ui, column, filter_rect, filter_clip) {
                            actions.push(GridAction::FiltersChanged);
                        }
                    }
                }
                // The add-column button after the last column.
                let add_rect = Rect::from_min_size(
                    pos2(origin.x + x, visible.top()),
                    vec2(FILLER_WIDTH, HEAD_HEIGHT),
                );
                if editable
                    && add_rect.left() < visible.right()
                    && add_rect.right() > visible.left() + gutter
                {
                    let response = ui::sized_icon_button(
                        &mut ui
                            .new_child(UiBuilder::new().max_rect(add_rect.shrink2(vec2(5.0, 4.0)))),
                        Icon::Plus,
                        "Add column",
                        false,
                        "Add column",
                        26.0,
                    );
                    if response.clicked() {
                        actions.push(GridAction::AddColumn);
                    }
                }
                head_painter.hline(
                    head_rect.x_range(),
                    head_rect.bottom() - 0.5,
                    Stroke::new(1.0, theme::BORDER),
                );
                // The corner over the line numbers.
                let corner = Rect::from_min_size(visible.min, vec2(gutter, head));
                let painter = ui.painter().with_clip_rect(corner);
                painter.rect_filled(corner, 0.0, theme::BACKGROUND);
                painter.vline(
                    corner.right() - 0.5,
                    corner.y_range(),
                    Stroke::new(1.0, theme::BORDER),
                );
                painter.hline(
                    corner.x_range(),
                    corner.bottom() - 0.5,
                    Stroke::new(1.0, theme::BORDER),
                );
                painter.text(
                    pos2(corner.left() + 8.0, corner.top() + HEAD_HEIGHT * 0.5),
                    Align2::LEFT_CENTER,
                    "Line",
                    FontId::proportional(11.0),
                    theme::MUTED,
                );

                // Empty view inside the table.
                if self.view.is_empty() && !self.doc.rows.is_empty() {
                    let area =
                        Rect::from_min_max(pos2(visible.left(), visible.top() + head), visible.max);
                    let message = Rect::from_center_size(area.center(), vec2(260.0, 80.0));
                    let mut child = ui.new_child(UiBuilder::new().max_rect(message));
                    child.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("No rows match.")
                                .size(14.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                        if ui::action_button(ui, None, "Clear filters", false, None).clicked() {
                            actions.push(GridAction::ClearFilters);
                        }
                    });
                }
            });
        let _ = output;
        for (id, height) in new_heights {
            self.heights.insert(id, height);
        }
        if !self.heights.is_empty() && self.wrap {
            ui.ctx().request_repaint();
        }
        for action in actions {
            self.run(action, ui);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn show_header(
        &mut self,
        ui: &mut Ui,
        grid_id: Id,
        index: usize,
        column: &str,
        rect: Rect,
        clip: Rect,
        current: bool,
    ) -> Vec<GridAction> {
        let mut actions = Vec::new();
        let layout = self.layouts.get(column);
        let number = layout.is_some_and(|layout| layout.kind == Kind::Number);
        let painter = ui.painter().with_clip_rect(clip);
        painter.rect_filled(
            rect,
            0.0,
            if current {
                theme::RAISED
            } else {
                theme::BACKGROUND
            },
        );
        painter.vline(
            rect.right() - 0.5,
            rect.y_range(),
            Stroke::new(1.0, theme::BORDER_SUBTLE),
        );
        let menu_rect = Rect::from_min_size(
            pos2(rect.right() - 30.0, rect.top() + 4.0),
            vec2(26.0, 26.0),
        );
        let name_rect = Rect::from_min_max(rect.min, pos2(menu_rect.left(), rect.bottom()));
        let name = ui.interact(
            name_rect.intersect(clip),
            grid_id.with(("head", index)),
            Sense::click(),
        );
        if name.hovered() {
            painter.rect_filled(name_rect, 0.0, theme::RAISED);
        }
        let direction = self
            .sort
            .as_ref()
            .filter(|sort| sort.column == column)
            .map(|sort| sort.direction);
        let arrow = match direction {
            Some(Direction::Descending) => Icon::ArrowDown,
            _ => Icon::ArrowUp,
        };
        let galley = painter.layout_job(single_line(
            column,
            header_font(),
            theme::TEXT,
            (name_rect.width() - 34.0).max(10.0),
        ));
        let text_y = rect.center().y - galley.size().y * 0.5;
        let (text_x, arrow_x) = if number {
            let right = name_rect.right() - 6.0;
            (right - galley.size().x, right - galley.size().x - 14.0)
        } else {
            (
                rect.left() + PAD_X,
                rect.left() + PAD_X + galley.size().x + 4.0,
            )
        };
        painter.galley(pos2(text_x, text_y), galley, theme::TEXT);
        if direction.is_some() || name.hovered() {
            ui::paint_icon(
                &painter,
                Rect::from_min_size(pos2(arrow_x, rect.center().y - 6.0), vec2(12.0, 12.0)),
                arrow,
                if direction.is_some() {
                    theme::TEXT
                } else {
                    theme::MUTED
                },
            );
        }
        if name.on_hover_text(column).clicked() {
            actions.push(GridAction::Sort(column.to_owned()));
        }
        let menu = ui.interact(
            menu_rect.intersect(clip),
            grid_id.with(("head-menu", index)),
            Sense::click(),
        );
        if menu.hovered() {
            painter.rect_filled(menu_rect, theme::RADIUS_SM, theme::HOVERED);
        }
        ui::paint_icon(
            &painter,
            menu_rect.shrink(7.0),
            Icon::More,
            if menu.hovered() {
                theme::TEXT
            } else {
                theme::MUTED
            },
        );
        if menu
            .on_hover_text(format!("{column}, column actions"))
            .clicked()
        {
            actions.push(GridAction::Menu(
                MenuTarget::Column(column.to_owned()),
                menu_rect.left_bottom(),
            ));
        }
        // The resize handle on the right edge.
        let handle = Rect::from_min_max(
            pos2(rect.right() - 4.0, rect.top()),
            pos2(rect.right() + 3.0, rect.bottom()),
        );
        let drag = ui.interact(
            handle.intersect(clip.expand2(vec2(3.0, 0.0))),
            grid_id.with(("resize", index)),
            Sense::click_and_drag(),
        );
        if drag.hovered() || drag.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            painter.vline(
                rect.right() - 0.5,
                rect.y_range(),
                Stroke::new(2.0, theme::BORDER_STRONG),
            );
        }
        if drag.drag_started() {
            self.resizing = Some((
                column.to_owned(),
                rect.width(),
                drag.interact_pointer_pos().map_or(0.0, |at| at.x),
            ));
        }
        if drag.dragged()
            && let (Some((name, start_width, start_x)), Some(at)) =
                (&self.resizing, drag.interact_pointer_pos())
            && name == column
        {
            let width = (start_width + at.x - start_x)
                .max(MIN_RESIZED_WIDTH)
                .round();
            self.widths.insert(column.to_owned(), width);
            self.heights.clear();
        }
        if drag.drag_stopped() {
            self.resizing = None;
            self.save_widths();
        }
        if drag.double_clicked() {
            actions.push(GridAction::Fit(column.to_owned()));
        }
        drag.on_hover_text("Drag to resize, double-click to fit");
        actions
    }

    /// Returns whether the filter changed.
    fn show_filter(&mut self, ui: &mut Ui, column: &str, rect: Rect, clip: Rect) -> bool {
        let painter = ui.painter().with_clip_rect(clip);
        painter.rect_filled(rect, 0.0, theme::BACKGROUND);
        painter.vline(
            rect.right() - 0.5,
            rect.y_range(),
            Stroke::new(1.0, theme::BORDER_SUBTLE),
        );
        painter.hline(
            rect.x_range(),
            rect.top() + 0.5,
            Stroke::new(1.0, theme::BORDER_SUBTLE),
        );
        if clip.width() < 24.0 {
            return false;
        }
        let kind = self.kind(column);
        let query = self.filters.entry(column.to_owned()).or_default();
        let before = query.clone();
        let field = rect.shrink2(vec2(5.0, 4.0));
        let mut child = ui.new_child(UiBuilder::new().max_rect(field.intersect(clip)));
        child.set_clip_rect(clip);
        if kind == Kind::Choice || kind == Kind::Boolean {
            let cells = self.doc.column_cells(column);
            let counts = value_counts(&cells);
            let blanks = cells.iter().filter(|cell| is_blank(**cell)).count();
            let selected = if query.is_empty() {
                "All".to_owned()
            } else if query == "=" {
                "Empty".to_owned()
            } else {
                query.trim_start_matches('=').to_owned()
            };
            let combo = egui::ComboBox::from_id_salt(("filter", column))
                .selected_text(RichText::new(selected).size(12.0))
                .width(field.width())
                .show_ui(&mut child, |ui| {
                    ui.selectable_value(query, String::new(), "All");
                    for (value, count) in &counts {
                        ui.selectable_value(
                            query,
                            format!("={value}"),
                            format!("{value} ({})", js::grouped(*count)),
                        );
                    }
                    if blanks > 0 || query == "=" {
                        ui.selectable_value(
                            query,
                            "=".to_owned(),
                            format!("Empty ({})", js::grouped(blanks)),
                        );
                    }
                });
            combo.response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::ComboBox, true, format!("Filter {column}"))
            });
        } else {
            let active = !js::trim(query).is_empty();
            let edit = egui::TextEdit::singleline(query)
                .id(Id::unique(("filter", self.path.as_path(), column)))
                .hint_text(RichText::new("Filter").color(theme::MUTED))
                .desired_width(field.width())
                .margin(Margin::symmetric(6, 3))
                .font(FontId::proportional(12.0))
                .background_color(if active { theme::SELECTED } else { theme::WELL });
            child
                .add(edit)
                .on_hover_text("Contains text, or use = != > >= < <=");
        }
        *query != before
    }

    /// Shows the editor at `rect` and returns what the user did.
    fn show_editor(&mut self, ui: &mut Ui, rect: Rect) -> Vec<GridAction> {
        let mut actions = Vec::new();
        let editor = self.editor.as_mut().expect("open");
        let editor_id = Id::unique((
            "cell-editor",
            editor.position.id,
            editor.position.column.as_str(),
        ));
        let focus = std::mem::take(&mut editor.focus);
        let select_all = std::mem::take(&mut editor.select_all);
        let has_focus = ui.memory(|memory| memory.has_focus(editor_id));
        let keys = |ui: &mut Ui, enter: bool| -> Option<GridAction> {
            ui.input_mut(|input| {
                if input.consume_key(Modifiers::NONE, Key::Escape) {
                    Some(GridAction::Cancel)
                } else if enter && input.consume_key(Modifiers::NONE, Key::Enter) {
                    Some(GridAction::Finish(Move::Down))
                } else if input.consume_key(Modifiers::SHIFT, Key::Tab) {
                    Some(GridAction::Finish(Move::Left))
                } else if input.consume_key(Modifiers::NONE, Key::Tab) {
                    Some(GridAction::Finish(Move::Right))
                } else {
                    None
                }
            })
        };
        let error = editor.error.clone();
        match &mut editor.control {
            Control::Text { text, .. } => {
                if has_focus && let Some(action) = keys(ui, true) {
                    actions.push(action);
                }
                let lines = text
                    .split('\n')
                    .map(|line| line.chars().count().div_ceil(40).max(1))
                    .sum::<usize>()
                    .clamp(1, 12);
                let height = (lines as f32 * 17.0 + 12.0).max(rect.height());
                let area = Rect::from_min_size(rect.min, vec2(rect.width(), height));
                let response = ui.put(
                    area,
                    egui::TextEdit::multiline(text)
                        .id(editor_id)
                        .desired_rows(lines)
                        .font(text_font())
                        .margin(Margin::symmetric(10, 6))
                        .desired_width(area.width())
                        .background_color(theme::WELL)
                        .lock_focus(true),
                );
                ui.painter().rect_stroke(
                    area,
                    0.0,
                    Stroke::new(
                        2.0,
                        if error.is_some() {
                            theme::ERROR
                        } else {
                            theme::LINK
                        },
                    ),
                    StrokeKind::Inside,
                );
                if focus {
                    response.request_focus();
                    set_cursor(ui, editor_id, text.chars().count(), false);
                }
                if response.lost_focus() && actions.is_empty() && !focus {
                    actions.push(GridAction::Finish(Move::Stay));
                }
                show_error(ui, &error, area);
            }
            Control::Date { text, calendar, .. } => {
                if has_focus {
                    if ui.input_mut(|input| input.consume_key(Modifiers::ALT, Key::ArrowDown)) {
                        actions.push(GridAction::Calendar);
                    } else if let Some(action) = keys(ui, true) {
                        actions.push(action);
                    }
                }
                let area = Rect::from_min_size(rect.min, vec2(rect.width().max(170.0), ROW_HEIGHT));
                let field = Rect::from_min_max(area.min, pos2(area.right() - 30.0, area.bottom()));
                ui.painter().rect_filled(area, 0.0, theme::WELL);
                let response = ui.put(
                    field,
                    egui::TextEdit::singleline(text)
                        .id(editor_id)
                        .font(FontId::monospace(12.5))
                        .margin(Margin::symmetric(10, 6))
                        .hint_text(RichText::new("DD.MM.YYYY").color(theme::MUTED))
                        .frame(egui::Frame::NONE)
                        .desired_width(field.width()),
                );
                ui.painter().rect_stroke(
                    area,
                    0.0,
                    Stroke::new(
                        2.0,
                        if error.is_some() {
                            theme::ERROR
                        } else {
                            theme::LINK
                        },
                    ),
                    StrokeKind::Inside,
                );
                if focus {
                    response.request_focus();
                    set_cursor(ui, editor_id, text.chars().count(), select_all);
                }
                let button_rect = Rect::from_min_max(
                    pos2(field.right(), area.top() + 2.0),
                    pos2(area.right() - 2.0, area.bottom() - 2.0),
                );
                let mut child = ui.new_child(UiBuilder::new().max_rect(button_rect));
                if ui::sized_icon_button(
                    &mut child,
                    Icon::Calendar,
                    "Open calendar",
                    calendar.is_some(),
                    "Open calendar (Alt+Down)",
                    26.0,
                )
                .clicked()
                {
                    actions.push(GridAction::Calendar);
                }
                if let Some(month) = calendar {
                    if let Some(picked) =
                        show_calendar(ui, area.left_bottom(), month, parse_date(text))
                    {
                        *text = date_text(&picked);
                        *calendar = None;
                        actions.push(GridAction::FocusEditor);
                    }
                } else if response.lost_focus() && actions.is_empty() && !focus {
                    actions.push(GridAction::Finish(Move::Stay));
                }
                show_error(ui, &error, area);
            }
            Control::Choice {
                choices,
                current,
                highlighted,
            } => {
                // The list takes the keyboard while it is open.
                let count = choices.len() + 2;
                ui.input_mut(|input| {
                    if input.consume_key(Modifiers::NONE, Key::ArrowDown) {
                        *highlighted = (*highlighted + 1) % count;
                    }
                    if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
                        *highlighted = (*highlighted + count - 1) % count;
                    }
                });
                if let Some(action) = keys(ui, false) {
                    actions.push(action);
                }
                let enter = ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
                let mut items: Vec<(String, Option<String>)> =
                    vec![("Empty".into(), Some(String::new()))];
                items.extend(
                    choices
                        .iter()
                        .map(|value| (value.clone(), Some(value.clone()))),
                );
                items.push(("New value…".into(), None));
                let area = egui::Area::new(editor_id)
                    .order(egui::Order::Foreground)
                    .fixed_pos(rect.left_top())
                    .show(ui.ctx(), |ui| {
                        egui::Frame::new()
                            .fill(theme::RAISED)
                            .stroke(Stroke::new(1.0, theme::BORDER_STRONG))
                            .corner_radius(theme::RADIUS)
                            .inner_margin(4.0)
                            .show(ui, |ui| {
                                ui.set_min_width(rect.width().max(160.0));
                                egui::ScrollArea::vertical()
                                    .max_height(280.0)
                                    .show(ui, |ui| {
                                        for (index, (label, value)) in items.iter().enumerate() {
                                            let row = ui.selectable_label(
                                                *highlighted == index,
                                                RichText::new(label).size(12.5).color(
                                                    if value.as_deref() == Some(current.as_str()) {
                                                        theme::LINK
                                                    } else if value.is_none() || index == 0 {
                                                        theme::TEXT_SECONDARY
                                                    } else {
                                                        theme::TEXT
                                                    },
                                                ),
                                            );
                                            if *highlighted == index && focus {
                                                row.scroll_to_me(None);
                                            }
                                            if row.clicked() {
                                                actions.push(match value {
                                                    Some(value) => {
                                                        GridAction::Pick(Some(value.clone()))
                                                    }
                                                    None => GridAction::NewValue,
                                                });
                                            }
                                            if row.hovered() {
                                                *highlighted = index;
                                            }
                                        }
                                    });
                            });
                    });
                if enter {
                    actions.push(match &items[*highlighted].1 {
                        Some(value) => GridAction::Pick(Some(value.clone())),
                        None => GridAction::NewValue,
                    });
                }
                // A click outside the list leaves the cell unchanged.
                if ui.input(|input| input.pointer.any_pressed())
                    && !area.response.contains_pointer()
                    && !focus
                {
                    actions.push(GridAction::Cancel);
                }
            }
        }
        actions
    }

    fn run(&mut self, action: GridAction, ui: &mut Ui) {
        match action {
            GridAction::Focus => {
                if self.editor.is_some() {
                    self.finish_with(Move::Stay, false, true);
                }
            }
            GridAction::Select(id, column) => {
                if self.finish_editing(false) {
                    self.select(id, column);
                }
            }
            GridAction::Edit(id, column) => {
                if self.finish_editing(false) {
                    self.select(id, column);
                    self.start_editing(None);
                }
            }
            GridAction::Toggle(id, column) => {
                if self.finish_editing(false) {
                    self.select(id, column);
                    self.toggle_selected();
                }
            }
            GridAction::Menu(target, at) => {
                if self.finish_editing(false) {
                    if let MenuTarget::Cell(position) = &target {
                        self.select(position.id, position.column.clone());
                    }
                    self.menu = Some((target, at));
                }
            }
            GridAction::Sort(column) => {
                if self.finish_editing(false) {
                    self.cycle_sort(&column);
                }
            }
            GridAction::Fit(column) => self.fit_column(&column, ui.painter()),
            GridAction::FiltersChanged => self.update_view(),
            GridAction::ClearFilters => self.clear_filters(),
            GridAction::AddRow => self.insert_row(Place::End),
            GridAction::AddColumn => self.open_column_dialog(ColumnTask::Add(Place::End)),
            GridAction::Finish(movement) => {
                self.finish_with(movement, false, true);
            }
            GridAction::Cancel => self.cancel_editing(),
            GridAction::Pick(value) => self.pick_choice(value.as_deref()),
            GridAction::NewValue => {
                if let Some(editor) = &mut self.editor {
                    editor.control = Control::Text {
                        text: String::new(),
                        initial: String::new(),
                        change: TextChange::JsonString,
                    };
                    editor.focus = true;
                }
            }
            GridAction::Calendar => {
                if let Some(editor) = &mut self.editor
                    && let Control::Date { text, calendar, .. } = &mut editor.control
                {
                    *calendar = match calendar {
                        Some(_) => None,
                        None => {
                            let date = parse_date(text).unwrap_or_else(today);
                            Some((
                                date[..4].parse().unwrap_or(2026),
                                date[5..7].parse().unwrap_or(1),
                            ))
                        }
                    };
                    editor.focus = true;
                }
            }
            GridAction::FocusEditor => {
                if let Some(editor) = &mut self.editor {
                    editor.focus = true;
                }
            }
        }
    }

    fn menus(&mut self, ui: &mut Ui) {
        let Some((target, at)) = self.menu.take() else {
            return;
        };
        let locked = self.locked();
        let mut chosen: Option<MenuItem> = None;
        let items: Vec<Option<(&str, MenuItem, bool)>> = match &target {
            MenuTarget::Column(column) => {
                let sorted = self
                    .sort
                    .as_ref()
                    .is_some_and(|sort| sort.column == *column);
                let mut items = vec![
                    Some(("Sort ascending", MenuItem::SortAscending, false)),
                    Some(("Sort descending", MenuItem::SortDescending, false)),
                ];
                if sorted {
                    items.push(Some(("Clear sort", MenuItem::ClearSort, false)));
                }
                items.push(Some(("Fit to content", MenuItem::Fit, false)));
                if !locked {
                    items.extend([
                        None,
                        Some(("Rename…", MenuItem::Rename, false)),
                        Some(("Insert left…", MenuItem::InsertLeft, false)),
                        Some(("Insert right…", MenuItem::InsertRight, false)),
                        None,
                        Some(("Delete column", MenuItem::DeleteColumn, true)),
                    ]);
                }
                items
            }
            MenuTarget::Row(_) | MenuTarget::Cell(_) => {
                let mut items = Vec::new();
                if let MenuTarget::Cell(_) = &target {
                    if !locked {
                        items.push(Some(("Edit", MenuItem::Edit, false)));
                    }
                    items.push(Some(("Copy", MenuItem::Copy, false)));
                    if !locked {
                        items.push(Some(("Clear", MenuItem::Clear, false)));
                    }
                    items.push(None);
                }
                if !locked {
                    items.extend([
                        Some(("Insert above", MenuItem::InsertAbove, false)),
                        Some(("Insert below", MenuItem::InsertBelow, false)),
                        Some(("Duplicate row", MenuItem::Duplicate, false)),
                        None,
                        Some(("Delete row", MenuItem::DeleteRow, true)),
                    ]);
                }
                items
            }
        };
        let area = egui::Area::new(Id::unique("table-menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .constrain(true)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(theme::RAISED)
                    .stroke(Stroke::new(1.0, theme::BORDER_STRONG))
                    .corner_radius(theme::RADIUS)
                    .inner_margin(4.0)
                    .show(ui, |ui| {
                        ui.set_min_width(160.0);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for item in &items {
                            match item {
                                None => {
                                    ui::hairline(ui);
                                }
                                Some((label, value, danger)) => {
                                    let color = if *danger { theme::ERROR } else { theme::TEXT };
                                    let (rect, response) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), 26.0),
                                        Sense::click(),
                                    );
                                    if response.hovered() {
                                        ui.painter().rect_filled(
                                            rect,
                                            theme::RADIUS_SM,
                                            if *danger {
                                                theme::ERROR_BG
                                            } else {
                                                theme::HOVERED
                                            },
                                        );
                                    }
                                    ui.painter().text(
                                        pos2(rect.left() + 10.0, rect.center().y),
                                        Align2::LEFT_CENTER,
                                        *label,
                                        FontId::proportional(12.5),
                                        color,
                                    );
                                    response.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::Role::MenuItem,
                                            true,
                                            *label,
                                        )
                                    });
                                    if response.clicked() {
                                        chosen = Some(*value);
                                    }
                                }
                            }
                        }
                    });
            });
        let escape = ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
        let outside =
            ui.input(|input| input.pointer.any_pressed()) && !area.response.contains_pointer();
        match chosen {
            Some(item) => self.run_menu(item, target, ui),
            None if escape || outside => self.focus_grid = true,
            None => self.menu = Some((target, at)),
        }
    }

    fn run_menu(&mut self, item: MenuItem, target: MenuTarget, ui: &Ui) {
        let (row, column) = match &target {
            MenuTarget::Column(column) => (None, Some(column.clone())),
            MenuTarget::Row(id) => (Some(*id), None),
            MenuTarget::Cell(position) => (Some(position.id), Some(position.column.clone())),
        };
        self.focus_grid = true;
        match (item, row, column) {
            (MenuItem::SortAscending, _, Some(column)) => self.set_sort(Some(Sort {
                column,
                direction: Direction::Ascending,
            })),
            (MenuItem::SortDescending, _, Some(column)) => self.set_sort(Some(Sort {
                column,
                direction: Direction::Descending,
            })),
            (MenuItem::ClearSort, _, _) => self.set_sort(None),
            (MenuItem::Fit, _, Some(column)) => self.fit_column(&column, ui.painter()),
            (MenuItem::Rename, _, Some(column)) => {
                self.open_column_dialog(ColumnTask::Rename(column))
            }
            (MenuItem::InsertLeft, _, Some(column)) => {
                self.open_column_dialog(ColumnTask::Add(Place::Before(column)))
            }
            (MenuItem::InsertRight, _, Some(column)) => {
                self.open_column_dialog(ColumnTask::Add(Place::After(column)))
            }
            (MenuItem::DeleteColumn, _, Some(column)) => self.remove_column(&column),
            (MenuItem::Edit, _, _) => self.start_editing(None),
            (MenuItem::Copy, _, _) => {
                if let Some(text) = self.selected_text() {
                    ui.ctx().copy_text(text);
                    self.set_status("Copied");
                }
            }
            (MenuItem::Clear, _, _) => self.clear_selected(),
            (MenuItem::InsertAbove, Some(id), _) => self.insert_row(Place::Before(id)),
            (MenuItem::InsertBelow, Some(id), _) => self.insert_row(Place::After(id)),
            (MenuItem::Duplicate, Some(id), _) => self.copy_row(id),
            (MenuItem::DeleteRow, Some(id), _) => self.remove_row(id),
            _ => {}
        }
    }

    /// The dialog that names a new column or renames one.
    pub fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(dialog) = &mut self.column_dialog else {
            return;
        };
        let title = match dialog.task {
            ColumnTask::Rename(_) => "Rename column",
            ColumnTask::Add(_) => "Add column",
        };
        let mut submit = false;
        let response = ui::modal(
            ctx,
            "column",
            title,
            360.0,
            &[
                ui::Button::new("Cancel", ButtonKind::Secondary),
                ui::Button::new(title, ButtonKind::Primary),
            ],
            |ui| {
                if let Some(error) = dialog.error {
                    ui::message_box(ui, Severity::Error, error);
                    ui.add_space(theme::SPACING);
                }
                ui.label(RichText::new("Column name").size(11.5).color(theme::MUTED));
                let field = ui.add(
                    egui::TextEdit::singleline(&mut dialog.name)
                        .id(Id::unique("column-name"))
                        .desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(8, 6)),
                );
                if std::mem::take(&mut dialog.focus) {
                    field.request_focus();
                    let length = dialog.name.chars().count();
                    let mut state = egui::text_edit::TextEditState::load(ui.ctx(), field.id)
                        .unwrap_or_default();
                    state.cursor.set_char_range(Some(CCursorRange::two(
                        CCursor::new(0),
                        CCursor::new(length),
                    )));
                    state.store(ui.ctx(), field.id);
                }
                if field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
                    submit = true;
                }
            },
        );
        match response.clicked {
            Some(1) => submit = true,
            Some(0) => {
                self.column_dialog = None;
                self.focus_grid = true;
                return;
            }
            _ => {}
        }
        if response.dismissed {
            self.column_dialog = None;
            self.focus_grid = true;
        } else if submit {
            self.save_column();
        }
    }

    /// Writes what is still waiting before the app closes.
    pub fn finish(&mut self) {
        self.finish_editing(true);
        self.saver.finish();
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[derive(Clone, Copy, Debug)]
enum MenuItem {
    SortAscending,
    SortDescending,
    ClearSort,
    Fit,
    Rename,
    InsertLeft,
    InsertRight,
    DeleteColumn,
    Edit,
    Copy,
    Clear,
    InsertAbove,
    InsertBelow,
    Duplicate,
    DeleteRow,
}

enum GridAction {
    Focus,
    Select(u64, String),
    Edit(u64, String),
    Toggle(u64, String),
    Menu(MenuTarget, Pos2),
    Sort(String),
    Fit(String),
    FiltersChanged,
    ClearFilters,
    AddRow,
    AddColumn,
    Finish(Move),
    Cancel,
    Pick(Option<String>),
    NewValue,
    Calendar,
    FocusEditor,
}

fn grid_id(path: &Path) -> Id {
    Id::unique(("lineleaf-table-grid", path))
}

fn set_cursor(ui: &Ui, id: Id, end: usize, select_all: bool) {
    let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
    let range = if select_all {
        CCursorRange::two(CCursor::new(0), CCursor::new(end))
    } else {
        CCursorRange::one(CCursor::new(end))
    };
    state.cursor.set_char_range(Some(range));
    state.store(ui.ctx(), id);
}

fn show_error(ui: &Ui, error: &Option<String>, area: Rect) {
    if let Some(error) = error {
        let galley =
            ui.painter()
                .layout_no_wrap(error.clone(), FontId::proportional(11.5), theme::ERROR);
        let rect = Rect::from_min_size(area.left_bottom(), galley.size() + vec2(16.0, 8.0));
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            Id::unique("cell-error"),
        ));
        painter.rect(
            rect,
            theme::RADIUS_SM,
            theme::ERROR_BG,
            Stroke::new(1.0, theme::ERROR_BORDER),
            StrokeKind::Inside,
        );
        painter.galley(rect.min + vec2(8.0, 4.0), galley, theme::ERROR);
    }
}

fn single_line(text: &str, font: FontId, color: Color32, width: f32) -> LayoutJob {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = TextWrapping::truncate_at_width(width.max(1.0));
    job
}

fn text_width(painter: &Painter, text: &str, font: FontId) -> f32 {
    let text: String = text.chars().take(MAX_MEASURED_TEXT).collect();
    painter.layout_no_wrap(text, font, theme::TEXT).size().x
}

/// The width that shows a column's name and the longest of the given cells on one line.
fn natural_width(
    painter: &Painter,
    name: &str,
    cells: &[Option<&Cell>],
    layout: &ColumnLayout,
) -> f32 {
    let mut width = text_width(painter, name, header_font()) + HEADER_SPACE;
    if layout.kind == Kind::Number || layout.kind == Kind::Date {
        let longest = cells
            .iter()
            .map(|cell| {
                cell.map_or(String::new(), |cell| {
                    shown_text(Some(cell), Some(layout.kind))
                        + &decimal_pad(&cell.text, layout.places)
                })
            })
            .max_by_key(|text| text.chars().count())
            .unwrap_or_default();
        return (width.max(text_width(painter, &longest, mono_font()) + CELL_SPACE)).ceil();
    }
    for cell in cells.iter().flatten() {
        if cell.text.is_empty() {
            continue;
        }
        let content = if layout.kind == Kind::Choice && cell.kind == CellType::String {
            text_width(painter, &cell.text, chip_font()) + CHIP_SPACE
        } else if layout.kind == Kind::List {
            list_items(Some(cell))
                .unwrap_or_else(|| vec![cell.text.clone()])
                .iter()
                .map(|item| text_width(painter, item, chip_font()) + CHIP_SPACE + CHIP_GAP)
                .sum()
        } else if cell.kind == CellType::Json {
            text_width(painter, &cell.text, mono_font())
        } else {
            text_width(
                painter,
                cell.text.split('\n').next().unwrap_or_default(),
                text_font(),
            )
        };
        width = width.max(content + CELL_SPACE);
    }
    width.ceil()
}

struct Drawn {
    /// The height the content wants when text wraps.
    height: f32,
    clipped: bool,
    checkbox: Option<Rect>,
}

/// Text with the search matches marked.
fn marked_job(
    text: &str,
    search: &str,
    font: FontId,
    color: Color32,
    wrap: Option<f32>,
) -> LayoutJob {
    let shown: String = if text.chars().count() > MAX_CELL_TEXT {
        text.chars().take(MAX_CELL_TEXT).collect::<String>() + "…"
    } else {
        text.to_owned()
    };
    let shown = if wrap.is_some() {
        shown
    } else {
        shown.replace(['\n', '\r'], " ")
    };
    let mut job = LayoutJob::default();
    let normal = TextFormat::simple(font.clone(), color);
    let marked = TextFormat {
        background: theme::MARK,
        color: theme::ON_MARK,
        ..TextFormat::simple(font, theme::ON_MARK)
    };
    let lower = shown.to_lowercase();
    // Lowercasing can change the length of a few characters, so those cells stay unmarked.
    if search.is_empty() || lower.len() != shown.len() {
        job.append(&shown, 0.0, normal);
    } else {
        let mut start = 0;
        while let Some(found) = lower[start..].find(search) {
            let at = start + found;
            if !shown.is_char_boundary(at) || !shown.is_char_boundary(at + search.len()) {
                break;
            }
            job.append(&shown[start..at], 0.0, normal.clone());
            job.append(&shown[at..at + search.len()], 0.0, marked.clone());
            start = at + search.len();
        }
        job.append(&shown[start..], 0.0, normal);
    }
    match wrap {
        Some(width) => {
            job.wrap = TextWrapping {
                max_width: width,
                max_rows: WRAP_LINES,
                break_anywhere: true,
                overflow_character: Some('…'),
            };
        }
        None => job.wrap = TextWrapping::truncate_at_width(f32::INFINITY),
    }
    job
}

fn paint_chip(
    painter: &Painter,
    at: Pos2,
    text: &str,
    fill: Color32,
    color: Color32,
    max: f32,
) -> Rect {
    let galley = painter.layout_job(single_line(text, chip_font(), color, (max - 12.0).max(8.0)));
    let rect = Rect::from_min_size(at, vec2(galley.size().x + 12.0, 20.0));
    painter.rect_filled(rect, theme::RADIUS_SM, fill);
    painter.galley(
        pos2(rect.left() + 6.0, rect.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
    rect
}

fn chip_widget(ui: &mut Ui, text: &str, fill: Color32, color: Color32) {
    let galley = ui
        .painter()
        .layout_job(single_line(text, chip_font(), color, 180.0));
    let (rect, _) = ui.allocate_exact_size(vec2(galley.size().x + 12.0, 20.0), Sense::hover());
    ui.painter().rect_filled(rect, theme::RADIUS_SM, fill);
    ui.painter().galley(
        pos2(rect.left() + 6.0, rect.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
}

/// Paints one cell's value as its column shows it.
fn paint_cell(
    painter: &Painter,
    rect: Rect,
    cell: Option<&Cell>,
    layout: Option<&ColumnLayout>,
    search: &str,
    wrap: bool,
) -> Drawn {
    let kind = layout.map_or(Kind::Text, |layout| layout.kind);
    let kind_type = cell.map_or(CellType::Null, |cell| cell.kind);
    let inner = Rect::from_min_max(rect.min + vec2(PAD_X, 0.0), rect.max - vec2(PAD_X, 0.0));
    let mid = rect.top() + ROW_HEIGHT * 0.5;
    let mut drawn = Drawn {
        height: ROW_HEIGHT,
        clipped: false,
        checkbox: None,
    };
    if kind == Kind::Boolean && kind_type == CellType::Boolean {
        let check = Rect::from_center_size(pos2(inner.left() + 7.5, mid), vec2(15.0, 15.0));
        let on = cell.is_some_and(|cell| cell.text == "true");
        painter.rect(
            check,
            3.0,
            if on { theme::LINK } else { theme::WELL },
            Stroke::new(
                1.0,
                if on {
                    theme::LINK
                } else {
                    theme::BORDER_STRONG
                },
            ),
            StrokeKind::Inside,
        );
        if on {
            ui::paint_icon(painter, check.shrink(2.0), Icon::Check, theme::ON_MARK);
        }
        drawn.checkbox = Some(check.expand(6.0));
        return drawn;
    }
    if kind == Kind::Boolean && is_blank(cell) {
        painter.text(
            pos2(inner.left(), mid),
            Align2::LEFT_CENTER,
            "–",
            text_font(),
            theme::MUTED,
        );
        return drawn;
    }
    if kind == Kind::Choice
        && kind_type == CellType::String
        && cell.is_some_and(|cell| !cell.text.is_empty())
    {
        let text = &cell.expect("checked").text;
        let hue = layout
            .and_then(|layout| layout.hues.get(text).copied())
            .unwrap_or_else(|| choice_hue(text));
        let (fill, color) = theme::choice_colors(hue);
        let chip = paint_chip(
            painter,
            pos2(inner.left(), mid - 10.0),
            text,
            fill,
            color,
            inner.width(),
        );
        drawn.clipped = chip.right() > inner.right();
        return drawn;
    }
    if kind == Kind::List
        && let Some(items) = list_items(cell)
    {
        let (fill, color) = theme::chip_colors();
        let mut x = inner.left();
        let mut y = mid - 10.0;
        for item in items {
            let galley_width = painter
                .layout_no_wrap(item.clone(), chip_font(), color)
                .size()
                .x
                + 12.0;
            if wrap
                && x > inner.left()
                && x + galley_width > inner.right()
                && y + 46.0 < rect.top() + ROW_HEIGHT + 24.0 * WRAP_LINES as f32
            {
                x = inner.left();
                y += 24.0;
            }
            let chip = paint_chip(painter, pos2(x, y), &item, fill, color, inner.right() - x);
            drawn.clipped |= chip.right() > inner.right();
            x = chip.right() + CHIP_GAP;
        }
        drawn.height = (y + 20.0 + 5.0 - rect.top()).max(ROW_HEIGHT);
        return drawn;
    }
    if is_blank(cell) {
        return drawn;
    }
    let cell = cell.expect("not blank");
    let text = shown_text(Some(cell), Some(kind));
    let (font, color) = if kind == Kind::Number || kind == Kind::Date {
        (mono_font(), theme::TEXT)
    } else if kind_type == CellType::Json {
        (mono_font(), theme::TEXT_SECONDARY)
    } else {
        (text_font(), theme::TEXT)
    };
    let job = marked_job(
        &text,
        search,
        font.clone(),
        color,
        wrap.then_some(inner.width().max(10.0)),
    );
    let galley: Arc<Galley> = painter.layout_job(job);
    let mut x = inner.left();
    if kind == Kind::Number && kind_type == CellType::Number {
        let pad = decimal_pad(&cell.text, layout.map_or(0, |layout| layout.places));
        let pad_width = painter.layout_no_wrap(pad, font, theme::TEXT).size().x;
        x = (inner.right() - pad_width - galley.size().x).max(inner.left());
    }
    let top = if wrap {
        rect.top() + 6.0
    } else {
        mid - galley.size().y * 0.5
    };
    drawn.clipped = galley.size().x > inner.width() + 0.5 || galley.elided;
    drawn.height = if wrap {
        (galley.size().y + 12.0).max(ROW_HEIGHT)
    } else {
        ROW_HEIGHT
    };
    painter.galley(pos2(x, top), galley, color);
    drawn
}

fn today() -> String {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() / 86_400) as i64;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Day of the week, Monday 0.
fn weekday(year: i32, month: u32, day: u32) -> u32 {
    const OFFSETS: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let year = if month < 3 { year - 1 } else { year };
    let sunday_first =
        (year + year / 4 - year / 100 + year / 400 + OFFSETS[month as usize - 1] + day as i32)
            .rem_euclid(7) as u32;
    (sunday_first + 6) % 7
}

fn month_days(year: i32, month: u32) -> u32 {
    (28..=31)
        .rev()
        .find(|&day| is_date(&format!("{year:04}-{month:02}-{day:02}")))
        .unwrap_or(28)
}

/// A month calendar under a date editor. Returns the picked date.
fn show_calendar(
    ui: &Ui,
    at: Pos2,
    month: &mut (i32, u32),
    selected: Option<String>,
) -> Option<String> {
    const NAMES: [&str; 12] = [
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
    let mut picked = None;
    egui::Area::new(Id::unique("cell-calendar"))
        .order(egui::Order::Foreground)
        .fixed_pos(at + vec2(0.0, 2.0))
        .constrain(true)
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(theme::RAISED)
                .stroke(Stroke::new(1.0, theme::BORDER_STRONG))
                .corner_radius(theme::RADIUS)
                .inner_margin(8.0)
                .show(ui, |ui| {
                    let (year, number) = *month;
                    ui.horizontal(|ui| {
                        if ui::sized_icon_button(
                            ui,
                            Icon::ChevronUp,
                            "Previous month",
                            false,
                            "Previous month",
                            24.0,
                        )
                        .clicked()
                        {
                            *month = if number == 1 {
                                (year - 1, 12)
                            } else {
                                (year, number - 1)
                            };
                        }
                        ui.label(
                            RichText::new(format!("{} {year}", NAMES[number as usize - 1]))
                                .size(12.5)
                                .color(theme::TEXT),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui::sized_icon_button(
                                ui,
                                Icon::ChevronDown,
                                "Next month",
                                false,
                                "Next month",
                                24.0,
                            )
                            .clicked()
                            {
                                *month = if number == 12 {
                                    (year + 1, 1)
                                } else {
                                    (year, number + 1)
                                };
                            }
                        });
                    });
                    let (year, number) = *month;
                    let cell = Vec2::splat(28.0);
                    egui::Grid::new("calendar-days")
                        .spacing(vec2(2.0, 2.0))
                        .show(ui, |ui| {
                            for name in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"] {
                                ui.allocate_ui(cell, |ui| {
                                    ui.centered_and_justified(|ui| {
                                        ui.label(
                                            RichText::new(name).size(11.0).color(theme::MUTED),
                                        );
                                    });
                                });
                            }
                            ui.end_row();
                            let first = weekday(year, number, 1);
                            for _ in 0..first {
                                ui.allocate_exact_size(cell, Sense::hover());
                            }
                            for day in 1..=month_days(year, number) {
                                let date = format!("{year:04}-{number:02}-{day:02}");
                                let chosen = selected.as_deref() == Some(date.as_str());
                                let (rect, response) = ui.allocate_exact_size(cell, Sense::click());
                                let fill = if chosen {
                                    theme::SELECTED
                                } else if response.hovered() {
                                    theme::HOVERED
                                } else {
                                    Color32::TRANSPARENT
                                };
                                ui.painter().rect_filled(rect, theme::RADIUS_SM, fill);
                                ui.painter().text(
                                    rect.center(),
                                    Align2::CENTER_CENTER,
                                    day.to_string(),
                                    FontId::monospace(11.5),
                                    theme::TEXT,
                                );
                                if response.clicked() {
                                    picked = Some(date);
                                }
                                if (first + day).is_multiple_of(7) {
                                    ui.end_row();
                                }
                            }
                        });
                });
        });
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendars_know_their_weekdays() {
        assert_eq!(weekday(2026, 12, 15), 1);
        assert_eq!(weekday(2024, 2, 29), 3);
        assert_eq!(month_days(2024, 2), 29);
        assert_eq!(month_days(2026, 4), 30);
        assert!(is_date(&today()));
    }

    #[test]
    fn editors_read_like_the_web_terminal() {
        let position = Position {
            id: 0,
            column: "a".into(),
        };
        let editor = |control| CellEditor {
            position: position.clone(),
            control,
            error: None,
            focus: false,
            select_all: false,
        };
        let date = editor(Control::Date {
            text: "31.3.27".into(),
            current: String::new(),
            calendar: None,
        });
        assert_eq!(
            date.read(),
            Ok(Some(Change::Source("\"2027-03-31\"".into())))
        );
        let invalid = editor(Control::Date {
            text: "soon".into(),
            current: String::new(),
            calendar: None,
        });
        assert_eq!(
            invalid.read(),
            Err("Enter a date such as 31.12.2026.".into())
        );
        let cleared = editor(Control::Date {
            text: " ".into(),
            current: "2027-03-31".into(),
            calendar: None,
        });
        assert_eq!(cleared.read(), Ok(Some(Change::Source("null".into()))));
        let list = editor(Control::Text {
            text: "a, b".into(),
            initial: String::new(),
            change: TextChange::List,
        });
        assert_eq!(
            list.read(),
            Ok(Some(Change::Source("[\"a\",\"b\"]".into())))
        );
        let same = editor(Control::Text {
            text: "x".into(),
            initial: "x".into(),
            change: TextChange::Typed,
        });
        assert_eq!(same.read(), Ok(None));
    }
}
