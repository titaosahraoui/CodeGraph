//! CodeGraph analysis engine. No desktop-framework or async-runtime dependency.
//!
//! Pipeline: walk + parse ([`walk`]) → index symbols and resolve calls
//! ([`resolve`]) → assemble the call graph ([`graph`]).

pub mod analyzers;
pub mod graph;
pub mod job;
pub mod model;
pub mod resolve;
pub mod structure;
pub mod walk;

pub use analyzers::default_analyzers;
pub use graph::{CodeGraph, EdgeChanges, is_traceable_root};
pub use job::{AnalyzeError, CancelToken, JobControl, Phase, Progress};
pub use model::*;
pub use resolve::{
    CallResolver, HeuristicResolver, ResolvedCall, SiteAnswer, SiteRef, SymbolIndex, overlay,
};
pub use walk::ProjectAnalysis;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

/// Everything known about an analyzed project, kept in memory by the shell.
pub struct Analysis {
    pub project: Arc<ProjectAnalysis>,
    pub index: Arc<SymbolIndex>,
    /// What the resolver the analysis ran with found, before any answers.
    pub resolved: Arc<Vec<ResolvedCall>>,
    pub graph: CodeGraph,
    /// TS/JS import edges; other languages' come from `graph` per query.
    pub imports: Arc<structure::StaticImports>,
}

impl Analysis {
    /// This analysis with the call sites in `answers` resolved by them
    /// instead (see [`overlay`]); sites without an answer keep their
    /// resolution. Project, index and first resolution are shared.
    pub fn with_answers(&self, answers: &HashMap<SiteRef, SiteAnswer>) -> Analysis {
        let resolved = overlay(&self.resolved, answers);
        Analysis {
            project: Arc::clone(&self.project),
            index: Arc::clone(&self.index),
            resolved: Arc::clone(&self.resolved),
            graph: CodeGraph::build(&self.project, &resolved),
            imports: Arc::clone(&self.imports),
        }
    }
}

/// Analyzes the project at `root` with the default analyzers, resolving
/// calls with `resolver`.
pub fn analyze(root: &Path, resolver: &dyn CallResolver) -> Analysis {
    let never = CancelToken::default();
    let quiet = JobControl {
        cancel: &never,
        progress: &|_| {},
    };
    finish_job(
        walk::analyze_files(root, &default_analyzers()),
        resolver,
        &quiet,
    )
    .expect("a job that is never cancelled finishes")
}

/// [`analyze`] as a job: reports progress through every [`Phase`], stops
/// when cancelled and fails when `root` is not a readable folder.
pub fn analyze_job(
    root: &Path,
    resolver: &dyn CallResolver,
    job: &JobControl,
) -> Result<Analysis, AnalyzeError> {
    let project = walk::analyze_files_job(root, &default_analyzers(), None, job)?;
    finish_job(project, resolver, job)
}

/// Analyzes `previous`'s project again, re-parsing only the files whose
/// modified time changed (and new ones); index, calls and graph are rebuilt.
pub fn reanalyze_job(
    previous: &Analysis,
    resolver: &dyn CallResolver,
    job: &JobControl,
) -> Result<Analysis, AnalyzeError> {
    let root = &previous.project.root;
    let project =
        walk::analyze_files_job(root, &default_analyzers(), Some(&previous.project), job)?;
    finish_job(project, resolver, job)
}

fn finish_job(
    project: ProjectAnalysis,
    resolver: &dyn CallResolver,
    job: &JobControl,
) -> Result<Analysis, AnalyzeError> {
    job.check()?;
    job.report(Phase::Indexing, 0, 1);
    let index = SymbolIndex::build(&project);
    job.report(Phase::Indexing, 1, 1);
    job.check()?;
    job.report(Phase::Resolving, 0, 1);
    let resolved = resolver.resolve(&project, &index);
    job.report(Phase::Resolving, 1, 1);
    job.check()?;
    let graph = CodeGraph::build(&project, &resolved);
    let imports = structure::static_edges(&project, &index);
    let files = project.files.len();
    job.report(Phase::Done, files, files);
    Ok(Analysis {
        project: Arc::new(project),
        index: Arc::new(index),
        resolved: Arc::new(resolved),
        graph,
        imports: Arc::new(imports),
    })
}
