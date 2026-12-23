//! A Markdown document: reading, editing side by side, saving shortly after typing, and
//! finding text.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{
    Align, FontId, Key, KeyboardShortcut, Layout, Margin, Modifiers, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, pos2, vec2,
};

use super::editor::{SourceEditor, find_matches, search_text};
use super::links::Target;
use super::parse::{self, Document};
use super::reader::{Action, Find, Reader, section_matches};
use super::render::Visuals;
use crate::files::{self, Format, LoadError, SaveError, SaveOutcome, Saver, Stamp, Version};
use crate::jsonl::js;
use crate::settings::MarkdownMode;
use crate::theme;
use crate::ui::{self, Icon, SegmentMark, Severity};

const AUTOSAVE: Duration = Duration::from_millis(800);
const CHECK_INTERVAL: Duration = Duration::from_secs(2);
const FIND: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::F);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AlertAction {
    Retry,
    LoadCurrent,
    RetryLoad,
}

/// The toolbar's find field: what to find and which match is current.
#[derive(Default)]
struct Search {
    query: String,
    current: usize,
}

/// `text`, which has LF line endings, with the endings its lines have in `raw`. A new line ends
/// like the one before it.
fn with_line_endings(text: &str, raw: &str) -> String {
    let new: Vec<&str> = text.split('\n').collect();
    let mut old: Vec<(&str, Option<&str>)> = raw
        .split('\n')
        .map(|line| match line.strip_suffix('\r') {
            Some(line) => (line, Some("\r\n")),
            None => (line, Some("\n")),
        })
        .collect();
    // What follows the last line break is not ended.
    if let Some(last) = old.last_mut() {
        *last = (raw.rsplit('\n').next().unwrap_or_default(), None);
    }
    let same = |(new, old): &(&&str, &(&str, Option<&str>))| **new == old.0;
    let start = new.iter().zip(&old).take_while(same).count();
    let end = new[start..]
        .iter()
        .rev()
        .zip(old[start..].iter().rev())
        .take_while(same)
        .count();
    let mut out = String::with_capacity(raw.len().max(text.len()));
    let mut ending = old[0].1.unwrap_or("\n");
    for (index, line) in new.iter().enumerate() {
        out.push_str(line);
        if index + 1 == new.len() {
            break;
        }
        let known = if index >= new.len() - end {
            old.get(index + old.len() - new.len())
        } else {
            old[..old.len() - end].get(index)
        };
        ending = known.and_then(|line| line.1).unwrap_or(ending);
        out.push_str(ending);
    }
    out
}

