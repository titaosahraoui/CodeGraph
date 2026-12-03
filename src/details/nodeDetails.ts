// What the details panel shows about one node: its callers and callees in the graph on the canvas.

import type { CallEdge, CodeNode, GraphData } from "../types/graph";

/** A neighbour and the step numbers of the calls between it and the node. */
export interface NeighbourCall {
  node: CodeNode;
  /** Ascending. */
  orders: number[];
}

export interface NodeDetails {
  node: CodeNode;
  /** Callers, by file then line. */
  incoming: NeighbourCall[];
  /** Callees, in call order. */
  outgoing: NeighbourCall[];
}

export function nodeDetails(graph: GraphData, nodeId: string): NodeDetails | undefined {
  const byId = new Map(graph.nodes.map((n) => [n.id, n]));
  const node = byId.get(nodeId);
  if (!node) return undefined;
  const outgoing = neighbours(
    graph.edges.filter((e) => e.source === nodeId),
    (e) => e.target,
    byId,
  ).sort((a, b) => a.orders[0] - b.orders[0]);
  const incoming = neighbours(
    graph.edges.filter((e) => e.target === nodeId),
    (e) => e.source,
    byId,
  ).sort(
    (a, b) =>
      a.node.filePath.localeCompare(b.node.filePath) ||
      a.node.lineRange[0] - b.node.lineRange[0] ||
      a.node.id.localeCompare(b.node.id),
  );
  return { node, incoming, outgoing };
}

function neighbours(
  calls: CallEdge[],
  other: (call: CallEdge) => string,
  byId: Map<string, CodeNode>,
): NeighbourCall[] {
  const found = new Map<string, NeighbourCall>();
  for (const call of calls) {
    const node = byId.get(other(call));
    if (!node) continue;
    const entry = found.get(node.id) ?? { node, orders: [] };
    entry.orders.push(call.order);
    found.set(node.id, entry);
  }
  for (const entry of found.values()) entry.orders.sort((a, b) => a - b);
  return [...found.values()];
}
