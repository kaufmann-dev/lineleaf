//! The Markdown reader: the parsed document laid out as prose in the family's dark look.

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{
    Align, Color32, CursorIcon, FontFamily, FontId, Frame, Image, Label, Layout, Margin, Rect,
    RichText, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2,
};

use super::frontmatter::{Cell as FrontmatterCell, Frontmatter};
use super::links::Target;
use super::parse::{Align as ColumnAlign, Block, Document, Inline, Section, Style};
use super::render::{State, Visual, Visuals};
use crate::theme;

const PARAGRAPH_GAP: f32 = theme::PROSE;
const LINE_HEIGHT: f32 = theme::PROSE * 1.6;
const CODE_SIZE: f32 = theme::PROSE * 0.875;
const TABLE_MIN: f32 = 112.0;
const TABLE_MAX: f32 = 420.0;
const OVERSCAN: f32 = 600.0;
/// Wide diagrams shrink to 70% of their size at most and scroll beyond.
const DIAGRAM_SHRINK: f32 = 0.7;

/// Search matches to mark: the lowercase query and the index of the current match.
#[derive(Clone, Copy)]
pub struct Find<'a> {
    pub query: &'a str,
    pub current: usize,
}

/// One piece of a paragraph's flow.
enum Run {
    Text {
        parts: Vec<(String, Style, bool)>,
        link: Option<usize>,
    },
    Image {
        path: Option<std::path::PathBuf>,
        alt: String,
        link: Option<usize>,
    },
    Math {
        tex: String,
        display: bool,
    },
}

fn runs(inlines: &[Inline]) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    let push_text = |out: &mut Vec<Run>, text: &str, style: Style, code: bool| {
        if let Some(Run::Text { parts, link }) = out.last_mut()
            && *link == style.link
        {
            parts.push((text.to_owned(), style, code));
            return;
        }
        out.push(Run::Text {
            parts: vec![(text.to_owned(), style, code)],
            link: style.link,
        });
    };
    for inline in inlines {
        match inline {
            Inline::Text { text, style } => push_text(&mut out, text, *style, false),
            Inline::Code { text, style } => push_text(&mut out, text, *style, true),
            Inline::SoftBreak => {
                let style = match out.last() {
                    Some(Run::Text { link, .. }) => Style {
                        link: *link,
                        ..Style::default()
                    },
                    _ => Style::default(),
                };
                push_text(&mut out, " ", style, false);
            }
            Inline::HardBreak => {
                let style = match out.last() {
                    Some(Run::Text { link, .. }) => Style {
                        link: *link,
                        ..Style::default()
                    },
                    _ => Style::default(),
                };
                push_text(&mut out, "\n", style, false);
            }
            Inline::Image { path, alt, style } => out.push(Run::Image {
                path: path.clone(),
                alt: alt.clone(),
                link: style.link,
            }),
            Inline::Math { tex, display } => out.push(Run::Math {
                tex: tex.clone(),
                display: *display,
            }),
        }
    }
    out
}

/// Counts the case-insensitive matches of `query` in `text`, as the reader marks them.
fn count_matches(text: &str, query: &str) -> usize {
    if query.is_empty() {
        return 0;
    }
    let lower = text.to_lowercase();
    if lower.len() != text.len() {
        return 0;
    }
    lower.matches(query).count()
}

fn inline_matches(inlines: &[Inline], query: &str) -> usize {
    runs(inlines)
        .iter()
        .map(|run| match run {
            Run::Text { parts, .. } => parts
                .iter()
                .map(|(text, ..)| count_matches(text, query))
                .sum(),
            _ => 0,
        })
        .sum()
}

fn block_matches(block: &Block, query: &str) -> usize {
    match block {
        Block::Heading { inlines, .. } | Block::Paragraph(inlines) | Block::Plain(inlines) => {
            inline_matches(inlines, query)
        }
        Block::Code(text) => count_matches(text, query),
        Block::Mermaid(_) | Block::Rule => 0,
        Block::Quote(blocks) => blocks.iter().map(|block| block_matches(block, query)).sum(),
        Block::List { items, .. } => items
            .iter()
            .flatten()
            .map(|block| block_matches(block, query))
            .sum(),
        Block::Table { head, rows, .. } => head
            .iter()
            .chain(rows.iter().flatten())
            .map(|cell| inline_matches(cell, query))
            .sum(),
    }
}

