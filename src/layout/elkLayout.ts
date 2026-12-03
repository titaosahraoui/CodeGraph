// ELK layered layout, left to right.

import type { Edge, Node } from "@xyflow/react";
import ELK, { type ElkNode } from "elkjs/lib/elk.bundled.js";
import type { CallFlowData } from "./viewModel";

const elk = new ELK();

/** Node size used for layout; FlowNode / StubNode render at these exact sizes. */
export const NODE_WIDTH = 200;
export const NODE_HEIGHT = 48;
export const STUB_WIDTH = 108;
export const STUB_HEIGHT = 34;

export const SUMMARY_WIDTH = 220;
export const SUMMARY_HEIGHT = 56;
/** File and folder nodes of the structural views. */
export const FILE_WIDTH = 210;
export const FILE_HEIGHT = 56;
/** Room above a group's members for its header. */
export const GROUP_HEADER = 32;

const NODE_DIMENSIONS: Record<string, { width: number; height: number }> = {
  code: { width: NODE_WIDTH, height: NODE_HEIGHT },
  stub: { width: STUB_WIDTH, height: STUB_HEIGHT },
  summary: { width: SUMMARY_WIDTH, height: SUMMARY_HEIGHT },
  file: { width: FILE_WIDTH, height: FILE_HEIGHT },
  folder: { width: FILE_WIDTH, height: FILE_HEIGHT },
  more: { width: STUB_WIDTH, height: STUB_HEIGHT },
};

const layoutOptions = {
  "elk.algorithm": "layered",
  "elk.direction": "RIGHT",
  "elk.layered.spacing.nodeNodeBetweenLayers": "80",
  "elk.spacing.nodeNode": "30",
  // Lay groups and their members out together, so edges crossing a group's border still read left to right.
  "elk.hierarchyHandling": "INCLUDE_CHILDREN",
};

const groupLayoutOptions = {
  "elk.padding": `[top=${GROUP_HEADER},left=16,bottom=16,right=16]`,
};

/**
 * Returns `nodes` positioned so execution reads left to right (excluding back-edges from layering).
 * Nodes with a `parentId` are laid out inside that parent as an ELK compound node; their positions
 * come back relative to it, and the parent gets the `width` and `height` that fit them.
 */
export async function layoutLeftToRight<N extends Node>(nodes: N[], edges: Edge[]): Promise<N[]> {
  const layoutEdges = edges.filter((e) => !(e.data as Partial<CallFlowData> | undefined)?.backEdge);
  const childrenOf = new Map<string | undefined, N[]>();
  for (const n of nodes) {
    const siblings = childrenOf.get(n.parentId);
    if (siblings) siblings.push(n);
    else childrenOf.set(n.parentId, [n]);
  }
  // A role (or file-view side) puts a top-level node in a fixed left-to-right column: ELK partitions.
  const columnOf = (n: N): number | undefined => {
    const column = (n.data as { column?: unknown } | undefined)?.column;
    return n.parentId === undefined && typeof column === "number" ? column : undefined;
  };
  const partitioned = nodes.some((n) => columnOf(n) !== undefined);
  const toElk = (n: N): ElkNode => {
    const column = columnOf(n);
    const partition: Record<string, string> =
      column === undefined ? {} : { "elk.partitioning.partition": String(column) };
    const children = childrenOf.get(n.id);
    if (children) {
      return { id: n.id, layoutOptions: { ...groupLayoutOptions, ...partition }, children: children.map(toElk) };
    }
    return { id: n.id, layoutOptions: partition, ...(NODE_DIMENSIONS[n.type ?? "code"] ?? NODE_DIMENSIONS.code) };
  };
  const laid = await elk.layout({
    id: "root",
    layoutOptions: partitioned ? { ...layoutOptions, "elk.partitioning.activate": "true" } : layoutOptions,
    children: (childrenOf.get(undefined) ?? []).map(toElk),
    edges: layoutEdges.map((e) => ({ id: e.id, sources: [e.source], targets: [e.target] })),
  });
  const boxes = new Map<string, ElkNode>();
  const collect = (n: ElkNode) => {
    boxes.set(n.id, n);
    n.children?.forEach(collect);
  };
  laid.children?.forEach(collect);
  return nodes.map((n) => {
    const box = boxes.get(n.id);
    if (!box) return n;
    const position = { x: box.x ?? 0, y: box.y ?? 0 };
    return childrenOf.has(n.id) ? { ...n, position, width: box.width, height: box.height } : { ...n, position };
  });
}
