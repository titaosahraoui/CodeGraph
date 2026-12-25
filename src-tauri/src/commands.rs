//! The command layer: plain functions over [`AppState`], so they can be
//! tested without a Tauri runtime. The `#[tauri::command]` wrappers in
//! `lib.rs` only add threading and IPC.

pub use crate::export::{ExportContents, export_filter, write_export};
use crate::servers::{ResolverFactory, ServerResolver, detecting_resolvers};
use crate::{editor, recent, trust};
use maintrail_core::structure::{
    FileDetails, FileView, FolderDetails, ImportEdge, MapView, TreeEntry,
};
use maintrail_core::walk::{ProjectAnalysis, SkippedFile};
use maintrail_core::{
    Analysis, AnalyzeError, CallEdge, CancelToken, CodeNode, GraphData, HeuristicResolver,
    JobControl, MetadataUpgrades, Phase, Progress, Resolution, analyze_job, reanalyze_job,
};
use maintrail_lsp::{LanguageStatus, LspOptions, LspResolver, Servers};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::ffi::OsStr;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// Identifies one analysis job; ids only grow.
pub type JobId = u64;

/// The open project, the running job, the open project's language servers
/// and where lists kept between runs live.
pub struct AppState {
    analysis: Mutex<Option<Arc<Analysis>>>,
    jobs: Mutex<Jobs>,
    /// `None` keeps no recent-projects list.
    recents_file: Option<PathBuf>,
    /// `None` remembers trust only while the app runs.
    trust_file: Option<PathBuf>,
    /// Trust given while the app runs, when there is no trust file.
    trusted_now: Mutex<Vec<String>>,
    /// Where servers are installed; `None` installs nowhere.
    app_data: Option<PathBuf>,
    make_resolver: Box<ResolverFactory>,
    resolver: Mutex<Option<OpenServers>>,
}

/// The open project's servers: started for `root`, trusted or not.
struct OpenServers {
    root: PathBuf,
    trusted: bool,
    resolver: Arc<dyn ServerResolver>,
}

impl Default for AppState {
    /// No lists kept on disk and no language servers.
    fn default() -> Self {
        Self {
            analysis: Mutex::default(),
            jobs: Mutex::default(),
            recents_file: None,
            trust_file: None,
            trusted_now: Mutex::default(),
            app_data: None,
            make_resolver: Box::new(|root, trusted| {
                Arc::new(LspResolver::new(
                    root,
                    trusted,
                    Servers::none(),
                    LspOptions::default(),
                ))
            }),
            resolver: Mutex::default(),
        }
    }
}

#[derive(Debug, Default)]
struct Jobs {
    last_id: JobId,
    revision: u64,
    running: Option<(JobId, CancelToken)>,
}

impl Jobs {
    fn next_revision(&mut self) -> u64 {
        self.revision += 1;
        self.revision
    }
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

    /// Keeps recent and trusted projects in `app_data`, installs servers
    /// there, and uses the servers found there or on PATH.
    pub fn in_folder(app_data: PathBuf) -> Self {
        Self {
            recents_file: Some(app_data.join("recent-projects.json")),
            trust_file: Some(app_data.join("trusted-projects.json")),
            make_resolver: detecting_resolvers(&app_data),
            app_data: Some(app_data),
            ..Self::default()
        }
    }

    /// Makes each project's servers with `make` instead.
    pub fn with_resolvers(
        mut self,
        make: impl Fn(&Path, bool) -> Arc<dyn ServerResolver> + Send + Sync + 'static,
    ) -> Self {
        self.make_resolver = Box::new(make);
        self
    }

    pub fn app_data(&self) -> Option<&Path> {
        self.app_data.as_deref()
    }

    fn current(&self) -> Option<Arc<Analysis>> {
        lock(&self.analysis).clone()
    }

    fn is_trusted(&self, root: &str) -> bool {
        match &self.trust_file {
            Some(file) => trust::is_trusted(file, root),
            None => lock(&self.trusted_now)
                .iter()
                .any(|r| trust::same_root(r, root)),
        }
    }

    /// The servers for `root`: the running ones when they were started for
    /// it with the same trust, else new ones (stopping the others).
    fn resolver_for(&self, root: &Path, trusted: bool) -> Arc<dyn ServerResolver> {
        let mut slot = lock(&self.resolver);
        if let Some(open) = &*slot
            && open.root == root
            && open.trusted == trusted
        {
            return Arc::clone(&open.resolver);
        }
        let resolver = (self.make_resolver)(root, trusted);
        let old = slot.replace(OpenServers {
            root: root.to_path_buf(),
            trusted,
            resolver: Arc::clone(&resolver),
        });
        drop(slot);
        if let Some(old) = old {
            old.resolver.shutdown();
        }
        resolver
    }

