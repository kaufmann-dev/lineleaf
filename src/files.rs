//! Reading and writing documents: the size and encoding limits of the web terminal, versions
//! that detect changes made elsewhere, atomic saves, and folder listings.

use std::cmp::Ordering;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};

use crossbeam_channel::{Receiver, Sender};
use sha2::{Digest, Sha256};

pub const MAX_MARKDOWN_BYTES: u64 = 512 * 1024;
pub const MAX_JSONL_BYTES: u64 = 5 * 1024 * 1024;
const BOM: &str = "\u{FEFF}";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Markdown,
    Jsonl,
}

impl Format {
    pub fn of(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?.to_lowercase();
        match extension.as_str() {
            "md" | "markdown" => Some(Self::Markdown),
            "jsonl" => Some(Self::Jsonl),
            _ => None,
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Self::Markdown => "MD",
            Self::Jsonl => "JSONL",
        }
    }

    fn limit(self) -> u64 {
        match self {
            Self::Markdown => MAX_MARKDOWN_BYTES,
            Self::Jsonl => MAX_JSONL_BYTES,
        }
    }
}

/// The SHA-256 of a file's bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version([u8; 32]);

impl Version {
    pub fn of(bytes: &[u8]) -> Self {
        Self(Sha256::digest(bytes).into())
    }
}

/// Cheap facts that change when a file is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    len: u64,
    modified: Option<SystemTime>,
}

pub fn stamp(path: &Path) -> Option<Stamp> {
    let metadata = fs::metadata(path).ok()?;
    Some(Stamp {
        len: metadata.len(),
        modified: metadata.modified().ok(),
    })
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LoadError {
    #[error("This file exceeds the 512 KiB preview limit.")]
    MarkdownTooLarge,
    #[error("This file exceeds the 5 MiB table limit.")]
    JsonlTooLarge,
    #[error("This file is not valid UTF-8 Markdown.")]
    MarkdownNotUtf8,
    #[error("This file is not valid UTF-8 JSONL.")]
    JsonlNotUtf8,
    #[error("This file is unavailable. It may have been moved or deleted.")]
    Unavailable,
    #[error("LineLeaf does not have permission to read this file.")]
    Permission,
    #[error("{0}")]
    Other(String),
}

#[derive(Clone, Debug)]
pub struct Loaded {
    /// The text without a leading byte order mark.
    pub text: String,
    pub bom: bool,
    pub version: Version,
    pub stamp: Option<Stamp>,
    pub writable: bool,
}

fn io_load_error(error: std::io::Error) -> LoadError {
    match error.kind() {
        ErrorKind::NotFound => LoadError::Unavailable,
        ErrorKind::PermissionDenied => LoadError::Permission,
        _ => LoadError::Other(error.to_string()),
    }
}

pub fn load(path: &Path, format: Format) -> Result<Loaded, LoadError> {
    let metadata = fs::metadata(path).map_err(io_load_error)?;
    if !metadata.is_file() {
        return Err(LoadError::Unavailable);
    }
    let too_large = match format {
        Format::Markdown => LoadError::MarkdownTooLarge,
        Format::Jsonl => LoadError::JsonlTooLarge,
    };
    if metadata.len() > format.limit() {
        return Err(too_large);
    }
    let bytes = fs::read(path).map_err(io_load_error)?;
    if bytes.len() as u64 > format.limit() {
        return Err(too_large);
    }
    let not_text = match format {
        Format::Markdown => LoadError::MarkdownNotUtf8,
        Format::Jsonl => LoadError::JsonlNotUtf8,
    };
    if format == Format::Markdown && bytes.contains(&0) {
        return Err(not_text);
    }
    let version = Version::of(&bytes);
    let mut text = String::from_utf8(bytes).map_err(|_| not_text)?;
    // The browser's decoder drops a byte order mark, so it is not part of the text.
    let bom = text.starts_with(BOM);
    if bom {
        text.drain(..BOM.len());
    }
    let writable = fs::OpenOptions::new().append(true).open(path).is_ok();
    Ok(Loaded {
        text,
        bom,
        version,
        stamp: stamp(path),
        writable,
    })
}

/// The bytes to write for a document's text.
pub fn encode(text: &str, bom: bool) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len() + 3);
    if bom {
        bytes.extend_from_slice(BOM.as_bytes());
    }
    bytes.extend_from_slice(text.as_bytes());
    bytes
}

