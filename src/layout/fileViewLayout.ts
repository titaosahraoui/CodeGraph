// Layout of a file view: the files using it, the file, the files it calls (ADR 0007).

import type { Edge, Node } from "@xyflow/react";
import type { ElkNode } from "elkjs/lib/elk.bundled.js";
import { NODE_DIMENSIONS, NODE_WIDTH, elk } from "./elkLayout";
import type { CallFlowData } from "./viewModel";

/** Room above a file-view compartment's symbols for its title. */
export const COMPARTMENT_HEADER = 30;
/** The three card bands at the top of a frame around nested symbols, and the room below its header. */
export const CONTAINER_HEADER = 60;
export const CONTAINER_GAP = 10;
/** A container's Hooks & state strip: its title, then each row; and its Returns line. */
export const HOOKS_HEADER = 24;
export const HOOK_ROW = 20;
export const RETURNS_ROW = 22;

/** Extra handles of nodes with `sideHandles`, for edges that do not run left to right. */
export const IN_RIGHT = "in-right";
export const OUT_LEFT = "out-left";
export const OUT_INNER = "out-inner";

const HEADING_HEIGHT = 24;
/** Space inside a frame, around what it holds. */
const PADDING = 16;
/** Space left of nested symbols, where the edges to them run down from their frame's header. */
const NEST_INDENT = 32;
/** Space between stacked frames. */
const STACK_GAP = 16;
/** Space right of the compartments, where edges between them loop. */
const GUTTER = 48;
/** Space between the file and its neighbours, for edges and their labels. */
const COLUMN_GAP = 150;
/** A group or compartment with nothing in it. */
const EMPTY_SIZE = { width: NODE_WIDTH, height: 40 };

interface Size {
  width: number;
  height: number;
}
interface Placed extends Size {
  at: Map<string, { x: number; y: number }>;
}
interface Box extends Size {
  x: number;
  y: number;
}

/** The node `id` names, then what it is nested in, outwards. */
function ancestry(id: string, byId: ReadonlyMap<string, Node>): Node[] {
  const node = byId.get(id);
  if (!node) return [];
  return node.parentId ? [node, ...ancestry(node.parentId, byId)] : [node];
}

/**
 * Positions a file view (`fileViewModel`): the files using it, the file, the files it calls. Compartments
 * are stacked in the order given, so the file reads the same way whatever its edges; ELK only arranges
 * the symbols within one frame. Edges come back routed by where their ends landed.
 */
