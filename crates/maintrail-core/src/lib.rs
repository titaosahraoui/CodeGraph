//! Maintrail analysis engine. No desktop-framework or async-runtime dependency.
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
pub use graph::{CodeGraph, EdgeChanges, is_findable_node, is_traceable_root};
pub use job::{AnalyzeError, CancelToken, JobControl, Phase, Progress};
pub use model::*;
pub use resolve::{
    CallResolver, HeuristicResolver, ImportTypeUpgrade, MetadataUpgrades, NodeMetadataUpgrade,
    ResolvedCall, SiteAnswer, SiteRef, SymbolIndex, overlay, type_ref_needs_lsp,
};
pub use walk::ProjectAnalysis;

use std::collections::{HashMap, HashSet};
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

    /// This analysis with both edge `answers` and monotonic Pass 2 `metadata`
    /// upgrades applied (ADR 0006). Pass 2 never creates, deletes, or re-IDs
    /// nodes and never mutates `kind`, `displayLabel`, facets, or compartments.
    pub fn with_answers_and_metadata(
        &self,
        answers: &HashMap<SiteRef, SiteAnswer>,
        metadata: &MetadataUpgrades,
    ) -> Analysis {
        if metadata.is_empty() {
            return self.with_answers(answers);
        }
        let resolved = overlay(&self.resolved, answers);
        let project = apply_node_metadata(&self.project, &metadata.nodes)
            .map(Arc::new)
            .unwrap_or_else(|| Arc::clone(&self.project));
        let imports = apply_import_metadata(&self.imports, &self.project, &self.index, &metadata.imports)
            .map(Arc::new)
            .unwrap_or_else(|| Arc::clone(&self.imports));
        Analysis {
            project: Arc::clone(&project),
            index: Arc::clone(&self.index),
            resolved: Arc::clone(&self.resolved),
            graph: CodeGraph::build(&project, &resolved),
            imports,
        }
    }
}

/// Returns whether a node's `(archetype, archetype_confidence)` may be upgraded
/// monotonically to `new_conf`: only `Heuristic` archetypes can be confirmed or
/// corrected by `Lsp`; `Syntax` stays strictly locked and `Lsp` never regresses.
fn can_upgrade_archetype(
    node: &CodeNode,
    new_archetype: Option<Archetype>,
    new_conf: ArchetypeConfidence,
) -> bool {
    if new_conf != ArchetypeConfidence::Lsp {
        return false;
    }
    if node.archetype_confidence != Some(ArchetypeConfidence::Heuristic) {
        return false;
    }
    node.archetype != new_archetype || node.archetype_confidence != Some(new_conf)
}

fn apply_node_metadata(
    base: &ProjectAnalysis,
    upgrades: &[NodeMetadataUpgrade],
) -> Option<ProjectAnalysis> {
    if upgrades.is_empty() {
        return None;
    }
    let mut by_id: HashMap<&str, &NodeMetadataUpgrade> = HashMap::new();
    for up in upgrades {
        by_id.entry(up.node_id.as_str()).or_insert(up);
    }
    let mut changed = false;
    let mut project = base.clone();
    for file in &mut project.files {
        for sym in &mut file.symbols {
            if let Some(up) = by_id.get(sym.node.id.as_str())
                && can_upgrade_archetype(&sym.node, up.archetype, up.archetype_confidence)
            {
                sym.node.archetype = up.archetype;
                sym.node.archetype_confidence = Some(up.archetype_confidence);
                changed = true;
            }
        }
    }
    changed.then_some(project)
}