/// The version of the file on disk now.
pub fn current_version(path: &Path) -> Option<Version> {
    fs::read(path).ok().map(|bytes| Version::of(&bytes))
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SaveError {
    #[error("This file changed on disk.")]
    Conflict,
    #[error("This file is unavailable. It may have been moved or deleted.")]
    Unavailable,
    #[error("{0}")]
    Other(String),
}

fn io_save_error(error: std::io::Error) -> SaveError {
    match error.kind() {
        ErrorKind::NotFound => SaveError::Unavailable,
        _ => SaveError::Other(error.to_string()),
    }
}

/// Replaces an existing file atomically if it still holds `expected`. A symbolic link keeps
/// pointing to its file, which gets the new content.
pub fn save(path: &Path, bytes: &[u8], expected: Version) -> Result<Version, SaveError> {
    let target = fs::canonicalize(path).map_err(io_save_error)?;
    let current = fs::read(&target).map_err(io_save_error)?;
    if Version::of(&current) != expected {
        return Err(SaveError::Conflict);
    }
    let permissions = fs::metadata(&target).map_err(io_save_error)?.permissions();
    let folder = target.parent().ok_or(SaveError::Unavailable)?;
    let mut temp = tempfile::Builder::new()
        .prefix(".lineleaf-")
        .suffix(".tmp")
        .tempfile_in(folder)
        .map_err(io_save_error)?;
    temp.write_all(bytes).map_err(io_save_error)?;
    temp.as_file().sync_all().map_err(io_save_error)?;
    fs::set_permissions(temp.path(), permissions).map_err(io_save_error)?;
    temp.persist(&target)
        .map_err(|error| io_save_error(error.error))?;
    Ok(Version::of(bytes))
}

/// Creates a new, empty document. Never replaces an existing file.
pub fn create(path: &Path) -> std::io::Result<()> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map(drop)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved { revision: u64, version: Version },
    Failed { revision: u64, error: SaveError },
}

enum Job {
    Save { revision: u64, bytes: Vec<u8> },
    Reset(Version),
}

/// Writes a document in the background. Only the newest of the waiting changes is written.
pub struct Saver {
    jobs: Option<Sender<Job>>,
    outcomes: Receiver<SaveOutcome>,
    worker: Option<JoinHandle<()>>,
}

impl Saver {
    pub fn new(path: PathBuf, version: Version, repaint: Option<egui::Context>) -> Self {
        let (jobs, job_receiver) = crossbeam_channel::unbounded::<Job>();
        let (outcome_sender, outcomes) = crossbeam_channel::unbounded();
        let worker = std::thread::Builder::new()
            .name("lineleaf-save".into())
            .spawn(move || {
                let mut version = version;
                while let Ok(job) = job_receiver.recv() {
                    let mut latest = None;
                    for job in std::iter::once(job).chain(job_receiver.try_iter()) {
                        match job {
                            Job::Save { revision, bytes } => latest = Some((revision, bytes)),
                            Job::Reset(reset) => {
                                version = reset;
                                latest = None;
                            }
                        }
                    }
                    let Some((revision, bytes)) = latest else {
                        continue;
                    };
                    let outcome = match save(&path, &bytes, version) {
                        Ok(saved) => {
                            version = saved;
                            SaveOutcome::Saved {
                                revision,
                                version: saved,
                            }
                        }
                        Err(error) => SaveOutcome::Failed { revision, error },
                    };
                    if outcome_sender.send(outcome).is_err() {
                        break;
                    }
                    if let Some(context) = &repaint {
                        context.request_repaint();
                    }
                }
            })
            .expect("the save thread starts");
        Self {
            jobs: Some(jobs),
            outcomes,
            worker: Some(worker),
        }
    }

    pub fn save(&self, revision: u64, bytes: Vec<u8>) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(Job::Save { revision, bytes });
        }
    }

    /// The file now holds `version`, for example after it was loaded again.
    pub fn reset(&self, version: Version) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(Job::Reset(version));
        }
    }

    pub fn poll(&self) -> Vec<SaveOutcome> {
        self.outcomes.try_iter().collect()
    }

    /// Waits up to `timeout` for the next outcome.
    pub fn wait(&self, timeout: Duration) -> Option<SaveOutcome> {
        self.outcomes.recv_timeout(timeout).ok()
    }

    /// Writes what is still waiting and stops the thread.
    pub fn finish(&mut self) {
        self.jobs = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        self.finish();
    }
}

/// An entry of a folder listing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub folder: bool,
    pub format: Option<Format>,
    pub modified: Option<SystemTime>,
}

