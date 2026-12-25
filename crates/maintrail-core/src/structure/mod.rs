//! The progressive map of a codebase: the overview, folder and file views,
//! the project tree and the details of a file or folder. Structural views
//! (overview, folder) are built from import edges; the file view from call
//! edges (ADR 0001).

mod imports;
mod roles;
mod tree;

pub use imports::{AmbiguousImport, ImportEdge, StaticImports};
pub(crate) use imports::{call_edges, static_edges};
pub use roles::{Role, classify_file, classify_folder};
use roles::classify_file_with_shape;
pub use tree::TreeEntry;

use crate::Analysis;
use crate::analyzers::{DefinedSymbol, ExportSpec, FileAnalysis, FileShape, ImportBinding};
use crate::model::{
    Archetype, ArchetypeConfidence, CallEdge, CodeNode, Directive, EntryKind, ImportMode, Language,
    NodeKind,
};
use crate::resolve::{BindingKind, SymbolIndex, classify_binding, resolve_specifier};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MapNodeKind {
    File,
    Folder,
    /// "+N more files": files of an expanded folder nothing visible reaches.
    More,
}

/// A file or folder in a structural view. Ids are `file:<path>`,
/// `dir:<path>` and `more:<path>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapNode {
    pub id: String,
    pub kind: MapNodeKind,
    pub label: String,
    pub path: String,
    pub role: Role,
    /// The left-to-right layer of the role, if it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<u8>,
    /// Folders: source files inside. Stubs: files hidden.
    pub file_count: usize,
    /// Stubs: files hidden while "Types" is off. Leaves out the types files
    /// only type-only imports lead to: opening their importers shows none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_count_types_off: Option<usize>,
    /// Showing a ▸ chevron: expanding would reveal something.
    pub expandable: bool,
    /// An expanded folder (shown as a group) or file.
    pub expanded: bool,
    /// The expanded folder this node sits in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    /// A node beyond the folder in focus (folder view only).
    pub outside: bool,
    /// Only type-only imports bring it into the view: hidden while "Types" is
    /// off. Never set on the members of a folder view.
    pub type_only: bool,
    /// Folder view: a member no entry reaches; for a folder, none of its files.
    /// Ambient declaration and test files are not expected to be reached.
    pub unreached: bool,
    /// Files: the `"use client"` / `"use server"` the file opens with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directive: Option<Directive>,
    /// One line on what is inside, counting value imports only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapEdge {
    pub id: String,
    pub source: String,
    pub target: String,
    pub names: Vec<String>,
    pub mode: ImportMode,
    pub is_type_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapView {
    pub nodes: Vec<MapNode>,
    pub edges: Vec<MapEdge>,
}

/// One file: what it defines, how it calls internally, and one hop each way.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileView {
    pub file_path: String,
    pub role: Option<Role>,
    /// Defined in the file.
    pub nodes: Vec<CodeNode>,
    /// Functions of other files the file calls or renders (right).
    pub outgoing: Vec<CodeNode>,
    /// Functions of other files that use the file (left).
    pub incoming: Vec<CodeNode>,
    /// Among the file's nodes and between them and the neighbours.
    pub edges: Vec<CallEdge>,
    /// The file is nothing but re-exports, whatever its role: a root `index.ts`
    /// is an entry.
    #[serde(default)]
    pub is_barrel: bool,
    /// What the file re-exports from other modules, import-then-export included.
    #[serde(default)]
    pub re_exports: Vec<ExportEntry>,
    /// Ids of `value` nodes that wire things together (a server, a router, a
    /// wrapped component) rather than hold data.
    #[serde(default)]
    pub wiring_values: Vec<String>,
}

/// One public export row for `FileDetails` / `MapDetailsPanel` (ADR 0008).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
    pub label: String,
    pub kind: NodeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archetype: Option<Archetype>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archetype_confidence: Option<ArchetypeConfidence>,
    pub is_default: bool,
    pub is_type_only: bool,
    pub is_ambient: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    /// Re-exports: defining symbol ID when the chain reaches a project declaration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_node_id: Option<String>,
    /// Re-exports: defining file path, or last project file reached if unresolved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_path: Option<String>,
    /// Re-exports: files walked from the re-exporting file to `target_path`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chain: Vec<String>,
    /// Re-exports: true when the chain entered a project file but stopped before a declaration.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chain_unresolved: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDetails {
    pub path: String,
    pub role: Role,
    pub exports: Vec<ExportEntry>,
    pub value_import_count: usize,
    pub type_import_count: usize,
    pub value_importer_count: usize,
    pub type_importer_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub literal_importer_count: Option<usize>,
    pub reached: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderDetails {
    pub path: String,
    pub file_count: usize,
    /// Roles of the files inside, most common first.
    pub roles: Vec<(Role, usize)>,
    /// Unreached files in the folder, excluding ambient `.d.ts` and test files.
    pub unreached_count: usize,
}

/// Derived facts about a project's files and import edges, built per query
/// batch from an [`Analysis`].
struct Structure<'a> {
    analysis: &'a Analysis,
    /// Source files, sorted.
    files: Vec<&'a str>,
    analyses: HashMap<&'a str, &'a FileAnalysis>,
    edges: Vec<ImportEdge>,
    roles: HashMap<&'a str, Role>,
    reachability_roots: BTreeSet<String>,
    overview_roots: BTreeSet<String>,
    /// Collapsed route/page folders when no primary root entry exists (ADR 0008).
    overview_root_dirs: BTreeSet<String>,
}

pub(crate) fn is_test_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    path.split('/')
        .any(|d| matches!(d, "__tests__" | "tests" | "test" | "spec" | "specs"))
        || name.contains(".test.")
        || name.contains(".spec.")
        || name.starts_with("test_")
        || name.contains("_test.")
}

fn is_declaration_file(path: &str) -> bool {
    path.ends_with(".d.ts") || path.ends_with(".d.mts") || path.ends_with(".d.cts")
}

