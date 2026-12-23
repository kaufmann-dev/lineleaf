//! The window: toolbar, files on the left, the open document, its inspector and the status bar.

use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender};
use egui::{
    Align, Align2, Color32, FontId, Key, KeyboardShortcut, Layout, Modifiers, Rect, RichText,
    Sense, Stroke, StrokeKind, UiBuilder, vec2,
};

use crate::files::{self, Entry, Format};
use crate::jsonl::table::TableView;
use crate::markdown::links::Target;
use crate::markdown::view::MarkdownView;
use crate::settings::{MarkdownMode, Settings, Store};
use crate::theme;
use crate::ui::{self, Icon, MenuEntry, Severity};

const OPEN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
const LIST_INTERVAL: Duration = Duration::from_secs(2);
const READ_ONLY: &str = "Read only";

/// The open document.
pub enum Document {
    Markdown(Box<MarkdownView>),
    Table(Box<TableView>),
}

impl Document {
    fn path(&self) -> &Path {
        match self {
            Self::Markdown(view) => view.path(),
            Self::Table(view) => view.path(),
        }
    }

    fn writable(&self) -> bool {
        match self {
            Self::Markdown(view) => view.writable(),
            Self::Table(view) => view.writable(),
        }
    }

    fn alert(&self) -> Option<&str> {
        match self {
            Self::Markdown(view) => view.alert(),
            Self::Table(view) => view.alert(),
        }
    }

    /// Saves what is still waiting. Returns false when it could not be saved.
    fn flush(&mut self) -> bool {
        match self {
            Self::Markdown(view) => view.flush(),
            Self::Table(view) => view.flush(),
        }
    }
}

enum Picked {
    File(PathBuf),
    Folder(PathBuf),
    New(PathBuf, Format),
}

/// What waits for the decision about changes that could not be saved.
enum Leaving {
    Open(PathBuf, Option<String>),
    Quit,
}

pub struct App {
    store: Option<Store>,
    settings: Settings,
    entries: Vec<Entry>,
    listing_error: Option<String>,
    listed: Option<Instant>,
    document: Option<Document>,
    leaving: Option<Leaving>,
    error: Option<String>,
    focused: bool,
    title: String,
    picked: (Sender<Picked>, Receiver<Picked>),
    repaint: Option<egui::Context>,
}

