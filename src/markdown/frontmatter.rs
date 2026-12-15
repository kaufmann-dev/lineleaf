//! YAML frontmatter, read like the web terminal reads it with js-yaml 5 and its core schema, and
//! shown as a table like GitHub's: top-level keys head the rows, keys of nested mappings head
//! their columns, and lists become single-row tables.

use std::rc::Rc;
use std::sync::LazyLock;

use regex::Regex;
use saphyr_parser::{Event, Parser, ScalarStyle, Tag};

/// The value budget stops aliases from expanding without bound.
const MAX_VALUES: usize = 1000;

/// `^---[ \t]*\r?\n(?:([\s\S]*?)\r?\n)?(?:---|\.\.\.)[ \t]*(?:\r?\n|$)`, returning the YAML
/// source (None when the group did not take part) and the length of the whole match.
pub fn split(text: &str) -> Option<(Option<&str>, usize)> {
    fn newline(text: &str, at: usize) -> Option<usize> {
        let rest = &text[at..];
        if rest.starts_with("\r\n") {
            Some(at + 2)
        } else if rest.starts_with('\n') {
            Some(at + 1)
        } else {
            None
        }
    }
    fn closing(text: &str, at: usize) -> Option<usize> {
        let rest = &text[at..];
        if !(rest.starts_with("---") || rest.starts_with("...")) {
            return None;
        }
        let mut end = at + 3;
        end += text[end..]
            .bytes()
            .take_while(|b| *b == b' ' || *b == b'\t')
            .count();
        if end == text.len() {
            Some(end)
        } else {
            newline(text, end)
        }
    }

    let rest = text.strip_prefix("---")?;
    let spaces = rest
        .bytes()
        .take_while(|b| *b == b' ' || *b == b'\t')
        .count();
    let start = newline(text, 3 + spaces)?;
    // The lazy group tries the shortest content first and is preferred to leaving it out.
    for (index, _) in text[start..].match_indices(['\r', '\n']) {
        let end = start + index;
        if let Some(after) = newline(text, end)
            && let Some(done) = closing(text, after)
        {
            return Some((Some(&text[start..end]), done));
        }
    }
    closing(text, start).map(|done| (None, done))
}

