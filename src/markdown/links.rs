//! Where links and images in a Markdown file point, resolved like the web terminal's reader.

use std::path::{Component, Path, PathBuf};

/// What clicking a link does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// An `http` or `https` address, opened in the browser.
    Web(String),
    /// A heading in the same document, by its fragment.
    Heading(String),
    /// A file, with the heading to show when it is a Markdown file.
    File {
        path: PathBuf,
        fragment: Option<String>,
    },
}

/// Images the reader shows; others become their alternative text.
const IMAGE_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "avif", "svg", "bmp", "ico",
];

pub fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| IMAGE_EXTENSIONS.contains(&extension.to_lowercase().as_str()))
}

pub fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| matches!(extension.to_lowercase().as_str(), "md" | "markdown"))
}

/// `decodeURIComponent`, or None for malformed escapes.
pub fn decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = text.get(index + 1..index + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn has_scheme(url: &str) -> bool {
    if url.starts_with("//") {
        return true;
    }
    let mut chars = url.chars();
    if !chars.next().is_some_and(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    for c in chars {
        if c == ':' {
            return true;
        }
        if !(c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-')) {
            return false;
        }
    }
    false
}

/// `path.resolve` for a relative or absolute POSIX-style path, without touching the disk.
fn resolve(base: &Path, relative: &str) -> PathBuf {
    let mut path = if relative.starts_with('/') {
        let mut root = PathBuf::new();
        for component in base.components() {
            match component {
                Component::Prefix(_) | Component::RootDir => root.push(component.as_os_str()),
                _ => break,
            }
        }
        root
    } else {
        base.to_path_buf()
    };
    for segment in relative.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                path.pop();
            }
            name => path.push(name),
        }
    }
    path
}

/// A link or image address in the document at `document`, or None when it does not point to a
/// local file.
pub fn local_reference(url: &str, document: &Path) -> Option<(PathBuf, Option<String>)> {
    if has_scheme(url) {
        return None;
    }
    let pathname = url.split(['?', '#']).next().unwrap_or_default();
    let fragment = match url.find('#') {
        Some(hash) => Some(decode(&url[hash + 1..])?),
        None => None,
    };
    let segments: Vec<String> = pathname.split('/').map(decode).collect::<Option<_>>()?;
    if segments.iter().any(|segment| {
        segment
            .chars()
            .any(|c| matches!(c, '\\' | '/' | '\0'..='\x1f' | '\x7f'))
    }) {
        return None;
    }
    let path = if pathname.is_empty() {
        document.to_path_buf()
    } else {
        let joined = segments.join("/");
        let directory = document.parent().unwrap_or(Path::new("/"));
        resolve(directory, &joined)
    };
    Some((path, fragment))
}

/// `/^https?:\/\//i` with a host, which `URL.canParse` requires.
fn is_web_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let Some(rest) = lower
        .strip_prefix("http://")
        .or_else(|| lower.strip_prefix("https://"))
    else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit('@').next().unwrap_or_default();
    !host.is_empty() && !host.starts_with(':') && !host.contains(char::is_whitespace)
}

/// Where a link goes, or None when it is shown as plain text.
pub fn link_target(url: &str, document: &Path) -> Option<Target> {
    if is_web_url(url) {
        return Some(Target::Web(url.to_owned()));
    }
    let (path, fragment) = local_reference(url, document)?;
    if url.starts_with('#') {
        return Some(Target::Heading(fragment.unwrap_or_default()));
    }
    Some(Target::File { path, fragment })
}

/// The local image an image address shows, or None for its alternative text.
pub fn image_path(src: &str, document: &Path) -> Option<PathBuf> {
    if src.is_empty() || src.starts_with('#') {
        return None;
    }
    let (path, _) = local_reference(src, document)?;
    is_image(&path).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "/notes/project/readme.md";

    #[test]
    fn links_resolve_like_the_web_terminal() {
        let doc = Path::new(DOC);
        assert_eq!(
            link_target("https://example.com/a?b#c", doc),
            Some(Target::Web("https://example.com/a?b#c".into()))
        );
        assert_eq!(link_target("mailto:a@b.c", doc), None);
        assert_eq!(link_target("//example.com", doc), None);
        assert_eq!(link_target("javascript:alert(1)", doc), None);
        assert_eq!(
            link_target("#Install%20it", doc),
            Some(Target::Heading("Install it".into()))
        );
        assert_eq!(
            link_target("../other%20file.md#setup", doc),
            Some(Target::File {
                path: "/notes/other file.md".into(),
                fragment: Some("setup".into())
            })
        );
        assert_eq!(
            link_target("/etc/hosts", doc),
            Some(Target::File {
                path: "/etc/hosts".into(),
                fragment: None
            })
        );
        assert_eq!(
            link_target("?x", doc),
            Some(Target::File {
                path: DOC.into(),
                fragment: None
            })
        );
        assert_eq!(link_target("a%2Fb.md", doc), None);
        assert_eq!(link_target("bad%zz.md", doc), None);
    }

    #[test]
    fn only_local_images_are_shown() {
        let doc = Path::new(DOC);
        assert_eq!(
            image_path("img/a.PNG", doc),
            Some("/notes/project/img/a.PNG".into())
        );
        assert_eq!(image_path("https://example.com/a.png", doc), None);
        assert_eq!(image_path("notes.txt", doc), None);
        assert_eq!(image_path("#a.png", doc), None);
    }
}
