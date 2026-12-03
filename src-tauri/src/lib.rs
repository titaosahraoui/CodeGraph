//! CodeGraph desktop shell: a thin IPC layer over `codegraph-core`.

pub mod commands;
mod editor;
mod recent;

use codegraph_core::{CodeNode, GraphData};
use commands::{AppState, JobEvent, JobId, JobRequest};
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager, State};

/// Starts `request` on a blocking-task thread, its events going to the
/// front end, and returns its id at once.
fn spawn_job(app: AppHandle, request: JobRequest) -> Result<JobId, String> {
    let job = commands::start_job(&app.state::<AppState>(), request)?;
    let id = job.id();
    tauri::async_runtime::spawn_blocking(move || {
        let emit = |event: JobEvent| {
            let _ = app.emit(event.name(), &event);
        };
        let _ = job.run(&app.state::<AppState>(), &emit);
    });
    Ok(id)
}

/// Starts analyzing `root_path` (see `analysis://*` events); the project
/// replaces the open one when it succeeds. `trusted` is part of the
/// contract; it has no effect until language servers arrive.
#[tauri::command]
fn analyze_project(app: AppHandle, root_path: String, trusted: bool) -> Result<JobId, String> {
    let _ = trusted;
    spawn_job(app, JobRequest::Open(PathBuf::from(root_path)))
}

/// Starts re-analyzing the open project, re-parsing only changed files.
#[tauri::command]
fn reanalyze(app: AppHandle) -> Result<JobId, String> {
    spawn_job(app, JobRequest::Reanalyze)
}

#[tauri::command]
fn cancel_analysis(state: State<'_, AppState>, job_id: JobId) {
    commands::cancel_analysis(&state, job_id);
}

#[tauri::command]
fn list_recent_projects(state: State<'_, AppState>) -> Vec<String> {
    commands::list_recent_projects(&state)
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

/// Reads the file on a blocking-task thread, off the IPC thread.
#[tauri::command]
async fn read_snippet(
    app: AppHandle,
    file_path: String,
    line_range: (usize, usize),
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        commands::read_snippet(&app.state::<AppState>(), &file_path, line_range)
    })
    .await
    .map_err(|e| format!("reading the snippet failed: {e}"))?
}

/// Waits for the `code` launcher on a blocking-task thread.
#[tauri::command]
async fn open_in_editor(app: AppHandle, file_path: String, line: usize) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        commands::open_in_editor(&app.state::<AppState>(), &file_path, line)
    })
    .await
    .map_err(|e| format!("opening the editor failed: {e}"))?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            app.manage(AppState::with_recents_file(
                data_dir.join("recent-projects.json"),
            ));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            analyze_project,
            reanalyze,
            cancel_analysis,
            list_recent_projects,
            list_entry_points,
            search_nodes,
            get_workflow,
            get_full_graph,
            read_snippet,
            open_in_editor
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
