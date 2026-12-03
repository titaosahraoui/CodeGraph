// View-model transform: engine graph data → React Flow nodes and edges.

import { MarkerType, type Edge, type Node } from "@xyflow/react";
import type { CallEdge, CodeNode, GraphData, NodeKind } from "../types/graph";

export type CodeFlowNode = Node<{ node: CodeNode; focused?: boolean; dimmed?: boolean }, "code">;
export type StubFlowNode = Node<{ hiddenCount: number; label: string; dimmed?: boolean }, "stub">;
export type WorkflowNode = CodeFlowNode | StubFlowNode;

/** What a drawn edge stands for: one or more call sites from source to target. */
export interface CallFlowData extends Record<string, unknown> {
  /** Step numbers of the merged call sites, ascending. */
  orders: number[];
  /** Every call site may not run, so the call itself may not happen. */
  conditional: boolean;
  /** Every call site is a dynamic dispatch (trait object, virtual call). */
  dispatch: boolean;
  /** Every call site renders a component (a JSX element). */
  render: boolean;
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
export type StubFlowEdge = Edge<Record<string, never>>;
export type WorkflowEdge = CallFlowEdge | StubFlowEdge;

const DASHED = { strokeDasharray: "6 4" };
/** Dynamic dispatch: dotted, unlike direct (solid) and conditional (dashed) calls. */
const DOTTED = { strokeDasharray: "1 4", strokeLinecap: "round" as const };
/** A conditional dynamic dispatch: dash-dot, both at once. */
const DASH_DOTTED = { strokeDasharray: "6 3 1 3", strokeLinecap: "round" as const };
/** Heuristic edges are guesses by name: drawn fainter than confirmed ones. */
const FAINT = { opacity: 0.55 };
/** Readable on both the dark and the light background (`--back-edge` in App.css). */
export const BACK_EDGE_COLOR = "#d9822b";
/** Render edges (component trees), readable on both backgrounds; the dash patterns still apply. */
export const RENDER_EDGE_COLOR = "#8e6cd8";
/** Node kinds that hold methods: the classes of class grouping. */
export const CONTAINER_KINDS = new Set<NodeKind>(["struct", "trait", "class", "interface"]);

/**
 * Unpositioned flow elements; `layoutLeftToRight` assigns positions.
 * Parallel call sites between the same pair become one edge labelled with
 * all their step numbers ("1, 4, 7"). Truncated callers get "+N more" stub nodes.
 * Unconnected container nodes (struct/trait/class/interface) are hidden unless
 * they are the workflow root; under class grouping their group box stands for them.
 */
export function toFlowElements(
  graph: GraphData,
  rootId?: string,
): { nodes: WorkflowNode[]; edges: WorkflowEdge[] } {
  const connectedIds = new Set<string>();
  for (const call of graph.edges) {
    connectedIds.add(call.source);
    connectedIds.add(call.target);
  }
  for (const t of graph.truncated ?? []) {
    if (t.hiddenCount > 0) connectedIds.add(t.nodeId);
  }
  const soleNode = graph.nodes.length === 1;
  const codeNodes: CodeFlowNode[] = graph.nodes
    .filter((node) => !CONTAINER_KINDS.has(node.kind) || node.id === rootId || soleNode || connectedIds.has(node.id))
    .map((node) => ({
      id: node.id,
      type: "code",
      position: { x: 0, y: 0 },
      data: { node },
    }));
  const visibleIds = new Set(codeNodes.map((n) => n.id));
  const { stubNodes, stubEdges } = buildTruncatedStubs(graph.truncated ?? [], visibleIds);
  return {
    nodes: [...codeNodes, ...stubNodes],
    edges: [...mergeParallelEdges(graph.edges), ...stubEdges],
  };
}

function buildTruncatedStubs(
  truncated: NonNullable<GraphData["truncated"]>,
  visibleIds: Set<string>,
): { stubNodes: StubFlowNode[]; stubEdges: StubFlowEdge[] } {
  const stubNodes: StubFlowNode[] = [];
  const stubEdges: StubFlowEdge[] = [];
  const seen = new Set<string>();
  for (const { nodeId, hiddenCount } of truncated) {
    if (hiddenCount <= 0 || !visibleIds.has(nodeId) || seen.has(nodeId)) continue;
    seen.add(nodeId);
    const id = `stub:${nodeId}`;
    stubNodes.push({
      id,
      type: "stub",
      position: { x: 0, y: 0 },
      data: { hiddenCount, label: `+${hiddenCount} more` },
    });
    stubEdges.push({
      id: `${nodeId}->${id}`,
      source: nodeId,
      target: id,
      style: { ...DASHED, ...FAINT },
    });
  }
  return { stubNodes, stubEdges };
}

export function mergeParallelEdges(calls: CallEdge[]): CallFlowEdge[] {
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
      dispatch: group.every((c) => c.edgeKind === "dispatch"),
      render: group.every((c) => c.edgeKind === "render"),
      loop: group.some((c) => c.contexts.includes("loop")),
      awaited: group.some((c) => c.isAwaited),
      heuristic: group.every((c) => c.resolution === "heuristic"),
      backEdge: group.some((c) => c.isBackEdge),
    };
    const style = {
      ...strokePattern(data),
      ...(data.heuristic && FAINT),
      ...(data.render && { stroke: RENDER_EDGE_COLOR }),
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

function strokePattern({ conditional, dispatch }: CallFlowData) {
  if (conditional && dispatch) return DASH_DOTTED;
  if (dispatch) return DOTTED;
  if (conditional) return DASHED;
  return {};
}

function edgeLabel({ orders, loop, awaited, backEdge }: CallFlowData): string {
  return [orders.join(", "), loop && "⟳", awaited && "⏱", backEdge && "↺"].filter(Boolean).join(" ");
}
