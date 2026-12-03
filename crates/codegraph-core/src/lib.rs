//! CodeGraph analysis engine. No desktop-framework or async-runtime dependency.
//!
//! Pipeline: walk + parse ([`walk`]) → index symbols and resolve calls
//! ([`resolve`]) → assemble the call graph ([`graph`]).

pub mod analyzers;
pub mod graph;
pub mod job;
pub mod model;
pub mod resolve;
pub mod walk;

pub use analyzers::default_analyzers;
pub use graph::CodeGraph;
pub use job::{AnalyzeError, CancelToken, JobControl, Phase, Progress};
pub use model::*;
pub use resolve::{CallResolver, HeuristicResolver, SymbolIndex};
pub use walk::ProjectAnalysis;

use std::path::Path;

/// Everything known about an analyzed project, kept in memory by the shell.
pub struct Analysis {
    pub project: ProjectAnalysis,
    pub index: SymbolIndex,
    pub graph: CodeGraph,
}

/// Analyzes the project at `root` with the default analyzers, resolving
/// calls with `resolver`.
pub fn analyze(root: &Path, resolver: &dyn CallResolver) -> Analysis {
    finish(walk::analyze_files(root, &default_analyzers()), resolver)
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
    let files = project.files.len();
    job.report(Phase::Done, files, files);
    Ok(Analysis {
        project,
        index,
        graph,
    })
}

fn finish(project: ProjectAnalysis, resolver: &dyn CallResolver) -> Analysis {
    let index = SymbolIndex::build(&project);
    let resolved = resolver.resolve(&project, &index);
    let graph = CodeGraph::build(&project, &resolved);
    Analysis {
        project,
        index,
        graph,
    }
}
