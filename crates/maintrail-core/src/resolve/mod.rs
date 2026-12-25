//! Call resolution contract: map every call site in a project to its target.

mod heuristic;
mod index;
pub(crate) mod python;
mod tsconfig;
mod typescript;

pub use heuristic::HeuristicResolver;
pub use index::SymbolIndex;
pub(crate) use typescript::{
    BindingKind, TS_BUILTIN_TYPES, classify_binding, defining_file, resolve_specifier,
};

use crate::analyzers::{CallSite, CalleeExpr};
use crate::model::{Archetype, ArchetypeConfidence, EdgeKind, Resolution};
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

/// Monotonic Pass 2 metadata upgrade for an existing `CodeNode` (ADR 0006).
/// Pass 2 never creates, deletes, or re-IDs nodes and never mutates `kind`,
/// `displayLabel`, facets, or compartment membership.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeMetadataUpgrade {
    pub node_id: String,
    pub archetype: Option<Archetype>,
    pub archetype_confidence: ArchetypeConfidence,
}

/// Pass 2 LSP verdict for an untagged TS/JS import binding whose implicit
/// `isTypeOnly` flag was ambiguous after Pass 1 (when `verbatimModuleSyntax`
/// is off).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportTypeUpgrade {
    pub source: String,
    pub target: String,
    pub name: String,
    pub is_type_only: bool,
}

/// Atomic metadata delta produced by a completed Pass 2 language pass (or
/// before `resolver-status` on partial fallback).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MetadataUpgrades {
    pub nodes: Vec<NodeMetadataUpgrade>,
    pub imports: Vec<ImportTypeUpgrade>,
}

impl MetadataUpgrades {
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.imports.is_empty()
    }
}

/// Returns `true` when a `typeRef` site is unresolved or only heuristically
/// matched (not directly backed by a same-file declaration or import binding)
/// after Pass 1 core lookup, and should therefore be queued for Pass 2 LSP
/// (ADR 0006). Non-`typeRef` sites always return `false`.
pub fn type_ref_needs_lsp(
    site: &CallSite,
    file_path: &str,
    index: &SymbolIndex,
    pass1_target: Option<&str>,
) -> bool {
    if site.edge_kind != EdgeKind::TypeRef {
        return false;
    }
    let Some(target_id) = pass1_target else {
        return true;
    };
    if matches!(site.callee, CalleeExpr::Node { .. }) {
        return false;
    }
    if index
        .get(target_id)
        .is_some_and(|sym| sym.node.file_path == file_path)
    {
        return false;
    }
    let scope = index.file_scope(file_path);
    match &site.callee {
        CalleeExpr::Plain { name } => {
            !scope.is_some_and(|s| s.imports.iter().any(|b| b.local_name == *name))
        }
        CalleeExpr::Path { segments } => {
            let Some(first) = segments.first() else {
                return true;
            };
            !scope.is_some_and(|s| s.imports.iter().any(|b| b.local_name == *first))
        }
        _ => true,
    }
}

/// Whether `source` contains a non-type-only empty-name import (side-effect
/// `import './x'` or dynamic `import('./x')`) resolving to `target`.
pub(crate) fn empty_name_import_mode(
    project: &ProjectAnalysis,
    index: &SymbolIndex,
    source: &str,
    target: &str,
) -> Option<crate::model::ImportMode> {
    let file = project.files.iter().find(|f| f.file_path == source)?;
    let mut mode: Option<crate::model::ImportMode> = None;
    for import in &file.module_imports {
        if import.type_only || !import.names.is_empty() {
            continue;
        }
        if typescript::resolve_specifier(index, source, &import.specifier).as_deref()
            != Some(target)
        {
            continue;
        }
        let next = if import.lazy {
            crate::model::ImportMode::Lazy
        } else {
            crate::model::ImportMode::Static
        };
        mode = Some(match mode {
            Some(existing) => existing.merge(next),
            None => next,
        });
    }
    mode
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::default_analyzers;
    use crate::walk::analyze_files;
    use tempfile::TempDir;

    fn analyze_temp(files: &[(&str, &str)]) -> (TempDir, ProjectAnalysis, SymbolIndex, Vec<ResolvedCall>) {
        let dir = TempDir::new().unwrap();
        for (rel, contents) in files {
            let path = dir.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, contents).unwrap();
        }
        let project = analyze_files(dir.path(), &default_analyzers());
        let index = SymbolIndex::build(&project);
        let base = HeuristicResolver.resolve(&project, &index);
        (dir, project, index, base)
    }

    #[test]
    fn type_ref_needs_lsp_skips_local_and_imported_but_queues_unresolved_and_global_guesses() {
        let (_dir, project, index, base) = analyze_temp(&[
            ("types.ts", "export interface ImportedType { a: string }\nexport interface GlobalOnly { b: number }\n"),
            (
                "main.ts",
                "import { ImportedType } from './types';\ninterface LocalType { x: number }\nexport function f(a: LocalType, b: ImportedType, c: GlobalOnly, d: MissingType) {}\n",
            ),
        ]);
        let file_idx = project
            .files
            .iter()
            .position(|f| f.file_path == "main.ts")
            .unwrap();
        let file = &project.files[file_idx];
        let target_for = |site_idx| {
            base.iter()
                .find(|c| c.file_idx == file_idx && c.site_idx == site_idx)
                .map(|c| c.target_id.as_str())
        };
        let flagged: Vec<&str> = file
            .call_sites
            .iter()
            .enumerate()
            .filter(|(idx, site)| type_ref_needs_lsp(site, "main.ts", &index, target_for(*idx)))
            .filter_map(|(_, site)| match &site.callee {
                CalleeExpr::Plain { name } => Some(name.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(flagged, vec!["GlobalOnly", "MissingType"]);
    }
}
