// Project relationships. A Workflow only annotates which sites belong to this trace.

import type { CallEdge, CodeNode, EdgeKind, GraphData } from "../types/graph";
import type { FileView } from "../types/structure";

/** A neighbour and the sites of one edge kind between it and the node: what the canvas draws as one edge. */
export interface NeighbourCall {
  node: CodeNode;
  edgeKind: EdgeKind;
  /** The step number of each site, ascending. */
  orders: number[];
  /** What the sites are for (`onClick`, `use`), without repeats, sorted. */
  details: string[];
  guessed?: boolean;
  candidate?: boolean;
  outsideTrace?: boolean;
}

export interface NodeDetails {
  rows?: CodeNode[];
  methods?: CodeNode[];
  node: CodeNode;
  /** Callers, by file then line. */
  incoming: NeighbourCall[];
  /** Callees, in call order. */
  outgoing: NeighbourCall[];
}

export function nodeDetails(graph: GraphData, nodeId: string, workflow?: GraphData): NodeDetails | undefined {
  const byId = new Map(graph.nodes.map((n) => [n.id, n]));
  const node = byId.get(nodeId);
  if (!node) return undefined;
  const steps = workflow && new Set(workflow.edges.map((edge) => edge.id));
  const outgoing = neighbours(
    graph.edges.filter((e) => e.source === nodeId),
    (e) => e.target,
    byId,
    steps,
  ).sort((a, b) => a.orders[0] - b.orders[0]);
  const isVariantCall = (e: CallEdge) =>
    Boolean(
      node.rust?.row === "variant" &&
        node.parentId &&
        e.target === node.parentId &&
        e.edgeKind === "instantiate" &&
        e.detail === node.label,
    );
  const incoming = neighbours(
    graph.edges.filter((e) => e.target === nodeId || isVariantCall(e)),
    (e) => e.source,
    byId,
    steps,
  ).sort(
    (a, b) =>
      a.node.filePath.localeCompare(b.node.filePath) ||
      a.node.lineRange[0] - b.node.lineRange[0] ||
      a.node.id.localeCompare(b.node.id),
  );
  const rows = graph.nodes.filter((child) => child.parentId === nodeId && child.rust?.row);
  const methods = graph.nodes
    .filter((child) => child.parentId === nodeId && child.kind === "method" && !child.rust?.row)
    .sort(
      (a, b) =>
        a.filePath.localeCompare(b.filePath) ||
        a.lineRange[0] - b.lineRange[0] ||
        a.id.localeCompare(b.id),
    );
  return {
    node,
    incoming,
    outgoing,
    ...(rows.length && { rows }),
    ...(methods.length && { methods }),
  };
}

function neighbours(
  calls: CallEdge[],
  other: (call: CallEdge) => string,
  byId: Map<string, CodeNode>,
  steps?: ReadonlySet<string>,
): NeighbourCall[] {
  const found = new Map<string, NeighbourCall>();
  for (const call of calls) {
    const node = byId.get(other(call));
    if (!node) continue;
    const { edgeKind, order, detail } = call;
    const outsideTrace = steps !== undefined && !steps.has(call.id);
    const key = `${node.id}#${edgeKind}#${outsideTrace}`;
    const entry: NeighbourCall = found.get(key) ?? { node, edgeKind, orders: [], details: [], outsideTrace };
    if (call.resolution === "heuristic") entry.guessed = true;
    if (call.isCandidate) entry.candidate = true;
    entry.orders.push(order);
    if (detail && !entry.details.includes(detail)) entry.details.push(detail);
    found.set(key, entry);
  }
  for (const { orders, details } of found.values()) {
    orders.sort((a, b) => a - b);
    details.sort();
  }
  return [...found.values()];
}

/**
 * The symbol the details panel shows once a file's view opens: the one it was opened for, else the one
 * already in the panel if it lives in that file.
 */
export function panelNodeIn(
  view: Pick<FileView, "nodes">,
  panelNodeId: string | null,
  openedFor: string | null,
): string | null {
  return openedFor ?? view.nodes.find((n) => n.id === panelNodeId)?.id ?? null;
}