/// The number of matches in each section.
pub fn section_matches(doc: &Document, query: &str) -> Vec<usize> {
    doc.sections
        .iter()
        .map(|section| block_matches(&section.block, query))
        .collect()
}

/// Marks matches while a frame is drawn: `next` is the index of the next match.
struct Marker<'a> {
    find: Option<Find<'a>>,
    next: usize,
}

impl Marker<'_> {
    fn append(&mut self, job: &mut LayoutJob, text: &str, format: TextFormat) {
        let Some(find) = self.find.filter(|find| !find.query.is_empty()) else {
            job.append(text, 0.0, format);
            return;
        };
        let lower = text.to_lowercase();
        if lower.len() != text.len() {
            job.append(text, 0.0, format);
            return;
        }
        let mut start = 0;
        while let Some(found) = lower[start..].find(find.query) {
            let at = start + found;
            let end = at + find.query.len();
            if !text.is_char_boundary(at) || !text.is_char_boundary(end) {
                break;
            }
            job.append(&text[start..at], 0.0, format.clone());
            let current = self.next == find.current;
            job.append(
                &text[at..end],
                0.0,
                TextFormat {
                    background: if current { theme::AMBER } else { theme::MARK },
                    color: theme::ON_MARK,
                    ..format.clone()
                },
            );
            self.next += 1;
            start = end;
        }
        job.append(&text[start..], 0.0, format);
    }

    fn skip(&mut self, count: usize) {
        self.next += count;
    }
}

fn prose_format(style: Style, code: bool, size: f32, link: bool) -> TextFormat {
    let font = if code {
        FontId::monospace(size * 0.875)
    } else if style.strong {
        FontId::new(size, theme::semibold())
    } else {
        FontId::proportional(size)
    };
    let color = if link { theme::LINK } else { theme::TEXT };
    TextFormat {
        font_id: font,
        color,
        italics: style.emphasis,
        background: if code {
            theme::CONTROL
        } else {
            Color32::TRANSPARENT
        },
        strikethrough: if style.strike {
            Stroke::new(1.0, color)
        } else {
            Stroke::NONE
        },
        underline: if link {
            Stroke::new(1.0, theme::LINK.gamma_multiply(0.6))
        } else {
            Stroke::NONE
        },
        line_height: Some(size * 1.6),
        valign: Align::Center,
        ..Default::default()
    }
}

/// Where a reader is in its document, kept between frames.
#[derive(Default)]
pub struct Reader {
    tops: Vec<f32>,
    heights: Vec<f32>,
    measured_width: f32,
    generation: u64,
    measured_generation: u64,
    scroll_to: Option<f32>,
    pending_section: Option<usize>,
    /// The first section on screen.
    pub top_section: usize,
}

/// What the reader asks the app to do.
pub enum Action {
    Open(Target),
}

impl Reader {
    /// The document changed; heights must be measured again.
    pub fn changed(&mut self) {
        self.generation += 1;
    }

    pub fn scroll_to_section(&mut self, section: usize) {
        self.pending_section = Some(section);
    }

    /// Whether a jump to a section still waits for the layout.
    pub fn is_jumping(&self) -> bool {
        self.pending_section.is_some()
    }

