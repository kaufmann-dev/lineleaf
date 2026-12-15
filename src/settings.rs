//! Preferences kept between runs: the open folder, panel and view choices, and column widths.

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// Files whose column widths are remembered; older ones are forgotten.
const MAX_WIDTH_FILES: usize = 500;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MarkdownMode {
    #[default]
    Read,
    Edit,
    Split,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub folder: Option<PathBuf>,
    pub show_sidebar: bool,
    pub show_inspector: bool,
    pub show_hidden: bool,
    pub newest_first: bool,
    pub markdown_mode: MarkdownMode,
    pub table_filters: bool,
    pub table_wrap: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            folder: None,
            show_sidebar: true,
            show_inspector: true,
            show_hidden: false,
            newest_first: false,
            markdown_mode: MarkdownMode::Read,
            table_filters: false,
            table_wrap: false,
        }
    }
}

/// Where preferences are kept.
#[derive(Clone, Debug)]
pub struct Store {
    folder: PathBuf,
}

impl Store {
    /// The user's configuration folder for LineLeaf, if the system has one.
    pub fn default_location() -> Option<Self> {
        directories::ProjectDirs::from("dev", "kaufmann", "LineLeaf").map(|dirs| Self {
            folder: dirs.config_dir().to_path_buf(),
        })
    }

    pub fn at(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
        }
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        let result = (|| -> std::io::Result<()> {
            fs::create_dir_all(&self.folder)?;
            let mut temp = tempfile::NamedTempFile::new_in(&self.folder)?;
            temp.write_all(bytes)?;
            temp.persist(self.folder.join(name))
                .map_err(|error| error.error)?;
            Ok(())
        })();
        if let Err(error) = result {
            eprintln!("LineLeaf could not save {name}: {error}");
        }
    }

    pub fn load(&self) -> Settings {
        fs::read_to_string(self.folder.join("settings.toml"))
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, settings: &Settings) {
        if let Ok(text) = toml::to_string(settings) {
            self.write("settings.toml", text.as_bytes());
        }
    }

    fn all_widths(&self) -> IndexMap<String, HashMap<String, f32>> {
        fs::read(self.folder.join("columns.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// The column widths the user chose for a table.
    pub fn widths(&self, file: &Path) -> HashMap<String, f32> {
        self.all_widths()
            .shift_remove(&file.to_string_lossy().into_owned())
            .unwrap_or_default()
            .into_iter()
            .filter(|(_, width)| width.is_finite() && *width > 0.0)
            .collect()
    }

    pub fn save_widths(&self, file: &Path, widths: &HashMap<String, f32>) {
        let mut all = self.all_widths();
        let key = file.to_string_lossy().into_owned();
        all.shift_remove(&key);
        if !widths.is_empty() {
            all.insert(key, widths.clone());
        }
        while all.len() > MAX_WIDTH_FILES {
            all.shift_remove_index(0);
        }
        if let Ok(bytes) = serde_json::to_vec(&all) {
            self.write("columns.json", &bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_and_widths_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        assert_eq!(store.load(), Settings::default());
        let settings = Settings {
            folder: Some("/notes".into()),
            markdown_mode: MarkdownMode::Split,
            ..Settings::default()
        };
        store.save(&settings);
        assert_eq!(store.load(), settings);
        let file = Path::new("/notes/a.jsonl");
        store.save_widths(file, &HashMap::from([("name".into(), 140.0)]));
        assert_eq!(store.widths(file)["name"], 140.0);
        assert!(store.widths(Path::new("/other.jsonl")).is_empty());
    }
}
