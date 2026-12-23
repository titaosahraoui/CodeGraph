// Grouping: wrap flow nodes in file or container groups (ELK compound nodes).

import type { Edge, Node } from "@xyflow/react";
import { displayLabel, qualifiedLabel } from "../details/displayLabel";
import type { MapFlowNode } from "../map/mapElements";
import { EDGE_KIND_ORDER, FULL_HEURISTIC_OPACITY, IMPORT_EDGE_TOKENS } from "../theme/tokens";
import type { CodeNode, Directive, GraphData } from "../types/graph";
import type { Role } from "../types/structure";
import type { FileViewNode } from "./fileView";
import {
  BACK_EDGE_COLOR,
  CONTAINER_KINDS,
  endMarkerId,
  type CallFlowEdge,
  type CodeFlowNode,
  type WorkflowEdge,
  type WorkflowNode,
} from "./viewModel";

export type GroupMode = "none" | "file" | "container";

export interface GroupData extends Record<string, unknown> {
  groupId: string;
  label: string;
  /** Code nodes in the group. */
  memberCount: number;
  memberIds: readonly string[];
  /** File groups: the file, and what `locateNodes` knows about it. */
  path?: string;
  role?: Role;
  directive?: Directive;
  /** Holds no member of the cycle in focus. */
  dimmed?: boolean;
}

/** An expanded group: a box drawn around its members. */
export type GroupFlowNode = Node<GroupData, "group">;
/** A collapsed group: one node standing for all its members. */
export type SummaryFlowNode = Node<GroupData, "summary">;
export type GroupedNode = WorkflowNode | GroupFlowNode | SummaryFlowNode | MapFlowNode | FileViewNode;

/** The edges crossing a collapsed group's border, merged per source and target. */
export interface AggregatedData extends Record<string, unknown> {
  aggregated: true;
  sourceLabel: string;
  targetLabel: string;
  /** The edges this one stands for, of any kind. */
  merged: CallFlowEdge[];
  /** Call sites in all of them, and how many are matched by name only. */
  totalCount: number;
  heuristicCount: number;
  /** Every merged call site is a back-edge: kept out of ELK layering. */
  backEdge: boolean;
}
export type AggregatedFlowEdge = Edge<AggregatedData>;
export type GroupedEdge = WorkflowEdge | AggregatedFlowEdge;

/** What a group is: its id and title, and the node whose members it holds or the file it stands for. */
type GroupKey = Pick<GroupData, "label" | "path"> & { id: string; ownerId?: string };

/**
 * Wraps `elements` (from `toFlowElements`) in groups by `mode`. Groups come
 * before their members, as React Flow requires of parents. A group whose id is
 * in `collapsed` becomes one summary node: its members (and their "+N more"
 * stubs) disappear, edges inside it are dropped, and the edges crossing its
 * border merge into one edge per source and target, labelled with a
 * call-count badge ("×3") instead of step numbers.
 */
