//! The command layer: plain functions over [`AppState`], so they can be
//! tested without a Tauri runtime. The `#[tauri::command]` wrappers in
//! `lib.rs` only add threading and IPC.

use codegraph_core::walk::SkippedFile;
use codegraph_core::{Analysis, CodeNode, GraphData, HeuristicResolver};
use serde::Serialize;
use std::path::Path;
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
