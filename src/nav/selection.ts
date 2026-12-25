// Pure selection state and transitions extracted from App.tsx.

import { panelNodeIn } from "../details/nodeDetails";
import { collapsedGroupOf, type GroupedNode } from "../layout/grouping";
import type { MapNode } from "../types/structure";

export type MapSelection = { kind: "file"; path: string } | { kind: "folder"; path: string };

export interface SelectionState {
  selectedId: string | null;
  panelNodeId: string | null;
  mapPanel: MapSelection | null;
}

export const EMPTY_SELECTION_STATE: SelectionState = {
  selectedId: null,
  panelNodeId: null,
  mapPanel: null,
};

export function selectMapNodeState(node: MapNode): { mapPanel: MapSelection; panelNodeId: null; revealPath: string } | null {
  if (node.kind === "more") return null;
  const kind = node.kind === "folder" ? "folder" : "file";
  return { mapPanel: { kind, path: node.path }, panelNodeId: null, revealPath: node.path };
}

export function selectSymbolState(
  nodeId: string,
  tree: readonly { path: string }[],
): { mapPanel: null; panelNodeId: string; revealPath: string | null } {
  const file = nodeId.split("::")[0];
  return {
    mapPanel: null,
    panelNodeId: nodeId,
    revealPath: tree.some((e) => e.path === file) ? file : null,
  };
}

export function selectAndCenterState(
  nodes: readonly GroupedNode[],
  nodeId: string,
): { mapPanel: null; panelNodeId: string; groupId: string | undefined } {
  return {
    mapPanel: null,
    panelNodeId: nodeId,
    groupId: collapsedGroupOf(nodes, nodeId),
  };
}

export function structuralSelectionState(
  targetKind: "overview" | "folder" | "file",
  nodes: readonly { id: string }[] | null,
  currentFilePath: string | null,
  nextFilePath: string | null,
  latestPanelNodeId: string | null,
  focusNodeId: string | null,
  refreshingMap: boolean,
): {
  selectedId: string | null;
  panelNodeId: string | null;
  keepPanel: boolean;
  centerOnId: string | null;
  clearMapPanel: boolean;
} {
  const selectedId = targetKind === "file" ? focusNodeId : null;
  const reloaded = targetKind === "file" && nextFilePath === currentFilePath && !focusNodeId;
  if (reloaded) {
    return {
      selectedId,
      panelNodeId: latestPanelNodeId,
      keepPanel: true,
      centerOnId: null,
      clearMapPanel: false,
    };
  }
  const kept = targetKind === "file" && nodes ? panelNodeIn({ nodes: nodes as never }, latestPanelNodeId, focusNodeId) : null;
  return {
    selectedId,
    panelNodeId: kept,
    keepPanel: false,
    centerOnId: kept && targetKind === "file" ? kept : null,
    clearMapPanel: !refreshingMap && targetKind !== "overview",
  };
}
