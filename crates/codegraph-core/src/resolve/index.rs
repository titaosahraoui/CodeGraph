//! Lookup tables over every symbol defined in a project.

use crate::analyzers::DefinedSymbol;
use crate::walk::ProjectAnalysis;
use std::collections::HashMap;

pub struct SymbolIndex {
    symbols: Vec<DefinedSymbol>,
    by_id: HashMap<String, usize>,
    /// (file path, name) → top-level (ownerless) symbols.
    by_file_name: HashMap<(String, String), Vec<usize>>,
}

impl SymbolIndex {
    pub fn build(project: &ProjectAnalysis) -> Self {
        let symbols: Vec<DefinedSymbol> = project
            .files
            .iter()
            .flat_map(|f| f.symbols.iter().cloned())
            .collect();
        let mut by_id = HashMap::new();
        let mut by_file_name: HashMap<(String, String), Vec<usize>> = HashMap::new();
        for (i, s) in symbols.iter().enumerate() {
            by_id.insert(s.node.id.clone(), i);
            if s.owner.is_none() {
                by_file_name
                    .entry((s.node.file_path.clone(), s.name.clone()))
                    .or_default()
                    .push(i);
            }
        }
        Self {
            symbols,
            by_id,
            by_file_name,
        }
    }

    pub fn get(&self, id: &str) -> Option<&DefinedSymbol> {
        self.by_id.get(id).map(|&i| &self.symbols[i])
    }

    /// Top-level (ownerless) symbols named `name` defined in `file`.
    pub fn in_file(&self, file: &str, name: &str) -> Vec<&DefinedSymbol> {
        self.by_file_name
            .get(&(file.to_string(), name.to_string()))
            .map(|ids| ids.iter().map(|&i| &self.symbols[i]).collect())
            .unwrap_or_default()
    }
}