    pub fn scroll_to_heading(&mut self, doc: &Document, id: &str) -> bool {
        match doc.heading(id) {
            Some(section) => {
                self.scroll_to_section(section);
                true
            }
            None => false,
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        doc: &Document,
        visuals: &mut Visuals,
        find: Option<Find<'_>>,
        matches: &[usize],
    ) -> Option<Action> {
        let mut action = None;
        if let Some(section) = self.pending_section.take() {
            match self.tops.get(section) {
                Some(&top) if self.measured_generation == self.generation => {
                    self.scroll_to = Some(top)
                }
                _ => self.pending_section = Some(section),
            }
        }
        let mut area = egui::ScrollArea::vertical()
            .id_salt("markdown-reader")
            .auto_shrink(false);
        if let Some(top) = self.scroll_to.take() {
            area = area.vertical_scroll_offset(top);
        }
        let width = ui.available_width();
        let column = (width - 48.0).clamp(120.0, theme::PROSE_WIDTH);
        let margin = ((width - column) * 0.5).max(16.0);
        let measured = self.measured_generation == self.generation
            && (self.measured_width - column).abs() < 0.5
            && self.heights.len() == doc.sections.len();
        let mut tops = Vec::with_capacity(doc.sections.len());
        let mut heights = Vec::with_capacity(doc.sections.len());
        let mut top_section = 0;
        area.show_viewport(ui, |ui, viewport| {
            ui.style_mut().interaction.selectable_labels = true;
            let prose = Rect::from_min_size(
                ui.cursor().min + vec2(margin, 0.0),
                vec2(column, f32::INFINITY),
            );
            ui.scope_builder(UiBuilder::new().max_rect(prose), |ui| {
                ui.set_width(column);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                ui.add_space(32.0);
                let origin = ui.cursor().top();
                if let Some(frontmatter) = &doc.frontmatter {
                    show_frontmatter(ui, frontmatter);
                    ui.add_space(PARAGRAPH_GAP);
                }
                let mut marker = Marker { find, next: 0 };
                for (index, Section { block, .. }) in doc.sections.iter().enumerate() {
                    let top = ui.cursor().top() - origin;
                    tops.push(top);
                    let skip = measured
                        && (top + self.heights[index] < viewport.top() - OVERSCAN
                            || top > viewport.bottom() + OVERSCAN);
                    if top <= viewport.top() + 1.0 {
                        top_section = index;
                    }
                    if skip {
                        ui.add_space(self.heights[index]);
                        marker.skip(matches.get(index).copied().unwrap_or(0));
                        heights.push(self.heights[index]);
                        continue;
                    }
                    let first = index == 0 && doc.frontmatter.is_none();
                    let start = ui.cursor().top();
                    let mut context = Context {
                        visuals,
                        marker: &mut marker,
                        links: &doc.links,
                        action: &mut action,
                    };
                    // Ids that do not depend on which sections are laid out.
                    ui.push_id(index, |ui| show_block(ui, block, &mut context, first, 0));
                    heights.push(ui.cursor().top() - start);
                }
                ui.add_space(48.0);
            });
        });
        self.tops = tops;
        self.heights = heights;
        self.measured_width = column;
        self.measured_generation = self.generation;
        self.top_section = top_section;
        if self.pending_section.is_some() {
            ui.ctx().request_repaint();
        }
        action
    }
}

struct Context<'a, 'b> {
    visuals: &'a mut Visuals,
    marker: &'a mut Marker<'b>,
    links: &'a [Target],
    action: &'a mut Option<Action>,
}

fn show_block(
    ui: &mut Ui,
    block: &Block,
    context: &mut Context<'_, '_>,
    first: bool,
    depth: usize,
) {
    match block {
        Block::Heading { level, inlines, .. } => {
            let size = theme::heading_size(*level);
            if !first {
                ui.add_space(size * 1.2);
            }
            let style = Style {
                strong: true,
                ..Style::default()
            };
            let inlines: Vec<Inline> = inlines
                .iter()
                .map(|inline| match inline {
                    Inline::Text { text, style: own } => Inline::Text {
                        text: text.clone(),
                        style: Style {
                            strong: true,
                            ..*own
                        },
                    },
                    other => other.clone(),
                })
                .collect();
            let _ = style;
            show_inlines(ui, &inlines, context, size);
            ui.add_space(size * 0.5);
        }
        Block::Paragraph(inlines) => {
            show_inlines(ui, inlines, context, theme::PROSE);
            ui.add_space(PARAGRAPH_GAP);
        }
        Block::Plain(inlines) => show_inlines(ui, inlines, context, theme::PROSE),
        Block::Code(text) => {
            show_code(ui, text, context);
            ui.add_space(PARAGRAPH_GAP);
        }
        Block::Mermaid(source) => {
            show_diagram(ui, source, context);
            ui.add_space(PARAGRAPH_GAP);
        }
        Block::Quote(blocks) => {
            let start = ui.cursor().top();
            let left = ui.cursor().left();
            ui.horizontal_top(|ui| {
                ui.add_space(16.0);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    for (index, block) in blocks.iter().enumerate() {
                        show_block(ui, block, context, index == 0, depth);
                    }
                });
            });
            let bottom = ui.cursor().top() - PARAGRAPH_GAP.min(ui.cursor().top() - start);
            ui.painter().vline(
                left + 1.0,
                start..=bottom.max(start + LINE_HEIGHT),
                Stroke::new(2.0, theme::BORDER_STRONG),
            );
            ui.add_space(if matches!(blocks.last(), Some(Block::Paragraph(_))) {
                0.0
            } else {
                PARAGRAPH_GAP
            });
        }
        Block::List { start, items } => {
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    ui.add_space(theme::PROSE * 0.25);
                }
                let marker = match start {
                    Some(start) => format!("{}.", start + index as u64),
                    None => ["•", "◦", "▪"][depth % 3].to_owned(),
                };
                ui.horizontal_top(|ui| {
                    let indent = theme::PROSE * 1.65;
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(indent, LINE_HEIGHT), Sense::hover());
                    ui.painter().text(
                        pos2(rect.right() - 7.0, rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        marker,
                        FontId::proportional(theme::PROSE),
                        theme::TEXT_SECONDARY,
                    );
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        for (position, block) in item.iter().enumerate() {
                            let nested = matches!(block, Block::List { .. });
                            if nested {
                                ui.add_space(theme::PROSE * 0.25);
                            }
                            show_block(
                                ui,
                                block,
                                context,
                                position == 0,
                                depth + usize::from(nested),
                            );
                        }
                    });
                });
            }
            if depth == 0 {
                ui.add_space(PARAGRAPH_GAP);
            }
        }
        Block::Table {
            alignments,
            head,
            rows,
        } => {
            show_table(ui, alignments, head, rows, context);
            ui.add_space(PARAGRAPH_GAP);
        }
        Block::Rule => {
            ui.add_space(PARAGRAPH_GAP * 0.5);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            ui.painter().hline(
                rect.x_range(),
                rect.center().y,
                Stroke::new(1.0, theme::BORDER),
            );
            ui.add_space(PARAGRAPH_GAP * 1.5);
        }
    }
}

