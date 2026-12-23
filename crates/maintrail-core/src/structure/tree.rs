//! The project's folders and files as the Explorer lists them.

use crate::model::Directive;
use crate::walk::ALWAYS_SKIP;
use serde::{Deserialize, Serialize};
use std::path::Path;

use super::Role;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeEntry {
    /// Repo-relative, `/` separators.
    pub path: String,
    pub is_dir: bool,
    /// A file an analyzer claimed (it has a role).
    pub is_source: bool,
    pub role: Option<Role>,
    /// Some entry reaches this source file through imports.
    pub reached: bool,
    /// The `"use client"` / `"use server"` a source file opens with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directive: Option<Directive>,
}

/// Every file and folder under `root`, sorted by path, honouring ignore
/// files and [`ALWAYS_SKIP`].
pub(super) fn list(root: &Path) -> Vec<(String, bool)> {
    let walker = ignore::WalkBuilder::new(root)
        .require_git(false)
        .hidden(false)
        .git_global(false)
        .filter_entry(|entry| {
            !(entry.file_type().is_some_and(|t| t.is_dir())
                && ALWAYS_SKIP.iter().any(|skip| entry.file_name() == *skip))
        })
        .build()
        .filter_map(Result::ok);
    let mut out: Vec<(String, bool)> = walker
        .filter(|e| e.depth() > 0)
        .map(|e| {
            let rel = e.path().strip_prefix(root).unwrap_or(e.path());
            let path = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            (path, e.file_type().is_some_and(|t| t.is_dir()))
        })
        .collect();
    out.sort();
    out
}
