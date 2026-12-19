// Structural views → React Flow elements: files and folders by role column,
// and the file view as left (used by) / centre (this file) / right (calls) groups.

import type { Edge, Node } from "@xyflow/react";
import { formatScopedPath, shortestUniqueSuffixes } from "../details/pathSuffix";
import { mergeParallelEdges, type CodeFlowNodeData } from "../layout/viewModel";
import { IMPORT_EDGE_TOKENS } from "../theme/tokens";
import type { CodeNode, GraphData } from "../types/graph";
import type { FileView, ImportMode, MapEdge, MapNode, MapView, Role } from "../types/structure";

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

type FileViewNode = Node<CodeFlowNodeData, "code">;

/** The file view: the focused file's definitions in the centre group, files that use it left, files it calls right. */
export function fileViewElements(view: FileView): {
  nodes: (FileViewNode | MapGroupNode)[];
  edges: Edge[];
} {
  const own = new Set(view.nodes.map((n) => n.id));
  const right = view.outgoing.filter((n) => !own.has(n.id));
  const rightIds = new Set(right.map((n) => n.id));
  const left = view.incoming.filter((n) => !own.has(n.id) && !rightIds.has(n.id));
  const allPaths = [
    view.filePath,
    ...view.nodes.map((n) => n.filePath),
    ...left.map((n) => n.filePath),
    ...right.map((n) => n.filePath),
  ];
  const suffixes = shortestUniqueSuffixes(allPaths);

  const groups: MapGroupNode[] = [];
  const code: FileViewNode[] = [];
  const addSide = (members: CodeNode[], side: "left" | "centre" | "right") => {
    const byFile = new Map<string, CodeNode[]>();
    for (const n of members) byFile.set(n.filePath, [...(byFile.get(n.filePath) ?? []), n]);
    for (const [filePath, nodes] of byFile) {
      const id = `${side}:${filePath}`;
      const shortPath = formatScopedPath(filePath, suffixes);
      groups.push({
        id,
        type: "group",
        position: { x: 0, y: 0 },
        data: {
          groupId: id,
          label: side === "centre" ? `${shortPath} (this file)` : shortPath,
          memberCount: nodes.length,
          path: filePath,
          ...(side === "centre" && view.role && { role: view.role }),
          side,
          column: side === "left" ? 0 : side === "centre" ? 1 : 2,
        },
      });
      for (const node of nodes) {
        code.push({
          id: node.id,
          type: "code",
          position: { x: 0, y: 0 },
          parentId: id,
          data: { node, pathSuffixes: suffixes, inFileGroup: true },
        });
      }
    }
  };
  addSide(left, "left");
  // The focused file's group exists even when it defines nothing the graph knows.
  if (view.nodes.length === 0) {
    const shortPath = formatScopedPath(view.filePath, suffixes);
    groups.push({
      id: `centre:${view.filePath}`,
      type: "group",
      position: { x: 0, y: 0 },
      data: {
        groupId: `centre:${view.filePath}`,
        label: `${shortPath} (this file)`,
        memberCount: 0,
        path: view.filePath,
        ...(view.role && { role: view.role }),
        side: "centre",
        column: 1,
      },
    });
  }
  addSide(view.nodes, "centre");
  addSide(right, "right");

  const graph: GraphData = {
    nodes: [...view.nodes, ...left, ...right],
    edges: view.edges,
    cycles: [],
  };
  return {
    nodes: [...groups, ...code],
    edges: mergeParallelEdges(graph.edges, { mode: "file" }),
  };
}