export async function layoutFileView<N extends Node>(
  nodes: N[],
  edges: Edge[],
): Promise<{ nodes: N[]; edges: Edge[] }> {
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const childrenOf = new Map<string, N[]>();
  for (const n of nodes) {
    if (n.parentId) childrenOf.set(n.parentId, [...(childrenOf.get(n.parentId) ?? []), n]);
  }
  const sizes = new Map<string, Size>();
  const positions = new Map<string, { x: number; y: number }>();

  /** Sizes `node` around its laid-out children; children get positions relative to it. */
  const fit = async (node: N): Promise<void> => {
    const { headerHeight, side } = node.data as { headerHeight?: number; side?: string };
    if (headerHeight === undefined) {
      sizes.set(node.id, NODE_DIMENSIONS[node.type ?? "code"] ?? NODE_DIMENSIONS.code);
      return;
    }
    const children = childrenOf.get(node.id) ?? [];
    await Promise.all(children.map(fit));
    const stacksFrames = children[0]?.type === "compartment";
    let content: Placed;
    if (children.length === 0) {
      content = { ...(node.type === "compartment" ? { width: NODE_WIDTH, height: 0 } : EMPTY_SIZE), at: new Map() };
    } else if (stacksFrames || side === "left" || side === "right") {
      content = stack(children, sizes);
    } else {
      const { touched, between } = liftEdges(edges, node.id, byId);
      const linked = children.filter((n) => touched.has(n.id));
      const idle = children.filter((n) => !touched.has(n.id));
      const rows = await Promise.all(connectedSets(linked, between).map((set) => flow(set, between, sizes)));
      content = [...rows, pack(idle, sizes, node.type === "container" ? 0.6 : 1.6)].reduce(below);
    }
    const indent = node.type === "container" ? NEST_INDENT : PADDING;
    for (const [id, { x, y }] of content.at) positions.set(id, { x: x + indent, y: y + headerHeight });
    sizes.set(node.id, {
      width: content.width + indent + (stacksFrames ? GUTTER : PADDING),
      height: headerHeight + content.height + (content.height > 0 ? PADDING : 0),
    });
  };

  const top = nodes.filter((n) => !n.parentId);
  await Promise.all(top.map(fit));
  const column = (side: string) => top.filter((n) => n.type !== "heading" && (n.data as { side?: string }).side === side);
  const width = (members: N[]) => Math.max(0, ...members.map((n) => sizes.get(n.id)!.width));

  const [centre] = column("centre");
  const left = column("left");
  const right = column("right");
  const headings = top.filter((n) => n.type === "heading");
  // The file stays at the origin, so columns that come and go do not move it.
  positions.set(centre.id, { x: 0, y: 0 });
  /** Where a placed node is on the canvas: positions are relative to the parent. */
  const boxOf = (id: string): Box => {
    const chain = ancestry(id, byId).map((n) => positions.get(n.id)!);
    const sum = (axis: "x" | "y") => chain.reduce((total, p) => total + p[axis], 0);
    return { x: sum("x"), y: sum("y"), ...sizes.get(id)! };
  };

  for (const [side, members, x] of [
    ["left", left, -COLUMN_GAP - width(left)],
    ["right", right, sizes.get(centre.id)!.width + COLUMN_GAP],
  ] as const) {
    if (members.length === 0) continue;
    const ys = spread(
      members.map(({ id }) => ({ id, ...sizes.get(id)!, near: linkedHeights(id, edges, byId, boxOf) })),
    );
    for (const [id, y] of ys) positions.set(id, { x, y });
    for (const { id } of headings.filter((n) => (n.data as { side?: string }).side === side)) {
      positions.set(id, { x, y: Math.min(...ys.values()) - HEADING_HEIGHT - 8 });
      sizes.set(id, { width: width(members), height: HEADING_HEIGHT });
    }
  }

  return {
    nodes: nodes.map((n) => ({ ...n, position: positions.get(n.id)!, ...sizes.get(n.id)! })),
    edges: edges.map((e) => routeEdge(e, boxOf(e.source), boxOf(e.target), byId)),
  };
}

/** One above the other, all as wide as the widest. */
function stack(members: Node[], sizes: Map<string, Size>): Placed {
  const width = Math.max(...members.map((n) => sizes.get(n.id)!.width));
  const at: Placed["at"] = new Map();
  let y = 0;
  for (const { id } of members) {
    const { height } = sizes.get(id)!;
    at.set(id, { x: 0, y });
    sizes.set(id, { width, height });
    y += height + STACK_GAP;
  }
  return { width, height: y - STACK_GAP, at };
}

/**
 * `members` split into sets `edges` join, in order of their first member. Each gets rows of its own: side
 * by side, an edge from another frame to one set would run behind the other and look like the other's.
 */
function connectedSets(members: Node[], edges: [string, string][]): Node[][] {
  const setOf = new Map(members.map((n) => [n.id, [n]]));
  for (const [source, target] of edges) {
    const [a, b] = [setOf.get(source)!, setOf.get(target)!];
    if (a === b) continue;
    a.push(...b);
    for (const n of b) setOf.set(n.id, a);
  }
  const order = new Map(members.map((n, i) => [n.id, i]));
  return [...new Set(setOf.values())].map((set) => set.sort((a, b) => order.get(a.id)! - order.get(b.id)!));
}

/** Callers left of their callees. */
async function flow(members: Node[], edges: [string, string][], sizes: Map<string, Size>): Promise<Placed> {
  const ids = new Set(members.map((n) => n.id));
  const laid: ElkNode = await elk.layout({
    id: "root",
    layoutOptions: {
      "elk.algorithm": "layered",
      "elk.direction": "RIGHT",
      "elk.padding": "[top=0,left=0,bottom=0,right=0]",
      "elk.layered.spacing.nodeNodeBetweenLayers": "72",
      "elk.spacing.nodeNode": "16",
      "elk.layered.considerModelOrder.strategy": "NODES_AND_EDGES",
    },
    children: members.map((n) => ({ id: n.id, ...sizes.get(n.id)! })),
    edges: edges
      .filter(([source]) => ids.has(source))
      .map(([source, target], i) => ({ id: String(i), sources: [source], targets: [target] })),
  });
  return {
    width: laid.width ?? 0,
    height: laid.height ?? 0,
    at: new Map((laid.children ?? []).map((n) => [n.id, { x: n.x ?? 0, y: n.y ?? 0 }])),
  };
}

