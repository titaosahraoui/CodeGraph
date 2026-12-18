//! Cycle detection (Tarjan SCCs) and DFS back-edge marking.

use crate::model::{CallEdge, CodeNode, EdgeKind};
use petgraph::Direction;
use petgraph::algo::tarjan_scc;
use petgraph::graph::{DiGraph, EdgeIndex, NodeIndex};
use petgraph::visit::EdgeRef;

#[derive(Clone, Copy, PartialEq, Eq)]
enum VisitState {
    Unvisited,
    Visiting,
    Visited,
}

/// Strongly connected components of size > 1 or with a self-loop, sorted by id.
/// Excludes `wire` and `typeRef` edges so callbacks and recursive types do not
/// appear as execution cycles (ADR 0005, ADR 0009).
pub(super) fn find_cycles(graph: &DiGraph<CodeNode, CallEdge>) -> Vec<Vec<String>> {
    let exec = graph.filter_map(
        |_, node| Some(node),
        |_, edge| (!matches!(edge.edge_kind, EdgeKind::Wire | EdgeKind::TypeRef)).then_some(edge),
    );
    let mut cycles: Vec<Vec<String>> = tarjan_scc(&exec)
        .into_iter()
        .filter(|scc| scc.len() > 1 || (scc.len() == 1 && exec.contains_edge(scc[0], scc[0])))
        .map(|scc| {
            let mut ids: Vec<String> = scc.into_iter().map(|i| exec[i].id.clone()).collect();
            ids.sort();
            ids
        })
        .collect();
    cycles.sort();
    cycles
}

/// Marks DFS back-edges (`is_back_edge = true`), seeding from `entry_seeds`
/// first and then any remaining unvisited nodes in id order.
pub(super) fn mark_back_edges(
    graph: &mut DiGraph<CodeNode, CallEdge>,
    entry_seeds: Vec<NodeIndex>,
) {
    let mut remaining: Vec<NodeIndex> = graph.node_indices().collect();
    remaining.sort_by(|&a, &b| graph[a].id.cmp(&graph[b].id));

    let mut state = vec![VisitState::Unvisited; graph.node_count()];
    for seed in entry_seeds.into_iter().chain(remaining) {
        if state[seed.index()] == VisitState::Unvisited {
            dfs_from(graph, seed, &mut state);
        }
    }
}

fn dfs_from(graph: &mut DiGraph<CodeNode, CallEdge>, seed: NodeIndex, state: &mut [VisitState]) {
    let mut stack = vec![enter_node(graph, seed, state)];
    while let Some(top) = stack.last_mut() {
        if let Some(&(edge, target)) = top.edges.get(top.next) {
            top.next += 1;
            match state[target.index()] {
                VisitState::Visiting => graph[edge].is_back_edge = true,
                VisitState::Unvisited => stack.push(enter_node(graph, target, state)),
                VisitState::Visited => {}
            }
        } else {
            let done = stack.pop().unwrap();
            state[done.node.index()] = VisitState::Visited;
        }
    }
}

struct Frame {
    node: NodeIndex,
    edges: Vec<(EdgeIndex, NodeIndex)>,
    next: usize,
}

fn enter_node(
    graph: &DiGraph<CodeNode, CallEdge>,
    node: NodeIndex,
    state: &mut [VisitState],
) -> Frame {
    state[node.index()] = VisitState::Visiting;
    let mut edges: Vec<(EdgeIndex, NodeIndex)> = graph
        .edges_directed(node, Direction::Outgoing)
        .filter(|e| e.weight().edge_kind != EdgeKind::TypeRef)
        .map(|e| (e.id(), e.target()))
        .collect();
    edges.sort_by(|&(ea, ta), &(eb, tb)| {
        let edge_a = &graph[ea];
        let edge_b = &graph[eb];
        (edge_a.order, &graph[ta].id, &edge_a.id).cmp(&(edge_b.order, &graph[tb].id, &edge_b.id))
    });
    Frame {
        node,
        edges,
        next: 0,
    }
}
