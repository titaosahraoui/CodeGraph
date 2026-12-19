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
pub use tree::TreeEntry;

use crate::Analysis;
use crate::model::{
    Archetype, ArchetypeConfidence, CallEdge, CodeNode, EntryKind, ImportMode, NodeKind,
};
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
    /// Showing a ▸ chevron: expanding would reveal something.
    pub expandable: bool,
    /// An expanded folder (shown as a group) or file.
    pub expanded: bool,
    /// The expanded folder this node sits in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    /// A node beyond the folder in focus (folder view only).
    pub outside: bool,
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
    edges: Vec<ImportEdge>,
    roles: HashMap<&'a str, Role>,
    entries: BTreeSet<String>,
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

fn parent_dir(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn under(path: &str, dir: &str) -> bool {
    dir.is_empty() || path.starts_with(&format!("{dir}/"))
}

impl<'a> Structure<'a> {
    fn new(analysis: &'a Analysis) -> Self {
        let files: Vec<&str> = analysis
            .project
            .files
            .iter()
            .map(|f| f.file_path.as_str())
            .collect();
        let mut edges: Vec<ImportEdge> = analysis.imports.edges.clone();
        edges.extend(call_edges(&analysis.graph));
        let mut this = Self {
            analysis,
            files,
            edges,
            roles: HashMap::new(),
            entries: BTreeSet::new(),
        };
        this.entries = this.find_entries();
        this.roles = this
            .files
            .iter()
            .map(|&f| {
                let role = if this.entries.contains(f) {
                    Role::Entry
                } else {
                    classify_file(f)
                };
                (f, role)
            })
            .collect();
        this
    }

    /// Non-test entry files: a `main`, `index`, `app`, `server` file nothing
    /// imports, or the file of a program/React-root entry nothing imports.
    /// Falls back to the files nothing imports.
    fn find_entries(&self) -> BTreeSet<String> {
        let imported: HashSet<&str> = self
            .edges
            .iter()
            .filter(|e| !is_test_file(&e.source))
            .map(|e| e.target.as_str())
            .chain(self.analysis.imports.imported.iter().map(String::as_str))
            .collect();
        let has_edges: HashSet<&str> = self.edges.iter().map(|e| e.source.as_str()).collect();
        let mut out = BTreeSet::new();
        for node in self.analysis.graph.entry_points() {
            let counts = matches!(
                node.entry_kind,
                Some(EntryKind::Main | EntryKind::Module | EntryKind::ReactRoot)
            );
            if counts
                && !is_test_file(&node.file_path)
                && !imported.contains(node.file_path.as_str())
            {
                out.insert(node.file_path.clone());
            }
        }
        for &file in &self.files {
            let stem = base_name(file).split('.').next().unwrap_or_default();
            if matches!(stem, "app" | "server" | "main" | "index")
                && !is_test_file(file)
                && !imported.contains(file)
                && has_edges.contains(file)
            {
                out.insert(file.to_string());
            }
        }
        if out.is_empty() {
            out = self
                .files
                .iter()
                .filter(|f| !is_test_file(f) && !imported.contains(**f) && has_edges.contains(**f))
                .map(|f| f.to_string())
                .collect();
        }
        out
    }

    /// Files an entry reaches through import edges (including type-only imports)
    /// and literal barrel hits from non-test files, entries included.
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
        let mut seen: HashSet<&str> = self.entries.iter().map(String::as_str).collect();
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
            expandable,
            expanded,
            parent_id: None,
            outside: false,
        }
    }

    fn dir_node(&self, dir: &str, expanded: bool) -> MapNode {
        let inside = self.files_under(dir);
        // A folder is no entry because it holds one: judge its files by name.
        let roles: Vec<Role> = inside.iter().map(|f| classify_file(f)).collect();
        let role = classify_folder(dir, &roles);
        MapNode {
            id: format!("dir:{dir}"),
            kind: MapNodeKind::Folder,
            label: format!("{}/", base_name(dir)),
            path: dir.to_string(),
            role,
            column: role.column(),
            file_count: inside.len(),
            expandable: !expanded,
            expanded,
            parent_id: None,
            outside: false,
        }
    }

    fn has_outgoing(&self, file: &str) -> bool {
        self.edges.iter().any(|e| e.source == file)
    }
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
        let mut sources: BTreeSet<String> = s.entries.clone();
        for _ in 0..32 {
            let (file_nodes, _, _) = s.overview_pass(&sources, &expanded_dirs);
            let next: BTreeSet<String> = s
                .entries
                .iter()
                .cloned()
                .chain(
                    expanded_files
                        .iter()
                        .filter(|f| file_nodes.contains(**f))
                        .map(|f| f.to_string()),
                )
                .collect();
            if next == sources {
                break;
            }
            sources = next;
        }
        let (file_nodes, dir_nodes, edges) = s.overview_pass(&sources, &expanded_dirs);

        let mut nodes = Vec::new();
        let mut shown_dirs: BTreeSet<&str> = dir_nodes.iter().map(String::as_str).collect();
        shown_dirs.extend(
            expanded_dirs
                .iter()
                .copied()
                .filter(|d| file_nodes.iter().any(|f| under(f, d))),
        );
        for dir in &shown_dirs {
            nodes.push(s.dir_node(dir, expanded_dirs.contains(dir)));
        }
        for file in &file_nodes {
            let is_source = sources.contains(file);
            // Entries always show their imports; any other file can be opened or closed.
            let expandable = !s.entries.contains(file.as_str()) && s.has_outgoing(file);
            let mut node = s.file_node(file, is_source, expandable);
            node.parent_id = expanded_dirs
                .iter()
                .filter(|d| shown_dirs.contains(**d) && under(file, d))
                .max_by_key(|d| d.len())
                .map(|d| format!("dir:{d}"));
            nodes.push(node);
        }
        for dir in expanded_dirs.iter().filter(|d| shown_dirs.contains(**d)) {
            let reached = file_nodes.iter().filter(|f| under(f, dir)).count();
            let hidden = s.files_under(dir).len().saturating_sub(reached);
            if hidden > 0 {
                nodes.push(MapNode {
                    id: format!("more:{dir}"),
                    kind: MapNodeKind::More,
                    label: format!("+{hidden} more"),
                    path: dir.to_string(),
                    role: Role::Mixed,
                    column: None,
                    file_count: hidden,
                    expandable: false,
                    expanded: false,
                    parent_id: Some(format!("dir:{dir}")),
                    outside: false,
                });
            }
        }
        MapView { nodes, edges }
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
        let mut nodes: Vec<MapNode> = Vec::new();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for file in s.files_under(path) {
            let Some(id) = member(file) else { continue };
            if !seen.insert(id.clone()) {
                continue;
            }
            nodes.push(match id.strip_prefix("dir:") {
                Some(dir) => s.dir_node(dir, false),
                None => s.file_node(file, false, false),
            });
        }
        let mut merge = EdgeMerge::default();
        let mut outside: BTreeSet<String> = BTreeSet::new();
        for edge in s.edges.iter().filter(|e| !e.is_type_only) {
            let mut out_node = |file: &str| {
                let dir = parent_dir(file);
                outside.insert(dir.to_string());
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
        for dir in outside {
            let mut node = s.dir_node(&dir, false);
            node.outside = true;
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
        FileView {
            file_path: path.to_string(),
            role: s.roles.get(path).copied(),
            nodes,
            outgoing: outgoing.into_values().cloned().collect(),
            incoming: incoming.into_values().cloned().collect(),
            edges,
        }
    }

    /// Path, role, exports and import counts of one project file.
    pub fn file_details(&self, path: &str) -> Option<FileDetails> {
        let s = Structure::new(self);
        let file = self.project.files.iter().find(|f| f.file_path == path)?;
        let mut seen = HashSet::new();
        let mut exports: Vec<ExportEntry> = file
            .symbols
            .iter()
            .filter(|d| d.enclosing_fn.is_none() && d.owner.is_none())
            .filter(|d| d.node.kind != NodeKind::Module)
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
            })
            .collect();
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
        Some(FileDetails {
            path: path.to_string(),
            role: s.role(path),
            exports,
            value_import_count,
            type_import_count,
            value_importer_count,
            type_importer_count,
            literal_importer_count: None,
            reached: s.reached().contains(path),
        })
    }

    /// File count, roles and unreached count of one folder.
    pub fn folder_details(&self, path: &str) -> FolderDetails {
        let s = Structure::new(self);
        let path = path.trim_matches('/');
        let reached = s.reached();
        let mut counts: BTreeMap<Role, usize> = BTreeMap::new();
        let inside = s.files_under(path);
        let mut unreached_count = 0;
        for f in &inside {
            *counts.entry(s.role(f)).or_default() += 1;
            if !reached.contains(f) && !is_test_file(f) && !is_declaration_file(f) {
                unreached_count += 1;
            }
        }
        let mut roles: Vec<(Role, usize)> = counts.into_iter().collect();
        roles.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        FolderDetails {
            path: path.to_string(),
            file_count: inside.len(),
            roles,
            unreached_count,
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
                    is_dir,
                    is_source,
                    path,
                }
            })
            .collect()
    }
}

