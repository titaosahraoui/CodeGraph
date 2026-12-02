// View-model transform: engine graph data → React Flow nodes and edges.

import type { Edge, Node } from "@xyflow/react";
import type { CodeNode, GraphData } from "../types/graph";

export type CodeFlowNode = Node<{ node: CodeNode }, "code">;

/** Unpositioned flow elements; `layoutLeftToRight` assigns positions. */
export function toFlowElements(graph: GraphData): { nodes: CodeFlowNode[]; edges: Edge[] } {
  const nodes: CodeFlowNode[] = graph.nodes.map((node) => ({
    id: node.id,
    type: "code",
    position: { x: 0, y: 0 },
    data: { node },
  }));
  const edges: Edge[] = graph.edges.map((e) => ({
    id: e.id,
    source: e.source,
    target: e.target,
    label: String(e.order),
  }));
  return { nodes, edges };
}
