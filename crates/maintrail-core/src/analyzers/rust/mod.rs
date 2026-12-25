//! Rust analyzer (tree-sitter).

use super::{FileAnalysis, LanguageAnalyzer};
use crate::model::{Language, NodeKind};
use std::collections::HashSet;

mod calls;
mod defs;
mod imports;

pub(crate) use calls::unwrap_type_path;

pub struct RustAnalyzer;

impl LanguageAnalyzer for RustAnalyzer {
    fn language(&self) -> Language {
        Language::Rust
    }

    fn extensions(&self) -> &[&str] {
        &["rs"]
    }

    fn analyze_file(&self, rel_path: &str, source: &str) -> FileAnalysis {
        // A parser per call: parsers are not Sync, and files are analyzed in parallel.
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&tree_sitter_rust::LANGUAGE.into())
            .expect("tree-sitter-rust grammar matches the tree-sitter version");
        let mut analysis = FileAnalysis {
            file_path: rel_path.to_string(),
            language: Language::Rust,
            symbols: Vec::new(),
            call_sites: Vec::new(),
            imports: Vec::new(),
            module_imports: Vec::new(),
            trait_impls: Vec::new(),
            default_export: None,
            entry_targets: Vec::new(),
            file_shape: super::FileShape::Normal,
            directive: None,
            export_specs: Vec::new(),
            wiring_values: Vec::new(),
            pending_python_init: None,
        };
        let Some(tree) = parser.parse(source, None) else {
            return analysis;
        };
        let (definitions, trait_impls) = defs::collect(rel_path, source, tree.root_node());
        analysis.trait_impls = trait_impls;
        analysis.imports = imports::collect(source, tree.root_node());
        let imported_non_std_names: HashSet<&str> = analysis
            .imports
            .iter()
            .filter(|b| {
                b.path
                    .first()
                    .is_some_and(|first| !matches!(first.as_str(), "std" | "core" | "alloc"))
            })
            .map(|b| b.local_name.as_str())
            .collect();
        for (symbol, item) in &definitions {
            if matches!(
                symbol.node.kind,
                NodeKind::Function | NodeKind::Method | NodeKind::Value
            ) {
                let mut local_macros: HashSet<&str> = definitions
                    .iter()
                    .filter(|(other, _)| {
                        other.node.kind == NodeKind::Macro
                            && other.module == symbol.module
                            && (other.enclosing_fn.is_none()
                                || other.enclosing_fn == symbol.enclosing_fn)
                    })
                    .map(|(other, _)| other.name.as_str())
                    .collect();
                local_macros.extend(imported_non_std_names.iter().copied());
                calls::collect(
                    &symbol.node.id,
                    source,
                    *item,
                    &local_macros,
                    &mut analysis.call_sites,
                );
            }
        }
        for (symbol, _) in definitions {
            analysis.symbols.push(symbol);
        }
        analysis
    }
}
