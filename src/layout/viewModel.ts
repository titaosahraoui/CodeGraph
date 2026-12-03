// View-model transform: engine graph data → React Flow nodes and edges.

import { MarkerType, type Edge, type Node } from "@xyflow/react";
import type { CallEdge, CodeNode, GraphData } from "../types/graph";

export type CodeFlowNode = Node<{ node: CodeNode; focused?: boolean; dimmed?: boolean }, "code">;

/** What a drawn edge stands for: one or more call sites from source to target. */
export interface CallFlowData extends Record<string, unknown> {
  /** Step numbers of the merged call sites, ascending. */
  orders: number[];
  /** Every call site may not run, so the call itself may not happen. */
  conditional: boolean;
  /** Some call site runs in a loop. */
  loop: boolean;
  /** Some call site is awaited. */
  awaited: boolean;
  /** Every call site was resolved by name heuristics, not a language server. */
  heuristic: boolean;
  /** Some call site is a DFS back-edge returning up a cycle. */
  backEdge: boolean;
}

export type CallFlowEdge = Edge<CallFlowData>;

const DASHED = { strokeDasharray: "6 4" };
/** Heuristic edges are guesses by name: drawn fainter than confirmed ones. */
const FAINT = { opacity: 0.55 };
export const BACK_EDGE_COLOR = "#e5994b";

/**
 * Unpositioned flow elements; `layoutLeftToRight` assigns positions.
 * Parallel call sites between the same pair become one edge labelled with
 * all their step numbers ("1, 4, 7").
 */
export function toFlowElements(graph: GraphData): { nodes: CodeFlowNode[]; edges: CallFlowEdge[] } {
  const nodes: CodeFlowNode[] = graph.nodes.map((node) => ({
    id: node.id,
    type: "code",
    position: { x: 0, y: 0 },
    data: { node },
  }));
  return { nodes, edges: mergeParallelEdges(graph.edges) };
}

function mergeParallelEdges(calls: CallEdge[]): CallFlowEdge[] {
  // Map keeps first-seen order, so edges follow the engine's order.
  const groups = new Map<string, CallEdge[]>();
  for (const call of calls) {
    const key = `${call.source}->${call.target}`;
    groups.set(key, [...(groups.get(key) ?? []), call]);
  }
  return [...groups].map(([id, group]) => {
    const data: CallFlowData = {
      orders: group.map((c) => c.order).sort((a, b) => a - b),
      conditional: group.every((c) => c.contexts.includes("conditional")),
      loop: group.some((c) => c.contexts.includes("loop")),
      awaited: group.some((c) => c.isAwaited),
      heuristic: group.every((c) => c.resolution === "heuristic"),
      backEdge: group.some((c) => c.isBackEdge),
    };
    const style = {
      ...(data.conditional && DASHED),
      ...(data.heuristic && FAINT),
      ...(data.backEdge && { stroke: BACK_EDGE_COLOR }),
    };
    return {
      id,
      source: group[0].source,
      target: group[0].target,
      ...(data.backEdge && {
        type: "back",
        markerEnd: { type: MarkerType.ArrowClosed, color: BACK_EDGE_COLOR },
      }),
      label: edgeLabel(data),
      data,
      ...(Object.keys(style).length > 0 && { style }),
    };
  });
}

function edgeLabel({ orders, loop, awaited, backEdge }: CallFlowData): string {
  return [orders.join(", "), loop && "⟳", awaited && "⏱", backEdge && "↺"].filter(Boolean).join(" ");
}