fn apply_import_metadata(
    base_imports: &structure::StaticImports,
    project: &ProjectAnalysis,
    index: &SymbolIndex,
    upgrades: &[ImportTypeUpgrade],
) -> Option<structure::StaticImports> {
    if upgrades.is_empty() {
        return None;
    }
    let mut edges = base_imports.edges.clone();
    let mut seen: HashSet<(&str, &str, &str)> = HashSet::new();
    let mut changed = false;
    for up in upgrades {
        if !seen.insert((up.source.as_str(), up.target.as_str(), up.name.as_str())) {
            continue;
        }
        if !up.is_type_only {
            continue;
        }
        let Some(val_idx) = edges.iter().position(|e| {
            e.source == up.source
                && e.target == up.target
                && !e.is_type_only
                && e.names.iter().any(|n| n == &up.name)
        }) else {
            continue;
        };
        changed = true;
        edges[val_idx].names.retain(|n| n != &up.name);
        if edges[val_idx].names.is_empty() {
            match resolve::empty_name_import_mode(project, index, &up.source, &up.target) {
                Some(remaining_mode) => edges[val_idx].mode = remaining_mode,
                None => {
                    edges.remove(val_idx);
                }
            }
        }
        if let Some(ty_edge) = edges
            .iter_mut()
            .find(|e| e.source == up.source && e.target == up.target && e.is_type_only)
        {
            if !ty_edge.names.iter().any(|n| n == &up.name) {
                ty_edge.names.push(up.name.clone());
                ty_edge.names.sort();
            }
            ty_edge.mode = ty_edge.mode.merge(ImportMode::Static);
        } else {
            edges.push(structure::ImportEdge {
                source: up.source.clone(),
                target: up.target.clone(),
                names: vec![up.name.clone()],
                mode: ImportMode::Static,
                is_type_only: true,
            });
        }
    }
    if !changed {
        return None;
    }
    edges.sort_by(|a, b| {
        (&a.source, &a.target, a.is_type_only).cmp(&(&b.source, &b.target, b.is_type_only))
    });
    Some(structure::StaticImports {
        edges,
        imported: base_imports.imported.clone(),
        literal_imports: base_imports.literal_imports.clone(),
        ambiguous_imports: base_imports.ambiguous_imports.clone(),
    })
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
    mut project: ProjectAnalysis,
    resolver: &dyn CallResolver,
    job: &JobControl,
) -> Result<Analysis, AnalyzeError> {
    job.check()?;
    job.report(Phase::Indexing, 0, 1);
    for file in &mut project.files {
        if let Some((module, _)) = &file.pending_python_init {
            file.symbols.retain(|s| s.node.id != module.node.id);
            file.call_sites.retain(|s| s.caller_id != module.node.id);
        }
    }
    let mut index = SymbolIndex::build(&project);
    resolve::python::finalize_startup(&mut project, &mut index);
    index.link_rust_owners(&mut project);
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

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn analyze_temp(files: &[(&str, &str)]) -> (TempDir, Analysis) {
        let dir = TempDir::new().unwrap();
        for (rel, contents) in files {
            let path = dir.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, contents).unwrap();
        }
        let analysis = analyze(dir.path(), &HeuristicResolver);
        (dir, analysis)
    }

    #[test]
    fn metadata_upgrades_are_monotonic_lock_syntax_and_preserve_identity_and_facets() {
        let (_dir, base) = analyze_temp(&[(
            "src/a.tsx",
            "import { useState } from 'react';\nexport function Card() { const [n] = useState(0); return <div>{n}</div>; }\nexport function useHeuristic() { return 42; }\nexport function useConfirmed() { return 1; }\n",
        )]);
        let card_before = base.graph.node("src/a.tsx::Card").unwrap().clone();
        assert_eq!(card_before.archetype, Some(Archetype::Component));
        assert_eq!(card_before.archetype_confidence, Some(ArchetypeConfidence::Syntax));

        let heur_before = base.graph.node("src/a.tsx::useHeuristic").unwrap().clone();
        assert_eq!(heur_before.archetype, Some(Archetype::Hook));
        assert_eq!(heur_before.archetype_confidence, Some(ArchetypeConfidence::Heuristic));

        let meta = MetadataUpgrades {
            nodes: vec![
                NodeMetadataUpgrade {
                    node_id: "src/a.tsx::Card".into(),
                    archetype: None,
                    archetype_confidence: ArchetypeConfidence::Lsp,
                },
                NodeMetadataUpgrade {
                    node_id: "src/a.tsx::useHeuristic".into(),
                    archetype: None,
                    archetype_confidence: ArchetypeConfidence::Lsp,
                },
                NodeMetadataUpgrade {
                    node_id: "src/a.tsx::useConfirmed".into(),
                    archetype: Some(Archetype::Hook),
                    archetype_confidence: ArchetypeConfidence::Lsp,
                },
            ],
            imports: Vec::new(),
        };

        let upgraded = base.with_answers_and_metadata(&HashMap::new(), &meta);

        // `syntax` archetype stays strictly locked.
        let card_after = upgraded.graph.node("src/a.tsx::Card").unwrap();
        assert_eq!(card_after.archetype, Some(Archetype::Component));
        assert_eq!(card_after.archetype_confidence, Some(ArchetypeConfidence::Syntax));

        // Contradicted `heuristic` clears to None with Lsp confidence, keeping identity & facets.
        let heur_after = upgraded.graph.node("src/a.tsx::useHeuristic").unwrap();
        assert_eq!(heur_after.archetype, None);
        assert_eq!(heur_after.archetype_confidence, Some(ArchetypeConfidence::Lsp));
        assert_eq!(heur_after.id, heur_before.id);
        assert_eq!(heur_after.kind, heur_before.kind);
        assert_eq!(heur_after.display_label, heur_before.display_label);
        assert_eq!(heur_after.is_exported, heur_before.is_exported);
        assert_eq!(heur_after.is_default_export, heur_before.is_default_export);
        assert_eq!(heur_after.is_async, heur_before.is_async);
        assert_eq!(heur_after.directive, heur_before.directive);
        assert_eq!(heur_after.is_ambient, heur_before.is_ambient);

        // Confirmed `heuristic` advances to Lsp without altering archetype.
        let conf_after = upgraded.graph.node("src/a.tsx::useConfirmed").unwrap();
        assert_eq!(conf_after.archetype, Some(Archetype::Hook));
        assert_eq!(conf_after.archetype_confidence, Some(ArchetypeConfidence::Lsp));

        // Attempting to regress an `lsp` node fails silently.
        let regress = MetadataUpgrades {
            nodes: vec![NodeMetadataUpgrade {
                node_id: "src/a.tsx::useConfirmed".into(),
                archetype: None,
                archetype_confidence: ArchetypeConfidence::Heuristic,
            }],
            imports: Vec::new(),
        };
        let after_regress = upgraded.with_answers_and_metadata(&HashMap::new(), &regress);
        let conf_regressed = after_regress.graph.node("src/a.tsx::useConfirmed").unwrap();
        assert_eq!(conf_regressed.archetype, Some(Archetype::Hook));
        assert_eq!(conf_regressed.archetype_confidence, Some(ArchetypeConfidence::Lsp));
    }

    #[test]
    fn import_metadata_upgrade_splits_mixed_value_and_type_only_bindings() {
        let (_dir, base) = analyze_temp(&[
            ("src/types.ts", "export interface OnlyType { a: string }\n"),
            ("src/vals.ts", "export const realVal = 1;\n"),
            (
                "src/barrel.ts",
                "export * from 'some-external-pkg';\nexport * from './types';\nexport * from './vals';\n",
            ),
            (
                "src/main.ts",
                "import { OnlyType, realVal } from './barrel';\nexport const x = realVal;\n",
            ),
        ]);
        // `some-external-pkg` makes `OnlyType` ambiguous in Pass 1 (kept as `is_type_only: false`).
        assert!(
            base.imports
                .ambiguous_imports
                .iter()
                .any(|a| a.source == "src/main.ts" && a.name == "OnlyType"),
            "expected OnlyType in ambiguous_imports: {:?}",
            base.imports.ambiguous_imports
        );
        let amb_only = base
            .imports
            .ambiguous_imports
            .iter()
            .find(|a| a.source == "src/main.ts" && a.name == "OnlyType")
            .unwrap()
            .clone();
        let meta = MetadataUpgrades {
            nodes: Vec::new(),
            imports: vec![ImportTypeUpgrade {
                source: amb_only.source,
                target: amb_only.target.clone(),
                name: "OnlyType".into(),
                is_type_only: true,
            }],
        };

        let upgraded = base.with_answers_and_metadata(&HashMap::new(), &meta);
        assert!(
            upgraded.imports.edges.iter().any(|e| {
                e.source == "src/main.ts"
                    && e.target == amb_only.target
                    && e.is_type_only
                    && e.names == vec!["OnlyType".to_string()]
            }),
            "expected OnlyType edge upgraded to is_type_only: true; got {:?}",
            upgraded.imports.edges
        );
        assert!(
            !upgraded.imports.edges.iter().any(|e| {
                e.source == "src/main.ts"
                    && e.target == amb_only.target
                    && !e.is_type_only
                    && e.names.contains(&"OnlyType".to_string())
            }),
            "expected OnlyType removed from value edge; got {:?}",
            upgraded.imports.edges
        );
    }
}