/// Whether an entry is meant to reach `path`, so that not being reached says
/// something about it.
fn expects_entry(path: &str) -> bool {
    !is_test_file(path) && !is_declaration_file(path)
}

fn parent_dir(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn under(path: &str, dir: &str) -> bool {
    dir.is_empty() || path.starts_with(&format!("{dir}/"))
}

fn is_next_app_page_or_layout(path: &str) -> bool {
    let mut parts = path.split('/').rev();
    let file = parts.next().unwrap_or_default();
    let stem = file.split('.').next().unwrap_or_default();
    matches!(stem, "page" | "layout") && parts.any(|d| d == "app")
}

fn is_next_pages_entry(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    if parts.len() < 2 {
        return false;
    }
    let dirs = &parts[..parts.len() - 1];
    let is_pages_root = dirs.first() == Some(&"pages")
        || dirs.len() >= 2 && dirs[0] == "src" && dirs[1] == "pages";
    let in_api = dirs.windows(2).any(|w| w == ["pages", "api"]);
    is_pages_root && !in_api
}

fn collapsed_root_dir(path: &str) -> Option<String> {
    let parts: Vec<&str> = path.split('/').collect();
    if parts.len() < 2 {
        return None;
    }
    let dirs = &parts[..parts.len() - 1];
    if let Some(idx) = dirs.iter().rposition(|&d| d == "app" || d == "pages") {
        return Some(dirs[..=idx].join("/"));
    }
    Some(dirs.join("/"))
}

impl<'a> Structure<'a> {
    fn new(analysis: &'a Analysis) -> Self {
        let files: Vec<&str> = analysis
            .project
            .files
            .iter()
            .map(|f| f.file_path.as_str())
            .collect();
        let analyses: HashMap<&str, &FileAnalysis> = analysis
            .project
            .files
            .iter()
            .map(|f| (f.file_path.as_str(), f))
            .collect();
        let mut edges: Vec<ImportEdge> = analysis.imports.edges.clone();
        edges.extend(call_edges(&analysis.graph));
        let mut this = Self {
            analysis,
            files,
            analyses,
            edges,
            roles: HashMap::new(),
            reachability_roots: BTreeSet::new(),
            overview_roots: BTreeSet::new(),
            overview_root_dirs: BTreeSet::new(),
        };
        let (reachability_roots, overview_roots, overview_root_dirs) = this.find_roots();
        this.reachability_roots = reachability_roots;
        this.overview_roots = overview_roots;
        this.overview_root_dirs = overview_root_dirs;
        this.roles = this
            .files
            .iter()
            .map(|&f| {
                let role = if this.overview_roots.contains(f) {
                    Role::Entry
                } else {
                    this.non_entry_role(f)
                };
                (f, role)
            })
            .collect();
        this
    }

    fn file_shape(&self, file: &str) -> FileShape {
        self.analyses.get(file).map_or(FileShape::Normal, |f| f.file_shape)
    }

    fn non_entry_role(&self, file: &str) -> Role {
        classify_file_with_shape(file, self.file_shape(file))
    }

    /// Splits `reachability_roots` (`Main`, `Module`, `ReactRoot`, `EntryKind::Route`,
    /// Next.js App/Pages `page`/`layout`) from `overview_roots` (preferring
    /// `Main`/`Module`/`ReactRoot`, falling back to collapsed route/page folders
    /// when no primary root exists). Test files stay excluded from both.
    fn find_roots(&self) -> (BTreeSet<String>, BTreeSet<String>, BTreeSet<String>) {
        let imported: HashSet<&str> = self
            .edges
            .iter()
            .filter(|e| !is_test_file(&e.source))
            .map(|e| e.target.as_str())
            .chain(self.analysis.imports.imported.iter().map(String::as_str))
            .collect();
        let has_edges: HashSet<&str> = self.edges.iter().map(|e| e.source.as_str()).collect();
        let mut primary = BTreeSet::new();
        let mut routes = BTreeSet::new();
        for node in self.analysis.graph.entry_points() {
            if is_test_file(&node.file_path) {
                continue;
            }
            match node.entry_kind {
                Some(EntryKind::Main | EntryKind::Module | EntryKind::ReactRoot) => {
                    if !imported.contains(node.file_path.as_str())
                        && !is_next_pages_entry(&node.file_path)
                    {
                        primary.insert(node.file_path.clone());
                    }
                }
                Some(EntryKind::Route) => {
                    routes.insert(node.file_path.clone());
                }
                _ => {}
            }
        }
        for &file in &self.files {
            if is_test_file(file) || is_declaration_file(file) {
                continue;
            }
            let stem = base_name(file).split('.').next().unwrap_or_default();
            if matches!(stem, "app" | "server" | "main" | "index")
                && !imported.contains(file)
                && has_edges.contains(file)
                && !is_next_pages_entry(file)
            {
                primary.insert(file.to_string());
            }
            if self.file_shape(file) != FileShape::Barrel
                && (is_next_app_page_or_layout(file) || is_next_pages_entry(file))
            {
                routes.insert(file.to_string());
            }
        }
        let mut reachability_roots: BTreeSet<String> =
            primary.union(&routes).cloned().collect();
        let mut overview_roots = BTreeSet::new();
        let mut overview_root_dirs = BTreeSet::new();
        if !primary.is_empty() {
            overview_roots = primary;
        } else if !routes.is_empty() {
            for file in &routes {
                match collapsed_root_dir(file) {
                    Some(dir) => {
                        overview_root_dirs.insert(dir);
                    }
                    None => {
                        overview_roots.insert(file.clone());
                    }
                }
            }
        } else {
            let fallback: BTreeSet<String> = self
                .files
                .iter()
                .filter(|f| !is_test_file(f) && !imported.contains(**f) && has_edges.contains(**f))
                .map(|f| f.to_string())
                .collect();
            reachability_roots = fallback.clone();
            overview_roots = fallback;
        }
        (reachability_roots, overview_roots, overview_root_dirs)
    }

    /// Files a reachability root reaches through import edges (including
    /// type-only imports) and literal barrel hits from non-test files.
    fn reached(&self) -> HashSet<&str> {
        let mut by_source: HashMap<&str, Vec<&str>> = HashMap::new();
        // Tests import what they test: that does not make it reachable from an entry.
        for e in self.edges.iter().filter(|e| !is_test_file(&e.source)) {
            by_source.entry(&e.source).or_default().push(&e.target);
        }
        for (source, targets) in &self.analysis.imports.literal_imports {
            if is_test_file(source) {
                continue;
            }
            let entry = by_source.entry(source.as_str()).or_default();
            for target in targets {
                entry.push(target.as_str());
            }
        }
        let mut seen: HashSet<&str> = self
            .reachability_roots
            .iter()
            .map(String::as_str)
            .collect();
        let mut stack: Vec<&str> = seen.iter().copied().collect();
        while let Some(file) = stack.pop() {
            for &next in by_source.get(file).into_iter().flatten() {
                if seen.insert(next) {
                    stack.push(next);
                }
            }
        }
        seen
    }

    fn role(&self, file: &str) -> Role {
        self.roles.get(file).copied().unwrap_or(Role::Other)
    }

    fn files_under(&self, dir: &str) -> Vec<&'a str> {
        self.files
            .iter()
            .copied()
            .filter(|f| under(f, dir))
            .collect()
    }

    fn file_node(&self, file: &str, expanded: bool, expandable: bool) -> MapNode {
        MapNode {
            id: format!("file:{file}"),
            kind: MapNodeKind::File,
            label: base_name(file).to_string(),
            path: file.to_string(),
            role: self.role(file),
            column: self.role(file).column(),
            file_count: 0,
            file_count_types_off: None,
            expandable,
            expanded,
            parent_id: None,
            outside: false,
            type_only: false,
            unreached: false,
            directive: self.analyses.get(file).and_then(|f| f.directive),
            summary: self.file_summary(file),
        }
    }

    fn file_summary(&self, file: &str) -> Option<String> {
        if is_declaration_file(file) {
            return Some("ambient declarations".to_string());
        }
        let analysis = self.analyses.get(file)?;
        let exports = collect_exports(analysis, &self.analysis.index);
        if analysis.file_shape == FileShape::Barrel {
            let modules: BTreeSet<&str> =
                exports.iter().filter_map(|e| e.from_path.as_deref()).collect();
            return Some(format!("re-export barrel · {}", counted(modules.len(), "module")));
        }
        let is_type = |e: &ExportEntry| {
            e.is_type_only || matches!(e.kind, NodeKind::Interface | NodeKind::TypeAlias)
        };
        let deps = self
            .edges
            .iter()
            .filter(|e| e.source == file && !e.is_type_only)
            .count();
        let mut parts = Vec::new();
        if !exports.is_empty() {
            let noun = if exports.iter().all(is_type) { "type" } else { "export" };
            parts.push(counted(exports.len(), noun));
        }
        if deps > 0 {
            parts.push(counted(deps, "dep"));
        }
        (!parts.is_empty()).then(|| parts.join(" · "))
    }

    /// How many of `files` have each role, most common first.
    fn role_counts(&self, files: &[&str]) -> Vec<(Role, usize)> {
        let mut counts: BTreeMap<Role, usize> = BTreeMap::new();
        for f in files {
            *counts.entry(self.role(f)).or_default() += 1;
        }
        let mut roles: Vec<(Role, usize)> = counts.into_iter().collect();
        roles.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        roles
    }

    /// The file count, and the two commonest roles when they add to the
    /// folder's own `role`.
    fn folder_summary(&self, role: Role, files: &[&str]) -> String {
        let count = counted(files.len(), "file");
        let roles = self.role_counts(files);
        if let [(only, _)] = roles[..]
            && (only == role || only == Role::Other)
        {
            return count;
        }
        let top: Vec<String> = roles
            .iter()
            .take(2)
            .map(|(role, n)| format!("{n} {}", role.name()))
            .collect();
        format!("{count} · {}", top.join(", "))
    }

    fn dir_node(&self, dir: &str, expanded: bool) -> MapNode {
        let inside = self.files_under(dir);
        // A folder is no entry because it holds one: judge its files by shape/name/folder.
        let roles: Vec<Role> = inside.iter().map(|f| self.non_entry_role(f)).collect();
        let role = classify_folder(dir, &roles);
        MapNode {
            id: format!("dir:{dir}"),
            kind: MapNodeKind::Folder,
            label: format!("{}/", base_name(dir)),
            path: dir.to_string(),
            role,
            column: role.column(),
            file_count: inside.len(),
            file_count_types_off: None,
            expandable: !expanded,
            expanded,
            parent_id: None,
            outside: false,
            type_only: false,
            unreached: false,
            directive: None,
            summary: Some(self.folder_summary(role, &inside)),
        }
    }

    fn has_outgoing(&self, file: &str) -> bool {
        self.edges.iter().any(|e| e.source == file)
    }
}

