//! CodeGraph analysis engine. No desktop-framework or async-runtime dependency.
//!
//! Pipeline: walk + parse ([`walk`]) → index symbols and resolve calls
//! ([`resolve`]) → assemble the call graph ([`graph`]).

pub mod analyzers;
pub mod graph;
pub mod model;
pub mod resolve;
pub mod walk;

pub use analyzers::default_analyzers;
pub use graph::CodeGraph;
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
    let project = walk::analyze_files(root, &default_analyzers());
    let index = SymbolIndex::build(&project);
    let resolved = resolver.resolve(&project, &index);
    let graph = CodeGraph::build(&project, &resolved);
    Analysis {
        project,
        index,
        graph,
    }
}
