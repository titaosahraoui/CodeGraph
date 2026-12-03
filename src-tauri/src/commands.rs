//! The command layer: plain functions over [`AppState`], so they can be
//! tested without a Tauri runtime. The `#[tauri::command]` wrappers in
//! `lib.rs` only add threading and IPC.

pub use crate::export::{ExportContents, export_filter, write_export};
use crate::{editor, recent};
use codegraph_core::walk::SkippedFile;
use codegraph_core::{
    Analysis, AnalyzeError, CallEdge, CancelToken, CodeNode, GraphData, HeuristicResolver,
    JobControl, Phase, Progress, Resolution, analyze_job, reanalyze_job,
};
use serde::Serialize;
use std::ffi::OsStr;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// Identifies one analysis job; ids only grow.
pub type JobId = u64;

/// The open project, the running job and where the recent-projects list lives.
#[derive(Default)]
pub struct AppState {
    analysis: Mutex<Option<Arc<Analysis>>>,
    jobs: Mutex<Jobs>,
    /// `None` keeps no recent-projects list.
    recents_file: Option<PathBuf>,
}

#[derive(Default)]
struct Jobs {
    last_id: JobId,
    running: Option<(JobId, CancelToken)>,
}

/// A panic while holding a lock leaves the data intact: keep going.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl AppState {
    /// Keeps the recent-projects list in `file`.
    pub fn with_recents_file(file: PathBuf) -> Self {
        Self {
            recents_file: Some(file),
            ..Self::default()
        }
    }

    fn current(&self) -> Option<Arc<Analysis>> {
        lock(&self.analysis).clone()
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
    pub node_count: usize,
    pub edge_count: usize,
    /// Edges matched by name rather than confirmed by a language server.
    pub heuristic_edge_count: usize,
}

impl ProjectSummary {
    fn of(analysis: &Analysis) -> Self {
        let edges: Vec<&CallEdge> = analysis.graph.edges().collect();
        Self {
            root_path: analysis.project.root.display().to_string(),
            file_count: analysis.project.files.len(),
            skipped: analysis.project.skipped.clone(),
            entry_points: entry_points_of(analysis),
            node_count: analysis.graph.node_count(),
            edge_count: edges.len(),
            heuristic_edge_count: edges
                .iter()
                .filter(|e| e.resolution == Resolution::Heuristic)
                .count(),
        }
    }
}

/// An event a job emits; [`JobEvent::name`] is its IPC event name.
#[derive(Debug, Clone, Serialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
pub enum JobEvent {
    Progress {
        job_id: JobId,
        phase: Phase,
        done: usize,
        total: usize,
    },
    /// The job succeeded: `project` is now the open project.
    Snapshot {
        job_id: JobId,
        project: ProjectSummary,
    },
    /// Edges upgraded, added or removed (by id) once a language server answers.
    EdgesResolved {
        job_id: JobId,
        upgraded: Vec<CallEdge>,
        added: Vec<CallEdge>,
        removed: Vec<String>,
    },
    Error {
        job_id: JobId,
        message: String,
    },
    Cancelled {
        job_id: JobId,
    },
}

impl JobEvent {
    pub fn name(&self) -> &'static str {
        match self {
            JobEvent::Progress { .. } => "analysis://progress",
            JobEvent::Snapshot { .. } => "analysis://snapshot",
            JobEvent::EdgesResolved { .. } => "analysis://edges-resolved",
            JobEvent::Error { .. } => "analysis://error",
            JobEvent::Cancelled { .. } => "analysis://cancelled",
        }
    }
}

/// What a job analyzes.
#[derive(Debug, Clone)]
pub enum JobRequest {
    /// The project at this root, replacing the open one when it succeeds.
    Open(PathBuf),
    /// The open project again, re-parsing only files whose modified time changed.
    Reanalyze,
}

enum Work {
    Open(PathBuf),
    Reanalyze(Arc<Analysis>),
}

/// A started job, to [`Job::run`] on a blocking thread.
pub struct Job {
    id: JobId,
    cancel: CancelToken,
    work: Work,
}