/// A value as the frontmatter table shows it.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Text(String),
    List(Vec<Cell>),
    Map(Vec<(String, Cell)>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Frontmatter {
    Table(Vec<(String, Cell)>),
    /// YAML that is not a mapping, is invalid or is too large, shown as source.
    Source(String),
}

/// The frontmatter to show for the YAML source, or None when there is nothing to show.
pub fn render(source: Option<&str>) -> Option<Frontmatter> {
    let source = source.filter(|source| !crate::jsonl::js::trim(source).is_empty())?;
    let table = load(source).ok().and_then(|node| match &*node {
        Node::Map(entries) => table(entries).ok(),
        _ => None,
    });
    Some(table.map_or_else(
        || Frontmatter::Source(source.to_owned()),
        Frontmatter::Table,
    ))
}

#[derive(Debug)]
enum Node {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    Seq(Vec<Rc<Node>>),
    Map(Vec<(String, Rc<Node>)>),
}

struct Budget(usize);

impl Budget {
    fn spend(&mut self) -> Result<(), ()> {
        self.0 = self.0.checked_sub(1).ok_or(())?;
        Ok(())
    }
}

fn table(entries: &[(String, Rc<Node>)]) -> Result<Vec<(String, Cell)>, ()> {
    let mut budget = Budget(MAX_VALUES);
    ordered(entries)
        .into_iter()
        .map(|(key, value)| Ok((key.clone(), cell(value, &mut budget)?)))
        .collect()
}

fn cell(node: &Node, budget: &mut Budget) -> Result<Cell, ()> {
    budget.spend()?;
    Ok(match node {
        Node::Seq(items) => Cell::List(
            items
                .iter()
                .map(|item| cell(item, budget))
                .collect::<Result<_, _>>()?,
        ),
        Node::Map(entries) => Cell::Map(
            ordered(entries)
                .into_iter()
                .map(|(key, value)| Ok((key.clone(), cell(value, budget)?)))
                .collect::<Result<_, ()>>()?,
        ),
        scalar => Cell::Text(scalar_text(scalar)),
    })
}

/// `Object.entries` lists keys that are array indexes first, in numeric order.
fn ordered(entries: &[(String, Rc<Node>)]) -> Vec<(&String, &Node)> {
    let index = |key: &str| -> Option<u32> {
        let valid =
            key == "0" || (!key.starts_with('0') && key.bytes().all(|b| b.is_ascii_digit()));
        valid
            .then(|| key.parse::<u32>().ok())
            .flatten()
            .filter(|&n| n != u32::MAX)
    };
    let mut indexed: Vec<(u32, &String, &Node)> = Vec::new();
    let mut named = Vec::new();
    for (key, value) in entries {
        match index(key) {
            Some(n) => indexed.push((n, key, value)),
            None => named.push((key, &**value)),
        }
    }
    indexed.sort_by_key(|(n, _, _)| *n);
    indexed
        .into_iter()
        .map(|(_, key, value)| (key, value))
        .chain(named)
        .collect()
}

/// `String(value)` in JavaScript.
fn scalar_text(node: &Node) -> String {
    match node {
        Node::Null => String::new(),
        Node::Bool(value) => value.to_string(),
        Node::Number(value) => number_text(*value),
        Node::Text(text) => text.clone(),
        Node::Seq(items) => items
            .iter()
            .map(|item| match &**item {
                Node::Null => String::new(),
                other => scalar_text(other),
            })
            .collect::<Vec<_>>()
            .join(","),
        Node::Map(_) => "[object Object]".into(),
    }
}

/// `Number.prototype.toString()`.
pub fn number_text(value: f64) -> String {
    if value.is_nan() {
        return "NaN".into();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if value == 0.0 {
        return "0".into();
    }
    let magnitude = value.abs();
    if (1e-6..1e21).contains(&magnitude) {
        return format!("{value}");
    }
    // Exponential form: the shortest digits, with an explicit sign on the exponent.
    let text = format!("{value:e}");
    let (mantissa, exponent) = text.split_once('e').expect("exponential form");
    if exponent.starts_with('-') {
        format!("{mantissa}e{exponent}")
    } else {
        format!("{mantissa}e+{exponent}")
    }
}

static INTEGER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:0o[0-7]+|0x[0-9a-fA-F]+|[-+]?[0-9]+)$").unwrap());
static INTEGER_EXPLICIT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:[-+]?0b[0-1]+|[-+]?0o[0-7]+|[-+]?0x[0-9a-fA-F]+|[-+]?[0-9]+)$").unwrap()
});
static FLOAT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(?:[-+]?[0-9]+(?:\.[0-9]*)?(?:[eE][-+]?[0-9]+)?|[-+]?\.[0-9]+(?:[eE][-+]?[0-9]+)?|[-+]?\.(?:inf|Inf|INF)|\.(?:nan|NaN|NAN))$",
    )
    .unwrap()
});

fn parse_integer(source: &str) -> Option<f64> {
    let (sign, digits) = match source.as_bytes().first() {
        Some(b'-') => (-1.0, &source[1..]),
        Some(b'+') => (1.0, &source[1..]),
        _ => (1.0, source),
    };
    let (radix, digits) = if let Some(rest) = digits.strip_prefix("0b") {
        (2, rest)
    } else if let Some(rest) = digits.strip_prefix("0o") {
        (8, rest)
    } else if let Some(rest) = digits.strip_prefix("0x") {
        (16, rest)
    } else {
        (10, digits)
    };
    let value = if radix == 10 {
        digits.parse::<f64>().ok()?
    } else {
        digits.chars().try_fold(0.0f64, |total, c| {
            Some(total * radix as f64 + c.to_digit(radix)? as f64)
        })?
    };
    let value = sign * value;
    value.is_finite().then_some(value)
}

