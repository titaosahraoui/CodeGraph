//! Import edges: "file A depends on file B", from the module imports of
//! TS/JS files (libraries dropped, type-only imports retained with
//! `isTypeOnly: true`, barrels followed while literal hits feed `reached()`)
//! and, for languages without them yet, from calls aggregated by file.

use crate::analyzers::SourcePos;
use crate::graph::CodeGraph;
use crate::model::{ImportMode, Language};
use crate::resolve::{BindingKind, SymbolIndex, classify_binding, defining_file, resolve_specifier};
use crate::walk::ProjectAnalysis;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportEdge {
    pub source: String,
    pub target: String,
    /// The imported names (`default`, `*`, `a`); the called functions for an
    /// edge aggregated from calls.
    pub names: Vec<String>,
    /// Loading mode: `static`, `lazy`, or `mixed` when both occur.
    pub mode: ImportMode,
    /// True when this edge represents type-only imports.
    pub is_type_only: bool,
}

/// An untagged TS/JS import binding whose `isTypeOnly` status could not be
/// decided unambiguously by Pass 1 core cross-file lookup (when
/// `verbatimModuleSyntax` is off), queued for Pass 2 LSP (ADR 0006).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AmbiguousImport {
    pub source: String,
    pub target: String,
    pub specifier: String,
    pub name: String,
    pub position: Option<SourcePos>,
}

/// Import edges of the TS/JS files, plus every file some non-test file
/// imports literally (before barrels are followed): a barrel is reached
/// even when no structural edge ends at it.
#[derive(Debug, Default)]
pub struct StaticImports {
    pub edges: Vec<ImportEdge>,
    pub imported: BTreeSet<String>,
    /// Literal imports keyed by importing file (before barrel-following),
    /// used by `Structure::reached()` so only reached importers mark barrels reached.
    pub literal_imports: BTreeMap<String, BTreeSet<String>>,
    /// Untagged import bindings needing Pass 2 LSP verification.
    pub ambiguous_imports: Vec<AmbiguousImport>,
}

/// Edges of the TS/JS files' module imports.
pub(crate) fn static_edges(project: &ProjectAnalysis, index: &SymbolIndex) -> StaticImports {
    let mut imported = BTreeSet::new();
    let mut literal_imports: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut ambiguous_imports: Vec<AmbiguousImport> = Vec::new();
    let mut merged: BTreeMap<(String, String, bool), (BTreeSet<String>, ImportMode)> =
        BTreeMap::new();
    for file in project
        .files
        .iter()
        .filter(|f| f.language == Language::Typescript)
    {
        let vms = index.aliases().verbatim_module_syntax(&file.file_path);
        for import in &file.module_imports {
            let Some(target) = resolve_specifier(index, &file.file_path, &import.specifier) else {
                continue;
            };
            if !super::is_test_file(&file.file_path) {
                imported.insert(target.clone());
            }
            if target != file.file_path {
                literal_imports
                    .entry(file.file_path.clone())
                    .or_default()
                    .insert(target.clone());
            }
            let mode = if import.lazy {
                ImportMode::Lazy
            } else {
                ImportMode::Static
            };
            let mut hits: Vec<(String, Option<&str>, bool)> = Vec::new();
            if import.names.is_empty() {
                // Side-effect import (`import './setup'`) is value / static;
                // dynamic `import('./x')` is value / lazy.
                hits.push((target.clone(), None, import.type_only));
            }
            for (idx, name) in import.names.iter().enumerate() {
                let defined = if name == "*" {
                    target.clone()
                } else {
                    defining_file(index, &target, name)
                };
                let is_type_only = if import.type_only {
                    true
                } else if import.lazy || name == "*" || vms {
                    false
                } else {
                    match classify_binding(index, &target, name) {
                        BindingKind::TypeOnly => true,
                        BindingKind::Value => false,
                        BindingKind::Ambiguous => {
                            ambiguous_imports.push(AmbiguousImport {
                                source: file.file_path.clone(),
                                target: defined.clone(),
                                specifier: import.specifier.clone(),
                                name: name.clone(),
                                position: import.name_positions.get(idx).copied().flatten(),
                            });
                            false
                        }
                    }
                };
                hits.push((defined, Some(name.as_str()), is_type_only));
            }
            for (to, name, is_type_only) in hits {
                if to == file.file_path {
                    continue;
                }
                let entry = merged
                    .entry((file.file_path.clone(), to, is_type_only))
                    .and_modify(|(_, existing)| *existing = existing.merge(mode))
                    .or_insert_with(|| (BTreeSet::new(), mode));
                if let Some(name) = name {
                    entry.0.insert(name.to_string());
                }
            }
        }
    }
    let edges = merged
        .into_iter()
        .map(|((source, target, is_type_only), (names, mode))| ImportEdge {
            source,
            target,
            names: names.into_iter().collect(),
            mode,
            is_type_only,
        })
        .collect();
    StaticImports {
        edges,
        imported,
        literal_imports,
        ambiguous_imports,
    }
}

/// File-to-file edges aggregated from call edges, for files of languages
/// that have no import edges (Rust, Python), plus calls from TS into them.
pub(crate) fn call_edges(graph: &CodeGraph) -> Vec<ImportEdge> {
    let mut merged: BTreeMap<(String, String), BTreeSet<String>> = BTreeMap::new();
    for edge in graph.edges() {
        let (Some(from), Some(to)) = (graph.node(&edge.source), graph.node(&edge.target)) else {
            continue;
        };
        if from.file_path == to.file_path {
            continue;
        }
        let covered = from.language == Language::Typescript && to.language == Language::Typescript;
        if covered {
            continue;
        }
        merged
            .entry((from.file_path.clone(), to.file_path.clone()))
            .or_default()
            .insert(to.label.clone());
    }
    merged
        .into_iter()
        .map(|((source, target), names)| ImportEdge {
            source,
            target,
            names: names.into_iter().collect(),
            mode: ImportMode::Static,
            is_type_only: false,
        })
        .collect()
}
