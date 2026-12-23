//! Markdown parsed into blocks and inline runs that the reader lays out. The options match the
//! web terminal's reader: markdown-it's defaults (tables, strikethrough, no raw HTML, no
//! linkified bare addresses) plus `$` and `$$` math.

use std::ops::Range;
use std::path::{Path, PathBuf};

use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use super::frontmatter::{self, Frontmatter};
use super::links::{self, Target};
use super::slug::Slugger;

/// Styling of an inline run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub strong: bool,
    pub emphasis: bool,
    pub strike: bool,
    /// Index into [`Document::links`].
    pub link: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Inline {
    Text {
        text: String,
        style: Style,
    },
    Code {
        text: String,
        style: Style,
    },
    Image {
        path: Option<PathBuf>,
        alt: String,
        style: Style,
    },
    Math {
        tex: String,
        display: bool,
    },
    SoftBreak,
    HardBreak,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    None,
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Heading {
        level: u8,
        id: String,
        inlines: Vec<Inline>,
    },
    Paragraph(Vec<Inline>),
    /// The inline content of a tight list item, without the space of a paragraph.
    Plain(Vec<Inline>),
    Code(String),
    Mermaid(String),
    Quote(Vec<Block>),
    List {
        start: Option<u64>,
        items: Vec<Vec<Block>>,
    },
    Table {
        alignments: Vec<Align>,
        head: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
    },
    Rule,
}

/// A top-level block and the bytes of the file it comes from.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub block: Block,
    pub source: Range<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Heading {
    pub level: u8,
    pub text: String,
    pub id: String,
    /// The index of its section.
    pub section: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    pub frontmatter: Option<Frontmatter>,
    pub sections: Vec<Section>,
    pub outline: Vec<Heading>,
    pub links: Vec<Target>,
}

impl Document {
    pub fn is_empty(&self) -> bool {
        self.frontmatter.is_none() && self.sections.is_empty()
    }

    /// The section that holds the heading with this id.
    pub fn heading(&self, id: &str) -> Option<usize> {
        self.outline
            .iter()
            .find(|heading| heading.id == id)
            .map(|heading| heading.section)
    }
}

/// The text a heading's id is made from: text, inline code and image descriptions.
pub fn plain_text(inlines: &[Inline]) -> String {
    inlines
        .iter()
        .map(|inline| match inline {
            Inline::Text { text, .. } | Inline::Code { text, .. } => text.as_str(),
            Inline::Image { alt, .. } => alt.as_str(),
            Inline::SoftBreak | Inline::HardBreak => " ",
            Inline::Math { .. } => "",
        })
        .collect()
}

enum Frame {
    Quote(Vec<Block>),
    List {
        start: Option<u64>,
        items: Vec<Vec<Block>>,
    },
    Item(Vec<Block>),
    Table {
        alignments: Vec<Align>,
        head: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
        in_head: bool,
    },
    Row(Vec<Vec<Inline>>),
}

enum Leaf {
    Paragraph,
    /// Inline content of a tight list item, which has no paragraph of its own.
    Plain,
    Heading(u8),
    Cell,
    Code {
        mermaid: bool,
        text: String,
    },
    Html(String),
}

struct Builder<'a> {
    path: &'a Path,
    offset: usize,
    document: Document,
    slugger: Slugger,
    frames: Vec<Frame>,
    leaf: Option<Leaf>,
    inlines: Vec<Inline>,
    strong: usize,
    emphasis: usize,
    strike: usize,
    links: Vec<Option<usize>>,
    image: Option<(Option<PathBuf>, String)>,
}

