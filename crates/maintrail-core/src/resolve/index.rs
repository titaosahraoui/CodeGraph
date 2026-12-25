//! Lookup tables over every symbol defined in a project.

use super::tsconfig::PathAliases;
use crate::analyzers::{DefinedSymbol, ImportBinding};
use crate::model::{Language, NodeKind};
use crate::walk::ProjectAnalysis;
use std::collections::{HashMap, HashSet};

/// A module's address: its crate (the directory holding the crate root,
/// e.g. `crates/x/src`) and its path from that root (`["db", "query"]`).
pub(crate) type ModuleKey = (String, Vec<String>);

pub struct SymbolIndex {
    symbols: Vec<DefinedSymbol>,
    by_id: HashMap<String, usize>,
    /// (file path, name) → top-level (ownerless) symbols.
    by_file_name: HashMap<(String, String), Vec<usize>>,
    /// Name → every symbol with that plain name.
    by_name: HashMap<String, Vec<usize>>,
    /// File path → its symbols, in source order.
    by_file: HashMap<String, Vec<usize>>,
    /// (module, name) → path-addressable ownerless symbols declared there.
    by_module_name: HashMap<(ModuleKey, String), Vec<usize>>,
    /// Every module that holds a file or an inline `mod`, with its ancestors.
    modules: HashSet<ModuleKey>,
    /// File path → its module and `use` bindings.
    files: HashMap<String, FileScope>,
    /// Module → the files that define it (`db.rs`, or `db/mod.rs`).
    files_of: HashMap<ModuleKey, Vec<String>>,
    /// Type name → the traits implemented for it (`impl Trait for Type`).
    traits_of: HashMap<String, HashSet<String>>,
    /// tsconfig/jsconfig path aliases.
    aliases: PathAliases,
}

/// Where a file sits in its crate, and what it imports.
pub(crate) struct FileScope {
    pub module: ModuleKey,
    pub imports: Vec<ImportBinding>,
    /// TS/JS: the local name the file's default export refers to.
    pub default_export: Option<String>,
}

impl SymbolIndex {
    pub fn build(project: &ProjectAnalysis) -> Self {
        let mut index = Self {
            symbols: Vec::new(),
            by_id: HashMap::new(),
            by_file_name: HashMap::new(),
            by_name: HashMap::new(),
            by_file: HashMap::new(),
            by_module_name: HashMap::new(),
            modules: HashSet::new(),
            files: HashMap::new(),
            traits_of: HashMap::new(),
            files_of: HashMap::new(),
            aliases: PathAliases::load(&project.root, &project.files),
        };
        for file in &project.files {
            let module = file_module(&file.file_path);
            // Modules and crates are Rust's: other languages stay out of them.
            if file.language == Language::Rust {
                index.add_module(&module);
                index
                    .files_of
                    .entry(module.clone())
                    .or_default()
                    .push(file.file_path.clone());
            }
            index.files.insert(
                file.file_path.clone(),
                FileScope {
                    module,
                    imports: file.imports.clone(),
                    default_export: file.default_export.clone(),
                },
            );
        }
        for imp in project.files.iter().flat_map(|f| &f.trait_impls) {
            index
                .traits_of
                .entry(imp.type_name.clone())
                .or_default()
                .insert(imp.trait_name.clone());
        }
        for symbol in project.files.iter().flat_map(|f| f.symbols.iter().cloned()) {
            index.add_symbol(symbol);
        }
        index
    }

