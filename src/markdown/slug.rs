//! Heading ids exactly as the `github-slugger` package makes them.

use std::collections::HashMap;

use super::slug_table::REMOVED;

fn removed(c: char) -> bool {
    let code = c as u32;
    REMOVED
        .binary_search_by(|&(start, end)| {
            if end < code {
                std::cmp::Ordering::Less
            } else if start > code {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

/// The slug of a heading's text, without making it unique.
pub fn slug(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .filter(|&c| !removed(c))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// Makes slugs unique within one document: repeats get `-1`, `-2`, and so on.
#[derive(Default)]
pub struct Slugger {
    occurrences: HashMap<String, usize>,
}

impl Slugger {
    pub fn slug(&mut self, value: &str) -> String {
        let original = slug(value);
        let mut result = original.clone();
        while self.occurrences.contains_key(&result) {
            let count = self
                .occurrences
                .get_mut(&original)
                .expect("the original slug was seen");
            *count += 1;
            result = format!("{original}-{count}");
        }
        self.occurrences.insert(result.clone(), 0);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_match_github() {
        let mut slugger = Slugger::default();
        assert_eq!(slugger.slug("Hello, World!"), "hello-world");
        assert_eq!(slugger.slug("Hello World"), "hello-world-1");
        assert_eq!(slugger.slug("hello-world-1"), "hello-world-1-1");
        assert_eq!(slugger.slug("Ünïcödé & ‘quotes’"), "ünïcödé--quotes");
        assert_eq!(slugger.slug("😄 emoji"), "-emoji");
        assert_eq!(slugger.slug(""), "");
    }
}
