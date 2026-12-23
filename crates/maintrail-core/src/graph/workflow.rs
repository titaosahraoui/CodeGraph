//! Downstream workflow subgraph from a chosen root.

use super::{CodeGraph, WorkflowStep, cycles, is_traceable_root, workflow_step};
use crate::model::{CallEdge, GraphData, Truncation};
use petgraph::Direction;
use petgraph::graph::NodeIndex;
use petgraph::visit::EdgeRef;
use std::collections::{HashSet, VecDeque};

impl CodeGraph {
    /// Every node reachable from `root_id` (depth 0) within `max_depth` hops
    /// (`None` = unlimited), with the edges between them. Back-edges are
    /// re-marked by a DFS from the root, so a workflow started inside a cycle
    /// still reaches the whole cycle and what it leads to. The ancestors of
    /// those nodes come along to group by, but bring no edges or cycles unless
    /// the workflow reaches them too. `None` if the root is unknown.
    pub fn workflow(&self, root_id: &str, max_depth: Option<usize>) -> Option<GraphData> {
        let root = *self.index_of.get(root_id)?;
        let mut reached = HashSet::from([root]);
        let mut order = vec![root];
        let mut at_limit = Vec::new();
        let mut queue = VecDeque::from([(root, 0usize)]);
        while let Some((node, depth)) = queue.pop_front() {
            if max_depth.is_some_and(|max| depth >= max) {
                at_limit.push(node);
                continue;
            }
            for edge in self.graph.edges_directed(node, Direction::Outgoing) {
                let next = edge.target();
                match workflow_step(edge.weight().edge_kind, &self.graph[next]) {
                    WorkflowStep::Skip => {}
                    WorkflowStep::Terminal => {
                        if reached.insert(next) {
                            order.push(next);
                        }
                    }
                    WorkflowStep::Expand => {
                        if reached.insert(next) {
                            order.push(next);
                            queue.push_back((next, depth + 1));
                        }
                    }
                }
            }
        }

        let truncated = self.truncations(&at_limit, &reached);
        self.add_ancestors(&mut order, reached.clone());

        let reached_ids: HashSet<&str> =
            reached.iter().map(|&i| self.graph[i].id.as_str()).collect();
        let cycles = self
            .cycles
            .iter()
            .filter(|cycle| cycle.iter().all(|id| reached_ids.contains(id.as_str())))
            .cloned()
            .collect();

        Some(GraphData {
            nodes: order.iter().map(|&i| self.graph[i].clone()).collect(),
            edges: self.edges_from(root, &reached),
            cycles,
            truncated,
        })
    }

    /// The edges among `reached`, back-edges marked as seen from `root`.
    fn edges_from(&self, root: NodeIndex, reached: &HashSet<NodeIndex>) -> Vec<CallEdge> {
        // `filter_map` keeps node order, so the root's new index is its rank.
        let root_in_sub = NodeIndex::new(
            self.graph
                .node_indices()
                .filter(|i| reached.contains(i) && *i < root)
                .count(),
        );
        let mut sub = self.graph.filter_map(
            |i, node| reached.contains(&i).then(|| node.clone()),
            |e, edge| {
                let (source, target) = self.graph.edge_endpoints(e)?;
                // Terminal nodes (plain class/struct reached via instantiate) never expand
                // outgoing edges even when the target is reached via another path.
                if source != root && !is_traceable_root(&self.graph[source]) {
                    return None;
                }
                (workflow_step(edge.edge_kind, &self.graph[target]) != WorkflowStep::Skip).then(
                    || CallEdge {
                        is_back_edge: false,
                        ..edge.clone()
                    },
                )
            },
        );
        cycles::mark_back_edges(&mut sub, vec![root_in_sub]);
        sub.edge_weights().cloned().collect()
    }

    fn add_ancestors(&self, order: &mut Vec<NodeIndex>, mut included: HashSet<NodeIndex>) {
        for i in 0..order.len() {
            let mut current = order[i];
            while let Some(parent_id) = self.graph[current].parent_id.as_deref() {
                let Some(&parent_idx) = self.index_of.get(parent_id) else {
                    break;
                };
                if !included.insert(parent_idx) {
                    break;
                }
                order.push(parent_idx);
                current = parent_idx;
            }
        }
    }

    fn truncations(&self, at_limit: &[NodeIndex], reached: &HashSet<NodeIndex>) -> Vec<Truncation> {
        at_limit
            .iter()
            .filter_map(|&node| {
                let hidden: HashSet<NodeIndex> = self
                    .graph
                    .edges_directed(node, Direction::Outgoing)
                    .filter(|e| {
                        !reached.contains(&e.target())
                            && workflow_step(e.weight().edge_kind, &self.graph[e.target()])
                                != WorkflowStep::Skip
                    })
                    .map(|e| e.target())
                    .collect();
                (!hidden.is_empty()).then(|| Truncation {
                    node_id: self.graph[node].id.clone(),
                    hidden_count: hidden.len(),
                })
            })
            .collect()
    }
}
