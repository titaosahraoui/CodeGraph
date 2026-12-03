// ELK layered layout, left to right.

import type { Edge, Node } from "@xyflow/react";
import ELK from "elkjs/lib/elk.bundled.js";
import type { CallFlowData } from "./viewModel";

const elk = new ELK();

/** Node size used for layout; FlowNode renders at exactly this size. */
export const NODE_WIDTH = 200;
export const NODE_HEIGHT = 48;

const layoutOptions = {
  "elk.algorithm": "layered",
  "elk.direction": "RIGHT",
  "elk.layered.spacing.nodeNodeBetweenLayers": "80",
  "elk.spacing.nodeNode": "30",
};

/** Returns `nodes` positioned so execution reads left to right (excluding back-edges from layering). */
export async function layoutLeftToRight<N extends Node>(nodes: N[], edges: Edge[]): Promise<N[]> {
  const layoutEdges = edges.filter((e) => !(e.data as Partial<CallFlowData> | undefined)?.backEdge);
  const laid = await elk.layout({
    id: "root",
    layoutOptions,
    children: nodes.map((n) => ({ id: n.id, width: NODE_WIDTH, height: NODE_HEIGHT })),
    edges: layoutEdges.map((e) => ({ id: e.id, sources: [e.source], targets: [e.target] })),
  });
  const positions = new Map((laid.children ?? []).map((c) => [c.id, { x: c.x ?? 0, y: c.y ?? 0 }]));
  return nodes.map((n) => ({ ...n, position: positions.get(n.id) ?? n.position }));
}