    pub(crate) fn link_rust_owners(&mut self, project: &mut ProjectAnalysis) {
        for file in project
            .files
            .iter_mut()
            .filter(|f| f.language == Language::Rust)
        {
            let mut labels = HashMap::new();
            for (i, symbol) in file.symbols.iter_mut().enumerate() {
                super::heuristic::link_owner(symbol, self);
                let node = &mut symbol.node;
                let Some(facts) = &mut node.rust else {
                    continue;
                };
                facts.duplicate_label = false;
                let key = (
                    node.owner_label.as_ref().map(|o| o.label.clone()),
                    facts.trait_name.clone(),
                    node.display_label
                        .clone()
                        .unwrap_or_else(|| node.label.clone()),
                );
                labels.entry(key).or_insert_with(Vec::new).push(i);
            }
            for group in labels.values().filter(|g| g.len() > 1) {
                for &i in group {
                    file.symbols[i].node.rust.as_mut().unwrap().duplicate_label = true;
                }
            }
            for symbol in &file.symbols {
                let node = &symbol.node;
                let indexed = &mut self.symbols[self.by_id[&node.id]].node;
                if indexed != node {
                    indexed.clone_from(node);
                }
            }
        }
    }

    fn add_module(&mut self, (krate, path): &ModuleKey) {
        for len in 0..=path.len() {
            self.modules.insert((krate.clone(), path[..len].to_vec()));
        }
    }

    pub(super) fn add_symbol(&mut self, s: DefinedSymbol) {
        let i = self.symbols.len();
        self.by_id.insert(s.node.id.clone(), i);
        self.by_name.entry(s.name.clone()).or_default().push(i);
        self.by_file
            .entry(s.node.file_path.clone())
            .or_default()
            .push(i);
        if s.owner.is_none() {
            self.by_file_name
                .entry((s.node.file_path.clone(), s.name.clone()))
                .or_default()
                .push(i);
            if s.enclosing_fn.is_none() && s.node.language == Language::Rust {
                let module = self.module_of(&s);
                self.add_module(&module);
                self.by_module_name
                    .entry((module, s.name.clone()))
                    .or_default()
                    .push(i);
            }
        }
        self.symbols.push(s);
    }

    pub fn get(&self, id: &str) -> Option<&DefinedSymbol> {
        self.by_id.get(id).map(|&i| &self.symbols[i])
    }

    /// Top-level (ownerless) symbols named `name` defined in `file`.
    pub fn in_file(&self, file: &str, name: &str) -> Vec<&DefinedSymbol> {
        self.by_file_name
            .get(&(file.to_string(), name.to_string()))
            .map(|ids| self.all(ids))
            .unwrap_or_default()
    }

    /// The innermost function or method in `file` whose line range contains
    /// `line` (1-based).
    pub fn node_at(&self, file: &str, line: usize) -> Option<&DefinedSymbol> {
        self.all(self.by_file.get(file)?)
            .into_iter()
            .filter(|s| matches!(s.node.kind, NodeKind::Function | NodeKind::Method))
            .filter(|s| (s.node.line_range.0..=s.node.line_range.1).contains(&line))
            // Innermost: starts last, then ends first.
            .max_by_key(|s| (s.node.line_range.0, std::cmp::Reverse(s.node.line_range.1)))
    }

    /// The innermost node in `file` whose line range contains `line`
    /// (1-based), of any kind but module: where a definition found by a
    /// language server lands in the graph.
    pub fn definition_at(&self, file: &str, line: usize) -> Option<&DefinedSymbol> {
        self.all(self.by_file.get(file)?)
            .into_iter()
            .filter(|s| !matches!(s.node.kind, NodeKind::Module | NodeKind::External))
            .filter(|s| (s.node.line_range.0..=s.node.line_range.1).contains(&line))
            .max_by_key(|s| (s.node.line_range.0, std::cmp::Reverse(s.node.line_range.1)))
    }

    /// The member `name` declared in the body of the node `parent_id` (a
    /// class's method), if there is exactly one.
    pub fn member(&self, parent_id: &str, name: &str) -> Option<&DefinedSymbol> {
        let mut found = self
            .by_name(name)
            .into_iter()
            .filter(|s| s.node.parent_id.as_deref() == Some(parent_id));
        match (found.next(), found.next()) {
            (Some(one), None) => Some(one),
            _ => None,
        }
    }

