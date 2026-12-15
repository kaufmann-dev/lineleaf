//! A Markdown document: reading, editing side by side, saving shortly after typing, and
//! finding text.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{Align, FontId, Id, Key, KeyboardShortcut, Layout, Margin, Modifiers, RichText, Ui};

use super::editor::{SourceEditor, find_matches};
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AlertAction {
    Retry,
    LoadCurrent,
    RetryLoad,
}

struct FindBar {
    query: String,
    current: usize,
    focus: bool,
}

pub struct MarkdownView {
    pub path: PathBuf,
    /// The text with LF line endings.
    text: String,
    crlf: bool,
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
    find: Option<FindBar>,
    last_check: Instant,
}

impl MarkdownView {
    pub fn new(
        path: PathBuf,
        loaded: files::Loaded,
        mode: MarkdownMode,
        repaint: Option<egui::Context>,
    ) -> Self {
        let crlf = loaded.text.contains("\r\n");
        let text = if crlf {
            loaded.text.replace("\r\n", "\n")
        } else {
            loaded.text
        };
        let doc = parse::parse(&text, &path);
        Self {
            saver: Saver::new(path.clone(), loaded.version, repaint.clone()),
            visuals: Visuals::new(repaint),
            path,
            text,
            crlf,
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
            find: None,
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

    fn bytes(&self) -> Vec<u8> {
        let text = if self.crlf {
            self.text.replace('\n', "\r\n")
        } else {
            self.text.clone()
        };
        files::encode(&text, self.bom)
    }

    /// Writes the text now.
    pub fn save_now(&mut self) {
        if self.conflict || !self.is_dirty() {
            return;
        }
        self.edited = None;
        self.status = "Saving…".into();
        self.saver.save(self.revision, self.bytes());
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

    pub fn poll(&mut self, ctx: &egui::Context, focused_now: bool) {
        for outcome in self.saver.poll() {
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
                        self.alert =
                            Some((format!("Not saved. {error}"), "Retry", AlertAction::Retry));
                    }
                },
            }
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
        self.crlf = loaded.text.contains("\r\n");
        self.text = if self.crlf {
            loaded.text.replace("\r\n", "\n")
        } else {
            loaded.text
        };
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

    pub fn toolbar(&mut self, ui: &mut Ui) -> Option<MarkdownMode> {
        let mut mode = self.mode;
        let editable = self.writable && !self.conflict;
        let choices: Vec<(MarkdownMode, &str, SegmentMark, &str)> = if editable {
            vec![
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
            ]
        } else {
            vec![(
                MarkdownMode::Read,
                "Read only",
                SegmentMark::Icon(Icon::BookOpen),
                "This file cannot be changed",
            )]
        };
        let changed = ui::layout_segments(ui, &mut mode, &choices);
        if ui::icon_button(
            ui,
            Icon::Search,
            "Find",
            self.find.is_some(),
            "Find in document (Ctrl+F)",
        )
        .clicked()
        {
            self.toggle_find();
        }
        if changed {
            self.mode = mode;
            if mode != MarkdownMode::Read {
                self.editor.focus();
            }
            return Some(mode);
        }
        None
    }

    /// Shows the heading with this id once the document is laid out.
    pub fn scroll_to_heading(&mut self, id: &str) {
        if self.mode == MarkdownMode::Edit {
            self.mode = MarkdownMode::Split;
        }
        self.reader.scroll_to_heading(&self.doc, id);
    }

    pub fn toggle_find(&mut self) {
        self.find = match self.find.take() {
            Some(_) => None,
            None => Some(FindBar {
                query: String::new(),
                current: 0,
                focus: true,
            }),
        };
    }

    fn handle_keys(&mut self, ui: &mut Ui) {
        let (find, save) = ui.input_mut(|input| {
            (
                input.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::F)),
                input.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::S)),
            )
        });
        if find {
            match &mut self.find {
                Some(bar) => bar.focus = true,
                None => self.toggle_find(),
            }
        }
        if save {
            self.save_now();
        }
    }

    /// The document and its bars. Returns a link to open elsewhere.
    pub fn show(&mut self, ui: &mut Ui) -> Option<Target> {
        self.handle_keys(ui);
        self.visuals.begin_frame(ui.ctx());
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
                            match action {
                                AlertAction::Retry => {
                                    self.alert = None;
                                    self.save_now();
                                }
                                AlertAction::LoadCurrent | AlertAction::RetryLoad => {
                                    self.reload(true)
                                }
                            }
                        }
                    });
                });
            ui::hairline(ui);
        }

        // Search: matches in the reader by section, and in the source by position.
        let query = self
            .find
            .as_ref()
            .map(|bar| js::trim(&bar.query).to_lowercase())
            .unwrap_or_default();
        let source_matches = if self.mode == MarkdownMode::Edit {
            find_matches(&self.text, &query)
        } else {
            Vec::new()
        };
        let per_section = section_matches(&self.doc, &query);
        let total = if self.mode == MarkdownMode::Edit {
            source_matches.len()
        } else {
            per_section.iter().sum()
        };
        if self.find.is_some() {
            self.find_bar(ui, total, &per_section, &source_matches);
        }
        let current = self
            .find
            .as_ref()
            .map_or(0, |bar| bar.current.min(total.saturating_sub(1)));
        let find = self.find.as_ref().map(|_| Find {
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

    fn find_bar(
        &mut self,
        ui: &mut Ui,
        total: usize,
        per_section: &[usize],
        source: &[std::ops::Range<usize>],
    ) {
        let mode = self.mode;
        let Some(bar) = &mut self.find else { return };
        let mut close = false;
        let mut step: Option<isize> = None;
        egui::Frame::new()
            .fill(theme::RAISED)
            .inner_margin(Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut bar.query)
                            .id(Id::unique("markdown-find"))
                            .hint_text(RichText::new("Find in document").color(theme::MUTED))
                            .desired_width(240.0)
                            .margin(Margin::symmetric(8, 5))
                            .font(FontId::proportional(12.5)),
                    );
                    if std::mem::take(&mut bar.focus) {
                        field.request_focus();
                    }
                    if field.changed() {
                        bar.current = 0;
                        step = Some(0);
                    }
                    if field.has_focus() || field.lost_focus() {
                        ui.input_mut(|input| {
                            if input.consume_key(Modifiers::SHIFT, Key::Enter) {
                                step = Some(-1);
                            } else if input.consume_key(Modifiers::NONE, Key::Enter) {
                                step = Some(1);
                            }
                            if input.consume_key(Modifiers::NONE, Key::Escape) {
                                close = true;
                            }
                        });
                        if step.is_some() {
                            field.request_focus();
                        }
                    }
                    let shown = if total == 0 {
                        if js::trim(&bar.query).is_empty() {
                            String::new()
                        } else {
                            "No matches".into()
                        }
                    } else {
                        format!("{} of {}", bar.current.min(total - 1) + 1, total)
                    };
                    ui.label(
                        RichText::new(shown)
                            .font(FontId::monospace(11.5))
                            .color(theme::MUTED),
                    );
                    if ui::icon_button(
                        ui,
                        Icon::ChevronUp,
                        "Previous match",
                        false,
                        "Previous match (Shift+Enter)",
                    )
                    .clicked()
                    {
                        step = Some(-1);
                    }
                    if ui::icon_button(
                        ui,
                        Icon::ChevronDown,
                        "Next match",
                        false,
                        "Next match (Enter)",
                    )
                    .clicked()
                    {
                        step = Some(1);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui::icon_button(ui, Icon::Close, "Close find", false, "Close (Esc)")
                            .clicked()
                        {
                            close = true;
                        }
                    });
                });
            });
        ui::hairline(ui);
        if close {
            self.find = None;
            return;
        }
        let Some(step) = step else { return };
        if total == 0 {
            return;
        }
        let bar = self.find.as_mut().expect("open");
        bar.current = (bar.current as isize + step).rem_euclid(total as isize) as usize;
        let current = bar.current;
        if mode == MarkdownMode::Edit {
            if let Some(range) = source.get(current) {
                self.editor.reveal(range.clone());
            }
        } else {
            let mut seen = 0;
            for (section, count) in per_section.iter().enumerate() {
                if current < seen + count {
                    self.reader.scroll_to_section(section);
                    break;
                }
                seen += count;
            }
        }
    }

    pub fn inspector(&mut self, ui: &mut Ui) {
        let top = self.reader.top_section;
        let mut jump = None;
        ui::inspector_section(
            ui,
            "OUTLINE",
            |_| {},
            |ui| {
                if self.doc.outline.is_empty() {
                    ui.label(RichText::new("No headings").size(12.0).color(theme::MUTED));
                }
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
                for (index, heading) in self.doc.outline.iter().enumerate() {
                    let indent = f32::from(heading.level - min_level) * 12.0;
                    ui.horizontal(|ui| {
                        ui.add_space(indent);
                        let selected = current == Some(index);
                        let text = if heading.text.is_empty() {
                            "Untitled"
                        } else {
                            heading.text.as_str()
                        };
                        let label = RichText::new(text).size(12.0).color(if selected {
                            theme::TEXT
                        } else {
                            theme::TEXT_SECONDARY
                        });
                        let response = ui.add(
                            egui::Label::new(label)
                                .truncate()
                                .sense(egui::Sense::click()),
                        );
                        if response.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if response.clicked() {
                            jump = Some(heading.section);
                        }
                    });
                }
            },
        );
        if let Some(section) = jump {
            if self.mode == MarkdownMode::Edit {
                self.mode = MarkdownMode::Split;
            }
            self.reader.scroll_to_section(section);
        }
        ui.add_space(theme::SPACING);
        ui::inspector_section(
            ui,
            "DOCUMENT",
            |_| {},
            |ui| {
                let words = self.text.split_whitespace().count();
                ui::info_row(ui, "Words", &js::grouped(words));
                ui::info_row(ui, "Lines", &js::grouped(self.text.lines().count()));
                ui::info_row(
                    ui,
                    "Size",
                    &format!(
                        "{} KiB",
                        js::decimal((self.text.len() as f64 / 1024.0 * 10.0).round() / 10.0)
                    ),
                );
                ui::info_row(ui, "Line endings", if self.crlf { "CRLF" } else { "LF" });
                if !self.writable {
                    ui::info_row(ui, "Access", "Read only");
                }
            },
        );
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

    pub fn finish(&mut self) {
        self.save_now();
        self.saver.finish();
    }
}
