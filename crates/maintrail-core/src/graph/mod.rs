//! The project call graph and its queries.

mod cycles;
mod workflow;

use crate::model::{
    Archetype, CallEdge, CodeNode, EdgeKind, GraphData, Language, NodeKind, RustRow,
};
use crate::resolve::ResolvedCall;
use crate::walk::ProjectAnalysis;
use petgraph::Direction;
use petgraph::graph::{DiGraph, NodeIndex};
use petgraph::visit::EdgeRef;
use std::collections::HashMap;

fn is_excluded_archetype(archetype: Option<Archetype>) -> bool {
    matches!(archetype, Some(Archetype::Context | Archetype::Schema))
}

/// Shared Workflow root / `wire` target / `search_nodes` eligibility predicate
/// (ADR 0009):
/// - Excluded: `typeAlias`, `interface`, `enum`, `struct`, `trait`, `external`,
///   `archetype` in `{context, schema}`, and plain `class` without an included
///   `archetype`.
/// - Included: `function`, `method`, `module`, the 7 included archetypes, and
///   `value` nodes with at least one outgoing Workflow-traversable edge.
pub fn is_traceable_root(node: &CodeNode) -> bool {
    if node.rust.as_ref().is_some_and(|r| r.row.is_some())
        || node.python.as_ref().is_some_and(|p| p.is_property)
    {
        return false;
    }
    if matches!(
        node.kind,
        NodeKind::TypeAlias
            | NodeKind::Interface
            | NodeKind::Enum
            | NodeKind::Struct
            | NodeKind::Trait
            | NodeKind::Macro
            | NodeKind::External
    ) {
        return false;
    }
    if is_excluded_archetype(node.archetype) {
        return false;
    }
    if matches!(
        node.kind,
        NodeKind::Function | NodeKind::Method | NodeKind::Module
    ) {
        return true;
    }
    if matches!(
        node.archetype,
        Some(
            Archetype::Component
                | Archetype::Hook
                | Archetype::Effect
                | Archetype::Handler
                | Archetype::Route
                | Archetype::Middleware
                | Archetype::Test
        )
    ) {
        return true;
    }
    node.kind == NodeKind::Value && node.has_outgoing_traversable_edge == Some(true)
}