fn parse_float(source: &str) -> f64 {
    let lower = source.to_lowercase();
    let (sign, rest) = match lower.as_bytes().first() {
        Some(b'-') => (-1.0, &lower[1..]),
        Some(b'+') => (1.0, &lower[1..]),
        _ => (1.0, lower.as_str()),
    };
    match rest {
        ".inf" => sign * f64::INFINITY,
        ".nan" => f64::NAN,
        _ => sign * rest.parse::<f64>().unwrap_or(f64::NAN),
    }
}

/// Resolves a scalar like js-yaml's core schema.
fn scalar(value: &str, style: ScalarStyle, tag: Option<&Tag>) -> Result<Node, ()> {
    if let Some(tag) = tag {
        if !(tag.handle == "!!" || tag.is_yaml_core_schema()) {
            return Err(());
        }
        return match tag.suffix.as_str() {
            "str" => Ok(Node::Text(value.to_owned())),
            "null" if matches!(value, "" | "~" | "null" | "Null" | "NULL") => Ok(Node::Null),
            "bool" => match value {
                "true" | "True" | "TRUE" => Ok(Node::Bool(true)),
                "false" | "False" | "FALSE" => Ok(Node::Bool(false)),
                _ => Err(()),
            },
            "int" if INTEGER_EXPLICIT.is_match(value) => {
                parse_integer(value).map(Node::Number).ok_or(())
            }
            "float" if FLOAT.is_match(value) => Ok(Node::Number(parse_float(value))),
            _ => Err(()),
        };
    }
    if style != ScalarStyle::Plain {
        return Ok(Node::Text(value.to_owned()));
    }
    Ok(match value {
        "" | "~" | "null" | "Null" | "NULL" => Node::Null,
        "true" | "True" | "TRUE" => Node::Bool(true),
        "false" | "False" | "FALSE" => Node::Bool(false),
        _ if INTEGER.is_match(value) && parse_integer(value).is_some() => {
            Node::Number(parse_integer(value).expect("checked"))
        }
        _ if FLOAT.is_match(value) => Node::Number(parse_float(value)),
        _ => Node::Text(value.to_owned()),
    })
}

/// `String(key)`, the key an object gets for a mapping key.
fn key_text(node: &Node) -> String {
    match node {
        Node::Null => "null".into(),
        other => scalar_text(other),
    }
}

enum Frame {
    Seq(Vec<Rc<Node>>, usize),
    Map(Vec<(String, Rc<Node>)>, Option<String>, usize),
}