    /// Returns the already-open resolver for `root`, without starting one.
    fn active_resolver_for(&self, root: &Path) -> Option<Arc<dyn ServerResolver>> {
        let slot = lock(&self.resolver);
        slot.as_ref()
            .filter(|open| open.root == root)
            .map(|open| Arc::clone(&open.resolver))
    }

    /// Stops the open project's servers (on quit, or after installing one
    /// so the next analysis finds it).
    pub fn shutdown_servers(&self) {
        let old = lock(&self.resolver).take();
        if let Some(old) = old {
            old.resolver.shutdown();
        }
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
    /// Whether its language servers may run its code (build scripts, proc macros).
    pub trusted: bool,
}

/// How many edges `analysis` has, and how many of them are heuristic.
fn edge_counts(analysis: &Analysis) -> (usize, usize) {
    analysis.graph.edges().fold((0, 0), |(all, heuristic), e| {
        (
            all + 1,
            heuristic + usize::from(e.resolution == Resolution::Heuristic),
        )
    })
}

impl ProjectSummary {
    fn of(analysis: &Analysis, trusted: bool) -> Self {
        let (edge_count, heuristic_edge_count) = edge_counts(analysis);
        Self {
            trusted,
            root_path: analysis.project.root.display().to_string(),
            file_count: analysis.project.files.len(),
            skipped: analysis.project.skipped.clone(),
            entry_points: entry_points_of(analysis),
            node_count: analysis.graph.node_count(),
            edge_count,
            heuristic_edge_count,
        }
    }
}

/// Response payload for `get_hover_signatures` (ADR 0006).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HoverSignaturesResponse {
    pub revision: u64,
    pub signatures: BTreeMap<String, String>,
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
        revision: u64,
        project: ProjectSummary,
    },
    /// Edges upgraded, added or removed (by id) once a language server
    /// answers, after the snapshot; with the project's new edge counts.
    EdgesResolved {
        job_id: JobId,
        revision: u64,
        upgraded: Vec<CallEdge>,
        added: Vec<CallEdge>,
        removed: Vec<String>,
        edge_count: usize,
        heuristic_edge_count: usize,
    },
    /// Atomic node archetype/confidence and implicit `isTypeOnly` import-edge
    /// upgrades after a language pass completes (ADR 0006).
    MetadataUpgraded {
        job_id: JobId,
        revision: u64,
        nodes: Vec<CodeNode>,
        import_edges: Vec<ImportEdge>,
    },
    /// How each language's servers did, once they are done (not when cancelled).
    ResolverStatus {
        job_id: JobId,
        revision: u64,
        languages: Vec<LanguageStatus>,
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
            JobEvent::MetadataUpgraded { .. } => "analysis://metadata-upgraded",
            JobEvent::ResolverStatus { .. } => "analysis://resolver-status",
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
    /// project and an opened root goes first in the recent-projects list;
    /// then the language-server stage runs (see [`Job::resolve_with_servers`]).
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
            let still_running = is_running(&jobs, job_id);
            let outcome = match result {
                Ok(Ok(_)) if !still_running || self.cancel.is_cancelled() => Outcome::Cancelled,
                Ok(Ok(analysis)) => {
                    let analysis = Arc::new(analysis);
                    let trusted = state.is_trusted(&analysis.project.root.display().to_string());
                    let summary = ProjectSummary::of(&analysis, trusted);
                    let revision = jobs.next_revision();
                    // Under the jobs lock, so no newer job can finish first.
                    *lock(&state.analysis) = Some(Arc::clone(&analysis));
                    Outcome::Opened(summary, analysis, revision)
                }
                Ok(Err(AnalyzeError::Cancelled)) => Outcome::Cancelled,
                Ok(Err(e)) => Outcome::Failed(e.to_string()),
                Err(_) => Outcome::Failed("analysis failed unexpectedly".to_string()),
            };
            // An opened project's job runs on, into the language-server stage.
            if still_running && !matches!(outcome, Outcome::Opened(..)) {
                jobs.running = None;
            }
            outcome
        };

        match outcome {
            Outcome::Opened(summary, analysis, revision) => {
                if let (Work::Open(_), Some(file)) = (&self.work, &state.recents_file) {
                    // A list that cannot be saved is not worth failing the job over.
                    let _ = recent::record(file, &summary.root_path);
                }
                emit(JobEvent::Snapshot {
                    job_id,
                    revision,
                    project: summary.clone(),
                });
                self.resolve_with_servers(state, analysis, summary.trusted, emit);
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

impl Job {
    /// The language-server stage, after the heuristic snapshot: asks the
    /// project's servers about every call, and as answers arrive makes the
    /// refined graph the open project and emits the edges that changed.
    /// Ends with the servers' status (unless cancelled) and a `done` progress,
    /// unless a newer job took over meanwhile.
    fn resolve_with_servers(
        &self,
        state: &AppState,
        base: Arc<Analysis>,
        trusted: bool,
        emit: &(dyn Fn(JobEvent) + Sync),
    ) {
        let job_id = self.id;
        let resolver = state.resolver_for(&base.project.root, trusted);
        if let Work::Reanalyze(previous) = &self.work {
            resolver.invalidate_hover_cache();
            resolver.files_changed(&changed_files(&previous.project, &base.project));
        }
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
        struct PassState {
            answers: HashMap<maintrail_core::SiteRef, maintrail_core::SiteAnswer>,
            applied_metadata: MetadataUpgrades,
            shown: Arc<Analysis>,
        }
        let pass = std::cell::RefCell::new(PassState {
            answers: HashMap::new(),
            applied_metadata: MetadataUpgrades::default(),
            shown: Arc::clone(&base),
        });
        let statuses = resolver.resolve_pass2(
            &base.project,
            &base.index,
            &base.imports.ambiguous_imports,
            &control,
            &mut |batch| {
                let mut p = pass.borrow_mut();
                p.answers.extend(batch);
                let next = Arc::new(base.with_answers_and_metadata(&p.answers, &p.applied_metadata));
                let changes = next.graph.changes_from(&p.shown.graph);
                let revision = {
                    let mut jobs = lock(&state.jobs);
                    if !is_running(&jobs, job_id) || self.cancel.is_cancelled() {
                        return;
                    }
                    *lock(&state.analysis) = Some(Arc::clone(&next));
                    (!changes.is_empty()).then(|| jobs.next_revision())
                };
                p.shown = next;
                if let Some(revision) = revision {
                    let (edge_count, heuristic_edge_count) = edge_counts(&p.shown);
                    emit(JobEvent::EdgesResolved {
                        job_id,
                        revision,
                        upgraded: changes.upgraded,
                        added: changes.added,
                        removed: changes.removed,
                        edge_count,
                        heuristic_edge_count,
                    });
                }
            },
            &mut |meta| {
                if meta.is_empty() {
                    return;
                }
                let mut p = pass.borrow_mut();
                p.applied_metadata.nodes.extend(meta.nodes);
                p.applied_metadata.imports.extend(meta.imports);
                let next = Arc::new(base.with_answers_and_metadata(&p.answers, &p.applied_metadata));
                let upgraded_nodes = changed_nodes(&p.shown, &next);
                let upgraded_import_edges = changed_import_edges(&p.shown, &next);
                let revision = {
                    let mut jobs = lock(&state.jobs);
                    if !is_running(&jobs, job_id) || self.cancel.is_cancelled() {
                        return;
                    }
                    *lock(&state.analysis) = Some(Arc::clone(&next));
                    (!upgraded_nodes.is_empty() || !upgraded_import_edges.is_empty())
                        .then(|| jobs.next_revision())
                };
                p.shown = next;
                if let Some(revision) = revision {
                    emit(JobEvent::MetadataUpgraded {
                        job_id,
                        revision,
                        nodes: upgraded_nodes,
                        import_edges: upgraded_import_edges,
                    });
                }
            },
        );

        let status_revision = {
            let mut jobs = lock(&state.jobs);
            if !is_running(&jobs, job_id) {
                return;
            }
            jobs.running = None;
            (!self.cancel.is_cancelled()).then(|| jobs.next_revision())
        };
        if let Some(revision) = status_revision {
            emit(JobEvent::ResolverStatus {
                job_id,
                revision,
                languages: statuses,
            });
        }
        let files = base.project.files.len();
        progress(Progress {
            phase: Phase::Done,
            done: files,
            total: files,
        });
    }
}

fn is_running(jobs: &Jobs, job_id: JobId) -> bool {
    jobs.running.as_ref().is_some_and(|(id, _)| *id == job_id)
}

fn changed_nodes(before: &Analysis, after: &Analysis) -> Vec<CodeNode> {
    let mut nodes: Vec<CodeNode> = after
        .graph
        .nodes()
        .filter(|node| {
            before.graph.node(&node.id).is_some_and(|prev| {
                prev.archetype != node.archetype
                    || prev.archetype_confidence != node.archetype_confidence
            })
        })
        .cloned()
        .collect();
    nodes.sort_by(|a, b| a.id.cmp(&b.id));
    nodes
}

fn changed_import_edges(before: &Analysis, after: &Analysis) -> Vec<ImportEdge> {
    after
        .imports
        .edges
        .iter()
        .filter(|edge| !before.imports.edges.contains(edge))
        .cloned()
        .collect()
}

/// Files of `after` whose modified time differs from `before`'s, or that
/// only one of them has, sorted.
fn changed_files(before: &ProjectAnalysis, after: &ProjectAnalysis) -> Vec<String> {
    let mut changed: Vec<String> = after
        .modified
        .iter()
        .filter(|(file, time)| before.modified.get(*file) != Some(*time))
        .map(|(file, _)| file.clone())
        .chain(
            before
                .modified
                .keys()
                .filter(|file| !after.modified.contains_key(*file))
                .cloned(),
        )
        .collect();
    changed.sort();
    changed
}

/// How a job ended.
enum Outcome {
    Opened(ProjectSummary, Arc<Analysis>, u64),
    Cancelled,
    Failed(String),
}

/// Trusts the open project or not, remembering it in app data. Its servers
/// restart with the new settings at its next analysis.
pub fn set_project_trust(state: &AppState, trusted: bool) -> Result<(), String> {
    let root = with_analysis(state, |a| Ok(a.project.root.display().to_string()))?;
    match &state.trust_file {
        Some(file) => trust::set(file, &root, trusted)
            .map_err(|e| format!("cannot save the project's trust: {e}"))?,
        None => {
            let mut now = lock(&state.trusted_now);
            now.retain(|r| !trust::same_root(r, &root));
            if trusted {
                now.push(root);
            }
        }
    }
    Ok(())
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

/// All relationships of one symbol in the latest project analysis.
pub fn get_symbol_details(state: &AppState, node_id: &str) -> Result<GraphData, String> {
    with_analysis(state, |a| {
        a.graph
            .symbol_details(node_id)
            .ok_or_else(|| format!("unknown node: {node_id}"))
    })
}

/// Every node and edge of the open project.
pub fn get_full_graph(state: &AppState) -> Result<GraphData, String> {
    with_analysis(state, |a| Ok(a.graph.full()))
}

/// The overview: entry files and what they directly import.
pub fn get_overview(state: &AppState, expanded: &[String]) -> Result<MapView, String> {
    with_analysis(state, |a| Ok(a.overview(expanded)))
}

/// One folder's files, the imports among them and its boundary.
pub fn get_folder_view(state: &AppState, path: &str) -> Result<MapView, String> {
    with_analysis(state, |a| Ok(a.folder_view(path)))
}

/// One file's definitions, internal calls and one-hop neighbours.
pub fn get_file_view(state: &AppState, path: &str) -> Result<FileView, String> {
    with_analysis(state, |a| Ok(a.file_view(path)))
}

/// Cached on-demand `textDocument/hover` return-type signatures for
/// unannotated TS callable/`value` symbols lacking TSDoc `summary` (ADR 0006).
/// Returns `{ revision, signatures: {} }` silently when no LSP is active or in
/// any fallback mode.
pub fn get_hover_signatures(
    state: &AppState,
    node_ids: &[String],
) -> Result<HoverSignaturesResponse, String> {
    let (analysis, revision) = {
        let jobs = lock(&state.jobs);
        let analysis = state
            .current()
            .ok_or_else(|| "no project is open".to_string())?;
        (analysis, jobs.revision)
    };
    let signatures = match state.active_resolver_for(&analysis.project.root) {
        Some(resolver) => resolver.hover_signatures(&analysis, node_ids),
        None => BTreeMap::new(),
    };
    Ok(HoverSignaturesResponse {
        revision,
        signatures,
    })
}

/// Every listed file and folder of the open project, with roles.
pub fn get_project_tree(state: &AppState) -> Result<Vec<TreeEntry>, String> {
    with_analysis(state, |a| Ok(a.project_tree()))
}

pub fn get_file_details(state: &AppState, path: &str) -> Result<FileDetails, String> {
    with_analysis(state, |a| {
        a.file_details(path)
            .ok_or_else(|| format!("not an analyzed file: {path}"))
    })
}

pub fn get_folder_details(state: &AppState, path: &str) -> Result<FolderDetails, String> {
    with_analysis(state, |a| Ok(a.folder_details(path)))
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
