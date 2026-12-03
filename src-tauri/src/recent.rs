//! The recent-projects list: project root paths in a JSON file in app data,
//! most recent first.

use std::path::Path;

/// How many projects the list keeps.
pub const MAX_RECENT: usize = 10;

/// The list in `file`; empty when it is missing or unreadable.
pub fn load(file: &Path) -> Vec<String> {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Puts `root` first in the list in `file`, creating the file's folder.
pub fn record(file: &Path, root: &str) -> std::io::Result<()> {
    let mut list = load(file);
    list.retain(|r| r != root);
    list.insert(0, root.to_string());
    list.truncate(MAX_RECENT);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_string_pretty(&list).map_err(std::io::Error::other)?;
    std::fs::write(file, json)
}