/// A paragraph's flow: text runs, links, inline code, math and images.
fn show_inlines(ui: &mut Ui, inlines: &[Inline], context: &mut Context<'_, '_>, size: f32) {
    let width = ui.available_width();
    ui.allocate_ui_with_layout(
        vec2(width, 0.0),
        Layout::left_to_right(Align::Min).with_main_wrap(true),
        |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            for run in runs(inlines) {
                match run {
                    Run::Text { parts, link } => {
                        let mut job = LayoutJob::default();
                        for (text, style, code) in &parts {
                            let format = prose_format(*style, *code, size, link.is_some());
                            if *code {
                                // Inline code keeps a little room on both sides.
                                job.append("\u{2009}", 0.0, format.clone());
                                context.marker.append(&mut job, text, format.clone());
                                job.append("\u{2009}", 0.0, format);
                            } else {
                                context.marker.append(&mut job, text, format);
                            }
                        }
                        job.wrap = TextWrapping {
                            max_width: width,
                            ..Default::default()
                        };
                        match link {
                            Some(index) => {
                                let target = context.links.get(index).cloned();
                                let response = ui
                                    .add(Label::new(job).sense(Sense::click()).selectable(false))
                                    .on_hover_cursor(CursorIcon::PointingHand);
                                let response = match &target {
                                    Some(Target::Web(url)) => response.on_hover_text(url),
                                    Some(Target::File { path, .. }) => {
                                        response.on_hover_text(path.display().to_string())
                                    }
                                    _ => response,
                                };
                                if response.clicked()
                                    && let Some(target) = target
                                {
                                    *context.action = Some(Action::Open(target));
                                }
                            }
                            None => {
                                ui.add(Label::new(job).selectable(true));
                            }
                        }
                    }
                    Run::Math { tex, display } => {
                        if display {
                            ui.end_row();
                        }
                        let visual = Visual::Math {
                            tex: tex.clone(),
                            display,
                        };
                        let row_width = ui.available_width();
                        match context.visuals.get(ui.ctx(), &visual) {
                            State::Ready {
                                texture,
                                size: picture,
                                ..
                            } => {
                                let shown = if picture.x > width {
                                    *picture * (width / picture.x)
                                } else {
                                    *picture
                                };
                                if display {
                                    ui.add_space(((row_width - shown.x) * 0.5).max(0.0));
                                }
                                ui.add(Image::new((texture.id(), shown)));
                            }
                            State::Pending => {
                                ui.allocate_exact_size(vec2(24.0, size * 1.4), Sense::hover());
                            }
                            State::Failed(error) => {
                                ui.add(
                                    Label::new(
                                        RichText::new(if display {
                                            format!("$${tex}$$")
                                        } else {
                                            format!("${tex}$")
                                        })
                                        .font(FontId::monospace(CODE_SIZE))
                                        .color(theme::ERROR),
                                    )
                                    .wrap(),
                                )
                                .on_hover_text(error.as_str());
                            }
                        }
                        if display {
                            ui.end_row();
                        }
                    }
                    Run::Image { path, alt, link } => {
                        let shown = path.as_ref().and_then(|path| {
                            match context.visuals.get(ui.ctx(), &Visual::Image(path.clone())) {
                                State::Ready {
                                    texture,
                                    size: picture,
                                    ..
                                } => Some((texture.id(), *picture)),
                                _ => None,
                            }
                        });
                        let response = match shown {
                            Some((texture, picture)) => {
                                let shown = if picture.x > width {
                                    picture * (width / picture.x)
                                } else {
                                    picture
                                };
                                ui.add(Image::new((texture, shown)).sense(Sense::click()))
                                    .on_hover_text(alt.as_str())
                            }
                            None => ui.add(
                                Label::new(RichText::new(alt.as_str()).size(size).color(
                                    if link.is_some() {
                                        theme::LINK
                                    } else {
                                        theme::TEXT
                                    },
                                ))
                                .sense(Sense::click()),
                            ),
                        };
                        if let Some(index) = link
                            && response.clicked()
                            && let Some(target) = context.links.get(index).cloned()
                        {
                            *context.action = Some(Action::Open(target));
                        }
                    }
                }
            }
        },
    );
}

