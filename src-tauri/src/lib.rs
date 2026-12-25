//! Maintrail desktop shell: a thin IPC layer over `maintrail-core`.

pub mod commands;
mod editor;
mod export;
mod recent;
pub mod servers;
mod trust;

use commands::{AppState, ExportContents, JobEvent, JobId, JobRequest};
use maintrail_core::{CodeNode, GraphData, Language};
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
/// replaces the open one when it succeeds. Whether its language servers may
/// run its code is remembered per project (see `set_project_trust`).
#[tauri::command]
fn analyze_project(app: AppHandle, root_path: String) -> Result<JobId, String> {
    spawn_job(app, JobRequest::Open(PathBuf::from(root_path)))
}

/// Trusts the open project or not, then re-analyzes it so its language
/// servers restart with the matching settings. Resolves to the job id.
#[tauri::command]
fn set_project_trust(app: AppHandle, trusted: bool) -> Result<JobId, String> {
    commands::set_project_trust(&app.state::<AppState>(), trusted)?;
    spawn_job(app, JobRequest::Reanalyze)
}

/// Each known language server and whether it is installed (it runs
/// `--version` checks, so off the IPC thread).
#[tauri::command]
async fn list_language_servers(app: AppHandle) -> Result<Vec<servers::ServerInfo>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let app_data = state.app_data().ok_or("no app-data folder")?;
        Ok(servers::list_installed(app_data))
    })
    .await
    .map_err(|e| format!("listing language servers failed: {e}"))?
}

/// A step of a language-server install, as `servers://install-progress`.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallProgress {
    language: Language,
    #[serde(flatten)]
    step: maintrail_lsp::InstallStep,
}

/// Installs `language`'s server into app data, emitting
/// `servers://install-progress`. The open project's servers stop, so its
/// next analysis picks the new one up.
#[tauri::command]
async fn install_language_server(app: AppHandle, language: Language) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let app_data = state.app_data().ok_or("no app-data folder")?.to_path_buf();
        servers::install(language, &app_data, &|step| {
            let _ = app.emit(
                "servers://install-progress",
                InstallProgress { language, step },
            );
        })?;
        state.shutdown_servers();
        Ok(())
    })
    .await
    .map_err(|e| format!("installing failed: {e}"))?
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
fn get_symbol_details(state: State<'_, AppState>, node_id: String) -> Result<GraphData, String> {
    commands::get_symbol_details(&state, &node_id)
}

#[tauri::command]
fn get_full_graph(state: State<'_, AppState>) -> Result<GraphData, String> {
    commands::get_full_graph(&state)
}

#[tauri::command]
fn get_overview(
    state: State<'_, AppState>,
    expanded: Vec<String>,
) -> Result<maintrail_core::structure::MapView, String> {
    commands::get_overview(&state, &expanded)
}

#[tauri::command]
fn get_folder_view(
    state: State<'_, AppState>,
    path: String,
) -> Result<maintrail_core::structure::MapView, String> {
    commands::get_folder_view(&state, &path)
}

#[tauri::command]
fn get_file_view(
    state: State<'_, AppState>,
    path: String,
) -> Result<maintrail_core::structure::FileView, String> {
    commands::get_file_view(&state, &path)
}

/// Fetches cached on-demand hover return-type signatures off the IPC thread.
#[tauri::command]
async fn get_hover_signatures(
    app: AppHandle,
    node_ids: Vec<String>,
) -> Result<commands::HoverSignaturesResponse, String> {
    tauri::async_runtime::spawn_blocking(move || {
        commands::get_hover_signatures(&app.state::<AppState>(), &node_ids)
    })
    .await
    .map_err(|e| format!("fetching hover signatures failed: {e}"))?
}

#[tauri::command]
fn get_project_tree(
    state: State<'_, AppState>,
) -> Result<Vec<maintrail_core::structure::TreeEntry>, String> {
    commands::get_project_tree(&state)
}

#[tauri::command]
fn get_file_details(
    state: State<'_, AppState>,
    path: String,
) -> Result<maintrail_core::structure::FileDetails, String> {
    commands::get_file_details(&state, &path)
}

#[tauri::command]
fn get_folder_details(
    state: State<'_, AppState>,
    path: String,
) -> Result<maintrail_core::structure::FolderDetails, String> {
    commands::get_folder_details(&state, &path)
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

/// Asks where to save `file_name` (offering its extension) and writes
/// `contents` there. The dialog runs here, so the page cannot pick a path
/// on its own. Resolves to the chosen path, or `None` when the user cancels.
#[tauri::command]
async fn save_export(
    app: AppHandle,
    file_name: String,
    contents: ExportContents,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = app
            .dialog()
            .file()
            .set_title("Export graph")
            .set_file_name(&file_name);
        if let Some((label, ext)) = commands::export_filter(&file_name) {
            dialog = dialog.add_filter(label, &[ext.as_str()]);
        }
        let Some(chosen) = dialog.blocking_save_file() else {
            return Ok(None);
        };
        let path = chosen.into_path().map_err(|e| e.to_string())?;
        commands::write_export(&path, contents)?;
        Ok(Some(path.display().to_string()))
    })
    .await
    .map_err(|e| format!("export failed: {e}"))?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            app.manage(AppState::in_folder(app.path().app_data_dir()?));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            analyze_project,
            set_project_trust,
            list_language_servers,
            install_language_server,
            reanalyze,
            cancel_analysis,
            list_recent_projects,
            save_export,
            list_entry_points,
            search_nodes,
            get_workflow,
            get_full_graph,
            get_symbol_details,
            get_overview,
            get_folder_view,
            get_file_view,
            get_hover_signatures,
            get_project_tree,
            get_file_details,
            get_folder_details,
            read_snippet,
            open_in_editor
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            // Language servers are child processes: stop them on the way out.
            if let tauri::RunEvent::Exit = event {
                app.state::<AppState>().shutdown_servers();
            }
        });
}
