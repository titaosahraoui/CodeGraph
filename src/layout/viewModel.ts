// View-model transform: engine graph data → React Flow nodes and edges.

import type { Edge, Node } from "@xyflow/react";
import { qualifiedLabel } from "../details/displayLabel";
import {
  CONDITIONAL_DASH,
  CONDITIONAL_DISPATCH_DASH,
  EDGE_KIND_TOKENS,
  FULL_HEURISTIC_OPACITY,
  edgeKindColorVar,
} from "../theme/tokens";
import type { CallEdge, CodeNode, Directive, EdgeKind, GraphData, NodeKind } from "../types/graph";

export interface CodeFlowNodeData extends Record<string, unknown> {
  node: CodeNode;
  focused?: boolean;
  dimmed?: boolean;
  /** Shortest unique trailing path of each file. */
  pathSuffixes?: ReadonlyMap<string, string>;
  /** Hide file path in Band 2 when the enclosing group already names the file. */
  inFileGroup?: boolean;
  /** Shown instead of the node's own display label. */
  label?: string;
  /** The runtime boundary to mark on the card (ADR 0009). */
  directive?: Directive;
  /** Connectable on both sides, for layouts where an edge can leave leftwards or loop back. */
  sideHandles?: boolean;
  /** The edge that brought a declaration out of the side rail. */
  promotedBy?: string;
  /** Render as a 10px container frame (e.g., object-literal value or nested component/hook). */
  isContainer?: boolean;
  /** Tag like `1 of 3` on other symbols sharing the selected symbol's name in a File view (spec §8.3). */
  sameNameTag?: string;
}

export type CodeFlowNode = Node<CodeFlowNodeData, "code">;
export type StubFlowNode = Node<{ hiddenCount: number; label: string; dimmed?: boolean }, "stub">;
export type WorkflowNode = CodeFlowNode | StubFlowNode;

/** What a drawn edge stands for: one or more call sites with the same `(source, target, edgeKind)`. */
export interface CallFlowData extends Record<string, unknown> {
  edgeKind: EdgeKind;
  /** Step numbers of the merged call sites, ascending. */
  orders: number[];
  /** Every call site may not run (`false` for `wire` and `typeRef`). */
  conditional: boolean;
  /** True when `edgeKind === "dispatch"`. */
  dispatch: boolean;
  /** True when `edgeKind === "render"`. */
  render: boolean;
  /** Some call site runs in a loop (`false` for `wire` and `typeRef`). */
  loop: boolean;
  /** Some call site is awaited (`false` for `wire` and `typeRef`). */
  awaited: boolean;
  /** Some call site was resolved heuristically (not confirmed by a language server). */
  heuristic: boolean;
  /** Number of heuristic call sites in this merged edge. */
  heuristicCount: number;
  /** Total number of call sites in this merged edge. */
  totalCount: number;
  /** Deduplicated sorted `detail` strings from the merged sites. */
  details: string[];
  /** Some call site is a DFS back-edge returning up a cycle. */
  backEdge: boolean;
}

export type CallFlowEdge = Edge<CallFlowData>;
export type StubFlowEdge = Edge<Record<string, never>>;
export type WorkflowEdge = CallFlowEdge | StubFlowEdge;

const DASHED = { strokeDasharray: CONDITIONAL_DASH };
const FAINT = { opacity: FULL_HEURISTIC_OPACITY };

/** CSS variable referencing theme-paired orange-coral back-edge color (ADR 0007). */
export const BACK_EDGE_COLOR = "var(--back-edge)";
/** CSS variable referencing theme-paired render edge color (ADR 0007). */
export const RENDER_EDGE_COLOR = "var(--edge-render)";
/** Node kinds that hold methods. */
export const CONTAINER_KINDS = new Set<NodeKind>(["struct", "trait", "class", "interface"]);

export interface MergeParallelEdgesOptions {
  /** `"workflow"` shows step numbers; `"file"` shows `×N` multiplicity (when N ≥ 2) only. */
  mode?: "workflow" | "file";
}

/** Ids of the `<marker>`s `GraphCanvas` defines. Ids, not `url(#…)`: React Flow adds that itself. */
export function startMarkerId(edgeKind: EdgeKind, backEdge: boolean): string | undefined {
  const marker = EDGE_KIND_TOKENS[edgeKind].startMarker;
  if (marker === "none") return undefined;
  return `cg-start-${marker}-${backEdge ? "back" : edgeKind}`;
}

export function endMarkerId(edgeKind: EdgeKind, backEdge: boolean): string {
  const marker = EDGE_KIND_TOKENS[edgeKind].endMarker;
  return `cg-end-${marker}-${backEdge ? "back" : edgeKind}`;
}

/** True when a merged edge has both heuristic and confirmed call sites. */
export function isPartialHeuristic(data: Pick<CallFlowData, "heuristicCount" | "totalCount">): boolean {
  return data.heuristicCount > 0 && data.heuristicCount < data.totalCount;
}

/** Hover tooltip for a merged behavioural edge (ADR 0007). */
export function edgeTooltip(source: string, target: string, data: CallFlowData): string {
  const lines = [`${source} → ${target} · ${data.edgeKind}`];
  if (data.details.length > 0) {
    lines.push(`details: ${data.details.join(", ")}`);
  }
  const flags = [
    data.conditional && "conditional",
    data.loop && "loop",
    data.awaited && "awaited",
    data.backEdge && "backEdge",
  ].filter(Boolean);
  if (flags.length > 0) {
    lines.push(flags.join(", "));
  }
  if (data.heuristicCount > 0) {
    lines.push(`${data.heuristicCount}/${data.totalCount} heuristic`);
  }
  return lines.join("\n");
}