fn show_code(ui: &mut Ui, text: &str, context: &mut Context<'_, '_>) {
    Frame::new()
        .fill(theme::RAISED)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(theme::RADIUS_SM)
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut job = LayoutJob::default();
            let format = TextFormat {
                font_id: FontId::monospace(CODE_SIZE),
                color: theme::TEXT,
                line_height: Some(CODE_SIZE * 1.55),
                ..Default::default()
            };
            context
                .marker
                .append(&mut job, text.strip_suffix('\n').unwrap_or(text), format);
            job.wrap = TextWrapping {
                max_width: ui.available_width(),
                break_anywhere: true,
                ..Default::default()
            };
            ui.add(Label::new(job).selectable(true));
        });
}

fn show_diagram(ui: &mut Ui, source: &str, context: &mut Context<'_, '_>) {
    let width = ui.available_width();
    let visual = Visual::Mermaid(source.to_owned());
    let mut failure = None;
    match context.visuals.get(ui.ctx(), &visual) {
        State::Ready { texture, size, .. } => {
            let shown_width = size.x.min((width - 2.0).max(size.x * DIAGRAM_SHRINK));
            let shown = *size * (shown_width / size.x.max(1.0));
            let texture = texture.id();
            Frame::new()
                .fill(theme::RAISED)
                .stroke(Stroke::new(1.0, theme::BORDER))
                .corner_radius(theme::RADIUS_SM)
                .show(ui, |ui| {
                    ui.set_width(width - 2.0);
                    egui::ScrollArea::horizontal()
                        .id_salt(("diagram", source))
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.add_space(((width - 2.0 - shown.x) * 0.5).max(0.0));
                                ui.add(Image::new((texture, shown)));
                            });
                        });
                });
        }
        State::Pending => {
            Frame::new()
                .fill(theme::RAISED)
                .stroke(Stroke::new(1.0, theme::BORDER))
                .corner_radius(theme::RADIUS_SM)
                .inner_margin(Margin::symmetric(16, 20))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("Rendering diagram…")
                            .size(13.0)
                            .color(theme::MUTED),
                    );
                });
        }
        State::Failed(error) => failure = Some(error.clone()),
    }
    if let Some(error) = failure {
        ui.add(
            Label::new(
                RichText::new(format!("Diagram could not be rendered: {error}"))
                    .size(14.0)
                    .color(theme::MUTED),
            )
            .wrap(),
        );
        ui.add_space(theme::PROSE * 0.5);
        show_code(ui, source, context);
    }
}

fn plain(inlines: &[Inline]) -> String {
    super::parse::plain_text(inlines)
}