/// The subfolders and documents of a folder. Hidden entries are listed only when asked for.
pub fn list(folder: &Path, hidden: bool, newest_first: bool) -> std::io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(folder)? {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        if !hidden && name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let Ok(metadata) = fs::metadata(&path) else {
            continue;
        };
        let format = Format::of(&path);
        if !(metadata.is_dir() || metadata.is_file() && format.is_some()) {
            continue;
        }
        entries.push(Entry {
            name,
            folder: metadata.is_dir(),
            format: if metadata.is_dir() { None } else { format },
            modified: metadata.modified().ok(),
            path,
        });
    }
    entries.sort_by(|a, b| {
        b.folder.cmp(&a.folder).then_with(|| {
            if newest_first {
                b.modified.cmp(&a.modified)
            } else {
                Ordering::Equal
            }
            .then_with(|| crate::jsonl::collate::base(&a.name, &b.name))
            .then_with(|| a.name.cmp(&b.name))
        })
    });
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_replaces_the_file_only_while_it_is_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.jsonl");
        fs::write(&path, "{\"a\":1}\n").unwrap();
        let loaded = load(&path, Format::Jsonl).unwrap();
        let saved = save(&path, b"{\"a\":2}\n", loaded.version).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"a\":2}\n");
        assert_eq!(save(&path, b"x", loaded.version), Err(SaveError::Conflict));
        save(&path, b"{\"a\":3}\n", saved).unwrap();
        let leftovers: Vec<_> = fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(leftovers.len(), 1);
        fs::remove_file(&path).unwrap();
        assert_eq!(save(&path, b"x", saved), Err(SaveError::Unavailable));
    }

    #[cfg(unix)]
    #[test]
    fn saving_keeps_links_and_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("real.md");
        fs::write(&path, "a").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        let link = dir.path().join("link.md");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        save(&link, b"b", Version::of(b"a")).unwrap();
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "b");
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o640
        );
    }

    #[test]
    fn loading_applies_the_web_terminal_limits() {
        let dir = tempfile::tempdir().unwrap();
        let big = dir.path().join("big.md");
        fs::write(&big, vec![b'a'; MAX_MARKDOWN_BYTES as usize + 1]).unwrap();
        assert_eq!(
            load(&big, Format::Markdown).unwrap_err(),
            LoadError::MarkdownTooLarge
        );
        let nul = dir.path().join("nul.md");
        fs::write(&nul, b"a\0b").unwrap();
        assert_eq!(
            load(&nul, Format::Markdown).unwrap_err(),
            LoadError::MarkdownNotUtf8
        );
        let latin = dir.path().join("latin.jsonl");
        fs::write(&latin, b"{\"a\":\"\xe9\"}").unwrap();
        assert_eq!(
            load(&latin, Format::Jsonl).unwrap_err(),
            LoadError::JsonlNotUtf8
        );
        let bom = dir.path().join("bom.jsonl");
        fs::write(&bom, "\u{FEFF}{\"a\":1}\n").unwrap();
        let loaded = load(&bom, Format::Jsonl).unwrap();
        assert_eq!(loaded.text, "{\"a\":1}\n");
        assert!(loaded.bom);
        assert_eq!(encode(&loaded.text, loaded.bom), fs::read(&bom).unwrap());
        assert_eq!(
            load(&dir.path().join("missing.md"), Format::Markdown).unwrap_err(),
            LoadError::Unavailable
        );
    }

    #[test]
    fn the_saver_writes_the_newest_change() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.md");
        fs::write(&path, "0").unwrap();
        let mut saver = Saver::new(path.clone(), Version::of(b"0"), None);
        for revision in 1..=5 {
            saver.save(revision, revision.to_string().into_bytes());
        }
        saver.finish();
        assert_eq!(fs::read_to_string(&path).unwrap(), "5");
        let outcomes = saver.poll();
        assert!(matches!(
            outcomes.last(),
            Some(SaveOutcome::Saved { revision: 5, .. })
        ));
    }

    #[test]
    fn listings_show_folders_and_documents() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["b.md", "a10.jsonl", "a2.MD", "notes.txt", ".hidden.md"] {
            fs::write(dir.path().join(name), "").unwrap();
        }
        fs::create_dir(dir.path().join("zeta")).unwrap();
        let names = |hidden| -> Vec<String> {
            list(dir.path(), hidden, false)
                .unwrap()
                .into_iter()
                .map(|entry| entry.name)
                .collect()
        };
        assert_eq!(names(false), ["zeta", "a2.MD", "a10.jsonl", "b.md"]);
        assert_eq!(
            names(true),
            ["zeta", ".hidden.md", "a2.MD", "a10.jsonl", "b.md"]
        );
    }
}