    /// What `new` on `target` runs: a class's constructor (`__init__` in
    /// Python) when it has one, else the class (or whatever else `target` is).
    pub fn instantiated<'a>(&'a self, target: &'a DefinedSymbol) -> &'a DefinedSymbol {
        if target.node.kind == NodeKind::Class {
            let constructor = match target.node.language {
                Language::Python => "__init__",
                _ => "constructor",
            };
            self.member(&target.node.id, constructor).unwrap_or(target)
        } else {
            target
        }
    }

    /// Every symbol named `name`, any owner, any file.
    pub(crate) fn by_name(&self, name: &str) -> Vec<&DefinedSymbol> {
        self.by_name
            .get(name)
            .map(|ids| self.all(ids))
            .unwrap_or_default()
    }

    /// Methods named `name` of the type or trait called `owner`, in any file.
    pub(crate) fn methods_of(&self, owner: &str, name: &str) -> Vec<&DefinedSymbol> {
        self.by_name(name)
            .into_iter()
            .filter(|s| s.owner.as_deref() == Some(owner))
            .collect()
    }

    /// Traits implemented for the type called `owner`.
    pub(crate) fn traits_of(&self, owner: &str) -> impl Iterator<Item = &str> {
        self.traits_of
            .get(owner)
            .into_iter()
            .flat_map(|ts| ts.iter().map(String::as_str))
    }

    /// Path-addressable ownerless symbols named `name` declared in `module`.
    pub(crate) fn in_module(&self, module: &ModuleKey, name: &str) -> Vec<&DefinedSymbol> {
        self.by_module_name
            .get(&(module.clone(), name.to_string()))
            .map(|ids| self.all(ids))
            .unwrap_or_default()
    }

    /// Whether some file or inline `mod` is the module `module`.
    pub(crate) fn has_module(&self, module: &ModuleKey) -> bool {
        self.modules.contains(module)
    }

    /// The files that define `module`.
    pub(crate) fn files_of(&self, module: &ModuleKey) -> impl Iterator<Item = &str> {
        self.files_of
            .get(module)
            .into_iter()
            .flat_map(|fs| fs.iter().map(String::as_str))
    }

    /// Whether `file` (repo-relative) was analyzed.
    pub(crate) fn has_file(&self, file: &str) -> bool {
        self.files.contains_key(file)
    }

    pub(crate) fn aliases(&self) -> &PathAliases {
        &self.aliases
    }

    pub(crate) fn file_scope(&self, file: &str) -> Option<&FileScope> {
        self.files.get(file)
    }

    /// The module a symbol is declared in: its file's module plus any
    /// inline `mod` blocks around it.
    pub(crate) fn module_of(&self, s: &DefinedSymbol) -> ModuleKey {
        let (krate, mut path) = self
            .files
            .get(&s.node.file_path)
            .map(|f| f.module.clone())
            .unwrap_or_else(|| file_module(&s.node.file_path));
        path.extend(s.module.iter().cloned());
        (krate, path)
    }

    fn all(&self, ids: &[usize]) -> Vec<&DefinedSymbol> {
        ids.iter().map(|&i| &self.symbols[i]).collect()
    }
}

/// The module a Rust file defines, from its repo-relative path: the crate is
/// the nearest enclosing `src` directory (else the file's own directory);
/// `main.rs`/`lib.rs` at the crate root and `mod.rs` name their directory.
/// `crates/x/src/db/mod.rs` → `("crates/x/src", ["db"])`.
fn file_module(path: &str) -> ModuleKey {
    let parts: Vec<&str> = path.split('/').collect();
    let (dirs, file) = parts.split_at(parts.len() - 1);
    let stem = file[0].rsplit_once('.').map_or(file[0], |(stem, _)| stem);
    let root = dirs
        .iter()
        .rposition(|d| *d == "src")
        .map_or(dirs.len(), |i| i + 1);
    let krate = dirs[..root].join("/");
    let mut module: Vec<String> = dirs[root..].iter().map(|d| d.to_string()).collect();
    let names_its_dir = stem == "mod" || (module.is_empty() && matches!(stem, "main" | "lib"));
    if !names_its_dir {
        module.push(stem.to_string());
    }
    (krate, module)
}