impl App {
    /// Opens the window's state. `paths` are files or folders from the command line.
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        paths: Vec<PathBuf>,
        store: Option<Store>,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        theme::apply(&cc.egui_ctx);
        let settings = store.as_ref().map(Store::load).unwrap_or_default();
        let mut app = Self {
            store,
            settings,
            entries: Vec::new(),
            listing_error: None,
            listed: None,
            document: None,
            leaving: None,
            error: None,
            focused: true,
            title: String::new(),
            picked: crossbeam_channel::unbounded(),
            repaint: Some(cc.egui_ctx.clone()),
        };
        match paths.into_iter().next() {
            Some(path) => app.open(path),
            None => {
                if app
                    .settings
                    .folder
                    .as_ref()
                    .is_some_and(|folder| !folder.is_dir())
                {
                    app.settings.folder = None;
                }
            }
        }
        Ok(app)
    }

    pub fn markdown(&self) -> Option<&MarkdownView> {
        match &self.document {
            Some(Document::Markdown(view)) => Some(view),
            _ => None,
        }
    }

    pub fn markdown_mut(&mut self) -> Option<&mut MarkdownView> {
        match &mut self.document {
            Some(Document::Markdown(view)) => Some(view),
            _ => None,
        }
    }

    pub fn table(&self) -> Option<&TableView> {
        match &self.document {
            Some(Document::Table(view)) => Some(view),
            _ => None,
        }
    }

    pub fn table_mut(&mut self) -> Option<&mut TableView> {
        match &mut self.document {
            Some(Document::Table(view)) => Some(view),
            _ => None,
        }
    }

    /// Whether pictures for the reader are still being rendered.
    pub fn is_busy(&self) -> bool {
        self.markdown().is_some_and(MarkdownView::is_busy)
    }

    fn save_settings(&self) {
        if let Some(store) = &self.store {
            store.save(&self.settings);
        }
    }

    /// Opens a file or a folder.
    pub fn open(&mut self, path: PathBuf) {
        let mut path = std::path::absolute(&path).unwrap_or(path);
        // The parent of `notes/..` would be `notes`.
        if path.components().any(|part| part == Component::ParentDir)
            && let Ok(resolved) = path.canonicalize()
        {
            path = resolved;
        }
        if path.is_dir() {
            self.set_folder(path);
            return;
        }
        if let Some(folder) = path.parent() {
            self.set_folder(folder.to_path_buf());
        }
        self.open_file(path, None);
    }

    fn set_folder(&mut self, folder: PathBuf) {
        if self.settings.folder.as_ref() != Some(&folder) {
            self.settings.folder = Some(folder);
            self.save_settings();
        }
        self.listed = None;
    }

    fn open_file(&mut self, path: PathBuf, fragment: Option<String>) {
        let Some(format) = Format::of(&path) else {
            self.error =
                Some("LineLeaf opens Markdown (.md, .markdown) and JSONL (.jsonl) files.".into());
            return;
        };
        if self
            .document
            .as_ref()
            .is_some_and(|document| document.path() == path)
        {
            if let (Some(fragment), Some(view)) = (fragment, self.markdown_mut()) {
                view.scroll_to_heading(&fragment);
            }
            return;
        }
        let loaded = match files::load(&path, format) {
            Ok(loaded) => loaded,
            Err(error) => {
                self.error = Some(error.to_string());
                return;
            }
        };
        if let Some(previous) = &mut self.document
            && !previous.flush()
        {
            self.leaving = Some(Leaving::Open(path, fragment));
            return;
        }
        self.error = None;
        self.document = Some(match format {
            Format::Markdown => {
                let mut view = MarkdownView::new(
                    path,
                    loaded,
                    self.settings.markdown_mode,
                    self.repaint.clone(),
                );
                if let Some(fragment) = fragment {
                    view.scroll_to_heading(&fragment);
                }
                Document::Markdown(Box::new(view))
            }
            Format::Jsonl => {
                let mut view =
                    TableView::new(path, loaded, self.store.clone(), self.repaint.clone());
                view.show_filters = self.settings.table_filters;
                view.wrap = self.settings.table_wrap;
                Document::Table(Box::new(view))
            }
        });
    }

    fn pick(&self, ctx: &egui::Context, folder: bool) {
        let mut dialog = rfd::AsyncFileDialog::new();
        if let Some(start) = &self.settings.folder {
            dialog = dialog.set_directory(start);
        }
        let (sender, ctx) = (self.picked.0.clone(), ctx.clone());
        if folder {
            let dialog = dialog.set_title("Open folder").pick_folder();
            std::thread::spawn(move || {
                if let Some(picked) = pollster::block_on(dialog) {
                    let _ = sender.send(Picked::Folder(picked.path().into()));
                    ctx.request_repaint();
                }
            });
        } else {
            let dialog = dialog
                .set_title("Open file")
                .add_filter("Markdown and JSONL", &["md", "markdown", "jsonl"])
                .pick_file();
            std::thread::spawn(move || {
                if let Some(picked) = pollster::block_on(dialog) {
                    let _ = sender.send(Picked::File(picked.path().into()));
                    ctx.request_repaint();
                }
            });
        }
    }

    fn pick_new(&self, ctx: &egui::Context, format: Format) {
        let (name, filter, extensions) = match format {
            Format::Markdown => ("Untitled.md", "Markdown", &["md"][..]),
            Format::Jsonl => ("Untitled.jsonl", "JSONL table", &["jsonl"][..]),
        };
        let mut dialog = rfd::AsyncFileDialog::new()
            .set_title("New file")
            .set_file_name(name)
            .add_filter(filter, extensions);
        if let Some(start) = &self.settings.folder {
            dialog = dialog.set_directory(start);
        }
        let dialog = dialog.save_file();
        let (sender, ctx) = (self.picked.0.clone(), ctx.clone());
        std::thread::spawn(move || {
            if let Some(picked) = pollster::block_on(dialog) {
                let _ = sender.send(Picked::New(picked.path().into(), format));
                ctx.request_repaint();
            }
        });
    }

    /// Creates an empty document and opens it.
    pub fn create(&mut self, path: PathBuf, format: Format) {
        let extension = match format {
            Format::Markdown => "md",
            Format::Jsonl => "jsonl",
        };
        let path = match Format::of(&path) {
            Some(found) if found == format => path,
            Some(_) => path.with_extension(extension),
            // `with_extension` would cut "Release 0.2" at its dot.
            None => {
                let mut name = path.into_os_string();
                name.push(".");
                name.push(extension);
                name.into()
            }
        };
        if path.exists() {
            self.error = Some(format!("{} already exists.", path.display()));
            return;
        }
        if let Err(error) = files::create(&path) {
            self.error = Some(format!("The file could not be created: {error}"));
            return;
        }
        self.open(path.clone());
        if let Some(view) = self.markdown_mut()
            && view.path() == path
        {
            view.mode = MarkdownMode::Edit;
        }
    }

    fn follow(&mut self, ctx: &egui::Context, target: Target) {
        match target {
            Target::Web(url) => ctx.open_url(egui::OpenUrl::new_tab(url)),
            Target::Heading(_) => {}
            Target::File { path, fragment } => {
                if Format::of(&path).is_some() && path.is_file() {
                    if let Some(folder) = path.parent() {
                        self.set_folder(folder.to_path_buf());
                    }
                    self.open_file(path, fragment);
                } else if path.is_dir() {
                    self.open(path);
                } else if path.exists() {
                    if let Err(error) = show_in_folder(&path) {
                        self.error =
                            Some(format!("{} could not be shown: {error}", path.display()));
                    }
                } else {
                    self.error = Some(format!("{} does not exist.", path.display()));
                }
            }
        }
    }

    fn refresh_listing(&mut self, force: bool) {
        if !force
            && self
                .listed
                .is_some_and(|listed| listed.elapsed() < LIST_INTERVAL)
        {
            return;
        }
        self.listed = Some(Instant::now());
        let Some(folder) = &self.settings.folder else {
            self.entries.clear();
            return;
        };
        match files::list(
            folder,
            self.settings.show_hidden,
            self.settings.newest_first,
        ) {
            Ok(entries) => {
                self.entries = entries;
                self.listing_error = None;
            }
            Err(error) => {
                self.entries.clear();
                self.listing_error = Some(error.to_string());
            }
        }
    }

    fn handle_input(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_path_buf())
                .collect()
        });
        if let Some(path) = dropped.into_iter().next() {
            self.open(path);
        }
        while let Ok(picked) = self.picked.1.try_recv() {
            match picked {
                Picked::File(path) | Picked::Folder(path) => self.open(path),
                Picked::New(path, format) => self.create(path, format),
            }
        }
        if ctx.input_mut(|input| input.consume_shortcut(&OPEN)) {
            self.pick(ctx, false);
        }
        if ctx.input(|input| input.viewport().close_requested())
            && let Some(document) = &mut self.document
            && !document.flush()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.leaving = Some(Leaving::Quit);
        }
        let focused = ctx.input(|input| input.focused);
        let focused_now = focused && !self.focused;
        self.focused = focused;
        match &mut self.document {
            Some(Document::Markdown(view)) => view.poll(ctx, focused_now),
            Some(Document::Table(view)) => view.poll(focused_now),
            None => {}
        }
        self.refresh_listing(focused_now);
        ctx.request_repaint_after(LIST_INTERVAL);
        let title = match &self.document {
            Some(document) => format!(
                "LineLeaf — {}",
                document
                    .path()
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default()
            ),
            None => "LineLeaf".into(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // From the right: the panel toggle and the document's own controls. The files toggle
            // and the file name take what is left.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let mut mode_change = None;
                let mut toggle_inspector = false;
                if let Some(document) = &mut self.document {
                    let tooltip = match document {
                        Document::Markdown(_) => "Show or hide the outline",
                        Document::Table(_) => "Show or hide the column details",
                    };
                    if ui::icon_button(
                        ui,
                        Icon::InspectorRight,
                        "Toggle details panel",
                        self.settings.show_inspector,
                        tooltip,
                    )
                    .clicked()
                    {
                        toggle_inspector = true;
                    }
                    ui::separator(ui);
                    match document {
                        Document::Markdown(view) => mode_change = view.toolbar(ui),
                        Document::Table(view) => {
                            let (filters, wrap) = (view.show_filters, view.wrap);
                            view.toolbar(ui);
                            if (filters, wrap) != (view.show_filters, view.wrap) {
                                self.settings.table_filters = view.show_filters;
                                self.settings.table_wrap = view.wrap;
                                self.save_settings();
                            }
                        }
                    }
                }
                if toggle_inspector {
                    self.settings.show_inspector = !self.settings.show_inspector;
                    self.save_settings();
                }
                if let Some(mode) = mode_change {
                    self.settings.markdown_mode = mode;
                    self.save_settings();
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (mark, _) = ui.allocate_exact_size(vec2(24.0, 28.0), Sense::hover());
                    ui::paint_icon(
                        ui.painter(),
                        Rect::from_center_size(mark.center(), vec2(22.0, 22.0)),
                        Icon::BrandMark,
                        theme::TEXT,
                    );
                    if ui::icon_button(
                        ui,
                        Icon::SidebarLeft,
                        "Toggle files panel",
                        self.settings.show_sidebar,
                        "Show or hide the files",
                    )
                    .clicked()
                    {
                        self.settings.show_sidebar = !self.settings.show_sidebar;
                        self.save_settings();
                    }
                    if let Some(document) = &self.document {
                        let read_only = !document.writable();
                        let badge = if read_only {
                            ui::badge_width(ui, READ_ONLY) + 8.0
                        } else {
                            0.0
                        };
                        let name = document
                            .path()
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        ui.allocate_ui_with_layout(
                            vec2((ui.available_width() - badge).max(40.0), 28.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(name).size(13.0).color(theme::TEXT),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(document.path().display().to_string());
                            },
                        );
                        if read_only {
                            ui::format_badge(ui, READ_ONLY)
                                .on_hover_text("This file cannot be changed");
                        }
                    }
                });
            });
        });
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let folder = self.settings.folder.clone();
        let mut navigate = None;
        let mut action = None;
        ui::panel_bar(ui, |ui| {
            if let Some(folder) = &folder {
                let parent = folder.parent().map(Path::to_path_buf);
                ui.add_enabled_ui(parent.is_some(), |ui| {
                    if ui::sized_icon_button(
                        ui,
                        Icon::ChevronUp,
                        "Parent folder",
                        false,
                        "Parent folder",
                        24.0,
                    )
                    .clicked()
                    {
                        navigate = parent.clone();
                    }
                });
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let more =
                    ui::sized_icon_button(ui, Icon::More, "Folder menu", false, "More", 24.0);
                let shortcut = ui.ctx().format_shortcut(&OPEN);
                egui::Popup::menu(&more).frame(ui::menu_frame()).show(|ui| {
                    let picked = ui::menu_items(
                        ui,
                        &[
                            MenuEntry::Action("Open folder…"),
                            MenuEntry::Shortcut("Open file…", &shortcut),
                            MenuEntry::Separator,
                            MenuEntry::Check("Show hidden files", self.settings.show_hidden),
                            MenuEntry::Check("Newest first", self.settings.newest_first),
                        ],
                    );
                    let picked = match picked {
                        Some(0) => Some(SidebarAction::OpenFolder),
                        Some(1) => Some(SidebarAction::OpenFile),
                        Some(3) => Some(SidebarAction::ToggleHidden),
                        Some(4) => Some(SidebarAction::ToggleNewest),
                        _ => None,
                    };
                    if picked.is_some() {
                        action = picked;
                    }
                });
                let new = ui::sized_icon_button(
                    ui,
                    Icon::Plus,
                    "New file",
                    false,
                    "New document or table",
                    24.0,
                );
                egui::Popup::menu(&new).frame(ui::menu_frame()).show(|ui| {
                    let picked = ui::menu_items(
                        ui,
                        &[
                            MenuEntry::Action("Markdown document…"),
                            MenuEntry::Action("JSONL table…"),
                        ],
                    );
                    match picked {
                        Some(0) => action = Some(SidebarAction::New(Format::Markdown)),
                        Some(1) => action = Some(SidebarAction::New(Format::Jsonl)),
                        _ => {}
                    }
                });
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| match &folder {
                    Some(folder) => {
                        let name = folder.file_name().map_or_else(
                            || folder.display().to_string(),
                            |name| name.to_string_lossy().into_owned(),
                        );
                        ui.add(
                            egui::Label::new(RichText::new(name).size(12.5).color(theme::TEXT))
                                .truncate(),
                        )
                        .on_hover_text(folder.display().to_string());
                    }
                    None => ui::panel_title(ui, "FILES"),
                });
            });
        });
        match action {
            Some(SidebarAction::OpenFolder) => self.pick(ui.ctx(), true),
            Some(SidebarAction::OpenFile) => self.pick(ui.ctx(), false),
            Some(SidebarAction::New(format)) => self.pick_new(ui.ctx(), format),
            Some(SidebarAction::ToggleHidden) => {
                self.settings.show_hidden = !self.settings.show_hidden;
                self.save_settings();
                self.listed = None;
            }
            Some(SidebarAction::ToggleNewest) => {
                self.settings.newest_first = !self.settings.newest_first;
                self.save_settings();
                self.listed = None;
            }
            None => {}
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        if folder.is_none() {
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(12, 12))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Open a folder to list its Markdown files and tables.")
                            .size(12.0)
                            .color(theme::MUTED),
                    );
                });
            return;
        }
        if let Some(error) = &self.listing_error {
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(10, 10))
                .show(ui, |ui| {
                    ui::message_box(ui, Severity::Error, error);
                });
        }
        let current = self
            .document
            .as_ref()
            .map(|document| document.path().to_path_buf());
        let mut open = None;
        egui::ScrollArea::vertical()
            .id_salt(("files", &folder))
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add_space(4.0);
                if self.entries.is_empty() && self.listing_error.is_none() {
                    egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(12, 6))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("No Markdown files or tables here.")
                                    .size(12.0)
                                    .color(theme::MUTED),
                            );
                        });
                }
                for entry in &self.entries {
                    let selected = current.as_ref() == Some(&entry.path);
                    if file_row(ui, entry, selected).clicked() {
                        if entry.folder {
                            navigate = Some(entry.path.clone());
                        } else {
                            open = Some(entry.path.clone());
                        }
                    }
                }
            });
        if let Some(folder) = navigate {
            self.set_folder(folder);
        }
        if let Some(path) = open {
            self.open_file(path, None);
        }
    }

    /// Asks before a document is left whose changes could not be saved.
    fn leave_dialog(&mut self, ctx: &egui::Context) {
        let (Some(_), Some(document)) = (&self.leaving, &self.document) else {
            return;
        };
        let reason = document.alert().unwrap_or_default();
        let response = ui::modal(
            ctx,
            "leave",
            "Changes not saved",
            400.0,
            &[
                ui::Button::new("Keep open", ui::Kind::Secondary),
                ui::Button::new("Discard changes", ui::Kind::Danger),
            ],
            |ui| {
                ui.label(RichText::new(reason).color(theme::TEXT_SECONDARY));
            },
        );
        if response.clicked == Some(1) {
            self.document = None;
            match self.leaving.take() {
                Some(Leaving::Open(path, fragment)) => self.open_file(path, fragment),
                Some(Leaving::Quit) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                None => {}
            }
        } else if response.clicked.is_some() || response.dismissed {
            self.leaving = None;
        }
    }

    fn status(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            match &mut self.document {
                Some(Document::Markdown(view)) => view.status(ui),
                Some(Document::Table(view)) => view.status(ui),
                None => {
                    ui.label(
                        RichText::new("Open or drop a Markdown file or JSONL table to begin")
                            .size(11.5)
                            .color(theme::MUTED),
                    );
                }
            }
        });
    }

    fn empty(&mut self, ui: &mut egui::Ui) {
        let area = ui.max_rect();
        let height = if self.error.is_some() { 400.0 } else { 330.0 };
        let card = Align2::CENTER_CENTER
            .align_size_within_rect(vec2(456.0_f32.min(area.width() - 32.0), height), area);
        ui.scope_builder(UiBuilder::new().max_rect(card), |ui| {
            ui::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    let (mark, _) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::hover());
                    ui::paint_icon(ui.painter(), mark, Icon::BrandMark, theme::TEXT);
                    ui.add_space(10.0);
                    let (title, subtitle) =
                        if self.settings.folder.is_some() && self.settings.show_sidebar {
                            (
                                "Choose a file on the left",
                                "You can also drop a file or folder here",
                            )
                        } else {
                            (
                                "Drop a file or folder here",
                                "Markdown documents and JSONL tables",
                            )
                        };
                    ui.label(RichText::new(title).size(17.0).color(theme::TEXT));
                    ui.add_space(4.0);
                    ui.label(RichText::new(subtitle).size(12.0).color(theme::MUTED));
                    if let Some(error) = &self.error {
                        ui.add_space(12.0);
                        ui::message_box(ui, Severity::Error, error);
                    }
                    ui.add_space(14.0);
                });
                ui.spacing_mut().item_spacing.y = 6.0;
                let shortcut = ui.ctx().format_shortcut(&OPEN);
                if ui::action_row(ui, Icon::FileText, "Open file…", Some(&shortcut), true).clicked()
                {
                    self.pick(ui.ctx(), false);
                }
                if ui::action_row(ui, Icon::FolderOpen, "Open folder…", None, false).clicked() {
                    self.pick(ui.ctx(), true);
                }
                if ui::action_row(ui, Icon::Plus, "New Markdown document…", None, false).clicked()
                {
                    self.pick_new(ui.ctx(), Format::Markdown);
                }
                if ui::action_row(ui, Icon::Table, "New JSONL table…", None, false).clicked() {
                    self.pick_new(ui.ctx(), Format::Jsonl);
                }
            });
        });
    }
}