pub struct MarkdownView {
    pub path: PathBuf,
    /// The text with LF line endings.
    text: String,
    /// The text as last read or written, with its own line endings.
    raw: String,
    bom: bool,
    version: Version,
    stamp: Option<Stamp>,
    writable: bool,
    doc: Document,
    saver: Saver,
    revision: u64,
    saved_revision: u64,
    edited: Option<Instant>,
    conflict: bool,
    alert: Option<(String, &'static str, AlertAction)>,
    status: String,
    pub mode: MarkdownMode,
    reader: Reader,
    editor: SourceEditor,
    visuals: Visuals,
    search: Search,
    last_check: Instant,
}

impl MarkdownView {
    pub fn new(
        path: PathBuf,
        loaded: files::Loaded,
        mode: MarkdownMode,
        repaint: Option<egui::Context>,
    ) -> Self {
        let text = loaded.text.replace("\r\n", "\n");
        let doc = parse::parse(&text, &path);
        Self {
            saver: Saver::new(path.clone(), loaded.version, repaint.clone()),
            visuals: Visuals::new(repaint),
            path,
            text,
            raw: loaded.text,
            bom: loaded.bom,
            version: loaded.version,
            stamp: loaded.stamp,
            writable: loaded.writable,
            doc,
            revision: 0,
            saved_revision: 0,
            edited: None,
            conflict: false,
            alert: None,
            status: String::new(),
            mode: if loaded.writable {
                mode
            } else {
                MarkdownMode::Read
            },
            reader: Reader::default(),
            editor: SourceEditor::default(),
            search: Search::default(),
            last_check: Instant::now(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn document(&self) -> &Document {
        &self.doc
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn writable(&self) -> bool {
        self.writable
    }

    pub fn alert(&self) -> Option<&str> {
        self.alert.as_ref().map(|(text, ..)| text.as_str())
    }

    pub fn is_dirty(&self) -> bool {
        self.revision != self.saved_revision
    }

    pub fn is_busy(&self) -> bool {
        self.visuals.is_busy()
    }

    fn bytes(&mut self) -> Vec<u8> {
        self.raw = with_line_endings(&self.text, &self.raw);
        files::encode(&self.raw, self.bom)
    }

    /// Writes the text now.
    pub fn save_now(&mut self) {
        if self.conflict || !self.is_dirty() {
            return;
        }
        self.edited = None;
        self.status = "Saving…".into();
        let bytes = self.bytes();
        self.saver.save(self.revision, bytes);
    }

    fn text_changed(&mut self) {
        self.revision += 1;
        self.edited = Some(Instant::now());
        self.doc = parse::parse(&self.text, &self.path);
        self.reader.changed();
    }

    /// Replaces the whole text, as typing would.
    pub fn set_text(&mut self, text: String) {
        self.text = text;
        self.text_changed();
    }

    /// Takes the outcome of a save.
    fn settle(&mut self, outcome: SaveOutcome) {
        match outcome {
            SaveOutcome::Saved { revision, version } => {
                self.saved_revision = self.saved_revision.max(revision);
                self.version = version;
                self.stamp = files::stamp(&self.path);
                if !self.is_dirty() {
                    self.status = "Saved".into();
                    self.alert = None;
                }
            }
            SaveOutcome::Failed { error, .. } => match error {
                SaveError::Conflict => {
                    self.conflict = true;
                    self.status.clear();
                    self.alert = Some((
                        "This file changed on disk. Your last change was not saved.".into(),
                        "Load current version",
                        AlertAction::LoadCurrent,
                    ));
                }
                error => {
                    self.status = "Not saved".into();
                    self.alert = Some((format!("Not saved. {error}"), "Retry", AlertAction::Retry));
                }
            },
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context, focused_now: bool) {
        for outcome in self.saver.poll() {
            self.settle(outcome);
        }
        if let Some(edited) = self.edited {
            let waited = edited.elapsed();
            if waited >= AUTOSAVE {
                self.save_now();
            } else {
                ctx.request_repaint_after(AUTOSAVE - waited);
            }
        }
        if focused_now || self.last_check.elapsed() >= CHECK_INTERVAL {
            self.last_check = Instant::now();
            self.reload(false);
        }
    }

    /// Loads the file again when it changed on disk and nothing typed is waiting.
    pub fn reload(&mut self, force: bool) {
        if !force && (self.is_dirty() || self.conflict) {
            return;
        }
        if !force && files::stamp(&self.path) == self.stamp && self.alert.is_none() {
            return;
        }
        let loaded = match files::load(&self.path, Format::Markdown) {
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
        self.text = loaded.text.replace("\r\n", "\n");
        self.raw = loaded.text;
        self.bom = loaded.bom;
        self.version = loaded.version;
        self.saver.reset(loaded.version);
        self.saved_revision = self.revision;
        self.edited = None;
        self.conflict = false;
        self.alert = None;
        self.status = "Updated from disk".into();
        self.doc = parse::parse(&self.text, &self.path);
        self.reader.changed();
        if !self.writable {
            self.mode = MarkdownMode::Read;
        }
    }

    /// The document's controls in the app's toolbar, added from right to left: find, then the
    /// view switch. Returns the view the user switched to.
    pub fn toolbar(&mut self, ui: &mut Ui) -> Option<MarkdownMode> {
        let focus = ui.input_mut(|input| input.consume_shortcut(&FIND));
        let total = self.matches().3;
        let current = self.search.current.min(total.saturating_sub(1));
        let count = if total == 0 {
            "0/0".to_owned()
        } else {
            format!("{}/{}", current + 1, total)
        };
        let search = ui::search_field(
            ui,
            &mut self.search.query,
            "Find in document",
            Some(&count),
            true,
            focus,
        );
        if search.changed {
            self.search.current = 0;
            ui.ctx().request_repaint();
            if !search.escaped {
                self.step_match(0);
            }
        } else if let Some(step) = search.step {
            self.step_match(step);
        }

        if !self.writable {
            return None;
        }
        let mut mode = self.mode;
        let choices = [
            (
                MarkdownMode::Read,
                "Read",
                SegmentMark::Icon(Icon::BookOpen),
                "Read the document",
            ),
            (
                MarkdownMode::Edit,
                "Edit",
                SegmentMark::Icon(Icon::Pencil),
                "Edit the Markdown source",
            ),
            (
                MarkdownMode::Split,
                "Split",
                SegmentMark::Icon(Icon::Columns),
                "Source and preview side by side",
            ),
        ];
        if !ui::layout_segments(ui, &mut mode, &choices) {
            return None;
        }
        self.mode = mode;
        if mode != MarkdownMode::Read {
            self.editor.focus();
        }
        Some(mode)
    }

    /// Shows the heading with this id once the document is laid out.
    pub fn scroll_to_heading(&mut self, id: &str) {
        if self.mode == MarkdownMode::Edit {
            self.mode = MarkdownMode::Split;
        }
        self.reader.scroll_to_heading(&self.doc, id);
    }

    /// The search in lowercase, its matches in the source, its matches per section of the
    /// reader, and how many matches the current view shows.
    fn matches(&self) -> (String, Vec<Range<usize>>, Vec<usize>, usize) {
        let query = search_text(js::trim(&self.search.query));
        let source = if self.mode == MarkdownMode::Edit {
            find_matches(&self.text, &query)
        } else {
            Vec::new()
        };
        let per_section = section_matches(&self.doc, &query);
        let total = if self.mode == MarkdownMode::Edit {
            source.len()
        } else {
            per_section.iter().sum()
        };
        (query, source, per_section, total)
    }

    /// Moves `step` matches on and shows the match.
    fn step_match(&mut self, step: isize) {
        let (_, source, per_section, total) = self.matches();
        if total == 0 {
            return;
        }
        let current = (self.search.current as isize + step).rem_euclid(total as isize) as usize;
        self.search.current = current;
        if self.mode == MarkdownMode::Edit {
            if let Some(range) = source.get(current) {
                self.editor.reveal(range.clone());
            }
            return;
        }
        let mut seen = 0;
        for (section, count) in per_section.iter().enumerate() {
            if current < seen + count {
                self.reader.scroll_to_section(section);
                break;
            }
            seen += count;
        }
    }

    fn handle_keys(&mut self, ui: &mut Ui) {
        if ui.input_mut(|input| {
            input.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::S))
        }) {
            self.save_now();
        }
    }

    /// The document and its bars. Returns a link to open elsewhere.
    pub fn show(&mut self, ui: &mut Ui) -> Option<Target> {
        self.handle_keys(ui);
        self.visuals.begin_frame(ui.ctx());
        if let Some((text, label, action)) = self.alert.clone() {
            let severity = if action == AlertAction::LoadCurrent {
                Severity::Warning
            } else {
                Severity::Error
            };
            if ui::banner(ui, severity, &text, Some(label), false).action {
                match action {
                    AlertAction::Retry => {
                        self.alert = None;
                        self.save_now();
                    }
                    AlertAction::LoadCurrent | AlertAction::RetryLoad => self.reload(true),
                }
            }
        }

        // Matches in the reader by section, and in the source by position.
        let (query, source_matches, per_section, total) = self.matches();
        let current = self.search.current.min(total.saturating_sub(1));
        let find = (!query.is_empty()).then_some(Find {
            query: &query,
            current,
        });

        let editable = self.writable && !self.conflict;
        let mut target = None;
        match self.mode {
            MarkdownMode::Read => target = self.show_reader(ui, find, &per_section),
            MarkdownMode::Edit => {
                let output = self.editor.show(
                    ui,
                    &mut self.text,
                    editable,
                    &source_matches,
                    find.map(|find| find.current),
                );
                if output.changed {
                    self.text_changed();
                }
            }
            MarkdownMode::Split => {
                let width = ui.available_width();
                let height = ui.available_height();
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let mut top = None;
                    ui.allocate_ui_with_layout(
                        egui::vec2(width * 0.5, height),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_min_size(egui::vec2(width * 0.5, height));
                            let output = self.editor.show(ui, &mut self.text, editable, &[], None);
                            if output.changed {
                                self.text_changed();
                            }
                            top = output.top;
                        },
                    );
                    let (rule, _) =
                        ui.allocate_exact_size(egui::vec2(1.0, height), egui::Sense::hover());
                    ui.painter().vline(
                        rule.center().x,
                        rule.y_range(),
                        egui::Stroke::new(1.0, theme::BORDER),
                    );
                    if let Some(top) = top
                        && !self.reader.is_jumping()
                        && let Some(section) = self
                            .doc
                            .sections
                            .iter()
                            .position(|section| section.source.end > top)
                    {
                        self.reader.scroll_to_section(section);
                    }
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), height),
                        Layout::top_down(Align::Min),
                        |ui| {
                            target = self.show_reader(ui, find, &per_section);
                        },
                    );
                });
            }
        }
        target
    }

    fn show_reader(
        &mut self,
        ui: &mut Ui,
        find: Option<Find<'_>>,
        per_section: &[usize],
    ) -> Option<Target> {
        if self.doc.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label(
                    RichText::new("This file is empty.")
                        .size(15.0)
                        .color(theme::TEXT_SECONDARY),
                );
            });
            return None;
        }
        match self
            .reader
            .show(ui, &self.doc, &mut self.visuals, find, per_section)
        {
            Some(Action::Open(Target::Heading(id))) => {
                self.reader.scroll_to_heading(&self.doc, &id);
                None
            }
            Some(Action::Open(Target::File { path, fragment })) if path == self.path => {
                if let Some(id) = fragment {
                    self.reader.scroll_to_heading(&self.doc, &id);
                }
                None
            }
            Some(Action::Open(target)) => Some(target),
            None => None,
        }
    }

    /// The outline: one row per heading, the one being read marked.
    pub fn inspector(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        if self.doc.outline.is_empty() {
            egui::Frame::new()
                .inner_margin(Margin::symmetric(12, 6))
                .show(ui, |ui| {
                    ui.label(RichText::new("No headings").size(12.0).color(theme::MUTED));
                });
            return;
        }
        let top = self.reader.top_section;
        let min_level = self
            .doc
            .outline
            .iter()
            .map(|heading| heading.level)
            .min()
            .unwrap_or(1);
        let current = self
            .doc
            .outline
            .iter()
            .rposition(|heading| heading.section <= top);
        let mut jump = None;
        ui.spacing_mut().item_spacing.y = 0.0;
        for (index, heading) in self.doc.outline.iter().enumerate() {
            let text = if heading.text.is_empty() {
                "Untitled"
            } else {
                heading.text.as_str()
            };
            let reading = current == Some(index);
            let (rect, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
            response
                .widget_info(|| egui::WidgetInfo::selected(egui::Role::Link, true, reading, text));
            let painter = ui.painter_at(rect);
            if response.hovered() {
                painter.rect_filled(rect, 0.0, theme::HOVERED);
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if reading {
                painter.rect_filled(
                    Rect::from_min_max(rect.min, pos2(rect.left() + 2.0, rect.bottom())),
                    0.0,
                    theme::TEXT,
                );
            }
            if response.has_focus() {
                painter.rect_stroke(
                    rect,
                    0.0,
                    Stroke::new(2.0, theme::FOCUS),
                    StrokeKind::Inside,
                );
            }
            let left = 12.0 + f32::from(heading.level - min_level) * 12.0;
            let color = if reading || response.hovered() {
                theme::TEXT
            } else {
                theme::TEXT_SECONDARY
            };
            let mut job = egui::text::LayoutJob::simple_singleline(
                text.to_owned(),
                FontId::proportional(12.0),
                color,
            );
            job.wrap =
                egui::text::TextWrapping::truncate_at_width((rect.width() - left - 8.0).max(20.0));
            let galley = painter.layout_job(job);
            painter.galley(
                pos2(rect.left() + left, rect.center().y - galley.size().y * 0.5),
                galley,
                color,
            );
            if response.on_hover_text(text).clicked() {
                jump = Some(heading.section);
            }
        }
        if let Some(section) = jump {
            if self.mode == MarkdownMode::Edit {
                self.mode = MarkdownMode::Split;
            }
            self.reader.scroll_to_section(section);
        }
    }

    pub fn status(&mut self, ui: &mut Ui) {
        let words = self.text.split_whitespace().count();
        ui.label(
            RichText::new(format!("{} words", js::grouped(words)))
                .font(FontId::monospace(11.5))
                .color(theme::TEXT_SECONDARY),
        );
        if self.text.len() as u64 > files::MAX_MARKDOWN_BYTES {
            ui::status_pill(
                ui,
                Severity::Warning,
                "Larger than the 512 KiB the web terminal shows",
            );
        }
        if !self.status.is_empty() {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(&self.status).size(11.5).color(theme::MUTED));
            });
        }
    }

    /// Saves what is still waiting. Returns false when it could not be saved.
    pub fn flush(&mut self) -> bool {
        self.save_now();
        while self.is_dirty() && !self.conflict {
            let Some(outcome) = self.saver.wait() else {
                break;
            };
            let newest = outcome.revision() == self.revision;
            self.settle(outcome);
            if newest {
                break;
            }
        }
        !self.is_dirty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_lines_keep_their_line_endings() {
        let mixed = "one\ntwo\r\nthree\nfour\r\n";
        for (text, expected) in [
            ("one\ntwo\nthree\nfour\n", mixed),
            ("one\n2\nthree\nfour\n", "one\n2\r\nthree\nfour\r\n"),
            (
                "one\ntwo\nnew\nthree\nfour\n",
                "one\ntwo\r\nnew\r\nthree\nfour\r\n",
            ),
            ("three\nfour\n", "three\nfour\r\n"),
            (
                "one\ntwo\nthree\nfour\nfive\n",
                "one\ntwo\r\nthree\nfour\r\nfive\r\n",
            ),
            ("", ""),
        ] {
            assert_eq!(with_line_endings(text, mixed), expected);
        }
        assert_eq!(with_line_endings("a\nb\n", "a"), "a\nb\n");
        assert_eq!(with_line_endings("a\nb\nc", "a\r\nb"), "a\r\nb\r\nc");
    }
}