impl<'a> Structure<'a> {
    /// One round of the overview: the file nodes, folder nodes and edges
    /// that follow from `sources` importing their targets.
    fn overview_pass(
        &self,
        sources: &BTreeSet<String>,
        expanded_dirs: &BTreeSet<&str>,
    ) -> (BTreeSet<String>, BTreeSet<String>, Vec<MapEdge>) {
        let mut file_nodes: BTreeSet<String> = self.entries.clone();
        let mut reps: Vec<(&ImportEdge, Result<String, String>)> = Vec::new();
        for edge in self
            .edges
            .iter()
            .filter(|e| !e.is_type_only && sources.contains(&e.source))
        {
            if !self.files.contains(&edge.target.as_str()) {
                continue;
            }
            let rep = representative(&edge.source, &edge.target);
            let as_file = match &rep {
                Ok(_) => true,
                Err(dir) => expanded_dirs.contains(dir.as_str()),
            } || self.entries.contains(&edge.target);
            if as_file {
                file_nodes.insert(edge.target.clone());
            }
            reps.push((edge, rep));
        }
        let mut dir_nodes = BTreeSet::new();
        let mut merge = EdgeMerge::default();
        for (edge, rep) in reps {
            let target = if file_nodes.contains(&edge.target) {
                format!("file:{}", edge.target)
            } else {
                let dir = rep.expect_err("a target that is no file node stands as a folder");
                dir_nodes.insert(dir.clone());
                format!("dir:{dir}")
            };
            merge.add(format!("file:{}", edge.source), target, edge);
        }
        (file_nodes, dir_nodes, merge.finish())
    }
}
