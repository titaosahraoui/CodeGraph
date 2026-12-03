//! Which projects the user trusts to run their own code (build scripts,
//! proc macros): project roots in a JSON file in app data.

use std::path::Path;

/// The trusted roots in `file`; none when it is missing or unreadable.
pub fn load(file: &Path) -> Vec<String> {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn is_trusted(file: &Path, root: &str) -> bool {
    load(file).iter().any(|r| same_root(r, root))
}

/// Whether two roots name the same folder: on Windows, paths ignore case
/// and either slash.
pub fn same_root(a: &str, b: &str) -> bool {
    if cfg!(windows) {
        a.replace('\\', "/")
            .eq_ignore_ascii_case(&b.replace('\\', "/"))
    } else {
        a == b
    }
}

/// Marks `root` trusted or not in `file`, creating the file's folder.
pub fn set(file: &Path, root: &str, trusted: bool) -> std::io::Result<()> {
    let mut roots = load(file);
    roots.retain(|r| !same_root(r, root));
    if trusted {
        roots.push(root.to_string());
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_string_pretty(&roots).map_err(std::io::Error::other)?;
    std::fs::write(file, json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trust_is_kept_per_folder_whatever_the_path_spelling_on_windows() {
        let dir = tempfile::TempDir::new().unwrap();
        let file = dir.path().join("trusted-projects.json");
        set(&file, "C:/Work/App", true).unwrap();

        assert!(is_trusted(&file, "C:/Work/App"));
        assert!(!is_trusted(&file, "C:/Work/Other"));
        assert_eq!(is_trusted(&file, "c:\\work\\app"), cfg!(windows));

        set(&file, "C:/Work/App", false).unwrap();
        assert!(!is_trusted(&file, "C:/Work/App"));
    }
}
