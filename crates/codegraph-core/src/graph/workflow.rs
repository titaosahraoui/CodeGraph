//! Downstream workflow subgraph from a chosen root.

use super::CodeGraph;
use crate::model::GraphData;
use petgraph::Direction;
use petgraph::visit::EdgeRef;
use std::collections::{HashSet, VecDeque};

impl CodeGraph {
    /// Every node reachable from `root_id` (depth 0) within `max_depth` hops
    /// (`None` = unlimited), with the edges between them. `None` if the root
    /// is unknown.
    pub fn workflow(&self, root_id: &str, max_depth: Option<usize>) -> Option<GraphData> {
        let root = *self.index_of.get(root_id)?;
        let mut included = HashSet::from([root]);
        let mut order = vec![root];
        let mut queue = VecDeque::from([(root, 0usize)]);
        while let Some((node, depth)) = queue.pop_front() {
            if max_depth.is_some_and(|max| depth >= max) {
                continue;
            }
            for edge in self.graph.edges_directed(node, Direction::Outgoing) {
                if edge.weight().is_back_edge {
                    continue;
                }
                let next = edge.target();
                if included.insert(next) {
                    order.push(next);
                    queue.push_back((next, depth + 1));
                }
            }
        }

        let included_ids: HashSet<&str> = included
            .iter()
            .map(|&i| self.graph[i].id.as_str())
            .collect();
        let cycles = self
            .cycles
            .iter()
            .filter(|cycle| cycle.iter().all(|id| included_ids.contains(id.as_str())))
            .cloned()
            .collect();

        let edges = self
            .graph
            .edge_references()
            .filter(|e| included.contains(&e.source()) && included.contains(&e.target()))
            .map(|e| e.weight().clone())
            .collect();
        Some(GraphData {
            nodes: order.iter().map(|&i| self.graph[i].clone()).collect(),
            edges,
            cycles,
            truncated: Vec::new(),
        })
    }
}
