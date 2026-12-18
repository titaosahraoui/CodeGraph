//! Import edges: "file A depends on file B", from the module imports of
//! TS/JS files (libraries and type-only imports dropped, barrels followed)
//! and, for languages without them yet, from calls aggregated by file.

use crate::graph::CodeGraph;
use crate::model::{ImportMode, Language};
use crate::resolve::{SymbolIndex, defining_file, resolve_specifier};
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

/// Import edges of the TS/JS files, plus every file some non-test file
/// imports literally (before barrels are followed): a barrel is imported
/// even when no edge ends at it.
#[derive(Debug, Default)]
pub struct StaticImports {
    pub edges: Vec<ImportEdge>,
    pub imported: std::collections::BTreeSet<String>,
}

/// Edges of the TS/JS files' module imports.
pub(crate) fn static_edges(project: &ProjectAnalysis, index: &SymbolIndex) -> StaticImports {
    let mut imported = BTreeSet::new();
    let mut merged: BTreeMap<(String, String, bool), (BTreeSet<String>, ImportMode)> =
        BTreeMap::new();
    for file in project
        .files
        .iter()
        .filter(|f| f.language == Language::Typescript)
    {
        for import in file.module_imports.iter().filter(|i| !i.type_only) {
            let Some(target) = resolve_specifier(index, &file.file_path, &import.specifier) else {
                continue;
            };
            if !super::is_test_file(&file.file_path) {
                imported.insert(target.clone());
            }
            let mut hits: Vec<(String, Option<&str>)> = Vec::new();
            if import.names.is_empty() {
                hits.push((target.clone(), None));
            }
            for name in &import.names {
                let defined = if name == "*" {
                    target.clone()
                } else {
                    defining_file(index, &target, name)
                };
                hits.push((defined, Some(name)));
            }
            let mode = if import.lazy {
                ImportMode::Lazy
            } else {
                ImportMode::Static
            };
            for (to, name) in hits {
                if to == file.file_path {
                    continue;
                }
                let entry = merged
                    .entry((file.file_path.clone(), to, import.type_only))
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
    StaticImports { edges, imported }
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