/// Loads exactly one YAML document. Anything js-yaml would refuse is an error.
fn load(source: &str) -> Result<Rc<Node>, ()> {
    let mut anchors: std::collections::HashMap<usize, Rc<Node>> = Default::default();
    let mut stack: Vec<Frame> = Vec::new();
    let mut documents: Vec<Rc<Node>> = Vec::new();

    fn place(node: Rc<Node>, stack: &mut [Frame], documents: &mut Vec<Rc<Node>>) -> Result<(), ()> {
        match stack.last_mut() {
            None => documents.push(node),
            Some(Frame::Seq(items, _)) => items.push(node),
            Some(Frame::Map(entries, pending, _)) => match pending.take() {
                None => *pending = Some(key_text(&node)),
                Some(key) => {
                    if entries.iter().any(|(existing, _)| *existing == key) {
                        return Err(());
                    }
                    entries.push((key, node));
                }
            },
        }
        Ok(())
    }

    for item in Parser::new_from_str(source) {
        let (event, _) = item.map_err(|_| ())?;
        match event {
            Event::Scalar(value, style, anchor, tag) => {
                let node = Rc::new(scalar(&value, style, tag.as_deref())?);
                if anchor > 0 {
                    anchors.insert(anchor, node.clone());
                }
                place(node, &mut stack, &mut documents)?;
            }
            Event::Alias(anchor) => {
                let node = anchors.get(&anchor).cloned().ok_or(())?;
                place(node, &mut stack, &mut documents)?;
            }
            Event::SequenceStart(anchor, tag) => {
                if tag.is_some_and(|tag| tag.suffix != "seq") {
                    return Err(());
                }
                stack.push(Frame::Seq(Vec::new(), anchor));
            }
            Event::MappingStart(anchor, tag) => {
                if tag.is_some_and(|tag| tag.suffix != "map") {
                    return Err(());
                }
                stack.push(Frame::Map(Vec::new(), None, anchor));
            }
            Event::SequenceEnd | Event::MappingEnd => {
                let (node, anchor) = match stack.pop().ok_or(())? {
                    Frame::Seq(items, anchor) => (Node::Seq(items), anchor),
                    Frame::Map(entries, None, anchor) => (Node::Map(entries), anchor),
                    Frame::Map(_, Some(_), _) => return Err(()),
                };
                let node = Rc::new(node);
                if anchor > 0 {
                    anchors.insert(anchor, node.clone());
                }
                place(node, &mut stack, &mut documents)?;
            }
            _ => {}
        }
    }
    match documents.as_slice() {
        [document] => Ok(document.clone()),
        _ => Err(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> Cell {
        Cell::Text(value.into())
    }

    #[test]
    fn frontmatter_is_split_like_the_web_terminal() {
        assert_eq!(split("---\na: 1\n---\nbody"), Some((Some("a: 1"), 13)));
        assert_eq!(split("---\n---\nbody"), Some((None, 8)));
        assert_eq!(split("--- \r\na: 1\r\n... \r\n"), Some((Some("a: 1"), 18)));
        assert_eq!(split("---\na: 1\n---"), Some((Some("a: 1"), 12)));
        assert_eq!(split("---\n---\nfoo\n---\n"), Some((Some("---\nfoo"), 16)));
        assert_eq!(split("text\n---\n"), None);
        assert_eq!(split("---\na: 1\n"), None);
    }

    #[test]
    fn values_read_like_js_yaml() {
        let table = render(Some(
            "title: Notes\ncount: 0x1F\nratio: 1.50\nbig: 1e21\non: yes\nnone: ~\ndate: 2026-12-15\n\
             2024: year\ntags: [a, 1, true]\nmeta:\n  a: 1\n  b: [x]\n",
        ));
        assert_eq!(
            table,
            Some(Frontmatter::Table(vec![
                ("2024".into(), text("year")),
                ("title".into(), text("Notes")),
                ("count".into(), text("31")),
                ("ratio".into(), text("1.5")),
                ("big".into(), text("1e+21")),
                ("on".into(), text("yes")),
                ("none".into(), text("")),
                ("date".into(), text("2026-12-15")),
                (
                    "tags".into(),
                    Cell::List(vec![text("a"), text("1"), text("true")])
                ),
                (
                    "meta".into(),
                    Cell::Map(vec![
                        ("a".into(), text("1")),
                        ("b".into(), Cell::List(vec![text("x")]))
                    ])
                ),
            ]))
        );
    }

    #[test]
    fn invalid_or_oversized_yaml_is_shown_as_source() {
        for source in ["a: 1\na: 2", "- a\n- b", "a: [", "plain", "a: !custom 1"] {
            assert_eq!(
                render(Some(source)),
                Some(Frontmatter::Source(source.into())),
                "{source}"
            );
        }
        let laughs = "a: &a [x, x, x, x, x, x, x, x, x, x]\nb: &b [*a, *a, *a, *a, *a, *a, *a, *a, *a, *a]\n\
                      c: &c [*b, *b, *b, *b, *b, *b, *b, *b, *b, *b]\nd: [*c, *c]";
        assert_eq!(
            render(Some(laughs)),
            Some(Frontmatter::Source(laughs.into()))
        );
        assert_eq!(render(Some("  ")), None);
        assert_eq!(render(None), None);
    }

    #[test]
    fn numbers_print_like_javascript() {
        assert_eq!(number_text(1.5), "1.5");
        assert_eq!(number_text(1e21), "1e+21");
        assert_eq!(number_text(1.5e-7), "1.5e-7");
        assert_eq!(number_text(0.000001), "0.000001");
        assert_eq!(
            number_text(123456789012345680000.0),
            "123456789012345680000"
        );
        assert_eq!(number_text(-0.0), "0");
    }
}
