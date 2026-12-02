//! The project call graph and its queries.

mod workflow;

use crate::model::{CallEdge, CodeNode, GraphData};
use crate::resolve::ResolvedCall;
use crate::walk::ProjectAnalysis;
use petgraph::graph::{DiGraph, NodeIndex};
use std::collections::HashMap;

pub struct CodeGraph {
    graph: DiGraph<CodeNode, CallEdge>,
    index_of: HashMap<String, NodeIndex>,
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
            graph.add_edge(
                from,
                to,
                CallEdge {
                    id: format!("{}->{}#{}", site.caller_id, call.target_id, site.order),
                    source: site.caller_id.clone(),
                    target: call.target_id.clone(),
                    order: site.order,
                    edge_kind: site.edge_kind,
                    contexts: site.contexts.clone(),
                    is_awaited: site.is_awaited,
                    resolution: call.resolution,
                    is_back_edge: false,
                },
            );
        }
        Self { graph, index_of }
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
            (a.language, a.entry_kind, &a.file_path, a.line_range.0).cmp(&(
                b.language,
                b.entry_kind,
                &b.file_path,
                b.line_range.0,
            ))
        });
        entries
    }

    /// The whole graph.
    pub fn full(&self) -> GraphData {
        GraphData {
            nodes: self.graph.node_weights().cloned().collect(),
            edges: self.graph.edge_weights().cloned().collect(),
            cycles: Vec::new(),
            truncated: Vec::new(),
        }
    }
}