enum SidebarAction {
    OpenFolder,
    OpenFile,
    New(Format),
    ToggleHidden,
    ToggleNewest,
}

/// Shows a file in the system's file manager. It is not opened: a link in a document from
/// elsewhere could start a program.
fn show_in_folder(path: &Path) -> std::io::Result<()> {
    // Opening a folder that is an app bundle would start the app.
    #[cfg(target_os = "macos")]
    return std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .status()
        .map(drop);
    #[cfg(not(target_os = "macos"))]
    open::that_detached(path.parent().unwrap_or(path))
}

fn file_row(ui: &mut egui::Ui, entry: &Entry, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, selected, &entry.name)
    });
    let (fill, color) = if selected {
        (theme::SELECTED, theme::TEXT)
    } else if response.hovered() {
        (theme::HOVERED, theme::TEXT)
    } else {
        (Color32::TRANSPARENT, theme::TEXT_SECONDARY)
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, fill);
    if selected {
        painter.rect_filled(
            Rect::from_min_max(rect.min, egui::pos2(rect.left() + 3.0, rect.bottom())),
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
    let icon = match (entry.folder, entry.format) {
        (true, _) => Icon::Folder,
        (_, Some(Format::Jsonl)) => Icon::Table,
        _ => Icon::FileText,
    };
    ui::paint_icon(
        &painter,
        Rect::from_center_size(
            egui::pos2(rect.left() + 20.0, rect.center().y),
            vec2(14.0, 14.0),
        ),
        icon,
        if entry.folder { theme::MUTED } else { color },
    );
    let mut job = egui::text::LayoutJob::simple_singleline(
        entry.name.clone(),
        FontId::proportional(12.5),
        color,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 44.0).max(20.0));
    let galley = painter.layout_job(job);
    painter.galley(
        egui::pos2(rect.left() + 34.0, rect.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
    response
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.handle_input(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let window_w = ctx.content_rect().width();
        egui::Panel::top("toolbar")
            .frame(
                egui::Frame::new()
                    .fill(theme::BACKGROUND)
                    .inner_margin(egui::Margin::symmetric(10, 7)),
            )
            .show_separator_line(true)
            .show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("status")
            .frame(
                egui::Frame::new()
                    .fill(theme::BACKGROUND)
                    .inner_margin(egui::Margin::symmetric(10, 4)),
            )
            .show_separator_line(true)
            .show(ui, |ui| self.status(ui));
        if self.settings.show_sidebar {
            let max = if window_w < 960.0 {
                200.0
            } else {
                (window_w * 0.26).clamp(200.0, 340.0)
            };
            egui::Panel::left("files")
                .frame(egui::Frame::new().fill(theme::BACKGROUND))
                .default_size(232.0_f32.min(max))
                .size_range(168.0..=max)
                .resizable(true)
                .show_separator_line(true)
                .show(ui, |ui| self.sidebar(ui));
        }
        if self.settings.show_inspector && self.document.is_some() {
            let max = if window_w < 960.0 {
                220.0
            } else {
                (window_w * 0.28).clamp(220.0, 340.0)
            };
            egui::Panel::right("inspector")
                .frame(egui::Frame::new().fill(theme::BACKGROUND))
                .default_size(248.0_f32.min(max))
                .size_range(198.0..=max)
                .resizable(true)
                .show_separator_line(true)
                .show(ui, |ui| {
                    let title = match &self.document {
                        Some(Document::Markdown(_)) => "OUTLINE",
                        _ => "COLUMN",
                    };
                    ui::panel_bar(ui, |ui| ui::panel_title(ui, title));
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let path = self.document.as_ref().map(Document::path);
                    egui::ScrollArea::vertical()
                        .id_salt(("inspector", path))
                        .auto_shrink(false)
                        .show(ui, |ui| match &mut self.document {
                            Some(Document::Markdown(view)) => view.inspector(ui),
                            Some(Document::Table(view)) => view.inspector(ui),
                            None => {}
                        });
                });
        }
        let mut follow = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BACKGROUND))
            .show(ui, |ui| {
                if let Some(error) = self.error.clone().filter(|_| self.document.is_some())
                    && ui::banner(ui, Severity::Error, &error, None, true).dismiss
                {
                    self.error = None;
                }
                match &mut self.document {
                    Some(Document::Markdown(view)) => {
                        // Every document has its own scroll position.
                        let id = view.path().to_path_buf();
                        follow = ui.push_id(id, |ui| view.show(ui)).inner;
                    }
                    Some(Document::Table(view)) => view.show(ui),
                    None => self.empty(ui),
                }
            });
        if let Some(Document::Table(view)) = &mut self.document {
            view.dialogs(&ctx);
        }
        self.leave_dialog(&ctx);
        if let Some(target) = follow {
            self.follow(&ctx, target);
        }
        if ctx.input(|input| !input.raw.hovered_files.is_empty()) {
            let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop"));
            let painter = ctx.layer_painter(layer);
            let screen = ctx.content_rect();
            painter.rect_filled(
                screen,
                0.0,
                Color32::from_rgba_unmultiplied(13, 15, 19, 214),
            );
            let card = Align2::CENTER_CENTER.align_size_within_rect(vec2(320.0, 148.0), screen);
            painter.rect(
                card,
                theme::RADIUS,
                theme::RAISED,
                Stroke::new(2.0, theme::BORDER_STRONG),
                StrokeKind::Inside,
            );
            ui::paint_icon(
                &painter,
                Rect::from_center_size(card.center() - vec2(0.0, 22.0), vec2(32.0, 32.0)),
                Icon::FolderOpen,
                theme::TEXT,
            );
            painter.text(
                card.center() + vec2(0.0, 20.0),
                Align2::CENTER_CENTER,
                "Drop a file or folder to open",
                FontId::proportional(16.0),
                theme::TEXT,
            );
        }
    }

    fn on_exit(&mut self) {
        if let Some(document) = &mut self.document {
            document.flush();
        }
    }
}
