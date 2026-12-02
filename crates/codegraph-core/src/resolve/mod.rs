//! Call resolution contract: map every call site in a project to its target.

mod heuristic;
mod index;

pub use heuristic::HeuristicResolver;
pub use index::SymbolIndex;

use crate::model::Resolution;
use crate::walk::ProjectAnalysis;

/// Call site `site_idx` of file `file_idx` (indices into
/// [`ProjectAnalysis::files`] and its `call_sites`) targets `target_id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedCall {
    pub file_idx: usize,
    pub site_idx: usize,
    pub target_id: String,
    pub resolution: Resolution,
}

/// Resolves all call sites of a project at once, so an implementation can
/// batch or pipeline its lookups. Unresolved call sites are simply absent.
pub trait CallResolver: Send + Sync {
    fn resolve(&self, project: &ProjectAnalysis, index: &SymbolIndex) -> Vec<ResolvedCall>;
}
