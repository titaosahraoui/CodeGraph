//! Rust analyzer (tree-sitter).

use super::{FileAnalysis, LanguageAnalyzer};
use crate::model::{Language, NodeKind};

mod calls;
mod defs;
mod imports;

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
        for (symbol, item) in definitions {
            if matches!(
                symbol.node.kind,
                NodeKind::Function | NodeKind::Method | NodeKind::Value
            ) {
                calls::collect(&symbol.node.id, source, item, &mut analysis.call_sites);
            }
            analysis.symbols.push(symbol);
        }
        analysis.imports = imports::collect(source, tree.root_node());
        analysis
    }
}