fn show_table(
    ui: &mut Ui,
    alignments: &[ColumnAlign],
    head: &[Vec<Inline>],
    rows: &[Vec<Vec<Inline>>],
    context: &mut Context<'_, '_>,
) {
    let available = ui.available_width();
    let columns = head.len().max(rows.iter().map(Vec::len).max().unwrap_or(0));
    let measure = |inlines: &[Inline], font: FontId| -> f32 {
        ui.painter()
            .layout_no_wrap(plain(inlines), font, theme::TEXT)
            .size()
            .x
            + 26.0
    };
    let mut widths: Vec<f32> = (0..columns)
        .map(|column| {
            let head = head.get(column).map_or(0.0, |cell| {
                measure(cell, FontId::new(14.0, theme::semibold()))
            });
            rows.iter()
                .filter_map(|row| row.get(column))
                .map(|cell| measure(cell, FontId::proportional(14.0)))
                .fold(head, f32::max)
                .clamp(TABLE_MIN, TABLE_MAX)
        })
        .collect();
    let total: f32 = widths.iter().sum();
    if total < available && total > 0.0 {
        let grow = available / total;
        for width in &mut widths {
            *width *= grow;
        }
    }
    let total: f32 = widths.iter().sum();
    egui::ScrollArea::horizontal()
        .id_salt(ui.next_auto_id())
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.set_width(total.max(available));
            let origin = ui.cursor().min;
            let mut lines = Vec::new();
            let mut y = origin.y;
            for (row_index, row) in std::iter::once(head)
                .chain(rows.iter().map(Vec::as_slice))
                .enumerate()
            {
                let header = row_index == 0;
                let background = ui.painter().add(Shape::Noop);
                let mut x = origin.x;
                let mut bottom = y;
                for (column, width) in widths.iter().enumerate() {
                    let rect = Rect::from_min_size(pos2(x, y), vec2(*width, 0.0));
                    // Centred and right-aligned cells move over when their text fits.
                    let inner = width - 24.0;
                    let needed = row.get(column).map_or(0.0, |cell| {
                        let font = if header {
                            FontId::new(14.0, theme::semibold())
                        } else {
                            FontId::proportional(14.0)
                        };
                        ui.painter()
                            .layout_no_wrap(plain(cell), font, theme::TEXT)
                            .size()
                            .x
                            + 2.0
                    });
                    let shift = match alignments.get(column) {
                        Some(ColumnAlign::Center) if needed < inner => (inner - needed) * 0.5,
                        Some(ColumnAlign::Right) if needed < inner => inner - needed,
                        _ => 0.0,
                    };
                    let mut child = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(
                        rect.min + vec2(12.0 + shift, 8.0),
                        vec2(inner - shift, f32::INFINITY),
                    )));
                    child.spacing_mut().item_spacing = Vec2::ZERO;
                    if let Some(cell) = row.get(column) {
                        let cell: Vec<Inline> = if header {
                            cell.iter()
                                .map(|inline| match inline {
                                    Inline::Text { text, style } => Inline::Text {
                                        text: text.clone(),
                                        style: Style {
                                            strong: true,
                                            ..*style
                                        },
                                    },
                                    other => other.clone(),
                                })
                                .collect()
                        } else {
                            cell.clone()
                        };
                        show_inlines(&mut child, &cell, context, 14.0);
                    }
                    bottom = bottom.max(child.min_rect().bottom() + 8.0);
                    x += width;
                }
                let row_rect = Rect::from_min_max(
                    pos2(origin.x, y),
                    pos2(origin.x + total, bottom.max(y + 34.0)),
                );
                if header {
                    ui.painter()
                        .set(background, Shape::rect_filled(row_rect, 0.0, theme::RAISED));
                }
                let mut x = origin.x;
                for width in &widths {
                    lines.push(Rect::from_min_size(
                        pos2(x, row_rect.top()),
                        vec2(*width, row_rect.height()),
                    ));
                    x += width;
                }
                y = row_rect.bottom();
            }
            for rect in lines {
                ui.painter().rect_stroke(
                    rect,
                    0.0,
                    Stroke::new(1.0, theme::BORDER),
                    StrokeKind::Inside,
                );
            }
            ui.allocate_rect(
                Rect::from_min_max(origin, pos2(origin.x + total, y)),
                Sense::hover(),
            );
        });
}

fn frontmatter_label(ui: &mut Ui, text: &str, wrap: bool) {
    let label = Label::new(RichText::new(text).size(14.0).color(theme::TEXT)).selectable(true);
    ui.add(if wrap { label.wrap() } else { label.extend() });
}

fn bordered(ui: &mut Ui, fill: Color32, add: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, add);
}

