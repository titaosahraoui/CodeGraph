// Brings one cycle forward: everything that is not part of it dims (ADR 0009).

import type { Edge } from "@xyflow/react";
import { isAggregated, type GroupedNode } from "./grouping";

/**
 * `nodes` and `edges` with all but `cycle` dimmed, and the nodes to look at: its members, or the collapsed
 * groups hiding them. Nothing dims when none of the cycle is drawn.
 */
export function dimOutsideCycle(
  nodes: GroupedNode[],
  edges: Edge[],
  cycle: readonly string[],
): { nodes: GroupedNode[]; edges: Edge[]; focusIds: string[] } {
  const members = new Set(cycle);
  const holdsMember = (n: GroupedNode): boolean =>
    n.type === "group" || n.type === "summary"
      ? ((n.data.memberIds as readonly string[] | undefined)?.some((id) => members.has(id)) ?? false)
      : members.has(n.id);
  const focusIds = nodes.filter((n) => n.type !== "group" && holdsMember(n)).map((n) => n.id);
  if (focusIds.length === 0) return { nodes, edges, focusIds };

  const inCycle = (e: Edge): boolean =>
    isAggregated(e.data) ? e.data.merged.some(inCycle) : members.has(e.source) && members.has(e.target);
  return {
    nodes: nodes.map((n) => {
      const held = holdsMember(n);
      const focused = n.type === "code" && held;
      return { ...n, data: { ...n.data, ...(focused && { focused }), dimmed: !held } } as GroupedNode;
    }),
    edges: edges.map((e) => (inCycle(e) ? e : { ...e, className: "cycle-dimmed" })),
    focusIds,
  };
}
