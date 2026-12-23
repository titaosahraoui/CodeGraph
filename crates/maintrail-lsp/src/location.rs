//! Between project files and the URIs and positions a server speaks in.

use lsp_types::{GotoDefinitionResponse, Position, Url};
use maintrail_core::walk::ProjectAnalysis;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The analyzed files of a project, found again from the URIs a server
/// answers with.
pub(crate) struct ProjectFiles {
    root: PathBuf,
    /// The root as compared: `/` separators, trailing `/`, folded case on
    /// Windows (where paths ignore case and servers vary the drive letter's).
    root_key: String,
    /// Folded repo-relative path → the path as the analysis spells it.
    files: HashMap<String, String>,
}

impl ProjectFiles {
    pub fn new(root: &Path, project: &ProjectAnalysis) -> Self {
        let mut root_key = fold(&slashes(root));
        if !root_key.ends_with('/') {
            root_key.push('/');
        }
        Self {
            root: root.to_path_buf(),
            root_key,
            files: project
                .files
                .iter()
                .map(|f| (fold(&f.file_path), f.file_path.clone()))
                .collect(),
        }
    }

    pub fn uri(&self, file_path: &str) -> Option<Url> {
        Url::from_file_path(self.root.join(file_path)).ok()
    }

    /// Where `uri` is: outside the project (including `<root>/node_modules/**`
    /// and nested `node_modules/**`), or in it (in an analyzed file, or one
    /// that was not analyzed).
    pub fn place(&self, uri: &Url) -> Place<'_> {
        let Ok(path) = uri.to_file_path() else {
            return Place::Outside;
        };
        let key = fold(&slashes(&path));
        match key.strip_prefix(&self.root_key) {
            Some(rel) if !rel.split('/').any(|c| c == ".." || c == "node_modules") => {
                Place::Inside(self.files.get(rel).map(String::as_str))
            }
            _ => Place::Outside,
        }
    }
}

/// Normalized `/` lowercased path string for inspecting external package paths
/// (such as `node_modules/@types/react/` or `typescript/lib/lib.*.d.ts`).
pub(crate) fn path_key(uri: &Url) -> Option<String> {
    let path = uri.to_file_path().ok()?;
    Some(slashes(&path).to_ascii_lowercase())
}

/// Where a location is, relative to the project.
pub(crate) enum Place<'a> {
    Outside,
    /// In the project root, in this analyzed file if it is one.
    Inside(Option<&'a str>),
}

fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn fold(path: &str) -> String {
    if cfg!(windows) {
        path.to_lowercase()
    } else {
        path.to_string()
    }
}

/// The locations a definition or implementation answer points at: the
/// name's position for a link, the range start for a plain location.
pub(crate) fn locations(answer: Value) -> Vec<(Url, Position)> {
    match serde_json::from_value::<Option<GotoDefinitionResponse>>(answer) {
        Ok(Some(GotoDefinitionResponse::Scalar(l))) => vec![(l.uri, l.range.start)],
        Ok(Some(GotoDefinitionResponse::Array(ls))) => {
            ls.into_iter().map(|l| (l.uri, l.range.start)).collect()
        }
        Ok(Some(GotoDefinitionResponse::Link(ls))) => ls
            .into_iter()
            .map(|l| (l.target_uri, l.target_selection_range.start))
            .collect(),
        _ => Vec::new(),
    }
}
