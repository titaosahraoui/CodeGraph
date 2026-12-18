//! The language-server resolver: asks each language's server where every
//! call site's callee is defined, and maps the answers to graph nodes.

use crate::client::{Client, RpcError, lock};
use crate::location::{Place, ProjectFiles, locations};
use crate::servers::{
    Availability, ServerKind, ServerLaunch, Servers, initialization_options, kind_for,
};
use codegraph_core::analyzers::CallSite;
use codegraph_core::walk::ProjectAnalysis;
use codegraph_core::{
    CallResolver, CancelToken, EdgeKind, HeuristicResolver, JobControl, Language, NodeKind, Phase,
    Progress, ResolvedCall, SiteAnswer, SiteRef, SymbolIndex, overlay,
};
use futures_util::StreamExt;
use futures_util::stream::FuturesUnordered;
use lsp_types::{Position, Url};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};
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
    /// The project is untrusted and no bundled TypeScript server is available.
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
            .thread_name("codegraph-lsp")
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
        let languages: BTreeSet<Language> = project
            .files
            .iter()
            .filter(|f| !f.call_sites.is_empty())
            .map(|f| f.language)
            .collect();
        let files = ProjectFiles::new(&self.root, project);
        let mut statuses = Vec::new();
        for language in languages {
            if job.cancel.is_cancelled() {
                break;
            }
            let run = self.resolve_language(language, project, index, &files, job, on_answers);
            statuses.push(self.runtime().block_on(run));
        }
        statuses
    }

    /// Tells running servers that these project files changed on disk.
    pub fn files_changed(&self, file_paths: &[String]) {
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

    async fn resolve_language(
        &self,
        language: Language,
        project: &ProjectAnalysis,
        index: &SymbolIndex,
        files: &ProjectFiles,
        job: &JobControl<'_>,
        on_answers: &mut dyn FnMut(Vec<(SiteRef, SiteAnswer)>),
    ) -> LanguageStatus {
        let kind = kind_for(language);
        let sites: Vec<(SiteRef, &str, &CallSite)> = project
            .files
            .iter()
            .enumerate()
            .filter(|(_, f)| f.language == language)
            .flat_map(|(file_idx, f)| {
                f.call_sites.iter().enumerate().map(move |(site_idx, s)| {
                    (SiteRef { file_idx, site_idx }, f.file_path.as_str(), s)
                })
            })
            .collect();
        let mut status = LanguageStatus {
            language,
            server: kind.name.to_string(),
            answered: 0,
            total: sites.len(),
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
        // the first ones open (tsserver): open them all, then wait for that
        // load too, or the first answers come from a half-loaded project.
        if kind.open_documents {
            let mut opened_any = false;
            let language_files: BTreeSet<&str> = sites.iter().map(|&(_, file, _)| file).collect();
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
                total: sites.len(),
            })
        };
        report(0);
        let session_ref: &Session = &session;
        let mut pending = sites.iter();
        let mut in_flight = FuturesUnordered::new();
        let mut batch = Vec::new();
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
                        on_answers(std::mem::take(&mut batch));
                        self.forget(language, &session);
                        let message = format!("{} stopped answering", kind.name);
                        return fall_back(status, FallbackReason::TimedOut, message);
                    }
                }
                Err(RpcError::Server(_)) => timeouts_in_a_row = 0,
                Err(RpcError::Dead(reason)) => {
                    on_answers(std::mem::take(&mut batch));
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
            on_answers(batch);
        }
        report(done);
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
        let options = initialization_options(kind, &launch, &self.root, self.trusted);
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
            return Err(failed(format!(
                "no TypeScript is installed beside {}, and an untrusted project's own is not run",
                kind.name
            )));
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
                return Err(failed(format!("{} refused to start: {message}", kind.name)));
            }
        }
        let _ = client.notify("initialized", json!({})).await;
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
        // parameter, a hook's setter. Calling it is no call to the function.
        if def_pos.line as usize + 1 != target.node.line_range.0
            && encloses_caller(index, &target.node.id, &call.caller_id)
        {
            return Ok(None);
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

fn is_trait_method(index: &SymbolIndex, node: &codegraph_core::CodeNode) -> bool {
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