impl Builder<'_> {
    fn style(&self) -> Style {
        Style {
            strong: self.strong > 0,
            emphasis: self.emphasis > 0,
            strike: self.strike > 0,
            link: self.links.iter().rev().find_map(|link| *link),
        }
    }

    fn push_block(&mut self, block: Block, range: &Range<usize>) {
        match self.frames.last_mut() {
            Some(Frame::Quote(blocks) | Frame::Item(blocks)) => blocks.push(block),
            Some(_) => {}
            None => {
                if let Block::Heading { level, id, inlines } = &block {
                    self.document.outline.push(Heading {
                        level: *level,
                        text: plain_text(inlines),
                        id: id.clone(),
                        section: self.document.sections.len(),
                    });
                }
                self.document.sections.push(Section {
                    block,
                    source: self.offset + range.start..self.offset + range.end,
                });
            }
        }
    }

    fn inline(&mut self, inline: Inline) {
        if let Some((_, alt)) = &mut self.image {
            if let Inline::Text { text, .. } | Inline::Code { text, .. } = &inline {
                alt.push_str(text);
            }
            return;
        }
        if self.leaf.is_none() {
            self.leaf = Some(Leaf::Plain);
        }
        self.inlines.push(inline);
    }

    /// Ends the inline content of a tight list item before a block inside it.
    fn close_plain(&mut self, range: &Range<usize>) {
        if matches!(self.leaf, Some(Leaf::Plain)) {
            self.leaf = None;
            let inlines = std::mem::take(&mut self.inlines);
            self.push_block(Block::Plain(inlines), range);
        }
    }

    fn start(&mut self, tag: Tag<'_>, range: &Range<usize>) {
        match tag {
            Tag::Paragraph => self.leaf = Some(Leaf::Paragraph),
            Tag::Heading { level, .. } => {
                let level = match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    HeadingLevel::H3 => 3,
                    HeadingLevel::H4 => 4,
                    HeadingLevel::H5 => 5,
                    HeadingLevel::H6 => 6,
                };
                self.close_plain(range);
                self.leaf = Some(Leaf::Heading(level));
            }
            Tag::BlockQuote(_) => {
                self.close_plain(range);
                self.frames.push(Frame::Quote(Vec::new()));
            }
            Tag::CodeBlock(kind) => {
                self.close_plain(range);
                let mermaid = matches!(&kind, CodeBlockKind::Fenced(info)
                    if info.split_whitespace().next() == Some("mermaid"));
                self.leaf = Some(Leaf::Code {
                    mermaid,
                    text: String::new(),
                });
            }
            Tag::HtmlBlock => {
                self.close_plain(range);
                self.leaf = Some(Leaf::Html(String::new()));
            }
            Tag::List(start) => {
                self.close_plain(range);
                self.frames.push(Frame::List {
                    start,
                    items: Vec::new(),
                });
            }
            Tag::Item => self.frames.push(Frame::Item(Vec::new())),
            Tag::Table(alignments) => {
                self.close_plain(range);
                self.frames.push(Frame::Table {
                    alignments: alignments
                        .into_iter()
                        .map(|alignment| match alignment {
                            Alignment::None => Align::None,
                            Alignment::Left => Align::Left,
                            Alignment::Center => Align::Center,
                            Alignment::Right => Align::Right,
                        })
                        .collect(),
                    head: Vec::new(),
                    rows: Vec::new(),
                    in_head: false,
                })
            }
            Tag::TableHead => {
                if let Some(Frame::Table { in_head, .. }) = self.frames.last_mut() {
                    *in_head = true;
                }
            }
            Tag::TableRow => self.frames.push(Frame::Row(Vec::new())),
            Tag::TableCell => self.leaf = Some(Leaf::Cell),
            Tag::Emphasis => self.emphasis += 1,
            Tag::Strong => self.strong += 1,
            Tag::Strikethrough => self.strike += 1,
            Tag::Link { dest_url, .. } => {
                let link = links::link_target(&dest_url, self.path).map(|target| {
                    self.document.links.push(target);
                    self.document.links.len() - 1
                });
                self.links.push(link);
            }
            Tag::Image { dest_url, .. } => {
                self.image = Some((links::image_path(&dest_url, self.path), String::new()));
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd, range: &Range<usize>) {
        match tag {
            TagEnd::Paragraph => {
                self.leaf = None;
                let inlines = std::mem::take(&mut self.inlines);
                self.push_block(Block::Paragraph(inlines), range);
            }
            TagEnd::Heading(_) => {
                let Some(Leaf::Heading(level)) = self.leaf.take() else {
                    return;
                };
                let inlines = std::mem::take(&mut self.inlines);
                let id = self.slugger.slug(&plain_text(&inlines));
                self.push_block(Block::Heading { level, id, inlines }, range);
            }
            TagEnd::CodeBlock => {
                if let Some(Leaf::Code { mermaid, text }) = self.leaf.take() {
                    let block = if mermaid {
                        Block::Mermaid(text)
                    } else {
                        Block::Code(text)
                    };
                    self.push_block(block, range);
                }
            }
            TagEnd::HtmlBlock => {
                if let Some(Leaf::Html(text)) = self.leaf.take() {
                    // Raw HTML is never rendered; its text is shown as written.
                    let mut inlines = Vec::new();
                    for (index, line) in text.trim_end_matches('\n').split('\n').enumerate() {
                        if index > 0 {
                            inlines.push(Inline::SoftBreak);
                        }
                        inlines.push(Inline::Text {
                            text: line.to_owned(),
                            style: Style::default(),
                        });
                    }
                    self.push_block(Block::Paragraph(inlines), range);
                }
            }
            TagEnd::BlockQuote(_) => {
                self.close_plain(range);
                if let Some(Frame::Quote(blocks)) = self.frames.pop() {
                    self.push_block(Block::Quote(blocks), range);
                }
            }
            TagEnd::Item => {
                self.close_plain(range);
                if let Some(Frame::Item(blocks)) = self.frames.pop()
                    && let Some(Frame::List { items, .. }) = self.frames.last_mut()
                {
                    items.push(blocks);
                }
            }
            TagEnd::List(_) => {
                if let Some(Frame::List { start, items }) = self.frames.pop() {
                    self.push_block(Block::List { start, items }, range);
                }
            }
            TagEnd::TableCell => {
                self.leaf = None;
                let cell = std::mem::take(&mut self.inlines);
                match self.frames.last_mut() {
                    Some(Frame::Row(cells)) => cells.push(cell),
                    Some(Frame::Table { head, .. }) => head.push(cell),
                    _ => {}
                }
            }
            TagEnd::TableHead => {
                if let Some(Frame::Table { in_head, .. }) = self.frames.last_mut() {
                    *in_head = false;
                }
            }
            TagEnd::TableRow => {
                if let Some(Frame::Row(cells)) = self.frames.pop()
                    && let Some(Frame::Table { rows, .. }) = self.frames.last_mut()
                {
                    rows.push(cells);
                }
            }
            TagEnd::Table => {
                if let Some(Frame::Table {
                    alignments,
                    head,
                    rows,
                    ..
                }) = self.frames.pop()
                {
                    self.push_block(
                        Block::Table {
                            alignments,
                            head,
                            rows,
                        },
                        range,
                    );
                }
            }
            TagEnd::Emphasis => self.emphasis = self.emphasis.saturating_sub(1),
            TagEnd::Strong => self.strong = self.strong.saturating_sub(1),
            TagEnd::Strikethrough => self.strike = self.strike.saturating_sub(1),
            TagEnd::Link => {
                self.links.pop();
            }
            TagEnd::Image => {
                if let Some((path, alt)) = self.image.take() {
                    let style = self.style();
                    self.inline(Inline::Image { path, alt, style });
                }
            }
            _ => {}
        }
    }

    fn text(&mut self, text: &str) {
        match &mut self.leaf {
            Some(Leaf::Code { text: code, .. }) => code.push_str(text),
            Some(Leaf::Html(html)) => html.push_str(text),
            _ => {
                let style = self.style();
                self.inline(Inline::Text {
                    text: text.to_owned(),
                    style,
                });
            }
        }
    }
}

