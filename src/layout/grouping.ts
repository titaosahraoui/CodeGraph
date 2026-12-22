// Grouping: wrap flow nodes in file or class groups (ELK compound nodes).

import { MarkerType, type Edge, type Node } from "@xyflow/react";
import type { MapFlowNode } from "../map/mapElements";
import type { CodeNode, GraphData } from "../types/graph";
import type { FileViewNode } from "./fileView";
import { BACK_EDGE_COLOR, CONTAINER_KINDS, type CallFlowData, type WorkflowEdge, type WorkflowNode } from "./viewModel";

export type GroupMode = "none" | "file" | "class";

export interface GroupData extends Record<string, unknown> {
  groupId: string;
  label: string;
  /** Code nodes in the group. */
  memberCount: number;
}

/** An expanded group: a box drawn around its members. */
export type GroupFlowNode = Node<GroupData, "group">;
/** A collapsed group: one node standing for all its members. */
export type SummaryFlowNode = Node<GroupData, "summary">;
export type GroupedNode = WorkflowNode | GroupFlowNode | SummaryFlowNode | MapFlowNode | FileViewNode;

/** Call sites crossing a collapsed group's border, merged per neighbour. */
export interface AggregatedData extends Record<string, unknown> {
  aggregated: true;
  callCount: number;
  /** Every merged call site is a back-edge: kept out of ELK layering. */
  backEdge: boolean;
}
export type AggregatedFlowEdge = Edge<AggregatedData>;
export type GroupedEdge = WorkflowEdge | AggregatedFlowEdge;

interface Group {
  id: string;
  label: string;
  memberCount: number;
}

/**
 * Wraps `elements` (from `toFlowElements`) in groups by `mode`. Groups come
 * before their members, as React Flow requires of parents. A group whose id is
 * in `collapsed` becomes one summary node: its members (and their "+N more"
 * stubs) disappear, edges inside it are dropped, and the edges crossing its
 * border merge into one edge per neighbour and direction, labelled with a
 * call-count badge ("×3") instead of step numbers.
 */
export function groupElements(
  elements: { nodes: WorkflowNode[]; edges: WorkflowEdge[] },
  graph: GraphData,
  mode: GroupMode,
  collapsed: ReadonlySet<string>,
): { nodes: GroupedNode[]; edges: GroupedEdge[] } {
  if (mode === "none") return elements;
  const codeById = new Map(graph.nodes.map((n) => [n.id, n]));
  const groupOf = new Map<string, Group>();
  const groups = new Map<string, Group>();
  for (const node of elements.nodes) {
    if (node.type !== "code") continue;
    const key = groupKey(node.data.node, mode, codeById);
    if (!key) continue;
    let group = groups.get(key.id);
    if (!group) {
      group = { ...key, memberCount: 0 };
      groups.set(key.id, group);
    }
    group.memberCount++;
    groupOf.set(node.id, group);
  }
  // A "+N more" stub lives with the node it continues.
  const stubIds = new Set(elements.nodes.filter((n) => n.type === "stub").map((n) => n.id));
  for (const e of elements.edges) {
    const owner = groupOf.get(e.source);
    if (owner && stubIds.has(e.target)) groupOf.set(e.target, owner);
  }

  const groupNodes: (GroupFlowNode | SummaryFlowNode)[] = [...groups.values()].map((g) => ({
    id: g.id,
    type: collapsed.has(g.id) ? "summary" : "group",
    position: { x: 0, y: 0 },
    data: { groupId: g.id, label: g.label, memberCount: g.memberCount },
  }));
  const members: WorkflowNode[] = [];
  for (const n of elements.nodes) {
    const group = groupOf.get(n.id);
    if (!group) members.push(n);
    else if (!collapsed.has(group.id)) members.push({ ...n, parentId: group.id });
  }

  /** Where an edge end is drawn: the node itself, or its collapsed group. */
  const endOf = (id: string) => {
    const group = groupOf.get(id);
    return group && collapsed.has(group.id) ? group.id : id;
  };
  const edges: GroupedEdge[] = [];
  const aggregated = new Map<string, AggregatedFlowEdge>();
  for (const e of elements.edges) {
    const source = endOf(e.source);
    const target = endOf(e.target);
    if (source === e.source && target === e.target) {
      edges.push(e);
      continue;
    }
    if (source === target) continue;
    const id = `${source}->${target}`;
    const call = e.data as Partial<CallFlowData> | undefined;
    const calls = call?.orders?.length ?? 0;
    const backEdge = call?.backEdge ?? false;
    const existing = aggregated.get(id);
    if (existing) {
      existing.data!.callCount += calls;
      existing.data!.backEdge &&= backEdge;
      continue;
    }
    const merged: AggregatedFlowEdge = { id, source, target, data: { aggregated: true, callCount: calls, backEdge } };
    aggregated.set(id, merged);
    edges.push(merged);
  }
  for (const merged of aggregated.values()) {
    const count = `×${merged.data!.callCount}`;
    if (merged.data!.backEdge) Object.assign(merged, RETURN_ARC, { label: `${RETURN_ARC.label} ${count}` });
    else merged.label = count;
  }
  return { nodes: [...groupNodes, ...members], edges };
}

/** How an all-back-edge aggregated edge is drawn: like a back-edge, minus order labels (its count badge follows "↺"). */
const RETURN_ARC = {
  type: "back",
  label: "↺",
  markerEnd: { type: MarkerType.ArrowClosed, color: BACK_EDGE_COLOR },
  style: { stroke: BACK_EDGE_COLOR },
} as const;

/** The id of the group `nodeId` is drawn in under `mode`, if any. */
export function groupIdOf(graph: GraphData, nodeId: string, mode: GroupMode): string | undefined {
  if (mode === "none") return undefined;
  const codeById = new Map(graph.nodes.map((n) => [n.id, n]));
  const node = codeById.get(nodeId);
  return node && groupKey(node, mode, codeById)?.id;
}

/** Above this many nodes the full graph opens collapsed by file. */
export const FULL_GRAPH_COLLAPSE_THRESHOLD = 1500;

/** How the full graph first opens: collapsed by file when it is too big to read. */
export function fullGraphGrouping(graph: GraphData): { mode: GroupMode; collapsed: ReadonlySet<string> } {
  if (graph.nodes.length <= FULL_GRAPH_COLLAPSE_THRESHOLD) return { mode: "none", collapsed: new Set() };
  return { mode: "file", collapsed: new Set(graph.nodes.map((n) => fileGroupId(n.filePath))) };
}

function fileGroupId(filePath: string): string {
  return `group:file:${filePath}`;
}

function groupKey(
  node: CodeNode,
  mode: GroupMode,
  codeById: Map<string, CodeNode>,
): { id: string; label: string } | undefined {
  if (mode === "file") return { id: fileGroupId(node.filePath), label: node.filePath };
  const owner = owningClass(node, codeById);
  return owner && { id: `group:class:${owner.id}`, label: owner.label };
}

/** The class itself, or the nearest class among `node`'s ancestors. */
function owningClass(node: CodeNode, codeById: Map<string, CodeNode>): CodeNode | undefined {
  const seen = new Set<string>();
  let current: CodeNode | undefined = node;
  while (current && !seen.has(current.id)) {
    if (CONTAINER_KINDS.has(current.kind)) return current;
    seen.add(current.id);
    current = current.parentId ? codeById.get(current.parentId) : undefined;
  }
  return undefined;
}