/** The nodes an edge or a "+N more" stub touches. */
function connectedIds(graph: GraphData): ReadonlySet<string> {
  const ids = new Set<string>();
  for (const call of graph.edges) {
    ids.add(call.source);
    ids.add(call.target);
  }
  for (const t of graph.truncated ?? []) {
    if (t.hiddenCount > 0) ids.add(t.nodeId);
  }
  return ids;
}

/**
 * The workflow from `rootId` without the ancestors the engine adds to group by: those the trace itself
 * does not reach. The full graph (no root) stays whole.
 */
export function traceGraph(graph: GraphData, rootId: string | undefined): GraphData {
  if (rootId === undefined) return graph;
  const connected = connectedIds(graph);
  return { ...graph, nodes: graph.nodes.filter((n) => n.id === rootId || connected.has(n.id)) };
}

/**
 * Unpositioned flow elements; `layoutLeftToRight` assigns positions.
 * Parallel sites sharing `(source, target, edgeKind)` merge into one edge.
 * Truncated callers get "+N more" stub nodes.
 * Ancestors a workflow does not reach are hidden, as are the full graph's unconnected container nodes
 * (struct/trait/class/interface); under container grouping their group box stands for them.
 */
export function toFlowElements(
  graph: GraphData,
  rootId?: string,
): { nodes: WorkflowNode[]; edges: WorkflowEdge[] } {
  let shown = traceGraph(graph, rootId).nodes.filter((n) => !n.rust?.row);
  if (rootId === undefined && shown.length > 1) {
    const connected = connectedIds(graph);
    shown = shown.filter((n) => !CONTAINER_KINDS.has(n.kind) || connected.has(n.id));
  }
  const codeNodes: CodeFlowNode[] = shown.map((node) => ({
    id: node.id,
    type: "code",
    position: { x: 0, y: 0 },
    data: { node, label: qualifiedLabel(node) },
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

export function mergeParallelEdges(
  calls: CallEdge[],
  options: MergeParallelEdgesOptions = {},
): CallFlowEdge[] {
  const mode = options.mode ?? "workflow";
  // Map keeps first-seen order, so edges follow the engine's order.
  const groups = new Map<string, CallEdge[]>();
  for (const call of calls) {
    const key = `${call.source}->${call.target}#${call.edgeKind}`;
    const group = groups.get(key);
    if (group) group.push(call);
    else groups.set(key, [call]);
  }
  return [...groups].map(([id, group]) => {
    const edgeKind = group[0].edgeKind;
    const allowContext = edgeKind !== "wire" && edgeKind !== "typeRef";
    const heuristicCount = group.filter((c) => c.resolution === "heuristic").length;
    const totalCount = group.length;
    const details = [...new Set(group.map((c) => c.detail).filter((d): d is string => Boolean(d)))].sort();
    const data: CallFlowData = {
      edgeKind,
      orders: group.map((c) => c.order).sort((a, b) => a - b),
      conditional: allowContext && group.every((c) => c.contexts.includes("conditional")),
      dispatch: edgeKind === "dispatch",
      render: edgeKind === "render",
      loop: allowContext && group.some((c) => c.contexts.includes("loop")),
      awaited: allowContext && group.some((c) => c.isAwaited),
      heuristic: heuristicCount > 0,
      heuristicCount,
      totalCount,
      details,
      backEdge: group.some((c) => c.isBackEdge),
    };
    const token = EDGE_KIND_TOKENS[edgeKind];
    const stroke = data.backEdge ? BACK_EDGE_COLOR : edgeKindColorVar(edgeKind);
    const dash = strokePattern(data);
    const opacity = heuristicCount === totalCount ? FULL_HEURISTIC_OPACITY : token.opacity;
    const style = {
      stroke,
      strokeWidth: token.width,
      ...(dash && { strokeDasharray: dash }),
      ...(token.roundCap && { strokeLinecap: "round" as const }),
      ...(opacity !== undefined && { opacity }),
    };
    const markerStart = startMarkerId(edgeKind, data.backEdge);
    const markerEnd = endMarkerId(edgeKind, data.backEdge);
    return {
      id,
      source: group[0].source,
      target: group[0].target,
      ...(data.backEdge && { type: "back" }),
      ...(markerStart && { markerStart }),
      markerEnd,
      label: edgeLabel(data, mode),
      data,
      style,
    };
  });
}

function strokePattern({ edgeKind, conditional }: CallFlowData): string | undefined {
  if (edgeKind === "dispatch") {
    return conditional ? CONDITIONAL_DISPATCH_DASH : EDGE_KIND_TOKENS.dispatch.dash;
  }
  if (conditional && edgeKind !== "wire" && edgeKind !== "typeRef") {
    return CONDITIONAL_DASH;
  }
  return EDGE_KIND_TOKENS[edgeKind].dash;
}

function edgeLabel(
  { orders, totalCount, loop, awaited, backEdge }: CallFlowData,
  mode: "workflow" | "file",
): string {
  const lead = mode === "file" ? (totalCount >= 2 ? `×${totalCount}` : undefined) : orders.join(", ");
  return [lead, loop && "⟳", awaited && "⏱", backEdge && "↺"].filter(Boolean).join(" ");
}
