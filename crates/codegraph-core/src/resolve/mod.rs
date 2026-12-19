//! Call resolution contract: map every call site in a project to its target.

mod heuristic;
mod index;
mod python;
mod tsconfig;
mod typescript;

pub use heuristic::HeuristicResolver;
pub use index::SymbolIndex;
pub(crate) use typescript::{
    BindingKind, TS_BUILTIN_TYPES, classify_binding, defining_file, resolve_specifier,
};

use crate::model::Resolution;
use crate::walk::ProjectAnalysis;
use std::collections::HashMap;

/// Call site `site_idx` of file `file_idx` (indices into
/// [`ProjectAnalysis::files`] and its `call_sites`) targets `target_id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedCall {
    pub file_idx: usize,
    pub site_idx: usize,
    pub target_id: String,
    pub resolution: Resolution,
    /// The target is one implementation a dynamic dispatch may reach, not
    /// the declaration the call names.
    pub dispatch: bool,
}

/// A call site, by its indices into [`ProjectAnalysis::files`] and that
/// file's `call_sites`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SiteRef {
    pub file_idx: usize,
    pub site_idx: usize,
}

/// What a language server said a call site calls. A site it could not
/// answer has no answer at all, and keeps its heuristic resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SiteAnswer {
    /// The callee is the project node `target_id`. When that is a trait or
    /// interface method declaration, `implementations` are the nodes a
    /// dispatch may reach (empty when there are too many to draw).
    Targets {
        target_id: String,
        implementations: Vec<String>,
    },
    /// The callee is outside the project: no edge.
    External,
}

/// `base` with every answered call site resolved by its answer instead:
/// the language server's word replaces the heuristic one, site by site.
pub fn overlay(base: &[ResolvedCall], answers: &HashMap<SiteRef, SiteAnswer>) -> Vec<ResolvedCall> {
    let answered = |c: &ResolvedCall| {
        answers.contains_key(&SiteRef {
            file_idx: c.file_idx,
            site_idx: c.site_idx,
        })
    };
    let mut out: Vec<ResolvedCall> = base.iter().filter(|c| !answered(c)).cloned().collect();
    let mut sites: Vec<_> = answers.iter().collect();
    sites.sort_by_key(|(site, _)| **site);
    for (site, answer) in sites {
        let SiteAnswer::Targets {
            target_id,
            implementations,
        } = answer
        else {
            continue;
        };
        let call = |target_id: &str, dispatch| ResolvedCall {
            file_idx: site.file_idx,
            site_idx: site.site_idx,
            target_id: target_id.to_string(),
            resolution: Resolution::Lsp,
            dispatch,
        };
        out.push(call(target_id, false));
        out.extend(
            implementations
                .iter()
                .filter(|i| *i != target_id)
                .map(|i| call(i, true)),
        );
    }
    out.sort_by_key(|c| (c.file_idx, c.site_idx));
    out
}

/// Resolves all call sites of a project at once, so an implementation can
/// batch or pipeline its lookups. Unresolved call sites are simply absent.
pub trait CallResolver: Send + Sync {
    fn resolve(&self, project: &ProjectAnalysis, index: &SymbolIndex) -> Vec<ResolvedCall>;
}
