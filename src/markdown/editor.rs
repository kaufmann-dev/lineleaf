//! The Markdown source editor: monospace text with the syntax coloured from pulldown-cmark's
//! own reading of the document.

use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;

use egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use egui::{Color32, FontId, Frame, Galley, Id, Margin, Stroke, TextBuffer, Ui, Vec2, vec2};
use pulldown_cmark::{Event, Options, Parser, Tag};

use super::frontmatter;
use crate::theme;

pub const FONT_SIZE: f32 = 13.5;
const MARGIN: Vec2 = vec2(28.0, 22.0);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
enum Class {
    Text,
    Heading,
    Emphasis,
    Strong,
    Code,
    Link,
    Math,
    Quiet,
    Marker,
    Quote,
}

fn format(class: Class, search: bool, current: bool) -> TextFormat {
    let color = match class {
        Class::Text => theme::TEXT,
        Class::Heading | Class::Link => theme::LINK,
        Class::Emphasis => theme::TEXT,
        Class::Strong => theme::BONE,
        Class::Code => theme::SUCCESS,
        Class::Math => theme::WARNING,
        Class::Quiet => theme::MUTED,
        Class::Marker => theme::AMBER,
        Class::Quote => theme::TEXT_SECONDARY,
    };
    let mut format = TextFormat {
        font_id: FontId::monospace(FONT_SIZE),
        color,
        italics: class == Class::Emphasis,
        line_height: Some(FONT_SIZE * 1.6),
        underline: if class == Class::Link {
            Stroke::new(1.0, theme::LINK.gamma_multiply(0.5))
        } else {
            Stroke::NONE
        },
        ..Default::default()
    };
    if search {
        format.background = if current { theme::AMBER } else { theme::MARK };
        format.color = theme::ON_MARK;
    }
    format
}

/// The class of every byte of the text.
fn classify(text: &str) -> Vec<Class> {
    let mut classes = vec![Class::Text; text.len()];
    let mut set = |range: Range<usize>, class: Class| {
        let end = range.end.min(classes.len());
        for slot in &mut classes[range.start.min(end)..end] {
            *slot = class;
        }
    };
    let offset = match frontmatter::split(text) {
        Some((_, length)) => {
            set(0..length, Class::Quiet);
            length
        }
        None => 0,
    };
    let body = &text[offset..];
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_MATH;
    for (event, range) in Parser::new_ext(body, options).into_offset_iter() {
        let range = range.start + offset..range.end + offset;
        match event {
            Event::Start(Tag::Heading { .. }) => set(range, Class::Heading),
            Event::Start(Tag::Emphasis) => set(range, Class::Emphasis),
            Event::Start(Tag::Strong) => set(range, Class::Strong),
            Event::Start(Tag::Strikethrough) => set(range, Class::Quiet),
            Event::Start(Tag::CodeBlock(_)) | Event::Code(_) => set(range, Class::Code),
            Event::Start(Tag::Link { .. } | Tag::Image { .. }) => set(range, Class::Link),
            Event::InlineMath(_) | Event::DisplayMath(_) => set(range, Class::Math),
            Event::Html(_) | Event::InlineHtml(_) | Event::Rule => set(range, Class::Quiet),
            Event::Start(Tag::BlockQuote(_)) => set(range, Class::Quote),
            Event::Start(Tag::Item) => {
                let marker = text[range.clone()]
                    .find(char::is_whitespace)
                    .unwrap_or(range.len());
                set(range.start..range.start + marker, Class::Marker);
            }
            Event::Start(Tag::TableHead) => set(range, Class::Strong),
            _ => {}
        }
    }
    classes
}

/// `text` in lowercase for searching. A letter whose lowercase has another length stays as it is,
/// so that positions are the same in both.
pub fn search_text(text: &str) -> String {
    text.chars()
        .map(|letter| {
            let mut lower = letter.to_lowercase();
            match lower.next() {
                Some(first) if lower.len() == 0 && first.len_utf8() == letter.len_utf8() => first,
                _ => letter,
            }
        })
        .collect()
}

/// The byte ranges of case-insensitive matches of `query`, itself from `search_text`.
pub fn find_matches(text: &str, query: &str) -> Vec<Range<usize>> {
    if query.is_empty() {
        return Vec::new();
    }
    search_text(text)
        .match_indices(query)
        .map(|(at, found)| at..at + found.len())
        .collect()
}

fn highlight(text: &str, matches: &[Range<usize>], current: Option<usize>) -> LayoutJob {
    let classes = classify(text);
    let mut marks = vec![0u8; text.len()];
    for (index, range) in matches.iter().enumerate() {
        let mark = if Some(index) == current { 2 } else { 1 };
        for slot in &mut marks[range.clone()] {
            *slot = mark;
        }
    }
    let mut job = LayoutJob::default();
    let mut start = 0;
    while start < text.len() {
        let key = (classes[start], marks[start]);
        let mut end = start + 1;
        while end < text.len() && (!text.is_char_boundary(end) || (classes[end], marks[end]) == key)
        {
            end += 1;
        }
        job.append(&text[start..end], 0.0, format(key.0, key.1 > 0, key.1 == 2));
        start = end;
    }
    if text.is_empty() {
        job.append("", 0.0, format(Class::Text, false, false));
    }
    job
}

