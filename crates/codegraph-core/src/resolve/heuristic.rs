//! Name-based call resolution. Never guesses: more than one candidate means
//! the call stays unresolved.

use super::{CallResolver, ResolvedCall, SymbolIndex};
use crate::analyzers::{CallSite, CalleeExpr, DefinedSymbol};
use crate::model::Resolution;
use crate::walk::ProjectAnalysis;

pub struct HeuristicResolver;

impl CallResolver for HeuristicResolver {
    fn resolve(&self, project: &ProjectAnalysis, index: &SymbolIndex) -> Vec<ResolvedCall> {
        let mut out = Vec::new();
        for (file_idx, file) in project.files.iter().enumerate() {
            for (site_idx, site) in file.call_sites.iter().enumerate() {
                if let Some(target_id) = resolve_site(&file.file_path, site, index) {
                    out.push(ResolvedCall {
                        file_idx,
                        site_idx,
                        target_id,
                        resolution: Resolution::Heuristic,
                    });
                }
            }
        }
        out
    }
}

fn resolve_site(file: &str, site: &CallSite, index: &SymbolIndex) -> Option<String> {
    match &site.callee {
        CalleeExpr::Plain { name } => sole_candidate(index.in_file(file, name)),
        _ => None,
    }
}

/// The only candidate's id; `None` when there are zero or several (never guess).
fn sole_candidate(candidates: Vec<&DefinedSymbol>) -> Option<String> {
    match candidates.as_slice() {
        [only] => Some(only.node.id.clone()),
        _ => None,
    }
}
