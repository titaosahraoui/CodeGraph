//! The language-server resolver: asks each language's server where every
//! call site's callee is defined, and maps the answers to graph nodes.

use crate::client::{Client, RpcError, lock};
use crate::location::{Place, ProjectFiles, locations, path_key};
use crate::servers::{
    Availability, ServerKind, ServerLaunch, Servers, bundled_is_ts7_only, initialization_options,
    kind_for, project_is_ts7_only, ts7_requirement_message,
};
use futures_util::StreamExt;
use futures_util::stream::FuturesUnordered;
use lsp_types::{Hover, HoverContents, MarkedString, Position, Url};
use maintrail_core::analyzers::CallSite;
use maintrail_core::structure::AmbiguousImport;
use maintrail_core::walk::ProjectAnalysis;
use maintrail_core::{
    Analysis, Archetype, ArchetypeConfidence, CallResolver, CancelToken, CodeNode, EdgeKind,
    HeuristicResolver, ImportTypeUpgrade, JobControl, Language, MetadataUpgrades, NodeKind,
    NodeMetadataUpgrade, Phase, Progress, ResolvedCall, SiteAnswer, SiteRef, SymbolIndex, overlay,
    type_ref_needs_lsp,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Timing and concurrency of the conversation with servers.
#[derive(Debug, Clone)]
pub struct LspOptions {
    /// How long one definition or implementation request may take.
    pub request_timeout: Duration,
    /// How long a server may take to start and finish indexing.
    pub ready_timeout: Duration,
    /// How long no indexing progress must run before a server counts as ready.
    pub quiet_period: Duration,
    /// How long to wait for a server's first indexing progress.
    pub initial_grace: Duration,
    /// Requests in flight per server.
    pub concurrency: usize,
    /// Timeouts in a row after which a server counts as hung.
    pub max_consecutive_timeouts: usize,
    /// Most implementations a dispatch is drawn to; with more, only the
    /// declaration is.
    pub max_implementations: usize,
    /// How often answers are handed over while resolving.
    pub batch_interval: Duration,
}

impl Default for LspOptions {
    fn default() -> Self {
        Self {
            request_timeout: Duration::from_secs(15),
            ready_timeout: Duration::from_secs(300),
            quiet_period: Duration::from_millis(500),
            initial_grace: Duration::from_secs(3),
            concurrency: 32,
            // Above `concurrency`: a first burst all timing out together is a
            // slow server, not yet a hung one.
            max_consecutive_timeouts: 64,
            max_implementations: 5,
            batch_interval: Duration::from_millis(300),
        }
    }
}

/// Why a language's calls stayed with name matching.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FallbackReason {
    /// No server is installed.
    Missing,
    /// The server exited.
    Crashed,
    /// The server took too long to index or stopped answering.
    TimedOut,
    /// The server could not be started or set up.
    Failed,
    /// Starting the server would require trusting the project.
    Untrusted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Fallback {
    pub reason: FallbackReason,
    /// Says what happened, for a person.
    pub message: String,
}

/// How resolving one language's calls went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanguageStatus {
    pub language: Language,
    pub server: String,
    /// Call sites the server answered, of `total`.
    pub answered: usize,
    pub total: usize,
    /// Set when the server could not be used, or stopped being usable:
    /// unanswered calls keep their heuristic resolution.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fallback: Option<Fallback>,
}

/// One server, started for this project and kept for later runs.
struct Session {
    client: Client,
    kind: &'static ServerKind,
    /// Documents opened on the server.
    opened: Mutex<HashSet<String>>,
}

/// One node whose `heuristic` archetype should be verified via `textDocument/typeDefinition`.
struct TypeCheckTarget {
    node_id: String,
    file_path: String,
    archetype: Archetype,
    label: String,
    line_0: u32,
}

/// Resolves calls with language servers: one per language, started on
/// first use and kept running until the resolver is dropped or shut down.
/// Languages without a usable server keep their heuristic resolution.
pub struct LspResolver {
    root: PathBuf,
    trusted: bool,
    servers: Servers,
    options: LspOptions,
    runtime: Option<tokio::runtime::Runtime>,
    sessions: Mutex<HashMap<Language, Arc<Session>>>,
    /// Cached on-demand `textDocument/hover` return-type strings keyed by `nodeId`.
    /// `Some(None)` caches an empty/unusable hover response so it is not re-requested.
    hover_cache: Mutex<HashMap<String, Option<String>>>,
    /// Set by [`LspResolver::shutdown`]: no server starts after it, even for
    /// a run still going on another thread.
    closed: AtomicBool,
}

impl LspResolver {
    /// A resolver for the project at `root`. With `trusted`, servers may run
    /// the project's code (build scripts, proc macros).
    pub fn new(root: &Path, trusted: bool, servers: Servers, options: LspOptions) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("maintrail-lsp")
            .enable_all()
            .build()
            .expect("a tokio runtime");
        Self {
            root: std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf()),
            trusted,
            servers,
            options,
            runtime: Some(runtime),
            sessions: Mutex::default(),
            hover_cache: Mutex::default(),
            closed: AtomicBool::new(false),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn trusted(&self) -> bool {
        self.trusted
    }

    fn runtime(&self) -> &tokio::runtime::Runtime {
        self.runtime.as_ref().expect("the runtime lives until drop")
    }

    /// Asks the servers about every call site of `project`, language by
    /// language, handing answers to `on_answers` in batches as they come.
    /// Reports `Indexing` (percent) while a server loads and `Resolving`
    /// (call sites) while it answers. Stops promptly when `job` is
    /// cancelled. Returns how each language with call sites went.
    pub fn resolve_answers(
        &self,
        project: &ProjectAnalysis,
        index: &SymbolIndex,
        job: &JobControl,
        on_answers: &mut dyn FnMut(Vec<(SiteRef, SiteAnswer)>),
    ) -> Vec<LanguageStatus> {
        self.resolve_pass2(project, index, &[], job, on_answers, &mut |_| {})
    }

