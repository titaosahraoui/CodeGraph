//! Python analyzer (tree-sitter): functions, classes, methods and named
//! nested functions, a `<module>` node per file for its top-level code,
//! `__main__` blocks, FastAPI/Flask routes and tests as entry points.

use super::{FileAnalysis, LanguageAnalyzer};
use crate::model::Language;
use tree_sitter::Node;

mod calls;
mod defs;
mod imports;

pub struct PythonAnalyzer;

impl LanguageAnalyzer for PythonAnalyzer {
    fn language(&self) -> Language {
        Language::Python
    }

    fn extensions(&self) -> &[&str] {
        &["py"]
    }

    fn analyze_file(&self, rel_path: &str, source: &str) -> FileAnalysis {
        // A parser per call: parsers are not Sync, and files are analyzed in parallel.
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&tree_sitter_python::LANGUAGE.into())
            .expect("tree-sitter-python grammar matches the tree-sitter version");
        let mut analysis = FileAnalysis {
            file_path: rel_path.to_string(),
            language: Language::Python,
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
        };
        let Some(tree) = parser.parse(source, None) else {
            return analysis;
        };
        let root = tree.root_node();
        let found = defs::collect(rel_path, source, root);
        let mut calls = calls::Collector::new(source, &found.boundaries);
        for (symbol, function) in &found.definitions {
            if let Some(function) = function {
                calls.function(&symbol.node.id, *function);
            }
        }
        let module = defs::module_node(rel_path, source, root);
        calls.module(&module.node.id, root);
        let call_sites = calls.finish();
        analysis.symbols = found.definitions.into_iter().map(|(s, _)| s).collect();
        if module.node.is_entry_point || call_sites.iter().any(|c| c.caller_id == module.node.id) {
            analysis.symbols.push(module);
        }
        analysis.call_sites = call_sites;
        analysis.imports = imports::collect(source, root);
        analysis
    }
}

fn text<'s>(source: &'s str, node: Node) -> &'s str {
    &source[node.byte_range()]
}

/// Whether `node` is `if __name__ == "__main__":` (either operand order,
/// either quote style).
fn is_main_guard(source: &str, node: Node) -> bool {
    if node.kind() != "if_statement" {
        return false;
    }
    let Some(condition) = node.child_by_field_name("condition") else {
        return false;
    };
    let compact: String = text(source, condition)
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '(' && *c != ')')
        .map(|c| if c == '\'' { '"' } else { c })
        .collect();
    compact == "__name__==\"__main__\"" || compact == "\"__main__\"==__name__"
}
