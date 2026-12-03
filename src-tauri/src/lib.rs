//! CodeGraph desktop shell: a thin IPC layer over `codegraph-core`.

pub mod commands;

use codegraph_core::{CodeNode, GraphData};
use commands::{AppState, ProjectSummary};
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};

/// Analyzes `root_path` on a blocking-task thread and keeps the result in
/// managed state. `trusted` is part of the contract; it has no effect until
/// language servers arrive.
#[tauri::command]
async fn analyze_project(
    app: AppHandle,
    root_path: String,
    trusted: bool,
) -> Result<ProjectSummary, String> {
    let _ = trusted;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        commands::analyze_project(&state, &PathBuf::from(root_path))
    })
    .await
    .map_err(|e| format!("analysis failed: {e}"))
}

#[tauri::command]
fn list_entry_points(state: State<'_, AppState>) -> Result<Vec<CodeNode>, String> {
    commands::list_entry_points(&state)
}

#[tauri::command]
fn search_nodes(
    state: State<'_, AppState>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<CodeNode>, String> {
    commands::search_nodes(&state, &query, limit)
}

#[tauri::command]
fn get_workflow(
    state: State<'_, AppState>,
    root_id: String,
    max_depth: Option<usize>,
) -> Result<GraphData, String> {
    commands::get_workflow(&state, &root_id, max_depth)
}

#[tauri::command]
fn get_full_graph(state: State<'_, AppState>) -> Result<GraphData, String> {
    commands::get_full_graph(&state)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            analyze_project,
            list_entry_points,
            search_nodes,
            get_workflow,
            get_full_graph
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
