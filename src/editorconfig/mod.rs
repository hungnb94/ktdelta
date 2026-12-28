//! `.editorconfig` lookup: the file's folder and its parents, nearest wins.

mod code_style;
mod glob;
mod parse;
mod properties;

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use parse::EditorConfigFile;

pub use code_style::CodeStyle;
pub use properties::{BodyExpressionWrapping, Config, EndOfLine, OFF};

/// Parsed `.editorconfig` files by folder, shared between threads.
#[derive(Debug, Default)]
pub struct EditorConfigCache {
    folders: Mutex<HashMap<PathBuf, Option<Arc<EditorConfigFile>>>>,
}

impl EditorConfigCache {
    /// The configuration of the file at `path`.
    pub fn config_for(&self, path: &Path) -> io::Result<Config> {
        Ok(Config::from_properties(&self.properties_for(path)?))
    }

    /// The properties that apply to the file at `path`.
    pub fn properties_for(&self, path: &Path) -> io::Result<HashMap<String, String>> {
        let path = std::path::absolute(path)?;
        let mut applicable = Vec::new();
        for folder in path.ancestors().skip(1) {
            if let Some(file) = self.load(folder)? {
                let root = file.root;
                applicable.push((folder, file));
                if root {
                    break;
                }
            }
        }
        let mut properties = HashMap::new();
        for (folder, file) in applicable.iter().rev() {
            let Ok(relative) = path.strip_prefix(folder) else {
                continue;
            };
            let relative = relative.to_string_lossy();
            for section in &file.sections {
                if glob::section_matches(&section.pattern, &relative) {
                    properties.extend(section.properties.iter().cloned());
                }
            }
        }
        Ok(properties)
    }

    fn load(&self, folder: &Path) -> io::Result<Option<Arc<EditorConfigFile>>> {
        let mut folders = self.folders.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(cached) = folders.get(folder) {
            return Ok(cached.clone());
        }
        let path = folder.join(".editorconfig");
        let file = if path.is_file() {
            let bytes = std::fs::read(&path)?;
            Some(Arc::new(parse::parse(&String::from_utf8_lossy(&bytes))))
        } else {
            None
        };
        folders.insert(folder.to_path_buf(), file.clone());
        Ok(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_file_wins_and_root_stops_the_search() {
        let base = std::env::temp_dir().join(format!("ktdelta-ec-{}", std::process::id()));
        let project = base.join("project");
        std::fs::create_dir_all(project.join("app")).unwrap();
        std::fs::write(base.join(".editorconfig"), "[*]\nouter = 1\n").unwrap();
        std::fs::write(
            project.join(".editorconfig"),
            "root = true\n[*]\nindent_size = 4\nmax_line_length = 100\n",
        )
        .unwrap();
        std::fs::write(
            project.join("app/.editorconfig"),
            "[*.kt]\nindent_size = 2\n",
        )
        .unwrap();

        let cache = EditorConfigCache::default();
        let properties = cache.properties_for(&project.join("app/A.kt")).unwrap();
        std::fs::remove_dir_all(&base).unwrap();

        assert_eq!(properties.get("indent_size").map(String::as_str), Some("2"));
        assert_eq!(
            properties.get("max_line_length").map(String::as_str),
            Some("100")
        );
        assert_eq!(properties.get("outer"), None);
    }
}
