// Structural views → React Flow elements: files and folders by role column.

import type { Edge, Node } from "@xyflow/react";
import { IMPORT_EDGE_TOKENS } from "../theme/tokens";
import type { ImportMode, MapEdge, MapNode, MapView, Role } from "../types/structure";

export interface MapNodeData extends Record<string, unknown> {
  map: MapNode;
  /** Layer the layout puts the node in (top-level nodes only). */
  column?: number;
}
export type FileFlowNode = Node<MapNodeData, "file">;
export type FolderFlowNode = Node<MapNodeData, "folder">;
export type MoreFlowNode = Node<MapNodeData, "more">;

export interface MapGroupData extends Record<string, unknown> {
  groupId: string;
  label: string;
  memberCount: number;
  /** The file or folder the group is, to open on double-click. */
  path?: string;
  role?: Role;
  side?: "left" | "centre" | "right";
  column?: number;
  /** An expanded folder of the overview: double-click collapses it. */
  collapsible?: boolean;
  /** File view: height of the title, above which the layout puts nothing. */
  headerHeight?: number;
  /** File view: shown in a group with nothing on the canvas. */
  note?: string;
}
export type MapGroupNode = Node<MapGroupData, "group">;

export interface ImportEdgeData extends Record<string, unknown> {
  names: string[];
  mode: ImportMode;
  isTypeOnly: boolean;
}
export type ImportFlowEdge = Edge<ImportEdgeData>;

export type MapFlowNode = FileFlowNode | FolderFlowNode | MoreFlowNode;

/** Names a hover shows for an import edge (ADR 0008). */
export function importTooltip(edge: Pick<MapEdge, "names" | "mode" | "isTypeOnly">): string {
  const emptyName =
    edge.mode === "static"
      ? "(side effect)"
      : edge.mode === "lazy"
        ? "(dynamic module)"
        : "(side effect + dynamic)";
  const names = edge.names.length > 0 ? edge.names.join(", ") : emptyName;
  const tags = [edge.isTypeOnly && "type", edge.mode !== "static" && edge.mode].filter(Boolean);
  return tags.length > 0 ? `${names} (${tags.join(", ")})` : names;
}

/** Overview or folder view → nodes (groups first, as React Flow requires of parents) and unlabelled edges. */
export function structuralElements(view: MapView): {
  nodes: (MapFlowNode | MapGroupNode)[];
  edges: ImportFlowEdge[];
} {
  const groups: MapGroupNode[] = [];
  const nodes: MapFlowNode[] = [];
  for (const map of view.nodes) {
    const column = map.parentId ? undefined : map.column;
    if (map.kind === "folder" && map.expanded) {
      groups.push({
        id: map.id,
        type: "group",
        position: { x: 0, y: 0 },
        data: {
          groupId: map.id,
          label: map.label,
          memberCount: view.nodes.filter((n) => n.parentId === map.id && n.kind === "file").length,
          path: map.path,
          role: map.role,
          column,
          collapsible: true,
        },
      });
      continue;
    }
    nodes.push({
      id: map.id,
      type: map.kind,
      position: { x: 0, y: 0 },
      ...(map.parentId && { parentId: map.parentId }),
      data: { map, column },
    });
  }
  const edges: ImportFlowEdge[] = view.edges.map((e) => {
    const token = e.isTypeOnly ? IMPORT_EDGE_TOKENS.typeOnly : IMPORT_EDGE_TOKENS.value;
    const stroke = e.isTypeOnly ? "var(--edge-typeRef)" : "var(--import-value)";
    const dash = token.dash[e.mode];
    const markerEnd = e.isTypeOnly
      ? "url(#cg-end-hollowTriangle-typeRef)"
      : "url(#cg-end-filledTriangle-import-value)";
    return {
      id: e.id,
      source: e.source,
      target: e.target,
      type: "import",
      markerEnd,
      data: { names: e.names, mode: e.mode, isTypeOnly: e.isTypeOnly },
      style: {
        stroke,
        strokeWidth: token.width,
        ...(dash && { strokeDasharray: dash }),
        ...(token.opacity !== undefined && { opacity: token.opacity }),
        ...(e.isTypeOnly && e.mode === "lazy" && { strokeLinecap: "round" as const }),
      },
    };
  });
  return { nodes: [...groups, ...nodes], edges };
}