/// Parses a Markdown file. `path` resolves its links and images.
pub fn parse(text: &str, path: &Path) -> Document {
    let (frontmatter, offset) = match frontmatter::split(text) {
        Some((source, length)) => (frontmatter::render(source), length),
        None => (None, 0),
    };
    let body = &text[offset..];
    let mut builder = Builder {
        path,
        offset,
        document: Document {
            frontmatter,
            ..Document::default()
        },
        slugger: Slugger::default(),
        frames: Vec::new(),
        leaf: None,
        inlines: Vec::new(),
        strong: 0,
        emphasis: 0,
        strike: 0,
        links: Vec::new(),
        image: None,
    };
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_MATH;
    for (event, range) in Parser::new_ext(body, options).into_offset_iter() {
        match event {
            Event::Start(tag) => builder.start(tag, &range),
            Event::End(tag) => builder.end(tag, &range),
            Event::Text(text) => builder.text(&text),
            Event::Code(text) => {
                let style = builder.style();
                builder.inline(Inline::Code {
                    text: text.into_string(),
                    style,
                });
            }
            Event::InlineMath(tex) => builder.inline(Inline::Math {
                tex: tex.into_string(),
                display: false,
            }),
            Event::DisplayMath(tex) => builder.inline(Inline::Math {
                tex: tex.into_string(),
                display: true,
            }),
            Event::Html(html) => builder.text(&html),
            Event::InlineHtml(html) => builder.text(&html),
            Event::SoftBreak => builder.inline(Inline::SoftBreak),
            Event::HardBreak => builder.inline(Inline::HardBreak),
            Event::Rule => {
                builder.close_plain(&range);
                builder.push_block(Block::Rule, &range);
            }
            _ => {}
        }
    }
    builder.document
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Inline {
        Inline::Text {
            text: text.into(),
            style: Style::default(),
        }
    }

    #[test]
    fn blocks_in_a_tight_list_item_stay_apart_from_its_text() {
        for (block, is_block) in [
            (
                "***",
                (|block| matches!(block, Block::Rule)) as fn(&Block) -> bool,
            ),
            (
                "# H",
                |block| matches!(block, Block::Heading { id, inlines, .. } if id == "h" && *inlines == [text("H")]),
            ),
            (
                "| x |\n  | - |\n  | y |",
                |block| matches!(block, Block::Table { head, .. } if *head == [vec![text("x")]]),
            ),
        ] {
            let doc = parse(&format!("- a\n  {block}\n"), Path::new("/d/a.md"));
            let Block::List { items, .. } = &doc.sections[0].block else {
                panic!("no list");
            };
            assert_eq!(items[0][0], Block::Plain(vec![text("a")]), "{block}");
            assert!(is_block(&items[0][1]), "{block}");
        }
    }

    #[test]
    fn blocks_keep_their_source_and_headings_their_ids() {
        let source = "---\ntitle: x\n---\n# Intro\n\nSome *text*.\n\n## Intro\n\n- a\n- b\n\n```mermaid\ngraph LR\n```\n";
        let doc = parse(source, Path::new("/d/readme.md"));
        assert!(matches!(doc.frontmatter, Some(Frontmatter::Table(_))));
        let ids: Vec<&str> = doc
            .outline
            .iter()
            .map(|heading| heading.id.as_str())
            .collect();
        assert_eq!(ids, ["intro", "intro-1"]);
        assert_eq!(&source[doc.sections[0].source.clone()], "# Intro\n");
        assert_eq!(
            doc.sections[3].block,
            Block::List {
                start: None,
                items: vec![
                    vec![Block::Plain(vec![text("a")])],
                    vec![Block::Plain(vec![text("b")])]
                ]
            }
        );
        assert_eq!(doc.sections[4].block, Block::Mermaid("graph LR\n".into()));
    }

    #[test]
    fn html_is_text_and_math_is_kept() {
        let doc = parse("a <b>x</b> $y^2$\n\n$$\nz\n$$\n", Path::new("/d/a.md"));
        let Block::Paragraph(inlines) = &doc.sections[0].block else {
            panic!("a paragraph");
        };
        assert_eq!(plain_text(inlines), "a <b>x</b> ");
        assert!(inlines.contains(&Inline::Math {
            tex: "y^2".into(),
            display: false
        }));
        let Block::Paragraph(inlines) = &doc.sections[1].block else {
            panic!("a paragraph");
        };
        assert!(matches!(&inlines[0], Inline::Math { display: true, .. }));
    }

    #[test]
    fn links_resolve_against_the_document() {
        let doc = parse(
            "[a](b.md#c) [x](mailto:y) ![i](p.png)",
            Path::new("/d/a.md"),
        );
        assert_eq!(
            doc.links,
            [Target::File {
                path: "/d/b.md".into(),
                fragment: Some("c".into())
            }]
        );
        let Block::Paragraph(inlines) = &doc.sections[0].block else {
            panic!("a paragraph");
        };
        assert!(matches!(
            &inlines[0],
            Inline::Text {
                style: Style { link: Some(0), .. },
                ..
            }
        ));
        assert!(matches!(
            &inlines[2],
            Inline::Text {
                style: Style { link: None, .. },
                ..
            }
        ));
        assert!(inlines.iter().any(|inline| matches!(inline,
            Inline::Image { path: Some(path), alt, .. } if path == Path::new("/d/p.png") && alt == "i")));
    }
}
