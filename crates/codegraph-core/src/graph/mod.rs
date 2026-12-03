//! The project call graph and its queries.

mod cycles;
mod workflow;

use crate::model::{CallEdge, CodeNode, EdgeKind, GraphData, NodeKind};
use crate::resolve::ResolvedCall;
use crate::walk::ProjectAnalysis;
use petgraph::graph::{DiGraph, NodeIndex};
use std::collections::HashMap;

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
            let site = &project.files[call.file_idx].call_sites[call.site_idx];
            let (Some(&from), Some(&to)) =
                (index_of.get(&site.caller_id), index_of.get(&call.target_id))
            else {
                continue;
            };
            // Calling a struct (`T(..)`, or `T::new()` with no project `new`)
            // constructs it, whatever the call looked like.
            let edge_kind = if graph[to].kind == NodeKind::Struct {
                EdgeKind::Instantiate
            } else {
                site.edge_kind
            };
            graph.add_edge(
                from,
                to,
                CallEdge {
                    id: format!("{}->{}#{}", site.caller_id, call.target_id, site.order),
                    source: site.caller_id.clone(),
                    target: call.target_id.clone(),
                    order: site.order,
                    edge_kind,
                    contexts: site.contexts.clone(),
                    is_awaited: site.is_awaited,
                    resolution: call.resolution,
                    is_back_edge: false,
                },
            );
        }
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

    /// Functions and methods whose label contains `query` (case ignored),
    /// at most `limit` of them: exact label matches first, then prefix
    /// matches, then the rest; ties by file, line and id.
    pub fn search_nodes(&self, query: &str, limit: usize) -> Vec<&CodeNode> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(u8, &CodeNode)> = self
            .graph
            .node_weights()
            .filter(|n| matches!(n.kind, NodeKind::Function | NodeKind::Method))
            .filter_map(|n| {
                let label = n.label.to_lowercase();
                let rank = if label == query {
                    0
                } else if label.starts_with(&query) {
                    1
                } else if label.contains(&query) {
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

    pub fn edges(&self) -> impl Iterator<Item = &CallEdge> {
        self.graph.edge_weights()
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