export function groupElements(
  elements: { nodes: WorkflowNode[]; edges: WorkflowEdge[] },
  graph: GraphData,
  mode: GroupMode,
  collapsed: ReadonlySet<string>,
): { nodes: GroupedNode[]; edges: GroupedEdge[] } {
  if (mode === "none") return elements;
  const cards = elements.nodes.filter((n): n is CodeFlowNode => n.type === "code");
  const keyOf = mode === "file" ? fileKey : containerKeys(cards, graph);
  const groups = new Map<string, GroupKey & { memberIds: string[] }>();
  const groupOf = new Map<string, GroupKey>();
  for (const { id, data } of cards) {
    const key = keyOf(data.node);
    if (!key) continue;
    const group = groups.get(key.id) ?? { ...key, memberIds: [] };
    groups.set(key.id, group);
    group.memberIds.push(id);
    groupOf.set(id, group);
  }
  // A "+N more" stub lives with the node it continues.
  const stubIds = new Set(elements.nodes.filter((n) => n.type === "stub").map((n) => n.id));
  for (const e of elements.edges) {
    const owner = groupOf.get(e.source);
    if (owner && stubIds.has(e.target)) groupOf.set(e.target, owner);
  }

  const groupNodes: (GroupFlowNode | SummaryFlowNode)[] = [...groups.values()].map(({ id, label, path, memberIds }) => ({
    id,
    type: collapsed.has(id) ? "summary" : "group",
    position: { x: 0, y: 0 },
    data: { groupId: id, label, memberCount: memberIds.length, memberIds, ...(path !== undefined && { path }) },
  }));
  const members: WorkflowNode[] = [];
  for (const n of elements.nodes) {
    const group = groupOf.get(n.id);
    if (!group) members.push(n);
    else if (!collapsed.has(group.id)) members.push(asMember(n, group));
  }

  /** Where an edge end is drawn: the node itself, or its collapsed group. */
  const endOf = (id: string) => {
    const group = groupOf.get(id);
    return group && collapsed.has(group.id) ? group.id : id;
  };
  const labelOf = new Map<string, string>(cards.map((n) => [n.id, qualifiedLabel(n.data.node)]));
  for (const group of groups.values()) labelOf.set(group.id, group.label);

  const edges: GroupedEdge[] = [];
  const crossings = new Map<string, CallFlowEdge[]>();
  for (const e of elements.edges) {
    const source = endOf(e.source);
    const target = endOf(e.target);
    if (source === e.source && target === e.target) {
      edges.push(e);
      continue;
    }
    if (source === target) continue;
    // Only call sites cross a border: a stub is always in the group of the node it continues.
    const crossing = e as CallFlowEdge;
    const id = `${source}->${target}`;
    const merged = crossings.get(id);
    if (merged) {
      merged.push(crossing);
      continue;
    }
    crossings.set(id, [crossing]);
    // Filled in below, once every crossing is known; pushed now to keep the engine's order.
    edges.push({ id, source, target });
  }
  return {
    nodes: [...groupNodes, ...members],
    edges: edges.map((e) => {
      const merged = crossings.get(e.id);
      return merged ? summaryEdge(e, merged, labelOf) : e;
    }),
  };
}

/** `node` drawn inside `group`, which already says part of what the card would. */
function asMember(node: WorkflowNode, group: GroupKey): WorkflowNode {
  if (node.type !== "code") return { ...node, parentId: group.id };
  const { node: code } = node.data;
  const data = {
    ...node.data,
    ...(group.path !== undefined && { inFileGroup: true }),
    ...(group.ownerId !== undefined && code.parentId === group.ownerId && { label: displayLabel(code) }),
  };
  return { ...node, parentId: group.id, data };
}

function summaryEdge(
  { id, source, target }: Pick<Edge, "id" | "source" | "target">,
  merged: CallFlowEdge[],
  labelOf: ReadonlyMap<string, string>,
): AggregatedFlowEdge {
  const totalCount = siteCount(merged);
  const heuristicCount = merged.reduce((sum, e) => sum + e.data!.heuristicCount, 0);
  const backEdge = merged.every((e) => e.data!.backEdge);
  return {
    id,
    source,
    target,
    ...(backEdge && { type: "back" }),
    label: backEdge ? `↺ ×${totalCount}` : `×${totalCount}`,
    markerEnd: backEdge ? endMarkerId("call", true) : "cg-end-filledTriangle-import-value",
    style: {
      stroke: backEdge ? BACK_EDGE_COLOR : "var(--import-value)",
      strokeWidth: IMPORT_EDGE_TOKENS.value.width,
      ...(heuristicCount === totalCount && { opacity: FULL_HEURISTIC_OPACITY }),
    },
    data: {
      aggregated: true,
      sourceLabel: labelOf.get(source) ?? source,
      targetLabel: labelOf.get(target) ?? target,
      merged,
      totalCount,
      heuristicCount,
      backEdge,
    },
  };
}

function siteCount(edges: CallFlowEdge[]): number {
  return edges.reduce((sum, e) => sum + e.data!.totalCount, 0);
}

export function isAggregated(data: unknown): data is AggregatedData {
  return typeof data === "object" && data !== null && "aggregated" in data;
}