    /// Pass 2 bounded LSP oracle (ADR 0006): queries `definition` (all
    /// `call`/`instantiate`/`render`/`dispatch`/`wire` sites, plus only
    /// ambiguous/unresolved `typeRef` sites and untagged `ImportEdge` bindings),
    /// `implementation` (`dispatch`, <= `max_implementations`), and
    /// `typeDefinition` (for `heuristic` archetype verification).
    /// Emits `on_metadata` once per completed language pass (or before
    /// returning on mid-run crash/timeout when upgrades were gathered).
    pub fn resolve_pass2(
        &self,
        project: &ProjectAnalysis,
        index: &SymbolIndex,
        ambiguous_imports: &[AmbiguousImport],
        job: &JobControl,
        on_answers: &mut dyn FnMut(Vec<(SiteRef, SiteAnswer)>),
        on_metadata: &mut dyn FnMut(MetadataUpgrades),
    ) -> Vec<LanguageStatus> {
        let base = HeuristicResolver.resolve(project, index);
        let base_targets: HashMap<SiteRef, &str> = base
            .iter()
            .map(|c| {
                (
                    SiteRef {
                        file_idx: c.file_idx,
                        site_idx: c.site_idx,
                    },
                    c.target_id.as_str(),
                )
            })
            .collect();
        let queued_ambiguous: Vec<&AmbiguousImport> = ambiguous_imports
            .iter()
            .filter(|a| a.position.is_some())
            .collect();
        let has_heuristic_ts_nodes = project.files.iter().any(|f| {
            f.language == Language::Typescript
                && f.symbols.iter().any(|s| {
                    s.node.archetype.is_some()
                        && s.node.archetype_confidence == Some(ArchetypeConfidence::Heuristic)
                })
        });
        let mut languages: BTreeSet<Language> = project
            .files
            .iter()
            .enumerate()
            .filter(|(file_idx, f)| {
                f.call_sites.iter().enumerate().any(|(site_idx, site)| {
                    if site.edge_kind == EdgeKind::TypeRef {
                        type_ref_needs_lsp(
                            site,
                            &f.file_path,
                            index,
                            base_targets
                                .get(&SiteRef {
                                    file_idx: *file_idx,
                                    site_idx,
                                })
                                .copied(),
                        )
                    } else {
                        true
                    }
                })
            })
            .map(|(_, f)| f.language)
            .collect();
        if !queued_ambiguous.is_empty() || has_heuristic_ts_nodes {
            languages.insert(Language::Typescript);
        }
        let files = ProjectFiles::new(&self.root, project);
        let mut statuses = Vec::new();
        for language in languages {
            if job.cancel.is_cancelled() {
                break;
            }
            let amb_for_lang = if language == Language::Typescript {
                queued_ambiguous.as_slice()
            } else {
                &[]
            };
            let run = self.resolve_language(
                language,
                project,
                index,
                &base_targets,
                amb_for_lang,
                &files,
                job,
                on_answers,
                on_metadata,
            );
            statuses.push(self.runtime().block_on(run));
        }
        statuses
    }

    /// Clears all cached on-demand `textDocument/hover` signatures.
    pub fn invalidate_hover_cache(&self) {
        lock(&self.hover_cache).clear();
    }

    /// Cached on-demand `textDocument/hover` enrichment returning `→ ReturnType`
    /// strictly for unannotated TypeScript callable/`value` symbols lacking
    /// TSDoc `summary`. Returns an empty map silently when no TS LSP session is
    /// active (including all fallback modes).
    pub fn hover_signatures(
        &self,
        analysis: &Analysis,
        node_ids: &[String],
    ) -> BTreeMap<String, String> {
        if self.closed.load(Ordering::SeqCst) || node_ids.is_empty() {
            return BTreeMap::new();
        }
        let Some(session) = lock(&self.sessions).get(&Language::Typescript).cloned() else {
            return BTreeMap::new();
        };
        if session.client.dead().is_some() {
            return BTreeMap::new();
        }
        let mut out = BTreeMap::new();
        let mut to_query: Vec<&CodeNode> = Vec::new();
        let mut seen = HashSet::new();
        {
            let cache = lock(&self.hover_cache);
            for id in node_ids {
                if !seen.insert(id.as_str()) {
                    continue;
                }
                let Some(node) = analysis.graph.node(id) else {
                    continue;
                };
                if !is_hover_eligible(node) {
                    continue;
                }
                match cache.get(id) {
                    Some(Some(sig)) => {
                        out.insert(id.clone(), sig.clone());
                    }
                    Some(None) => {}
                    None => to_query.push(node),
                }
            }
        }
        if to_query.is_empty() {
            return out;
        }
        let files = ProjectFiles::new(&self.root, &analysis.project);
        let fetched = self.runtime().block_on(async {
            let mut results: Vec<(String, Option<String>)> = Vec::new();
            for node in to_query {
                let Some(uri) = files.uri(&node.file_path) else {
                    continue;
                };
                let line_0 = node.line_range.0.saturating_sub(1);
                let Some(col) = self.ident_col(&node.file_path, line_0, &node.label) else {
                    continue;
                };
                if let Err(RpcError::Dead(_)) =
                    self.ensure_open(&session, &node.file_path, &uri).await
                {
                    self.forget(Language::Typescript, &session);
                    break;
                }
                let pos = Position::new(line_0 as u32, col);
                match session
                    .client
                    .request(
                        "textDocument/hover",
                        position_params(&uri, pos),
                        self.options.request_timeout,
                    )
                    .await
                {
                    Ok(answer) => {
                        let sig = extract_hover_return_type(&answer);
                        results.push((node.id.clone(), sig));
                    }
                    Err(RpcError::Dead(_)) => {
                        self.forget(Language::Typescript, &session);
                        break;
                    }
                    Err(RpcError::Timeout | RpcError::Server(_)) => {}
                }
            }
            results
        });
        let mut cache = lock(&self.hover_cache);
        for (id, sig) in fetched {
            if let Some(ref s) = sig {
                out.insert(id.clone(), s.clone());
            }
            cache.insert(id, sig);
        }
        out
    }

    /// Tells running servers that these project files changed on disk and
    /// invalidates the hover cache.
    pub fn files_changed(&self, file_paths: &[String]) {
        if !file_paths.is_empty() {
            self.invalidate_hover_cache();
        }
        let sessions: Vec<Arc<Session>> = lock(&self.sessions).values().cloned().collect();
        if sessions.is_empty() || file_paths.is_empty() {
            return;
        }
        let uris: Vec<Url> = file_paths
            .iter()
            .filter_map(|f| Url::from_file_path(self.root.join(f)).ok())
            .collect();
        self.runtime().block_on(async {
            for session in sessions {
                let changes: Vec<Value> = uris
                    .iter()
                    .map(|u| json!({ "uri": u, "type": 2 }))
                    .collect();
                let _ = session
                    .client
                    .notify(
                        "workspace/didChangeWatchedFiles",
                        json!({ "changes": changes }),
                    )
                    .await;
                // Open documents are read again when next asked about.
                for (file, uri) in file_paths.iter().zip(&uris) {
                    if lock(&session.opened).remove(file) {
                        let _ = session
                            .client
                            .notify(
                                "textDocument/didClose",
                                json!({ "textDocument": { "uri": uri } }),
                            )
                            .await;
                    }
                }
            }
        });
    }

