//! The command layer: plain functions over [`AppState`], so they can be
//! tested without a Tauri runtime. The `#[tauri::command]` wrappers in
//! `lib.rs` only add threading and IPC.

use codegraph_core::walk::SkippedFile;
use codegraph_core::{Analysis, CodeNode, GraphData, HeuristicResolver};
use serde::Serialize;
use crate::editor;
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// The currently open project. Opening another one replaces it.
#[derive(Default)]
pub struct AppState {
    analysis: Mutex<Option<Analysis>>,
}

impl AppState {
    fn lock(&self) -> MutexGuard<'_, Option<Analysis>> {
        // A panic while holding the lock leaves the data intact: keep going.
        self.analysis.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// What the front end needs right after analysis.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    pub root_path: String,
    pub file_count: usize,
    pub skipped: Vec<SkippedFile>,
    pub entry_points: Vec<CodeNode>,
}

/// Analyzes the project at `root` (blocking) and makes it the open project.
pub fn analyze_project(state: &AppState, root: &Path) -> ProjectSummary {
    let analysis = codegraph_core::analyze(root, &HeuristicResolver);
    let summary = ProjectSummary {
        root_path: root.display().to_string(),
        file_count: analysis.project.files.len(),
        skipped: analysis.project.skipped.clone(),
        entry_points: entry_points_of(&analysis),
    };
    *state.lock() = Some(analysis);
    summary
}

pub fn list_entry_points(state: &AppState) -> Result<Vec<CodeNode>, String> {
    with_analysis(state, |a| Ok(entry_points_of(a)))
}

/// How many search results come back when the caller names no limit.
pub const DEFAULT_SEARCH_LIMIT: usize = 50;

/// Functions and methods matching `query`, best matches first.
pub fn search_nodes(
    state: &AppState,
    query: &str,
    limit: Option<usize>,
) -> Result<Vec<CodeNode>, String> {
    with_analysis(state, |a| {
        Ok(a.graph
            .search_nodes(query, limit.unwrap_or(DEFAULT_SEARCH_LIMIT))
            .into_iter()
            .cloned()
            .collect())
    })
}

/// The downstream workflow from `root_id`, up to `max_depth` hops.
pub fn get_workflow(
    state: &AppState,
    root_id: &str,
    max_depth: Option<usize>,
) -> Result<GraphData, String> {
    with_analysis(state, |a| {
        a.graph
            .workflow(root_id, max_depth)
            .ok_or_else(|| format!("unknown node: {root_id}"))
    })
}

/// Every node and edge of the open project.
pub fn get_full_graph(state: &AppState) -> Result<GraphData, String> {
    with_analysis(state, |a| Ok(a.graph.full()))
}

/// Lines `line_range` (1-based, inclusive) of the project file `file_path`.
/// Only files inside the open project can be read.
pub fn read_snippet(
    state: &AppState,
    file_path: &str,
    line_range: (usize, usize),
) -> Result<String, String> {
    let (start, end) = line_range;
    if start == 0 || start > end {
        return Err(format!("invalid line range {start}-{end}"));
    }
    with_analysis(state, |a| {
        let path = project_file(&a.project.root, file_path)?;
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("cannot read {file_path}: {e}"))?;
        Ok(text
            .lines()
            .skip(start - 1)
            .take(end - start + 1)
            .collect::<Vec<_>>()
            .join("\n"))
    })
}

/// `file_path` (repo-relative) resolved inside `root`, refusing any path
/// that would leave it, through `..`, an absolute path or a symlink.
fn project_file(root: &Path, file_path: &str) -> Result<PathBuf, String> {
    let relative = Path::new(file_path);
    if !relative.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(format!("not a project file: {file_path}"));
    }
    let not_found = |e: std::io::Error| format!("cannot read {file_path}: {e}");
    let canonical_root = root.canonicalize().map_err(not_found)?;
    let path = root.join(relative);
    if !path.canonicalize().map_err(not_found)?.starts_with(&canonical_root) {
        return Err(format!("not a project file: {file_path}"));
    }
    // Not the canonical form: on Windows that is a `\?\` path editors reject.
    Ok(path)
}

/// Opens the project file `file_path` at `line` in VS Code (`code -g file:line`).
pub fn open_in_editor(state: &AppState, file_path: &str, line: usize) -> Result<(), String> {
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    open_in_editor_with(state, file_path, line, &path_var)
}

/// [`open_in_editor`], looking for `code` in `path_var` instead of `PATH`.
pub fn open_in_editor_with(
    state: &AppState,
    file_path: &str,
    line: usize,
    path_var: &OsStr,
) -> Result<(), String> {
    // Resolve under the lock, launch after releasing it: `code` may take a moment.
    let path = with_analysis(state, |a| project_file(&a.project.root, file_path))?;
    editor::open_at_line(&path, line, path_var)
}

fn entry_points_of(analysis: &Analysis) -> Vec<CodeNode> {
    analysis.graph.entry_points().into_iter().cloned().collect()
}

fn with_analysis<T>(
    state: &AppState,
    f: impl FnOnce(&Analysis) -> Result<T, String>,
) -> Result<T, String> {
    match state.lock().as_ref() {
        Some(analysis) => f(analysis),
        None => Err("no project is open".to_string()),
    }
}