/** Hover tooltip of a summary edge: its call sites by kind, and how many return up a cycle or are guesses. */
export function summaryTooltip(data: AggregatedData): string {
  const { sourceLabel, targetLabel, merged, totalCount, heuristicCount } = data;
  const byKind = EDGE_KIND_ORDER.map((kind) => ({
    kind,
    count: siteCount(merged.filter((e) => e.data!.edgeKind === kind)),
  }));
  const back = siteCount(merged.filter((e) => e.data!.backEdge));
  return [
    `${sourceLabel} → ${targetLabel}`,
    byKind
      .filter(({ count }) => count > 0)
      .map(({ kind, count }) => `${count} ${kind}`)
      .join(" · "),
    back > 0 && `${back}/${totalCount} back-edge`,
    heuristicCount > 0 && `${heuristicCount}/${totalCount} heuristic`,
  ]
    .filter(Boolean)
    .join("\n");
}

/** What double-clicking a group does, on its header or elsewhere in its box: open a file's view, or collapse it. */
export function groupDoubleClick(
  data: Record<string, unknown>,
  onHeader: boolean,
): { openFile: string } | "toggle" | null {
  const { side, path, memberIds } = data;
  const isWorkflowGroup = memberIds !== undefined;
  const opens = side ? side !== "centre" : isWorkflowGroup && onHeader;
  if (opens && typeof path === "string") return { openFile: path };
  return side ? null : "toggle";
}

/** The collapsed group `nodeId` is hidden in, if any. */
export function collapsedGroupOf(nodes: readonly GroupedNode[], nodeId: string): string | undefined {
  return nodes.find((n) => n.type === "summary" && n.data.memberIds.includes(nodeId))?.id;
}

/** Above this many nodes the full graph opens collapsed by file. */
export const FULL_GRAPH_COLLAPSE_THRESHOLD = 1500;

/** How the full graph is grouped: collapsed by file when it is too big to read. */
export function fullGraphGrouping(graph: GraphData): { mode: GroupMode; collapsed: ReadonlySet<string> } {
  if (graph.nodes.length <= FULL_GRAPH_COLLAPSE_THRESHOLD) return { mode: "none", collapsed: new Set() };
  return { mode: "file", collapsed: new Set(graph.nodes.map((n) => fileKey(n).id)) };
}

function fileKey({ filePath }: CodeNode): GroupKey {
  return { id: `group:file:${filePath}`, label: filePath, path: filePath };
}

/**
 * Finds the container each card is drawn in: the nearest one around it, or the container itself once a
 * card is nested in it. A container alone in its box stays a plain card. `graph` has the containers the
 * trace does not reach, which are no cards.
 */
function containerKeys(cards: CodeFlowNode[], graph: GraphData): (node: CodeNode) => GroupKey | undefined {
  const codeById = new Map(graph.nodes.map((n) => [n.id, n]));
  const around = new Map(cards.map(({ data: { node } }) => [node.id, enclosingContainer(node, codeById)]));
  const withMembers = new Set([...around.values()].map((container) => container?.id));
  const drawnIn = (node: CodeNode) => (withMembers.has(node.id) ? node : around.get(node.id));
  const boxed = new Set<string>();
  for (const { data } of cards) {
    const container = drawnIn(data.node);
    if (container && container !== data.node) boxed.add(container.id);
  }
  return (node) => {
    const container = drawnIn(node);
    if (!container || !boxed.has(container.id)) return undefined;
    return { id: `group:container:${container.id}`, label: qualifiedLabel(container), ownerId: container.id };
  };
}

function enclosingContainer(node: CodeNode, codeById: ReadonlyMap<string, CodeNode>): CodeNode | undefined {
  const seen = new Set([node.id]);
  let current = node.parentId === undefined ? undefined : codeById.get(node.parentId);
  while (current && !seen.has(current.id)) {
    if (isContainer(current)) return current;
    seen.add(current.id);
    current = current.parentId === undefined ? undefined : codeById.get(current.parentId);
  }
  return undefined;
}

/** Whether what is nested in `node` belongs to it as its members. A `value` with anything nested is an object literal. */
function isContainer({ kind, archetype }: CodeNode): boolean {
  return CONTAINER_KINDS.has(kind) || kind === "value" || archetype === "component" || archetype === "hook";
}