/// Whether a symbol can be found in search (spec §8.1): every project symbol
/// except libraries (`NodeKind::External`).
pub fn is_findable_node(node: &CodeNode) -> bool {
    node.kind != NodeKind::External
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WorkflowStep {
    /// Include in Workflow and expand its outgoing edges in BFS.
    Expand,
    /// Include in Workflow as a leaf without expanding outgoing edges
    /// (`instantiate` targeting a plain `class` with no constructor or `struct`).
    Terminal,
    /// Exclude from Workflow traversal, `truncations()`, and `has_outgoing_traversable_edge`.
    Skip,
}

pub(super) fn workflow_step(edge_kind: EdgeKind, target: &CodeNode) -> WorkflowStep {
    match edge_kind {
        EdgeKind::TypeRef => WorkflowStep::Skip,
        EdgeKind::Instantiate => {
            if is_traceable_root(target) {
                WorkflowStep::Expand
            } else if matches!(target.kind, NodeKind::Class | NodeKind::Struct)
                && !is_excluded_archetype(target.archetype)
            {
                WorkflowStep::Terminal
            } else {
                WorkflowStep::Skip
            }
        }
        EdgeKind::Call | EdgeKind::Render | EdgeKind::Dispatch | EdgeKind::Wire => {
            if is_traceable_root(target) {
                WorkflowStep::Expand
            } else {
                WorkflowStep::Skip
            }
        }
    }
}

/// Computes `has_outgoing_traversable_edge` on `NodeKind::Value` nodes via a
/// monotonic fixed point so chains like `app -> router -> route` mark both
/// `router` and `app` consistently while leaving dead value cycles `false`
/// and non-value nodes (including all Rust/Python nodes) `None`.
fn mark_value_traversable_edges(graph: &mut DiGraph<CodeNode, CallEdge>) {
    let value_nodes: Vec<NodeIndex> = graph
        .node_indices()
        .filter(|&i| graph[i].kind == NodeKind::Value)
        .collect();
    if value_nodes.is_empty() {
        return;
    }
    for &i in &value_nodes {
        graph[i].has_outgoing_traversable_edge = Some(false);
    }
    loop {
        let mut changed = false;
        for &i in &value_nodes {
            if graph[i].has_outgoing_traversable_edge == Some(true)
                || is_excluded_archetype(graph[i].archetype)
            {
                continue;
            }
            let has_traversable = graph.edges_directed(i, Direction::Outgoing).any(|e| {
                workflow_step(e.weight().edge_kind, &graph[e.target()]) != WorkflowStep::Skip
            });
            if has_traversable {
                graph[i].has_outgoing_traversable_edge = Some(true);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
}

/// Edges changed between two graphs of one project: `upgraded` keep their
/// id but changed (a language server confirmed them, or they became a
/// back-edge), `added` are new and `removed` (ids) are gone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EdgeChanges {
    pub upgraded: Vec<CallEdge>,
    pub added: Vec<CallEdge>,
    pub removed: Vec<String>,
}

impl EdgeChanges {
    pub fn is_empty(&self) -> bool {
        self.upgraded.is_empty() && self.added.is_empty() && self.removed.is_empty()
    }
}

/// Whether node `idx` is a method declared in a trait.
fn is_trait_method(
    graph: &DiGraph<CodeNode, CallEdge>,
    index_of: &HashMap<String, NodeIndex>,
    idx: NodeIndex,
) -> bool {
    let node = &graph[idx];
    node.kind == NodeKind::Method
        && node
            .parent_id
            .as_ref()
            .and_then(|p| index_of.get(p))
            .is_some_and(|&p| matches!(graph[p].kind, NodeKind::Trait | NodeKind::Interface))
}

pub struct CodeGraph {
    graph: DiGraph<CodeNode, CallEdge>,
    index_of: HashMap<String, NodeIndex>,
    cycles: Vec<Vec<String>>,
}

impl CodeGraph {
    pub fn build(project: &ProjectAnalysis, resolved: &[ResolvedCall]) -> Self {
        let mut graph = DiGraph::new();
        let mut index_of = HashMap::new();
        for symbol in project.files.iter().flat_map(|f| &f.symbols) {
            let idx = graph.add_node(symbol.node.clone());
            index_of.insert(symbol.node.id.clone(), idx);
        }
        for call in resolved {
            let file = &project.files[call.file_idx];
            let site = &file.call_sites[call.site_idx];
            let (Some(&from), Some(&to)) =
                (index_of.get(&site.caller_id), index_of.get(&call.target_id))
            else {
                continue;
            };
            // The component a React root renders starts a workflow, wherever it is.
            if let Some(target) = file
                .entry_targets
                .iter()
                .find(|t| t.site_idx == call.site_idx)
                && !graph[to].is_entry_point
            {
                graph[to].is_entry_point = true;
                graph[to].entry_kind = Some(target.kind);
            }
            // Calling a struct (`T(..)`) constructs it, whatever the call
            // looked like. Constructing an enum variant with a payload targets
            // the enum and names the variant in `detail`. Calling a trait
            // method declaration, or one of its implementations reached
            // through it, is a dynamic dispatch.
            let is_variant = graph[to]
                .rust
                .as_ref()
                .is_some_and(|r| r.row == Some(RustRow::Variant));
            let (to_idx, to_id, edge_kind, detail) = if is_variant
                && let Some(enum_id) = graph[to].parent_id.clone()
                && let Some(&enum_idx) = index_of.get(&enum_id)
            {
                (
                    enum_idx,
                    enum_id,
                    EdgeKind::Instantiate,
                    Some(graph[to].label.clone()),
                )
            } else {
                let edge_kind = if graph[to].kind == NodeKind::Struct {
                    EdgeKind::Instantiate
                } else if site.edge_kind == EdgeKind::Instantiate
                    && graph[from].language == Language::Python
                    && !(graph[to].kind == NodeKind::Class || graph[to].label == "__init__")
                {
                    // A capitalized name that is no class: a plain call.
                    EdgeKind::Call
                } else if call.dispatch || is_trait_method(&graph, &index_of, to) {
                    EdgeKind::Dispatch
                } else {
                    site.edge_kind
                };
                (to, call.target_id.clone(), edge_kind, site.detail.clone())
            };
            // `wire` and `typeRef` always have empty contexts and `is_awaited: false` (ADR 0005).
            let (contexts, is_awaited) = if matches!(edge_kind, EdgeKind::Wire | EdgeKind::TypeRef)
            {
                (Vec::new(), false)
            } else {
                (site.contexts.clone(), site.is_awaited)
            };
            graph.add_edge(
                from,
                to_idx,
                CallEdge {
                    id: format!("{}->{}#{}", site.caller_id, to_id, site.order),
                    source: site.caller_id.clone(),
                    target: to_id,
                    order: site.order,
                    edge_kind,
                    contexts,
                    is_awaited,
                    resolution: call.resolution,
                    is_back_edge: false,
                    detail,
                },
            );
        }
        mark_value_traversable_edges(&mut graph);
        let mut code_graph = Self {
            graph,
            index_of,
            cycles: Vec::new(),
        };
        let entry_seeds: Vec<NodeIndex> = code_graph
            .entry_points()
            .into_iter()
            .map(|n| code_graph.index_of[&n.id])
            .collect();
        cycles::mark_back_edges(&mut code_graph.graph, entry_seeds);
        code_graph.cycles = cycles::find_cycles(&code_graph.graph);
        code_graph
    }

    pub fn node(&self, id: &str) -> Option<&CodeNode> {
        self.index_of.get(id).map(|&i| &self.graph[i])
    }

    /// Entry-point nodes, sorted by language, entry kind, file and line.
    pub fn entry_points(&self) -> Vec<&CodeNode> {
        let mut entries: Vec<&CodeNode> = self
            .graph
            .node_weights()
            .filter(|n| n.is_entry_point)
            .collect();
        entries.sort_by(|a, b| {
            (
                a.language,
                a.entry_kind,
                &a.file_path,
                a.line_range.0,
                &a.id,
            )
                .cmp(&(
                    b.language,
                    b.entry_kind,
                    &b.file_path,
                    b.line_range.0,
                    &b.id,
                ))
        });
        entries
    }

    /// Symbols whose display label (or owning `ownerLabel.label`) contains
    /// `query` (case ignored), at most `limit` of them: exact matches first,
    /// then prefix matches, then the rest; ties by file, line and id.
    pub fn search_nodes(&self, query: &str, limit: usize) -> Vec<&CodeNode> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(u8, &CodeNode)> = self
            .graph
            .node_weights()
            .filter(|n| is_findable_node(n))
            .filter_map(|n| {
                let label = n.display_label.as_deref().unwrap_or(&n.label).to_lowercase();
                let owner = n.owner_label.as_ref().map(|o| o.label.to_lowercase());
                let qualified = owner.as_deref().map(|o| format!("{o}.{label}"));
                let rank = if label == query || qualified.as_deref() == Some(query.as_str()) {
                    0
                } else if label.starts_with(&query)
                    || owner.as_deref().is_some_and(|o| o.starts_with(&query))
                    || qualified.as_deref().is_some_and(|q| q.starts_with(&query))
                {
                    1
                } else if label.contains(&query)
                    || owner.as_deref().is_some_and(|o| o.contains(&query))
                    || qualified.as_deref().is_some_and(|q| q.contains(&query))
                {
                    2
                } else {
                    return None;
                };
                Some((rank, n))
            })
            .collect();
        hits.sort_by(|(ra, a), (rb, b)| {
            (ra, &a.file_path, a.line_range.0, &a.id).cmp(&(
                rb,
                &b.file_path,
                b.line_range.0,
                &b.id,
            ))
        });
        hits.into_iter().take(limit).map(|(_, n)| n).collect()
    }

    pub fn cycles(&self) -> &[Vec<String>] {
        &self.cycles
    }

    pub fn node_count(&self) -> usize {
        self.graph.node_count()
    }

    pub fn nodes(&self) -> impl Iterator<Item = &CodeNode> {
        self.graph.node_weights()
    }

    pub fn edges(&self) -> impl Iterator<Item = &CallEdge> {
        self.graph.edge_weights()
    }

    /// How this graph's edges differ from `before`'s, by edge id.
    pub fn changes_from(&self, before: &CodeGraph) -> EdgeChanges {
        let old: HashMap<&str, &CallEdge> = before.edges().map(|e| (e.id.as_str(), e)).collect();
        let new: HashMap<&str, &CallEdge> = self.edges().map(|e| (e.id.as_str(), e)).collect();
        let mut changes = EdgeChanges::default();
        for edge in self.edges() {
            match old.get(edge.id.as_str()) {
                None => changes.added.push(edge.clone()),
                Some(was) if *was != edge => changes.upgraded.push(edge.clone()),
                Some(_) => {}
            }
        }
        changes.removed = before
            .edges()
            .filter(|e| !new.contains_key(e.id.as_str()))
            .map(|e| e.id.clone())
            .collect();
        for list in [&mut changes.upgraded, &mut changes.added] {
            list.sort_by(|a, b| a.id.cmp(&b.id));
        }
        changes.removed.sort();
        changes
    }

    /// The symbol, its Rust variant and associated constant rows, and every incident site,
    /// independent of traversal and view filters.
    pub fn symbol_details(&self, id: &str) -> Option<GraphData> {
        let symbol = *self.index_of.get(id)?;
        let mut seen = std::collections::HashSet::from([symbol]);
        let mut nodes = vec![self.graph[symbol].clone()];
        let mut edges = Vec::new();
        for direction in [Direction::Incoming, Direction::Outgoing] {
            for edge in self.graph.edges_directed(symbol, direction) {
                let neighbour = match direction {
                    Direction::Incoming => edge.source(),
                    // Recursive calls already arrived through the incoming iterator.
                    Direction::Outgoing if edge.target() == symbol => continue,
                    Direction::Outgoing => edge.target(),
                };
                if seen.insert(neighbour) {
                    nodes.push(self.graph[neighbour].clone());
                }
                edges.push(edge.weight().clone());
            }
        }
        // Variant construction targets the parent enum with the variant in `detail`.
        if self.graph[symbol]
            .rust
            .as_ref()
            .is_some_and(|facts| facts.row == Some(RustRow::Variant))
            && let Some(parent_id) = self.graph[symbol].parent_id.as_deref()
            && let Some(&parent) = self.index_of.get(parent_id)
        {
            let variant_name = self.graph[symbol].label.as_str();
            for edge in self.graph.edges_directed(parent, Direction::Incoming) {
                let weight = edge.weight();
                if weight.edge_kind == EdgeKind::Instantiate
                    && weight.detail.as_deref() == Some(variant_name)
                {
                    let caller = edge.source();
                    if seen.insert(caller) {
                        nodes.push(self.graph[caller].clone());
                    }
                    edges.push(weight.clone());
                }
            }
        }
        // Rows and owned methods belong to their owner without an edge.
        for child in self.graph.node_indices() {
            let node = &self.graph[child];
            let is_row = node.rust.as_ref().is_some_and(|facts| facts.row.is_some());
            let is_method = node.kind == NodeKind::Method;
            if node.parent_id.as_deref() == Some(id) && (is_row || is_method) && seen.insert(child)
            {
                nodes.push(node.clone());
            }
        }
        Some(GraphData {
            nodes,
            edges,
            cycles: Vec::new(),
            truncated: Vec::new(),
        })
    }

    /// The whole graph.
    pub fn full(&self) -> GraphData {
        GraphData {
            nodes: self.graph.node_weights().cloned().collect(),
            edges: self.graph.edge_weights().cloned().collect(),
            cycles: self.cycles.clone(),
            truncated: Vec::new(),
        }
    }
}