/// What the editor did this frame.
#[derive(Default)]
pub struct Output {
    pub changed: bool,
    /// The byte offset of the first line on screen.
    pub top: Option<usize>,
}

#[derive(Default)]
pub struct SourceEditor {
    cache: Option<(u64, LayoutJob)>,
    reveal: Option<Range<usize>>,
    focus: bool,
    last_top: Option<usize>,
}

fn char_index(text: &str, byte: usize) -> usize {
    text[..byte.min(text.len())].chars().count()
}

impl SourceEditor {
    pub fn id() -> Id {
        Id::unique("lineleaf-markdown-source")
    }

    /// Selects a range and scrolls it into view on the next frame.
    pub fn reveal(&mut self, range: Range<usize>) {
        self.reveal = Some(range);
    }

    pub fn focus(&mut self) {
        self.focus = true;
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        text: &mut String,
        editable: bool,
        matches: &[Range<usize>],
        current: Option<usize>,
    ) -> Output {
        let id = Self::id();
        let mut output = Output::default();
        if self.last_top.is_none() {
            // egui keeps the cursor and the undo steps by id, so they are still those of the
            // document that was open before.
            egui::text_edit::TextEditState::default().store(ui.ctx(), id);
        }
        if let Some(range) = &self.reveal {
            let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(char_index(text, range.start)),
                CCursor::new(char_index(text, range.end)),
            )));
            state.store(ui.ctx(), id);
        }
        let cache = &mut self.cache;
        let mut layouter = |ui: &Ui, buffer: &dyn TextBuffer, wrap_width: f32| -> Arc<Galley> {
            let source = buffer.as_str();
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            source.hash(&mut hasher);
            matches.hash(&mut hasher);
            current.hash(&mut hasher);
            let key = hasher.finish();
            let job = match cache {
                Some((cached, job)) if *cached == key => job.clone(),
                _ => {
                    let job = highlight(source, matches, current);
                    *cache = Some((key, job.clone()));
                    job
                }
            };
            let mut job = job;
            job.wrap.max_width = wrap_width;
            ui.painter().layout_job(job)
        };
        let scroll = egui::ScrollArea::vertical()
            .id_salt("markdown-source")
            .auto_shrink(false)
            .show(ui, |ui| {
                Frame::new()
                    .inner_margin(Margin::ZERO)
                    .show(ui, |ui| {
                        let edit =
                            egui::TextEdit::multiline(text)
                                .id(id)
                                .font(FontId::monospace(FONT_SIZE))
                                // The frame holds the padding: a frame replaces the field's margin.
                                .frame(Frame::NONE.inner_margin(Margin::symmetric(
                                    MARGIN.x as i8,
                                    MARGIN.y as i8,
                                )))
                                .desired_width(f32::INFINITY)
                                .desired_rows(30)
                                .lock_focus(true)
                                .interactive(editable)
                                .background_color(Color32::TRANSPARENT)
                                .layouter(&mut layouter);
                        edit.show(ui)
                    })
                    .inner
            });
        let edit = scroll.inner;
        if std::mem::take(&mut self.focus) {
            edit.response.request_focus();
        }
        output.changed = edit.response.changed();
        if let Some(range) = self.reveal.take() {
            let cursor = CCursor::new(char_index(text, range.start));
            let rect = edit
                .galley
                .pos_from_cursor(cursor)
                .translate(edit.galley_pos.to_vec2());
            ui.scroll_to_rect(rect.expand2(vec2(0.0, 60.0)), None);
            ui.ctx().request_repaint();
        }
        let offset = scroll.state.clamped_offset().y - MARGIN.y;
        let cursor = edit.galley.cursor_from_pos(vec2(0.0, offset.max(0.0)));
        let byte = text
            .char_indices()
            .nth(cursor.index.0)
            .map_or(text.len(), |(byte, _)| byte);
        if self.last_top != Some(byte) {
            self.last_top = Some(byte);
            output.top = Some(byte);
        }
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_follow_the_markdown() {
        let text = "---\na: 1\n---\n# Title\n\nSome *em* and `code` [link](x) $m$\n\n- item\n";
        let classes = classify(text);
        let at = |needle: &str| classes[text.find(needle).unwrap()];
        assert_eq!(at("a: 1"), Class::Quiet);
        assert_eq!(at("Title"), Class::Heading);
        assert_eq!(at("em*"), Class::Emphasis);
        assert_eq!(at("code"), Class::Code);
        assert_eq!(at("link"), Class::Link);
        assert_eq!(at("$m$"), Class::Math);
        assert_eq!(at("- item"), Class::Marker);
        assert_eq!(at("Some"), Class::Text);
        assert_eq!(find_matches("Aa bA", "a"), [0..1, 1..2, 4..5]);
        // The lowercase of İ is longer.
        assert_eq!(find_matches("İzmir ÄAäa", "äa"), [7..10, 10..13]);
    }
}