/// Starts a job, cancelling the one running. Only one job runs at a time.
pub fn start_job(state: &AppState, request: JobRequest) -> Result<Job, String> {
    // Under the jobs lock: an open job finishing meanwhile cannot slip in
    // between reading the project and starting to re-analyze it.
    let mut jobs = lock(&state.jobs);
    let work = match request {
        JobRequest::Open(root) => Work::Open(root),
        JobRequest::Reanalyze => Work::Reanalyze(
            state
                .current()
                .ok_or_else(|| "no project is open".to_string())?,
        ),
    };
    if let Some((_, running)) = jobs.running.take() {
        running.cancel();
    }
    jobs.last_id += 1;
    let cancel = CancelToken::default();
    jobs.running = Some((jobs.last_id, cancel.clone()));
    Ok(Job {
        id: jobs.last_id,
        cancel,
        work,
    })
}

/// Asks job `job_id` to stop; does nothing if it is not the running job.
pub fn cancel_analysis(state: &AppState, job_id: JobId) {
    if let Some((id, cancel)) = &lock(&state.jobs).running
        && *id == job_id
    {
        cancel.cancel();
    }
}

impl Job {
    pub fn id(&self) -> JobId {
        self.id
    }

    /// Runs the job (blocking), emitting progress and then exactly one of
    /// snapshot, error or cancelled. On success the result becomes the open
    /// project and an opened root goes first in the recent-projects list.
    pub fn run(
        self,
        state: &AppState,
        emit: &(dyn Fn(JobEvent) + Sync),
    ) -> Result<ProjectSummary, String> {
        let job_id = self.id;
        let progress = |p: Progress| {
            emit(JobEvent::Progress {
                job_id,
                phase: p.phase,
                done: p.done,
                total: p.total,
            })
        };
        let control = JobControl {
            cancel: &self.cancel,
            progress: &progress,
        };
        let result = catch_unwind(AssertUnwindSafe(|| match &self.work {
            Work::Open(root) => analyze_job(root, &HeuristicResolver, &control),
            Work::Reanalyze(previous) => reanalyze_job(previous, &HeuristicResolver, &control),
        }));

        let outcome = {
            let mut jobs = lock(&state.jobs);
            let still_running = jobs.running.as_ref().is_some_and(|(id, _)| *id == job_id);
            if still_running {
                jobs.running = None;
            }
            match result {
                Ok(Ok(_)) if !still_running || self.cancel.is_cancelled() => Outcome::Cancelled,
                Ok(Ok(analysis)) => {
                    let summary = ProjectSummary::of(&analysis);
                    // Under the jobs lock, so no newer job can finish first.
                    *lock(&state.analysis) = Some(Arc::new(analysis));
                    Outcome::Opened(summary)
                }
                Ok(Err(AnalyzeError::Cancelled)) => Outcome::Cancelled,
                Ok(Err(e)) => Outcome::Failed(e.to_string()),
                Err(_) => Outcome::Failed("analysis failed unexpectedly".to_string()),
            }
        };

        match outcome {
            Outcome::Opened(summary) => {
                if let (Work::Open(_), Some(file)) = (&self.work, &state.recents_file) {
                    // A list that cannot be saved is not worth failing the job over.
                    let _ = recent::record(file, &summary.root_path);
                }
                emit(JobEvent::Snapshot {
                    job_id,
                    project: summary.clone(),
                });
                Ok(summary)
            }
            Outcome::Cancelled => {
                emit(JobEvent::Cancelled { job_id });
                Err(AnalyzeError::Cancelled.to_string())
            }
            Outcome::Failed(message) => {
                emit(JobEvent::Error {
                    job_id,
                    message: message.clone(),
                });
                Err(message)
            }
        }
    }
}

/// How a job ended.
enum Outcome {
    Opened(ProjectSummary),
    Cancelled,
    Failed(String),
}

/// Analyzes the project at `root` (blocking, no events) and makes it the open project.
pub fn analyze_project(state: &AppState, root: &Path) -> Result<ProjectSummary, String> {
    start_job(state, JobRequest::Open(root.to_path_buf()))?.run(state, &|_| {})
}

/// Project roots opened before, most recent first.
pub fn list_recent_projects(state: &AppState) -> Vec<String> {
    state
        .recents_file
        .as_deref()
        .map(recent::load)
        .unwrap_or_default()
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
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("cannot read {file_path}: {e}"))?;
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
    if !relative
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err(format!("not a project file: {file_path}"));
    }
    let not_found = |e: std::io::Error| format!("cannot read {file_path}: {e}");
    let canonical_root = root.canonicalize().map_err(not_found)?;
    let path = root.join(relative);
    if !path
        .canonicalize()
        .map_err(not_found)?
        .starts_with(&canonical_root)
    {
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
    match state.current() {
        Some(analysis) => f(&analysis),
        None => Err("no project is open".to_string()),
    }
}