/// `1 file`, `2 files`.
fn counted(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

/// The folder (or file) that stands in for `target` when `source` imports
/// it: a file in the shared folder itself, else the first folder below the
/// shared ancestor.
fn representative(source: &str, target: &str) -> Result<String, String> {
    let (s_dir, t_dir) = (parent_dir(source), parent_dir(target));
    let s_parts: Vec<&str> = s_dir.split('/').filter(|p| !p.is_empty()).collect();
    let t_parts: Vec<&str> = t_dir.split('/').filter(|p| !p.is_empty()).collect();
    let common = s_parts
        .iter()
        .zip(&t_parts)
        .take_while(|(a, b)| a == b)
        .count();
    if t_parts.len() == common {
        Ok(target.to_string())
    } else {
        Err(t_parts[..=common].join("/"))
    }
}

fn edge_id(source: &str, target: &str, is_type_only: bool) -> String {
    if is_type_only {
        format!("{source}->{target}#type")
    } else {
        format!("{source}->{target}")
    }
}

/// Edges merged by `(source, target, is_type_only)`: names united, mode merged.
#[derive(Default)]
struct EdgeMerge(BTreeMap<(String, String, bool), (BTreeSet<String>, ImportMode)>);

impl EdgeMerge {
    fn add(&mut self, source: String, target: String, edge: &ImportEdge) {
        if source == target {
            return;
        }
        let entry = self
            .0
            .entry((source, target, edge.is_type_only))
            .and_modify(|(_, mode)| *mode = mode.merge(edge.mode))
            .or_insert_with(|| (BTreeSet::new(), edge.mode));
        entry.0.extend(edge.names.iter().cloned());
    }

    fn finish(self) -> Vec<MapEdge> {
        self.0
            .into_iter()
            .map(|((source, target, is_type_only), (names, mode))| MapEdge {
                id: edge_id(&source, &target, is_type_only),
                source,
                target,
                names: names.into_iter().collect(),
                mode,
                is_type_only,
            })
            .collect()
    }
}

impl Analysis {
    /// The overview: every entry file and what it directly imports, folders
    /// standing in for their files. `expanded` holds node ids (`dir:…` /
    /// `file:…`) the user opened; each grows only itself.
    pub fn overview(&self, expanded: &[String]) -> MapView {
        let s = Structure::new(self);
        let expanded_dirs: BTreeSet<&str> = expanded
            .iter()
            .filter_map(|id| id.strip_prefix("dir:"))
            .collect();
        let expanded_files: BTreeSet<&str> = expanded
            .iter()
            .filter_map(|id| id.strip_prefix("file:"))
            .collect();
        let expanded_root_files: BTreeSet<String> = s
            .overview_root_dirs
            .iter()
            .filter(|d| expanded_dirs.contains(d.as_str()))
            .flat_map(|d| {
                s.reachability_roots
                    .iter()
                    .filter(move |f| under(f, d))
                    .cloned()
            })
            .collect();
        let base_sources: BTreeSet<String> = s
            .overview_roots
            .union(&expanded_root_files)
            .cloned()
            .collect();
        let draw = |over: Option<&OverviewDrawing>| {
            s.draw_overview(&base_sources, &expanded_files, &expanded_dirs, over)
        };
        let values = draw(None);
        let all = draw(Some(&values));

        let mut nodes = Vec::new();
        for dir in &all.dirs {
            let mut node = s.dir_node(dir, expanded_dirs.contains(dir.as_str()));
            node.type_only = !values.dirs.contains(dir);
            nodes.push(node);
        }
        let shown_expanded: Vec<&str> = expanded_dirs
            .iter()
            .copied()
            .filter(|d| all.dirs.contains(*d))
            .collect();
        for file in &all.files {
            let is_source = all.sources.contains(file);
            // Entries always show their imports; any other file can be opened or closed.
            let expandable = !s.overview_roots.contains(file.as_str())
                && !expanded_root_files.contains(file.as_str())
                && s.has_outgoing(file);
            let mut node = s.file_node(file, is_source, expandable);
            node.type_only = !values.files.contains(file);
            node.parent_id = shown_expanded
                .iter()
                .filter(|d| under(file, d))
                .max_by_key(|d| d.len())
                .map(|d| format!("dir:{d}"));
            nodes.push(node);
        }
        let imported = |file: &str, type_only: bool| {
            s.edges.iter().any(|e| e.target == file && e.is_type_only == type_only)
        };
        for dir in shown_expanded {
            let files = s.files_under(dir);
            let hidden = files.iter().filter(|f| !all.files.contains(**f)).count();
            let hidden_types_off = files
                .iter()
                .filter(|f| !values.files.contains(**f))
                .filter(|f| s.role(f) != Role::Types || imported(f, false) || !imported(f, true))
                .count();
            if hidden > 0 || hidden_types_off > 0 {
                nodes.push(MapNode {
                    id: format!("more:{dir}"),
                    kind: MapNodeKind::More,
                    label: format!("+{hidden} more"),
                    path: dir.to_string(),
                    role: Role::Mixed,
                    column: None,
                    file_count: hidden,
                    file_count_types_off: Some(hidden_types_off),
                    expandable: false,
                    expanded: false,
                    parent_id: Some(format!("dir:{dir}")),
                    outside: false,
                    type_only: !values.dirs.contains(dir),
                    unreached: false,
                    directive: None,
                    summary: None,
                });
            }
        }

        MapView {
            nodes,
            edges: all.edges,
        }
    }

    /// One folder: its direct files and sub-folders, the imports among them,
    /// and the folders outside it they import or are imported by.
    pub fn folder_view(&self, path: &str) -> MapView {
        let s = Structure::new(self);
        let path = path.trim_matches('/');
        let member = |file: &str| -> Option<String> {
            if !under(file, path) {
                return None;
            }
            let rest = if path.is_empty() {
                file
            } else {
                &file[path.len() + 1..]
            };
            Some(match rest.split_once('/') {
                Some((seg, _)) => {
                    let sub = if path.is_empty() {
                        seg.to_string()
                    } else {
                        format!("{path}/{seg}")
                    };
                    format!("dir:{sub}")
                }
                None => format!("file:{file}"),
            })
        };
        let reached = s.reached();
        let mut nodes: Vec<MapNode> = Vec::new();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for file in s.files_under(path) {
            let Some(id) = member(file) else { continue };
            if !seen.insert(id.clone()) {
                continue;
            }
            let (mut node, inside) = match id.strip_prefix("dir:") {
                Some(dir) => (s.dir_node(dir, false), s.files_under(dir)),
                None => (s.file_node(file, false, false), vec![file]),
            };
            let mut expected = inside.iter().filter(|f| expects_entry(f)).peekable();
            node.unreached = expected.peek().is_some() && expected.all(|f| !reached.contains(f));
            nodes.push(node);
        }
        let mut merge = EdgeMerge::default();
        // Neighbouring folders, and whether only type-only imports lead there.
        let mut outside: BTreeMap<String, bool> = BTreeMap::new();
        for edge in &s.edges {
            let mut out_node = |file: &str| {
                let dir = parent_dir(file);
                *outside.entry(dir.to_string()).or_insert(true) &= edge.is_type_only;
                format!("dir:{dir}")
            };
            match (member(&edge.source), member(&edge.target)) {
                (Some(a), Some(b)) => merge.add(a, b, edge),
                (Some(a), None) if s.files.contains(&edge.target.as_str()) => {
                    merge.add(a, out_node(&edge.target), edge)
                }
                (None, Some(b)) if s.files.contains(&edge.source.as_str()) => {
                    merge.add(out_node(&edge.source), b, edge)
                }
                _ => {}
            }
        }
        for (dir, type_only) in outside {
            let mut node = s.dir_node(&dir, false);
            node.outside = true;
            node.type_only = type_only;
            node.expandable = false;
            nodes.push(node);
        }
        MapView {
            nodes,
            edges: merge.finish(),
        }
    }

    /// One file: the functions, classes and components it defines, the calls
    /// among them, and the functions of other files it uses (outgoing) and
    /// that use it (incoming), one hop each way.
    pub fn file_view(&self, path: &str) -> FileView {
        let graph = &self.graph;
        let own: Vec<&CodeNode> = graph.nodes().filter(|n| n.file_path == path).collect();
        let own_ids: HashSet<&str> = own.iter().map(|n| n.id.as_str()).collect();
        let mut edges = Vec::new();
        let mut outgoing: BTreeMap<&str, &CodeNode> = BTreeMap::new();
        let mut incoming: BTreeMap<&str, &CodeNode> = BTreeMap::new();
        for edge in graph.edges() {
            let from_own = own_ids.contains(edge.source.as_str());
            let to_own = own_ids.contains(edge.target.as_str());
            if !from_own && !to_own {
                continue;
            }
            let (Some(from), Some(to)) = (graph.node(&edge.source), graph.node(&edge.target))
            else {
                continue;
            };
            if from.kind == NodeKind::External || to.kind == NodeKind::External {
                continue;
            }
            if from_own && !to_own {
                outgoing.insert(&to.id, to);
            } else if to_own && !from_own {
                incoming.insert(&from.id, from);
            }
            edges.push(edge.clone());
        }
        edges.sort_by(|a, b| a.id.cmp(&b.id));
        let s = Structure::new(self);
        let mut nodes: Vec<CodeNode> = own.into_iter().cloned().collect();
        nodes.sort_by(|a, b| (a.line_range.0, &a.id).cmp(&(b.line_range.0, &b.id)));
        let file = self.project.files.iter().find(|f| f.file_path == path);
        let mut re_exports = file.map_or_else(Vec::new, |f| collect_exports(f, &self.index));
        re_exports.retain(|e| e.from_path.is_some());
        FileView {
            file_path: path.to_string(),
            role: s.roles.get(path).copied(),
            nodes,
            outgoing: outgoing.into_values().cloned().collect(),
            incoming: incoming.into_values().cloned().collect(),
            edges,
            is_barrel: file.is_some_and(|f| f.file_shape == FileShape::Barrel),
            re_exports,
            wiring_values: file.map_or_else(Vec::new, |f| f.wiring_values.clone()),
        }
    }

    /// Path, role, exports and import counts of one project file.
    pub fn file_details(&self, path: &str) -> Option<FileDetails> {
        let s = Structure::new(self);
        let file = self.project.files.iter().find(|f| f.file_path == path)?;
        let role = s.role(path);
        let exports = collect_exports(file, &self.index);
        let value_import_count = s
            .edges
            .iter()
            .filter(|e| e.source == path && !e.is_type_only)
            .count();
        let type_import_count = s
            .edges
            .iter()
            .filter(|e| e.source == path && e.is_type_only)
            .count();
        let value_importer_count = s
            .edges
            .iter()
            .filter(|e| e.target == path && !e.is_type_only)
            .count();
        let type_importer_count = s
            .edges
            .iter()
            .filter(|e| e.target == path && e.is_type_only)
            .count();
        let literal_importer_count = (role == Role::Barrel).then(|| {
            self.imports
                .literal_imports
                .iter()
                .filter(|(source, targets)| !is_test_file(source) && targets.contains(path))
                .count()
        });
        Some(FileDetails {
            path: path.to_string(),
            role,
            exports,
            value_import_count,
            type_import_count,
            value_importer_count,
            type_importer_count,
            literal_importer_count,
            reached: s.reached().contains(path),
        })
    }

    /// File count, roles and unreached count of one folder.
    pub fn folder_details(&self, path: &str) -> FolderDetails {
        let s = Structure::new(self);
        let path = path.trim_matches('/');
        let reached = s.reached();
        let inside = s.files_under(path);
        FolderDetails {
            path: path.to_string(),
            file_count: inside.len(),
            roles: s.role_counts(&inside),
            unreached_count: inside
                .iter()
                .filter(|f| expects_entry(f) && !reached.contains(*f))
                .count(),
        }
    }

    /// Every listed file and folder of the project (gitignored and
    /// always-skipped ones left out) with its role and whether an entry
    /// reaches it.
    pub fn project_tree(&self) -> Vec<TreeEntry> {
        let s = Structure::new(self);
        let reached = s.reached();
        tree::list(&self.project.root)
            .into_iter()
            .map(|(path, is_dir)| {
                let is_source = !is_dir && s.roles.contains_key(path.as_str());
                TreeEntry {
                    role: is_source.then(|| s.role(&path)),
                    reached: is_source && reached.contains(path.as_str()),
                    directive: s.analyses.get(path.as_str()).and_then(|f| f.directive),
                    is_dir,
                    is_source,
                    path,
                }
            })
            .collect()
    }
}

/// What the overview draws, before it becomes nodes.
struct OverviewDrawing {
    /// Files whose imports are drawn: the entries, and the files the user opened.
    sources: BTreeSet<String>,
    files: BTreeSet<String>,
    /// Folders, whether they stand in for their files or are open around them.
    dirs: BTreeSet<String>,
    edges: Vec<MapEdge>,
    /// The node each import of `sources` points at, by its two files.
    targets: HashMap<(String, String), String>,
}

impl<'a> Structure<'a> {
    /// The overview grown from `base_sources` and those of `expanded_files` it
    /// comes to show. Counts value imports; `over` what those draw, type-only
    /// ones too, which add to that drawing and change none of it.
    fn draw_overview(
        &self,
        base_sources: &BTreeSet<String>,
        expanded_files: &BTreeSet<&str>,
        expanded_dirs: &BTreeSet<&str>,
        over: Option<&OverviewDrawing>,
    ) -> OverviewDrawing {
        let mut drawing = self.overview_pass(base_sources.clone(), expanded_dirs, over);
        for _ in 0..32 {
            let mut next = base_sources.clone();
            next.extend(
                expanded_files
                    .iter()
                    .filter(|f| drawing.files.contains(**f))
                    .map(|f| f.to_string()),
            );
            if next == drawing.sources {
                break;
            }
            drawing = self.overview_pass(next, expanded_dirs, over);
        }
        drawing.dirs.extend(self.overview_root_dirs.iter().cloned());
        let open = expanded_dirs
            .iter()
            .filter(|d| drawing.files.iter().any(|f| under(f, d)))
            .map(|d| d.to_string())
            .collect::<Vec<_>>();
        drawing.dirs.extend(open);
        drawing
    }

    /// One round of the overview: the file nodes, folder nodes and edges
    /// that follow from `sources` (and collapsed route/page root folders)
    /// importing their targets.
    fn overview_pass(
        &self,
        sources: BTreeSet<String>,
        expanded_dirs: &BTreeSet<&str>,
        over: Option<&OverviewDrawing>,
    ) -> OverviewDrawing {
        let edges: Vec<&ImportEdge> = self
            .edges
            .iter()
            .filter(|e| over.is_some() || !e.is_type_only)
            .filter(|e| self.files.contains(&e.target.as_str()))
            .collect();
        let mut files: BTreeSet<String> = self.overview_roots.union(&sources).cloned().collect();
        let mut dirs = BTreeSet::new();
        let mut targets = HashMap::new();
        let mut merge = EdgeMerge::default();
        // The folder that stands in for the target, unless it is open or shared.
        let folder_for = |edge: &ImportEdge| {
            representative(&edge.source, &edge.target)
                .err()
                .filter(|dir| !expanded_dirs.contains(dir.as_str()))
        };
        let own: Vec<(&ImportEdge, Option<String>)> = edges
            .iter()
            .filter(|e| sources.contains(&e.source))
            .map(|e| (*e, folder_for(e)))
            .collect();
        files.extend(
            own.iter()
                .filter(|(_, folder)| folder.is_none())
                .map(|(e, _)| e.target.clone()),
        );
        for (edge, folder) in own {
            let pair = (edge.source.clone(), edge.target.clone());
            // A type-only import points where the value import of the same pair does.
            let target = match (over.and_then(|o| o.targets.get(&pair)), folder) {
                (Some(target), _) => target.clone(),
                (None, Some(dir)) if !files.contains(&edge.target) => format!("dir:{dir}"),
                _ => format!("file:{}", edge.target),
            };
            if let Some(dir) = target.strip_prefix("dir:") {
                dirs.insert(dir.to_string());
            }
            merge.add(format!("file:{}", edge.source), target.clone(), edge);
            targets.insert(pair, target);
        }
        // Edges originating from collapsed route/page root folders.
        let collapsed_root_dir_of = |file: &str| -> Option<&str> {
            self.overview_root_dirs
                .iter()
                .map(String::as_str)
                .filter(|d| !expanded_dirs.contains(*d) && under(file, d))
                .max_by_key(|d| d.len())
        };
        for dir in self
            .overview_root_dirs
            .iter()
            .filter(|d| !expanded_dirs.contains(d.as_str()))
        {
            dirs.insert(dir.clone());
            for edge in edges.iter().filter(|e| {
                self.reachability_roots.contains(&e.source)
                    && collapsed_root_dir_of(&e.source) == Some(dir.as_str())
                    && !under(&e.target, dir)
            }) {
                let target = match folder_for(edge) {
                    Some(folder) => {
                        dirs.insert(folder.clone());
                        format!("dir:{folder}")
                    }
                    None => {
                        files.insert(edge.target.clone());
                        format!("file:{}", edge.target)
                    }
                };
                merge.add(format!("dir:{dir}"), target, edge);
            }
        }
        OverviewDrawing {
            sources,
            files,
            dirs,
            edges: merge.finish(),
            targets,
        }
    }
}

fn collect_exports(file: &FileAnalysis, index: &SymbolIndex) -> Vec<ExportEntry> {
    let mut exports = if file.language == Language::Typescript {
        collect_ts_exports(file, index)
    } else {
        let mut seen = HashSet::new();
        file.symbols
            .iter()
            .filter(|d| d.enclosing_fn.is_none() && d.owner.is_none())
            .filter(|d| d.node.kind != NodeKind::Module)
            .filter(|d| {
                d.node.entry_kind != Some(EntryKind::Test)
                    && d.node.archetype != Some(Archetype::Test)
            })
            .filter(|d| seen.insert(d.name.as_str()))
            .map(|d| ExportEntry {
                node_id: Some(d.node.id.clone()),
                label: d.name.clone(),
                kind: d.node.kind,
                archetype: d.node.archetype,
                archetype_confidence: d.node.archetype_confidence,
                is_default: d.node.is_default_export.unwrap_or(false),
                is_type_only: false,
                is_ambient: d.node.is_ambient.unwrap_or(false),
                from_path: None,
                original_name: None,
                line: Some(d.node.line_range.0),
                target_node_id: None,
                target_path: None,
                chain: Vec::new(),
                chain_unresolved: false,
            })
            .collect()
    };
    exports.sort_by(|a, b| {
        (
            a.from_path.is_some(),
            a.label.to_lowercase(),
            &a.label,
            a.line,
        )
            .cmp(&(
                b.from_path.is_some(),
                b.label.to_lowercase(),
                &b.label,
                b.line,
            ))
    });
    exports
}

fn collect_ts_exports(file: &FileAnalysis, index: &SymbolIndex) -> Vec<ExportEntry> {
    let mut locals_by_name: BTreeMap<&str, Vec<&DefinedSymbol>> = BTreeMap::new();
    for d in &file.symbols {
        if d.enclosing_fn.is_some()
            || d.owner.is_some()
            || d.node.kind == NodeKind::Module
            || d.node.entry_kind == Some(EntryKind::Test)
            || d.node.archetype == Some(Archetype::Test)
        {
            continue;
        }
        locals_by_name.entry(d.name.as_str()).or_default().push(d);
    }
    let mut direct_names: HashSet<&str> = HashSet::new();
    let mut has_default_export = false;
    for spec in &file.export_specs {
        match spec {
            ExportSpec::Direct { local_name } => {
                direct_names.insert(local_name.as_str());
            }
            ExportSpec::DefaultExport => {
                has_default_export = true;
            }
            _ => {}
        }
    }
    let mut import_by_local: HashMap<&str, &ImportBinding> = HashMap::new();
    for b in &file.imports {
        if b.local_name != "*" {
            import_by_local.entry(b.local_name.as_str()).or_insert(b);
        }
    }

    let mut local_entries: BTreeMap<(String, String), ExportEntry> = BTreeMap::new();
    let mut reexports: Vec<ExportEntry> = Vec::new();

    let push_local = |map: &mut BTreeMap<(String, String), ExportEntry>,
                      d: &DefinedSymbol,
                      label: String,
                      original_name: Option<String>,
                      is_default: bool,
                      is_type_only: bool,
                      line: usize| {
        map.entry((d.node.id.clone(), label.clone()))
            .and_modify(|e| {
                e.is_type_only |= is_type_only;
                e.is_default |= is_default;
            })
            .or_insert_with(|| ExportEntry {
                node_id: Some(d.node.id.clone()),
                label,
                kind: d.node.kind,
                archetype: d.node.archetype,
                archetype_confidence: d.node.archetype_confidence,
                is_default,
                is_type_only,
                is_ambient: d.node.is_ambient.unwrap_or(false),
                from_path: None,
                original_name,
                line: Some(line),
                target_node_id: None,
                target_path: None,
                chain: Vec::new(),
                chain_unresolved: false,
            });
    };

    for syms in locals_by_name.values() {
        for &d in syms {
            let is_def = d.node.is_default_export.unwrap_or(false);
            if direct_names.contains(d.name.as_str()) || (has_default_export && is_def) {
                let label = d
                    .node
                    .display_label
                    .clone()
                    .unwrap_or_else(|| d.name.clone());
                push_local(
                    &mut local_entries,
                    d,
                    label,
                    None,
                    is_def,
                    false,
                    d.node.line_range.0,
                );
            }
        }
    }

    for spec in &file.export_specs {
        match spec {
            ExportSpec::Direct { .. } | ExportSpec::DefaultExport => {}
            ExportSpec::LocalClause {
                local_name,
                exported_name,
                is_type_only,
                line,
            } => {
                if let Some(syms) = locals_by_name.get(local_name.as_str()) {
                    let original_name =
                        (exported_name != local_name).then(|| local_name.clone());
                    for &d in syms {
                        let entry_line = if original_name.is_some() {
                            *line
                        } else {
                            d.node.line_range.0
                        };
                        let is_def = exported_name == "default"
                            || (original_name.is_none()
                                && d.node.is_default_export.unwrap_or(false));
                        push_local(
                            &mut local_entries,
                            d,
                            exported_name.clone(),
                            original_name.clone(),
                            is_def,
                            *is_type_only,
                            entry_line,
                        );
                    }
                } else if let Some(imp) = import_by_local.get(local_name.as_str())
                    && let [specifier, imported_name] = imp.path.as_slice()
                {
                    reexports.push(build_reexport_entry(
                        index,
                        &file.file_path,
                        specifier,
                        imported_name,
                        exported_name,
                        imp.is_type_only || *is_type_only,
                        *line,
                    ));
                }
            }
            ExportSpec::DefaultRef { local_name, line } => {
                if let Some(syms) = locals_by_name.get(local_name.as_str()) {
                    for &d in syms {
                        let label = d
                            .node
                            .display_label
                            .clone()
                            .unwrap_or_else(|| d.name.clone());
                        push_local(
                            &mut local_entries,
                            d,
                            label,
                            None,
                            true,
                            false,
                            d.node.line_range.0,
                        );
                    }
                } else if let Some(imp) = import_by_local.get(local_name.as_str())
                    && let [specifier, imported_name] = imp.path.as_slice()
                {
                    reexports.push(build_reexport_entry(
                        index,
                        &file.file_path,
                        specifier,
                        imported_name,
                        "default",
                        imp.is_type_only,
                        *line,
                    ));
                }
            }
            ExportSpec::Reexport {
                specifier,
                imported_name,
                exported_name,
                is_type_only,
                line,
            } => {
                reexports.push(build_reexport_entry(
                    index,
                    &file.file_path,
                    specifier,
                    imported_name,
                    exported_name,
                    *is_type_only,
                    *line,
                ));
            }
        }
    }

    let mut out: Vec<ExportEntry> = local_entries.into_values().collect();
    out.extend(reexports);
    out
}

fn build_reexport_entry(
    index: &SymbolIndex,
    from_file: &str,
    specifier: &str,
    imported_name: &str,
    exported_name: &str,
    explicit_type_only: bool,
    line: usize,
) -> ExportEntry {
    let resolved = resolve_specifier(index, from_file, specifier);
    let from_path = resolved
        .clone()
        .unwrap_or_else(|| specifier.to_string());
    let original_name = (exported_name != imported_name).then(|| imported_name.to_string());
    if imported_name == "*" {
        let (target_path, chain) = match &resolved {
            Some(path) => (Some(path.clone()), vec![from_file.to_string(), path.clone()]),
            None => (None, Vec::new()),
        };
        return ExportEntry {
            node_id: None,
            label: exported_name.to_string(),
            kind: NodeKind::Module,
            archetype: None,
            archetype_confidence: None,
            is_default: false,
            is_type_only: explicit_type_only,
            is_ambient: is_declaration_file(from_file),
            from_path: Some(from_path),
            original_name,
            line: Some(line),
            target_node_id: None,
            target_path,
            chain,
            chain_unresolved: false,
        };
    }
    let is_type_only = explicit_type_only
        || resolved
            .as_deref()
            .is_some_and(|r| classify_binding(index, r, imported_name) == BindingKind::TypeOnly);
    let traced = resolved.as_deref().map(|r| {
        let mut visited = HashSet::new();
        let mut chain = vec![from_file.to_string()];
        let mut last_file = r.to_string();
        let sym = trace_reexport_symbol(
            index,
            r,
            imported_name,
            is_type_only,
            0,
            &mut visited,
            &mut chain,
            &mut last_file,
        );
        (sym, last_file, chain)
    });
    let target_sym = traced.as_ref().and_then(|(sym, _, _)| *sym);
    let (target_node_id, target_path, chain, chain_unresolved) = match traced {
        Some((Some(sym), _, chain)) => (
            Some(sym.node.id.clone()),
            Some(sym.node.file_path.clone()),
            chain,
            false,
        ),
        Some((None, last_file, chain)) => (None, Some(last_file), chain, true),
        None => (None, None, Vec::new(), false),
    };
    let kind = target_sym.map_or(
        if is_type_only {
            NodeKind::TypeAlias
        } else {
            NodeKind::Value
        },
        |s| s.node.kind,
    );
    ExportEntry {
        node_id: None,
        label: exported_name.to_string(),
        kind,
        archetype: target_sym.and_then(|s| s.node.archetype),
        archetype_confidence: target_sym.and_then(|s| s.node.archetype_confidence),
        is_default: exported_name == "default",
        is_type_only,
        is_ambient: target_sym
            .and_then(|s| s.node.is_ambient)
            .unwrap_or_else(|| is_declaration_file(from_file)),
        from_path: Some(from_path),
        original_name,
        line: Some(line),
        target_node_id,
        target_path,
        chain,
        chain_unresolved,
    }
}

#[allow(clippy::too_many_arguments)]
fn trace_reexport_symbol<'a>(
    index: &'a SymbolIndex,
    file: &str,
    name: &str,
    prefer_type: bool,
    hops: usize,
    visited: &mut HashSet<(String, String)>,
    chain: &mut Vec<String>,
    last_file: &mut String,
) -> Option<&'a DefinedSymbol> {
    if hops > 6 || !visited.insert((file.to_string(), name.to_string())) {
        return None;
    }
    if chain.last().map(String::as_str) != Some(file) {
        chain.push(file.to_string());
    }
    *last_file = file.to_string();
    let scope = index.file_scope(file)?;
    let local = match (name, scope.default_export.as_deref()) {
        ("default", Some(local)) => local,
        _ => name,
    };
    let declared: Vec<&DefinedSymbol> = index
        .in_file(file, local)
        .into_iter()
        .filter(|s| {
            s.enclosing_fn.is_none()
                && s.owner.is_none()
                && s.node.kind != NodeKind::Module
                && s.node.is_exported != Some(false)
        })
        .collect();
    if !declared.is_empty() {
        return declared
            .iter()
            .copied()
            .find(|s| {
                let is_ty = matches!(s.node.kind, NodeKind::Interface | NodeKind::TypeAlias);
                is_ty == prefer_type
            })
            .or_else(|| declared.first().copied());
    }
    if let Some(binding) = scope
        .imports
        .iter()
        .find(|b| b.local_name == local && b.local_name != "*")
        && let [specifier, imported] = binding.path.as_slice()
        && let Some(target) = resolve_specifier(index, file, specifier)
        && imported != "*"
    {
        return trace_reexport_symbol(
            index,
            &target,
            imported,
            prefer_type,
            hops + 1,
            visited,
            chain,
            last_file,
        );
    }
    if name == "default" {
        return None;
    }
    for star in scope.imports.iter().filter(|b| b.local_name == "*") {
        if let [specifier, _] = star.path.as_slice()
            && let Some(target) = resolve_specifier(index, file, specifier)
        {
            let mut branch_chain = chain.clone();
            let mut branch_last = last_file.clone();
            if let Some(found) = trace_reexport_symbol(
                index,
                &target,
                name,
                prefer_type,
                hops + 1,
                visited,
                &mut branch_chain,
                &mut branch_last,
            ) {
                *chain = branch_chain;
                *last_file = branch_last;
                return Some(found);
            }
        }
    }
    None
}