/// A nested frontmatter value: lists become rows, mappings tables with their keys on top.
fn frontmatter_value(ui: &mut Ui, cell: &FrontmatterCell) {
    match cell {
        FrontmatterCell::Text(text) => frontmatter_label(ui, text, false),
        FrontmatterCell::List(items) => {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                for item in items {
                    bordered(ui, Color32::TRANSPARENT, |ui| frontmatter_value(ui, item));
                }
            });
        }
        FrontmatterCell::Map(entries) => {
            egui::Grid::new(ui.next_auto_id())
                .spacing(Vec2::ZERO)
                .show(ui, |ui| {
                    for (key, _) in entries {
                        bordered(ui, theme::RAISED, |ui| {
                            ui.label(
                                RichText::new(key)
                                    .font(FontId::new(14.0, theme::semibold()))
                                    .color(theme::TEXT),
                            );
                        });
                    }
                    ui.end_row();
                    for (_, value) in entries {
                        bordered(ui, Color32::TRANSPARENT, |ui| frontmatter_value(ui, value));
                    }
                    ui.end_row();
                });
        }
    }
}

fn show_frontmatter(ui: &mut Ui, frontmatter: &Frontmatter) {
    match frontmatter {
        Frontmatter::Source(source) => {
            Frame::new()
                .fill(theme::RAISED)
                .stroke(Stroke::new(1.0, theme::BORDER))
                .corner_radius(theme::RADIUS_SM)
                .inner_margin(Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        Label::new(
                            RichText::new(source)
                                .font(FontId::monospace(CODE_SIZE))
                                .color(theme::TEXT),
                        )
                        .wrap()
                        .selectable(true),
                    );
                });
        }
        Frontmatter::Table(rows) => {
            let key_width = rows
                .iter()
                .map(|(key, _)| {
                    ui.painter()
                        .layout_no_wrap(
                            key.clone(),
                            FontId::new(14.0, theme::semibold()),
                            theme::TEXT,
                        )
                        .size()
                        .x
                })
                .fold(0.0, f32::max)
                + 24.0;
            let width = ui.available_width();
            let origin = ui.cursor().min;
            let mut y = origin.y;
            for (index, (key, value)) in rows.iter().enumerate() {
                let key_rect = Rect::from_min_size(pos2(origin.x, y), vec2(key_width, 0.0));
                let value_left = origin.x + key_width;
                let background = ui.painter().add(Shape::Noop);
                let mut key_ui = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(
                    key_rect.min + vec2(12.0, 8.0),
                    vec2(key_width - 24.0, f32::INFINITY),
                )));
                key_ui.label(
                    RichText::new(key)
                        .font(FontId::new(14.0, theme::semibold()))
                        .color(theme::TEXT),
                );
                let mut value_ui = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(
                    pos2(value_left + 12.0, y + 8.0),
                    vec2(width - key_width - 24.0, f32::INFINITY),
                )));
                value_ui.spacing_mut().item_spacing = Vec2::ZERO;
                match value {
                    FrontmatterCell::Text(text) => frontmatter_label(&mut value_ui, text, true),
                    nested => {
                        egui::ScrollArea::horizontal()
                            .id_salt(("frontmatter", index))
                            .auto_shrink([false, true])
                            .show(&mut value_ui, |ui| frontmatter_value(ui, nested));
                    }
                }
                let bottom = key_ui.min_rect().bottom().max(value_ui.min_rect().bottom()) + 8.0;
                let row = Rect::from_min_max(
                    pos2(origin.x, y),
                    pos2(origin.x + width, bottom.max(y + 34.0)),
                );
                let key_cell = Rect::from_min_max(row.min, pos2(value_left, row.bottom()));
                ui.painter()
                    .set(background, Shape::rect_filled(key_cell, 0.0, theme::RAISED));
                ui.painter().rect_stroke(
                    key_cell,
                    0.0,
                    Stroke::new(1.0, theme::BORDER),
                    StrokeKind::Inside,
                );
                ui.painter().rect_stroke(
                    Rect::from_min_max(pos2(value_left - 1.0, row.top()), row.max),
                    0.0,
                    Stroke::new(1.0, theme::BORDER),
                    StrokeKind::Inside,
                );
                y = row.bottom() - 1.0;
            }
            ui.allocate_rect(
                Rect::from_min_max(origin, pos2(origin.x + width, y + 1.0)),
                Sense::hover(),
            );
        }
    }
}

#[allow(dead_code)]
fn proportional(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