    /// Stops every server, asking each to exit first.
    pub fn shutdown(&self) {
        self.closed.store(true, Ordering::SeqCst);
        self.invalidate_hover_cache();
        let sessions: Vec<Arc<Session>> = lock(&self.sessions).drain().map(|(_, s)| s).collect();
        if sessions.is_empty() {
            return;
        }
        self.runtime().block_on(async {
            let stops = sessions.iter().map(|s| s.client.shutdown());
            let _ = tokio::time::timeout(
                Duration::from_secs(3),
                futures_util::future::join_all(stops),
            )
            .await;
        });
    }

    #[allow(clippy::too_many_arguments)]
    async fn resolve_language(
        &self,
        language: Language,
        project: &ProjectAnalysis,
        index: &SymbolIndex,
        base_targets: &HashMap<SiteRef, &str>,
        ambiguous_imports: &[&AmbiguousImport],
        files: &ProjectFiles,
        job: &JobControl<'_>,
        on_answers: &mut dyn FnMut(Vec<(SiteRef, SiteAnswer)>),
        on_metadata: &mut dyn FnMut(MetadataUpgrades),
    ) -> LanguageStatus {
        let kind = kind_for(language);
        let sites: Vec<(SiteRef, &str, &CallSite)> = project
            .files
            .iter()
            .enumerate()
            .filter(|(_, f)| f.language == language)
            .flat_map(|(file_idx, f)| {
                f.call_sites
                    .iter()
                    .enumerate()
                    .filter(move |(site_idx, site)| {
                        if site.edge_kind == EdgeKind::TypeRef {
                            type_ref_needs_lsp(
                                site,
                                &f.file_path,
                                index,
                                base_targets
                                    .get(&SiteRef {
                                        file_idx,
                                        site_idx: *site_idx,
                                    })
                                    .copied(),
                            )
                        } else {
                            true
                        }
                    })
                    .map(move |(site_idx, s)| {
                        (SiteRef { file_idx, site_idx }, f.file_path.as_str(), s)
                    })
            })
            .collect();
        let mut type_check_nodes: Vec<TypeCheckTarget> = if language == Language::Typescript {
            project
                .files
                .iter()
                .filter(|f| f.language == Language::Typescript)
                .flat_map(|f| f.symbols.iter())
                .filter_map(|s| {
                    let archetype = s.node.archetype?;
                    if s.node.archetype_confidence != Some(ArchetypeConfidence::Heuristic) {
                        return None;
                    }
                    Some(TypeCheckTarget {
                        node_id: s.node.id.clone(),
                        file_path: s.node.file_path.clone(),
                        archetype,
                        label: s.node.label.clone(),
                        line_0: s.node.line_range.0.saturating_sub(1) as u32,
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        type_check_nodes.sort_by(|a, b| {
            (&a.file_path, a.line_0, &a.node_id).cmp(&(&b.file_path, b.line_0, &b.node_id))
        });

        let total = sites.len() + ambiguous_imports.len();
        let mut status = LanguageStatus {
            language,
            server: kind.name.to_string(),
            answered: 0,
            total,
            fallback: None,
        };
        let fall_back = |mut status: LanguageStatus, reason, message: String| {
            status.fallback = Some(Fallback { reason, message });
            status
        };

        let session = match self.session(kind, job).await {
            Ok(Some(session)) => session,
            Ok(None) => return status,
            Err(fallback) => {
                status.fallback = Some(fallback);
                return status;
            }
        };
        match self.wait_ready(&session, job).await {
            Ok(true) => {}
            Ok(false) => return status,
            Err(fallback) => {
                self.forget(language, &session);
                status.fallback = Some(fallback);
                return status;
            }
        }
        // Servers that answer about open documents load their project when
        // the first ones open (tsserver): open every file with any queued
        // Pass 2 site, then wait for that load too.
        if kind.open_documents {
            let mut opened_any = false;
            let mut language_files: BTreeSet<&str> =
                sites.iter().map(|&(_, file, _)| file).collect();
            for amb in ambiguous_imports {
                language_files.insert(amb.source.as_str());
            }
            for target in &type_check_nodes {
                language_files.insert(target.file_path.as_str());
            }
            for file in language_files {
                let Some(uri) = files.uri(file) else { continue };
                if lock(&session.opened).contains(file) {
                    continue;
                }
                if let Err(RpcError::Dead(reason) | RpcError::Server(reason)) =
                    self.ensure_open(&session, file, &uri).await
                {
                    self.forget(language, &session);
                    let message = format!("{} crashed ({reason})", kind.name);
                    return fall_back(status, FallbackReason::Crashed, message);
                }
                opened_any = true;
            }
            if opened_any {
                session.client.activity().expect_more();
                match self.wait_ready(&session, job).await {
                    Ok(true) => {}
                    Ok(false) => return status,
                    Err(fallback) => {
                        self.forget(language, &session);
                        status.fallback = Some(fallback);
                        return status;
                    }
                }
            }
        }

        let report = |done| {
            (job.progress)(Progress {
                phase: Phase::Resolving,
                done,
                total,
            })
        };
        report(0);
        let session_ref: &Session = &session;
        let mut pending = sites.iter();
        let mut in_flight = FuturesUnordered::new();
        let mut batch = Vec::new();
        let mut metadata = MetadataUpgrades::default();
        let mut last_flush = Instant::now();
        let (mut done, mut timeouts_in_a_row) = (0, 0);
        loop {
            while in_flight.len() < self.options.concurrency.max(1)
                && let Some(&(site, file, call)) = pending.next()
            {
                in_flight.push(async move {
                    (
                        site,
                        self.answer_site(session_ref, files, index, file, call)
                            .await,
                    )
                });
            }
            let next = tokio::select! {
                next = in_flight.next() => next,
                _ = tokio::time::sleep(Duration::from_millis(50)) => {
                    if job.cancel.is_cancelled() {
                        return status;
                    }
                    continue;
                }
            };
            let Some((site, result)) = next else { break };
            done += 1;
            match result {
                Ok(answer) => {
                    timeouts_in_a_row = 0;
                    if let Some(answer) = answer {
                        status.answered += 1;
                        batch.push((site, answer));
                    }
                }
                Err(RpcError::Timeout) => {
                    timeouts_in_a_row += 1;
                    if timeouts_in_a_row >= self.options.max_consecutive_timeouts {
                        if !batch.is_empty() {
                            on_answers(std::mem::take(&mut batch));
                        }
                        if !metadata.is_empty() {
                            on_metadata(std::mem::take(&mut metadata));
                        }
                        self.forget(language, &session);
                        let message = format!("{} stopped answering", kind.name);
                        return fall_back(status, FallbackReason::TimedOut, message);
                    }
                }
                Err(RpcError::Server(_)) => timeouts_in_a_row = 0,
                Err(RpcError::Dead(reason)) => {
                    if !batch.is_empty() {
                        on_answers(std::mem::take(&mut batch));
                    }
                    if !metadata.is_empty() {
                        on_metadata(std::mem::take(&mut metadata));
                    }
                    self.forget(language, &session);
                    let message = format!("{} crashed ({reason})", kind.name);
                    return fall_back(status, FallbackReason::Crashed, message);
                }
            }
            if job.cancel.is_cancelled() {
                return status;
            }
            if last_flush.elapsed() >= self.options.batch_interval {
                if !batch.is_empty() {
                    on_answers(std::mem::take(&mut batch));
                }
                report(done);
                last_flush = Instant::now();
            }
        }
        if !batch.is_empty() {
            on_answers(std::mem::take(&mut batch));
        }

        // Phase 2b: resolve queued ambiguous untagged `ImportEdge` bindings.
        let mut amb_pending = ambiguous_imports.iter().copied();
        let mut amb_in_flight = FuturesUnordered::new();
        loop {
            while amb_in_flight.len() < self.options.concurrency.max(1)
                && let Some(amb) = amb_pending.next()
            {
                amb_in_flight.push(async move {
                    self.answer_ambiguous_import(session_ref, files, index, amb)
                        .await
                });
            }
            let next = tokio::select! {
                next = amb_in_flight.next() => next,
                _ = tokio::time::sleep(Duration::from_millis(50)) => {
                    if job.cancel.is_cancelled() {
                        return status;
                    }
                    continue;
                }
            };
            let Some(result) = next else { break };
            done += 1;
            match result {
                Ok(upgrade) => {
                    timeouts_in_a_row = 0;
                    if let Some(upgrade) = upgrade {
                        status.answered += 1;
                        metadata.imports.push(upgrade);
                    }
                }
                Err(RpcError::Timeout) => {
                    timeouts_in_a_row += 1;
                    if timeouts_in_a_row >= self.options.max_consecutive_timeouts {
                        if !metadata.is_empty() {
                            on_metadata(std::mem::take(&mut metadata));
                        }
                        self.forget(language, &session);
                        let message = format!("{} stopped answering", kind.name);
                        return fall_back(status, FallbackReason::TimedOut, message);
                    }
                }
                Err(RpcError::Server(_)) => timeouts_in_a_row = 0,
                Err(RpcError::Dead(reason)) => {
                    if !metadata.is_empty() {
                        on_metadata(std::mem::take(&mut metadata));
                    }
                    self.forget(language, &session);
                    let message = format!("{} crashed ({reason})", kind.name);
                    return fall_back(status, FallbackReason::Crashed, message);
                }
            }
            if job.cancel.is_cancelled() {
                return status;
            }
        }
        report(done);

        // Phase 2c: verify TS `heuristic` archetypes via `textDocument/typeDefinition`.
        let mut td_pending = type_check_nodes.iter();
        let mut td_in_flight = FuturesUnordered::new();
        loop {
            while td_in_flight.len() < self.options.concurrency.max(1)
                && let Some(target) = td_pending.next()
            {
                td_in_flight.push(async move {
                    self.answer_type_check(session_ref, files, index, target)
                        .await
                });
            }
            let next = tokio::select! {
                next = td_in_flight.next() => next,
                _ = tokio::time::sleep(Duration::from_millis(50)) => {
                    if job.cancel.is_cancelled() {
                        return status;
                    }
                    continue;
                }
            };
            let Some(result) = next else { break };
            match result {
                Ok(upgrade) => {
                    timeouts_in_a_row = 0;
                    if let Some(upgrade) = upgrade {
                        metadata.nodes.push(upgrade);
                    }
                }
                Err(RpcError::Timeout) => {
                    timeouts_in_a_row += 1;
                    if timeouts_in_a_row >= self.options.max_consecutive_timeouts {
                        if !metadata.is_empty() {
                            on_metadata(std::mem::take(&mut metadata));
                        }
                        self.forget(language, &session);
                        let message = format!("{} stopped answering", kind.name);
                        return fall_back(status, FallbackReason::TimedOut, message);
                    }
                }
                Err(RpcError::Server(_)) => timeouts_in_a_row = 0,
                Err(RpcError::Dead(reason)) => {
                    if !metadata.is_empty() {
                        on_metadata(std::mem::take(&mut metadata));
                    }
                    self.forget(language, &session);
                    let message = format!("{} crashed ({reason})", kind.name);
                    return fall_back(status, FallbackReason::Crashed, message);
                }
            }
            if job.cancel.is_cancelled() {
                return status;
            }
        }

        if !metadata.is_empty() {
            on_metadata(metadata);
        }
        if done > 0 && timeouts_in_a_row == done {
            // Not one request came back: the server as a whole timed out.
            self.forget(language, &session);
            let message = format!("{} did not answer", kind.name);
            return fall_back(status, FallbackReason::TimedOut, message);
        }
        status
    }

    /// The running server for `kind`, starting it if needed. `Ok(None)` when
    /// cancelled meanwhile.
    async fn session(
        &self,
        kind: &'static ServerKind,
        job: &JobControl<'_>,
    ) -> Result<Option<Arc<Session>>, Fallback> {
        if self.closed.load(Ordering::SeqCst) {
            return Ok(None);
        }
        if let Some(session) = lock(&self.sessions).get(&kind.language)
            && session.client.dead().is_none()
        {
            return Ok(Some(Arc::clone(session)));
        }
        let failed = |message: String| Fallback {
            reason: FallbackReason::Failed,
            message,
        };
        let launch: ServerLaunch = match self.servers.get(kind.language) {
            Availability::Found(launch) => launch,
            Availability::Missing(message) => {
                return Err(Fallback {
                    reason: FallbackReason::Missing,
                    message,
                });
            }
        };
        let manifests = if kind.language == Language::Rust {
            crate::linked_projects(&self.root)
        } else {
            Vec::new()
        };
        if !self.trusted {
            let restricted = |message| Fallback {
                reason: FallbackReason::Untrusted,
                message,
            };
            match kind.language {
                Language::Rust => {
                    crate::restricted::check_rust(&self.root, &manifests).map_err(restricted)?;
                    if !crate::restricted::outside(&self.root, &launch.program) {
                        return Err(restricted(format!(
                            "Cannot verify rust-analyzer outside the project at {}.",
                            launch.program.display()
                        )));
                    }
                }
                // An interpreter hint cannot prevent Pyright from falling back to
                // 'python' with the workspace as cwd. Even an empty project must
                // stay static until we can constrain that subprocess.
                Language::Python => {
                    return Err(restricted(
                        "Pyright may run python from the project directory or .venv.".to_owned(),
                    ));
                }
                Language::Typescript => {}
            }
        }
        let options = initialization_options(kind, &launch, &manifests, self.trusted);
        if kind.language == Language::Rust
            && options["linkedProjects"]
                .as_array()
                .is_some_and(Vec::is_empty)
        {
            return Err(failed(
                "no Cargo.toml found, so rust-analyzer has no project to load".into(),
            ));
        }
        // Without a TypeScript of ours, the server would run the project's
        // own (its `node_modules`, tsconfig plugins): only for trusted ones.
        if kind.language == Language::Typescript && !self.trusted && options["tsserver"].is_null() {
            let message = if project_is_ts7_only(&self.root) {
                format!(
                    "no bundled TypeScript 6 is installed beside {}, and an untrusted project's own TypeScript is not run",
                    kind.name
                )
            } else {
                format!(
                    "no TypeScript is installed beside {}, and an untrusted project's own is not run",
                    kind.name
                )
            };
            return Err(Fallback {
                reason: FallbackReason::Untrusted,
                message,
            });
        }
        if kind.language == Language::Typescript
            && self.trusted
            && options["tsserver"].is_null()
            && (project_is_ts7_only(&self.root) || bundled_is_ts7_only(&launch))
        {
            return Err(failed(ts7_requirement_message(kind.name)));
        }
        let client = Client::spawn(&launch, &self.root)
            .map_err(|e| failed(format!("{} could not be started: {e}", kind.name)))?;
        let root_uri = Url::from_directory_path(&self.root).ok();
        let params = json!({
            "processId": std::process::id(),
            "rootUri": root_uri,
            "workspaceFolders": [{ "uri": root_uri, "name": "project" }],
            "initializationOptions": options,
            "capabilities": {
                "window": { "workDoneProgress": true },
                "textDocument": {
                    "definition": { "linkSupport": true },
                    "implementation": { "linkSupport": true },
                    "typeDefinition": { "linkSupport": true },
                    "hover": { "contentFormat": ["markdown", "plaintext"] },
                },
                "experimental": { "serverStatusNotification": true },
            },
        });
        let initialize = client.request("initialize", params, self.options.ready_timeout);
        let result = tokio::select! {
            result = initialize => result,
            _ = cancelled(job.cancel) => {
                client.shutdown().await;
                return Ok(None);
            }
        };
        match result {
            Ok(_) => {}
            Err(RpcError::Timeout) => {
                client.shutdown().await;
                return Err(Fallback {
                    reason: FallbackReason::TimedOut,
                    message: format!("{} did not start in time", kind.name),
                });
            }
            Err(RpcError::Dead(reason)) => {
                return Err(Fallback {
                    reason: FallbackReason::Crashed,
                    message: format!("{} crashed while starting ({reason})", kind.name),
                });
            }
            Err(RpcError::Server(message)) => {
                client.shutdown().await;
                let lower = message.to_ascii_lowercase();
                if kind.language == Language::Typescript
                    && (lower.contains("tsserver.js")
                        || lower.contains("typescript 7")
                        || lower.contains("tsgo")
                        || (options["tsserver"].is_null()
                            && lower.contains("cannot find module")
                            && lower.contains("typescript")))
                {
                    return Err(failed(format!(
                        "{} ({message})",
                        ts7_requirement_message(kind.name)
                    )));
                }
                return Err(failed(format!("{} refused to start: {message}", kind.name)));
            }
        }
        let _ = client.notify("initialized", json!({})).await;
        if kind.language == Language::Python && self.trusted {
            let interpreter = self.root.join(if cfg!(windows) {
                ".venv/Scripts/python.exe"
            } else {
                ".venv/bin/python"
            });
            if interpreter.is_file() {
                let settings = json!({"settings": {"python": {"pythonPath": interpreter}}});
                let _ = client
                    .notify("workspace/didChangeConfiguration", settings)
                    .await;
            }
        }
        let session = Arc::new(Session {
            client,
            kind,
            opened: Mutex::default(),
        });
        let mut sessions = lock(&self.sessions);
        if self.closed.load(Ordering::SeqCst) {
            // Shut down meanwhile: nobody would ever stop this server.
            drop(sessions);
            session.client.shutdown().await;
            return Ok(None);
        }
        sessions.insert(kind.language, Arc::clone(&session));
        Ok(Some(session))
    }

    /// Waits until the server has finished indexing, reporting its progress.
    /// `Ok(false)` when cancelled meanwhile.
    async fn wait_ready(&self, session: &Session, job: &JobControl<'_>) -> Result<bool, Fallback> {
        let start = Instant::now();
        loop {
            if job.cancel.is_cancelled() {
                return Ok(false);
            }
            let (ready, percentage, dead) = {
                let a = session.client.activity();
                (
                    a.is_ready(self.options.quiet_period, self.options.initial_grace),
                    a.percentage,
                    a.dead.clone(),
                )
            };
            if let Some(reason) = dead {
                return Err(Fallback {
                    reason: FallbackReason::Crashed,
                    message: format!("{} crashed while indexing ({reason})", session.kind.name),
                });
            }
            if ready {
                return Ok(true);
            }
            if start.elapsed() >= self.options.ready_timeout {
                return Err(Fallback {
                    reason: FallbackReason::TimedOut,
                    message: format!("{} took too long to index the project", session.kind.name),
                });
            }
            (job.progress)(Progress {
                phase: Phase::Indexing,
                done: percentage.unwrap_or(0) as usize,
                total: 100,
            });
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Drops `session` from the kept ones (it crashed or hung), stopping it.
    fn forget(&self, language: Language, session: &Arc<Session>) {
        let mut sessions = lock(&self.sessions);
        if sessions
            .get(&language)
            .is_some_and(|s| Arc::ptr_eq(s, session))
        {
            sessions.remove(&language);
        }
        session.client.kill();
    }

    /// Where the callee of `call` (in `file`) is defined, as an answer;
    /// `None` when the server does not know.
    async fn answer_site(
        &self,
        session: &Session,
        files: &ProjectFiles,
        index: &SymbolIndex,
        file: &str,
        call: &CallSite,
    ) -> Result<Option<SiteAnswer>, RpcError> {
        let Some(uri) = files.uri(file) else {
            return Ok(None);
        };
        self.ensure_open(session, file, &uri).await?;
        let position = Position::new(call.position.line, call.position.column);
        let found = locations(
            session
                .client
                .request(
                    "textDocument/definition",
                    position_params(&uri, position),
                    self.options.request_timeout,
                )
                .await?,
        );
        if found.is_empty() {
            return Ok(None);
        }
        let node_at = |u: &Url, p: &Position| match files.place(u) {
            Place::Inside(Some(file)) => index.definition_at(file, p.line as usize + 1),
            _ => None,
        };
        let Some((target, (def_uri, def_pos))) = found
            .iter()
            .find_map(|(u, p)| node_at(u, p).map(|node| (node, (u, *p))))
        else {
            // Only a definition outside the project says the call leaves it;
            // one in the project but on no node (an `impl` line, a `const`)
            // says nothing the graph can use.
            let all_outside = found
                .iter()
                .all(|(u, _)| matches!(files.place(u), Place::Outside));
            return Ok(all_outside.then_some(SiteAnswer::External));
        };
        // A definition inside the caller (or a function around it), away
        // from where that function starts, is a local: a variable, a
        // parameter, a hook's setter. Calling it leaves the project graph
        // (removing any heuristic edge for it).
        if def_pos.line as usize + 1 != target.node.line_range.0
            && encloses_caller(index, &target.node.id, &call.caller_id)
        {
            return Ok(Some(SiteAnswer::External));
        }
        // `new C()` runs C's constructor when it has one.
        let target = match call.edge_kind {
            EdgeKind::Instantiate => index.instantiated(target),
            _ => target,
        };
        let target_id = target.node.id.clone();
        let mut implementations = Vec::new();
        if is_trait_method(index, &target.node) {
            let answer = session
                .client
                .request(
                    "textDocument/implementation",
                    position_params(def_uri, def_pos),
                    self.options.request_timeout,
                )
                .await;
            let found = match answer {
                Ok(answer) => locations(answer),
                Err(RpcError::Dead(reason)) => return Err(RpcError::Dead(reason)),
                Err(_) => Vec::new(),
            };
            for (u, p) in found {
                if let Some(node) = node_at(&u, &p)
                    && node.node.id != target_id
                    && !implementations.contains(&node.node.id)
                {
                    implementations.push(node.node.id.clone());
                }
            }
            if implementations.len() > self.options.max_implementations {
                implementations.clear();
            }
        }
        Ok(Some(SiteAnswer::Targets {
            target_id,
            implementations,
        }))
    }

    async fn answer_ambiguous_import(
        &self,
        session: &Session,
        files: &ProjectFiles,
        index: &SymbolIndex,
        amb: &AmbiguousImport,
    ) -> Result<Option<ImportTypeUpgrade>, RpcError> {
        let Some(pos) = amb.position else {
            return Ok(None);
        };
        let Some(uri) = files.uri(&amb.source) else {
            return Ok(None);
        };
        self.ensure_open(session, &amb.source, &uri).await?;
        let found = locations(
            session
                .client
                .request(
                    "textDocument/definition",
                    position_params(&uri, Position::new(pos.line, pos.column)),
                    self.options.request_timeout,
                )
                .await?,
        );
        if found.is_empty() {
            return Ok(None);
        }
        let mut saw_type = false;
        let mut saw_value = false;
        for (u, p) in &found {
            let Place::Inside(Some(file)) = files.place(u) else {
                continue;
            };
            let Some(sym) = index.definition_at(file, p.line as usize + 1) else {
                continue;
            };
            match sym.node.kind {
                NodeKind::Interface | NodeKind::TypeAlias => {
                    saw_type = true;
                    // Declaration merging: check if an exported value shares this name in the file.
                    if index.in_file(file, &sym.name).into_iter().any(|other| {
                        other.node.is_exported != Some(false)
                            && matches!(
                                other.node.kind,
                                NodeKind::Function
                                    | NodeKind::Class
                                    | NodeKind::Enum
                                    | NodeKind::Value
                                    | NodeKind::Module
                            )
                    }) {
                        saw_value = true;
                    }
                }
                NodeKind::Function
                | NodeKind::Class
                | NodeKind::Enum
                | NodeKind::Value
                | NodeKind::Module => {
                    saw_value = true;
                }
                _ => {}
            }
        }
        if !saw_type && !saw_value {
            return Ok(None);
        }
        Ok(Some(ImportTypeUpgrade {
            source: amb.source.clone(),
            target: amb.target.clone(),
            name: amb.name.clone(),
            is_type_only: saw_type && !saw_value,
        }))
    }

    async fn answer_type_check(
        &self,
        session: &Session,
        files: &ProjectFiles,
        index: &SymbolIndex,
        target: &TypeCheckTarget,
    ) -> Result<Option<NodeMetadataUpgrade>, RpcError> {
        let Some(uri) = files.uri(&target.file_path) else {
            return Ok(None);
        };
        let Some(col) = self.ident_col(&target.file_path, target.line_0 as usize, &target.label)
        else {
            return Ok(None);
        };
        self.ensure_open(session, &target.file_path, &uri).await?;
        let found = locations(
            session
                .client
                .request(
                    "textDocument/typeDefinition",
                    position_params(&uri, Position::new(target.line_0, col)),
                    self.options.request_timeout,
                )
                .await?,
        );
        Ok(
            classify_type_definition(target.archetype, &target.node_id, &found, files, index).map(
                |archetype| NodeMetadataUpgrade {
                    node_id: target.node_id.clone(),
                    archetype,
                    archetype_confidence: ArchetypeConfidence::Lsp,
                },
            ),
        )
    }

    fn ident_col(&self, file_path: &str, line_0: usize, label: &str) -> Option<u32> {
        let text = std::fs::read_to_string(self.root.join(file_path)).ok()?;
        let line = text.lines().nth(line_0)?;
        find_ident_col(line, label)
    }

    /// Opens `file` on servers that only answer about open documents.
    async fn ensure_open(&self, session: &Session, file: &str, uri: &Url) -> Result<(), RpcError> {
        if !session.kind.open_documents || !lock(&session.opened).insert(file.to_string()) {
            return Ok(());
        }
        let text = std::fs::read_to_string(self.root.join(file)).unwrap_or_default();
        let params = json!({ "textDocument": {
            "uri": uri, "languageId": language_id(session.kind, file), "version": 1, "text": text,
        }});
        session
            .client
            .notify("textDocument/didOpen", params)
            .await
            .map_err(|e| RpcError::Dead(e.to_string()))
    }
}

impl Drop for LspResolver {
    /// Kills the servers without waiting for them (a runtime cannot block
    /// here): call [`LspResolver::shutdown`] first to let them exit cleanly.
    fn drop(&mut self) {
        for (_, session) in lock(&self.sessions).drain() {
            session.client.kill();
        }
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

impl CallResolver for LspResolver {
    /// Heuristic resolution, with every call site a server answered
    /// resolved by its answer instead.
    fn resolve(&self, project: &ProjectAnalysis, index: &SymbolIndex) -> Vec<ResolvedCall> {
        let base = HeuristicResolver.resolve(project, index);
        let never = CancelToken::default();
        let job = JobControl {
            cancel: &never,
            progress: &|_| {},
        };
        let mut answers = HashMap::new();
        self.resolve_answers(project, index, &job, &mut |batch| answers.extend(batch));
        overlay(&base, &answers)
    }
}

/// The LSP `languageId` of `file`: TypeScript servers tell TS, JS and their
/// JSX variants apart by it.
fn language_id(kind: &ServerKind, file: &str) -> &'static str {
    if kind.language != Language::Typescript {
        return kind.language_id;
    }
    match file.rsplit_once('.').map(|(_, ext)| ext) {
        Some("tsx") => "typescriptreact",
        Some("js" | "mjs" | "cjs") => "javascript",
        Some("jsx") => "javascriptreact",
        _ => kind.language_id,
    }
}

/// Whether the node `id` is the caller `caller_id` or a function it is
/// nested in.
fn encloses_caller(index: &SymbolIndex, id: &str, caller_id: &str) -> bool {
    let mut scope = index.get(caller_id);
    while let Some(function) = scope {
        if function.node.id == id {
            return true;
        }
        scope = function.enclosing_fn.as_deref().and_then(|p| index.get(p));
    }
    false
}

fn position_params(uri: &Url, position: Position) -> Value {
    json!({ "textDocument": { "uri": uri }, "position": position })
}

fn is_trait_method(index: &SymbolIndex, node: &maintrail_core::CodeNode) -> bool {
    node.kind == NodeKind::Method
        && node
            .parent_id
            .as_deref()
            .and_then(|p| index.get(p))
            .is_some_and(|p| matches!(p.node.kind, NodeKind::Trait | NodeKind::Interface))
}

/// Resolves once `cancel` is set.
async fn cancelled(cancel: &CancelToken) {
    while !cancel.is_cancelled() {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

const SCHEMA_PKGS: &[&str] = &[
    "/zod/",
    "/yup/",
    "/valibot/",
    "/joi/",
    "/@sinclair/typebox/",
    "/arktype/",
    "/superstruct/",
    "/effect/",
];
const REACT_PKGS: &[&str] = &["/@types/react/", "/react/"];
const EXPRESS_NEXT_PKGS: &[&str] = &["/@types/express/", "/express/", "/next/"];
const TEST_PKGS: &[&str] = &[
    "/vitest/",
    "/@jest/",
    "/jest/",
    "/mocha/",
    "/@playwright/",
    "/bun-types/",
];

fn matches_any_pkg(path: &str, pkgs: &[&str]) -> bool {
    pkgs.iter().any(|p| path.contains(p))
}

fn is_ts_lib_dts(path: &str) -> bool {
    path.contains("/typescript/lib/lib.") && path.ends_with(".d.ts")
}

/// Evaluates `textDocument/typeDefinition` locations for a TS node whose
/// Pass 1 archetype has `Heuristic` confidence:
/// - `Some(Some(archetype))`: confirmed by LSP -> upgrade confidence to `Lsp`.
/// - `Some(None)`: positively contradicted by LSP -> clear archetype with `Lsp`.
/// - `None`: missing/inconclusive evidence -> leave `Heuristic` intact.
fn classify_type_definition(
    archetype: Archetype,
    node_id: &str,
    found: &[(Url, Position)],
    files: &ProjectFiles,
    index: &SymbolIndex,
) -> Option<Option<Archetype>> {
    if found.is_empty() {
        return None;
    }
    let expected_pkgs: &[&str] = match archetype {
        Archetype::Schema => SCHEMA_PKGS,
        Archetype::Component | Archetype::Context | Archetype::Effect | Archetype::Hook => {
            REACT_PKGS
        }
        Archetype::Middleware => EXPRESS_NEXT_PKGS,
        Archetype::Test => TEST_PKGS,
        Archetype::Handler => &[],
        Archetype::Route => return None,
    };
    let paths: Vec<String> = found.iter().filter_map(|(u, _)| path_key(u)).collect();
    if paths.is_empty() {
        return None;
    }
    let confirmed = match archetype {
        Archetype::Handler => paths
            .iter()
            .any(|p| matches_any_pkg(p, REACT_PKGS) || matches_any_pkg(p, EXPRESS_NEXT_PKGS)),
        _ => paths.iter().any(|p| matches_any_pkg(p, expected_pkgs)),
    };
    if confirmed {
        return Some(Some(archetype));
    }
    // Positive contradiction checks: only contradict when every returned
    // location clearly rules out the heuristic archetype.
    let all_contradicted = found.iter().all(|(u, pos)| {
        let Some(key) = path_key(u) else {
            return false;
        };
        if is_ts_lib_dts(&key) {
            return true;
        }
        // Known unrelated package.
        let other_known = match archetype {
            Archetype::Schema => {
                matches_any_pkg(&key, REACT_PKGS)
                    || matches_any_pkg(&key, EXPRESS_NEXT_PKGS)
                    || matches_any_pkg(&key, TEST_PKGS)
            }
            Archetype::Component | Archetype::Context | Archetype::Effect | Archetype::Hook => {
                matches_any_pkg(&key, SCHEMA_PKGS)
                    || matches_any_pkg(&key, EXPRESS_NEXT_PKGS)
                    || matches_any_pkg(&key, TEST_PKGS)
            }
            Archetype::Middleware => {
                matches_any_pkg(&key, SCHEMA_PKGS)
                    || matches_any_pkg(&key, REACT_PKGS)
                    || matches_any_pkg(&key, TEST_PKGS)
            }
            Archetype::Test => {
                matches_any_pkg(&key, SCHEMA_PKGS)
                    || matches_any_pkg(&key, REACT_PKGS)
                    || matches_any_pkg(&key, EXPRESS_NEXT_PKGS)
            }
            Archetype::Handler => matches_any_pkg(&key, SCHEMA_PKGS),
            Archetype::Route => false,
        };
        if other_known {
            return true;
        }
        if let Place::Inside(Some(file)) = files.place(u)
            && let Some(sym) = index.definition_at(file, pos.line as usize + 1)
            && sym.node.id != node_id
        {
            return matches!(
                sym.node.kind,
                NodeKind::Interface | NodeKind::TypeAlias | NodeKind::Enum | NodeKind::Value
            );
        }
        false
    });
    all_contradicted.then_some(None)
}

/// Finds the UTF-16 column of the first whole-identifier occurrence of `label`
/// on `line`. Returns `None` for synthetic labels (`<module>`, route labels).
fn find_ident_col(line: &str, label: &str) -> Option<u32> {
    if label.is_empty()
        || !label
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
    {
        return None;
    }
    let is_ident = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$';
    let mut start = 0;
    while let Some(rel) = line[start..].find(label) {
        let abs = start + rel;
        let end = abs + label.len();
        let before_ok = line[..abs].chars().next_back().is_none_or(|c| !is_ident(c));
        let after_ok = line[end..].chars().next().is_none_or(|c| !is_ident(c));
        if before_ok && after_ok {
            return Some(line[..abs].encode_utf16().count() as u32);
        }
        start = abs + label.chars().next().map_or(1, char::len_utf8);
    }
    None
}

/// Eligible strictly for unannotated TypeScript callable/`value` symbols
/// lacking TSDoc `summary` (ADR 0006).
fn is_hover_eligible(node: &CodeNode) -> bool {
    if node.language != Language::Typescript {
        return false;
    }
    if node
        .summary
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
    {
        return false;
    }
    let is_callable_kind = matches!(node.kind, NodeKind::Function | NodeKind::Method);
    let is_callable_archetype = node.kind != NodeKind::Class
        && matches!(
            node.archetype,
            Some(
                Archetype::Component
                    | Archetype::Hook
                    | Archetype::Effect
                    | Archetype::Handler
                    | Archetype::Route
                    | Archetype::Middleware
            )
        );
    let is_value = node.kind == NodeKind::Value;
    if !(is_callable_kind || is_callable_archetype || is_value) {
        return false;
    }
    match &node.signature {
        None => true,
        Some(sig) if is_value && !is_callable_archetype => {
            !sig.trim_start().starts_with(':') && !has_return_annotation(sig)
        }
        Some(sig) => !has_return_annotation(sig),
    }
}

/// Returns `true` when `sig` has an explicit return-type annotation `: ...`
/// immediately after the top-level parameter list `(...)`.
fn has_return_annotation(sig: &str) -> bool {
    let Some(close) = find_matching_param_close(sig) else {
        return false;
    };
    sig[close + 1..].trim_start().starts_with(':')
}

fn find_matching_param_close(sig: &str) -> Option<usize> {
    let mut paren = 0i32;
    let mut angle = 0i32;
    let mut brace = 0i32;
    let mut bracket = 0i32;
    let mut in_params = false;
    for (idx, ch) in sig.char_indices() {
        match ch {
            '<' if !in_params => angle += 1,
            '>' if !in_params && angle > 0 => angle -= 1,
            '(' if angle == 0 && brace == 0 && bracket == 0 => {
                if !in_params {
                    in_params = true;
                }
                paren += 1;
            }
            ')' if in_params && brace == 0 && bracket == 0 => {
                paren -= 1;
                if paren == 0 {
                    return Some(idx);
                }
            }
            '{' if in_params => brace += 1,
            '}' if in_params && brace > 0 => brace -= 1,
            '[' if in_params => bracket += 1,
            ']' if in_params && bracket > 0 => bracket -= 1,
            _ => {}
        }
    }
    None
}

const MAX_HOVER_LEN: usize = 120;

fn extract_hover_return_type(answer: &Value) -> Option<String> {
    let hover: Hover = serde_json::from_value(answer.clone()).ok()?;
    let raw = match hover.contents {
        HoverContents::Markup(m) => m.value,
        HoverContents::Scalar(MarkedString::String(s)) => s,
        HoverContents::Scalar(MarkedString::LanguageString(ls)) => ls.value,
        HoverContents::Array(items) => items
            .into_iter()
            .map(|item| match item {
                MarkedString::String(s) => s,
                MarkedString::LanguageString(ls) => ls.value,
            })
            .collect::<Vec<_>>()
            .join("\n"),
    };
    let code = extract_first_code_block(&raw);
    let sig = code
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("import "))
        .collect::<Vec<_>>()
        .join(" ");
    let sig = sig.trim().trim_end_matches(';').trim();
    if sig.is_empty() {
        return None;
    }
    let stripped = strip_hover_prefixes(sig);
    let ret = if stripped.starts_with("const ")
        || stripped.starts_with("let ")
        || stripped.starts_with("var ")
    {
        let colon = find_top_level_char(stripped, ':')?;
        let rhs = stripped[colon + 1..].trim();
        if let Some(arrow_ret) = extract_arrow_return(rhs) {
            arrow_ret
        } else {
            rhs
        }
    } else if stripped.starts_with("class ")
        || stripped.starts_with("interface ")
        || stripped.starts_with("type ")
        || stripped.starts_with("enum ")
        || stripped.starts_with("namespace ")
        || stripped.starts_with("module ")
    {
        return None;
    } else {
        let close = find_matching_param_close(stripped)?;
        let rest = stripped[close + 1..].trim_start();
        if let Some(t) = rest.strip_prefix(':') {
            t.trim()
        } else if let Some(t) = rest.strip_prefix("=>") {
            t.trim()
        } else {
            return None;
        }
    };
    let ret = ret.split_whitespace().collect::<Vec<_>>().join(" ");
    if ret.is_empty() {
        return None;
    }
    Some(format!("→ {}", truncate_chars(&ret, MAX_HOVER_LEN)))
}

fn extract_first_code_block(raw: &str) -> String {
    if let Some(start) = raw.find("```") {
        let after = &raw[start + 3..];
        let body = after.split_once('\n').map_or(after, |(_, rest)| rest);
        if let Some(end) = body.find("```") {
            return body[..end].to_string();
        }
        return body.to_string();
    }
    raw.split("\n\n").next().unwrap_or(raw).to_string()
}

fn strip_hover_prefixes(mut s: &str) -> &str {
    loop {
        s = s.trim_start();
        let next = [
            "(method) ",
            "(property) ",
            "(alias) ",
            "(local function) ",
            "(local var) ",
            "(const) ",
            "(getter) ",
            "(setter) ",
            "export ",
            "declare ",
            "async ",
            "public ",
            "private ",
            "protected ",
            "readonly ",
            "static ",
        ]
        .into_iter()
        .find_map(|prefix| s.strip_prefix(prefix));
        match next {
            Some(rest) => s = rest,
            None => return s,
        }
    }
}

fn find_top_level_char(s: &str, target: char) -> Option<usize> {
    let (mut paren, mut angle, mut brace, mut bracket) = (0i32, 0i32, 0i32, 0i32);
    for (idx, ch) in s.char_indices() {
        if ch == target && paren == 0 && angle == 0 && brace == 0 && bracket == 0 {
            return Some(idx);
        }
        match ch {
            '(' => paren += 1,
            ')' if paren > 0 => paren -= 1,
            '<' => angle += 1,
            '>' if angle > 0 => angle -= 1,
            '{' => brace += 1,
            '}' if brace > 0 => brace -= 1,
            '[' => bracket += 1,
            ']' if bracket > 0 => bracket -= 1,
            _ => {}
        }
    }
    None
}

fn extract_arrow_return(rhs: &str) -> Option<&str> {
    let trimmed = rhs.trim_start();
    if !(trimmed.starts_with('(') || trimmed.starts_with('<')) {
        return None;
    }
    let close = find_matching_param_close(trimmed)?;
    trimmed[close + 1..].trim_start().strip_prefix("=>").map(str::trim)
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        return input.to_string();
    }
    let mut out: String = input.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}