/** Rows of members without edges, filled in order, together about `aspectRatio` times as wide as high. */
function pack(members: Node[], sizes: Map<string, Size>, aspectRatio: number): Placed {
  const boxes = members.map((n) => ({ id: n.id, ...sizes.get(n.id)! }));
  const area = boxes.reduce((sum, b) => sum + (b.width + STACK_GAP) * (b.height + STACK_GAP), 0);
  const rowWidth = Math.sqrt(area * aspectRatio);
  const at: Placed["at"] = new Map();
  let [x, y, rowHeight, width] = [0, 0, 0, 0];
  for (const box of boxes) {
    if (x > 0 && x >= rowWidth) {
      y += rowHeight + STACK_GAP;
      [x, rowHeight] = [0, 0];
    }
    at.set(box.id, { x, y });
    width = Math.max(width, x + box.width);
    rowHeight = Math.max(rowHeight, box.height);
    x += box.width + STACK_GAP;
  }
  return { width, height: y + rowHeight, at };
}

/** `lower` placed under `upper`. */
function below(upper: Placed, lower: Placed): Placed {
  if (upper.at.size === 0 || lower.at.size === 0) return upper.at.size === 0 ? lower : upper;
  const top = upper.height + STACK_GAP;
  const moved = [...lower.at].map(([id, { x, y }]) => [id, { x, y: y + top }] as const);
  return {
    width: Math.max(upper.width, lower.width),
    height: top + lower.height,
    at: new Map([...upper.at, ...moved]),
  };
}

/** What `edges` mean to `parentId`'s own children, each standing for whatever is nested in it. */
function liftEdges(edges: Edge[], parentId: string, byId: ReadonlyMap<string, Node>) {
  const childHolding = (id: string) => ancestry(id, byId).find((n) => n.parentId === parentId)?.id;
  /** Children some edge touches, wherever its other end is. */
  const touched = new Set<string>();
  /** Edges among the children, for layering: without return arcs. */
  const between = new Map<string, [string, string]>();
  for (const e of edges) {
    const [source, target] = [childHolding(e.source), childHolding(e.target)];
    if (source) touched.add(source);
    if (target) touched.add(target);
    if ((e.data as Partial<CallFlowData> | undefined)?.backEdge) continue;
    if (source && target && source !== target) between.set(`${source} ${target}`, [source, target]);
  }
  return { touched, between: [...between.values()] };
}

/** How high up the canvas the symbols are that `groupId`'s own connect to in other groups. */
function linkedHeights(
  groupId: string,
  edges: Edge[],
  byId: ReadonlyMap<string, Node>,
  boxOf: (id: string) => Box,
): number[] {
  const isIn = (id: string) => ancestry(id, byId).some((n) => n.id === groupId);
  return edges
    .filter((e) => isIn(e.source) !== isIn(e.target))
    .map((e) => boxOf(isIn(e.source) ? e.target : e.source))
    .map(({ y, height }) => y + height / 2);
}

/** The y of each box of a column: centred on the heights it is `near`, without overlaps. */
function spread(boxes: (Size & { id: string; near: number[] })[]): Map<string, number> {
  const mean = (values: number[]) => values.reduce((a, b) => a + b, 0) / Math.max(1, values.length);
  const wanted = boxes
    .map(({ id, height, near }) => ({ id, height, y: mean(near) - height / 2 }))
    .sort((a, b) => a.y - b.y);
  const ys = new Map<string, number>();
  let floor = -Infinity;
  for (const { id, height, y } of wanted) {
    const placed = Math.max(floor, y);
    ys.set(id, placed);
    floor = placed + height + 2 * STACK_GAP;
  }
  // Pushing boxes down off each other moved the column down: centre it again.
  const drift = mean(wanted.map(({ id, y }) => ys.get(id)! - y));
  for (const [id, y] of ys) ys.set(id, y - drift);
  return ys;
}

/** Which sides an edge leaves and enters, so that it does not double back across the cards it joins. */
function routeEdge(edge: Edge, source: Box, target: Box, byId: ReadonlyMap<string, Node>): Edge {
  if (edge.type === "back" || target.x >= source.x + source.width) return edge;
  if (ancestry(edge.target, byId).some((n) => n.parentId === edge.source)) return { ...edge, type: "nest", sourceHandle: OUT_INNER };
  if (target.x + target.width <= source.x) return { ...edge, sourceHandle: OUT_LEFT, targetHandle: IN_RIGHT };
  return { ...edge, type: "gutter", targetHandle: IN_RIGHT };
}
