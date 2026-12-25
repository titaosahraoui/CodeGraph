// Pure selection state, view-transition rules, visibility, and visual emphasis (spec §8).

import type { Edge } from "@xyflow/react";
import type { RailCompartment, RailMode } from "../layout/disclosure";
import { RAIL_LIMIT, type RailSection } from "../layout/fileView";
import { collapsedGroupOf, type GroupedNode } from "../layout/grouping";
import type { CodeNode } from "../types/graph";
import type { MapNode, MapView, ReExportEntry } from "../types/structure";
import type { View } from "./history";

export type MapSelection = { kind: "file"; path: string } | { kind: "folder"; path: string };

/** The one selection across views: a symbol, a file, a folder, or nothing (spec §8.3). */
export type Selection =
  | { kind: "symbol"; id: string; filePath?: string }
  | MapSelection
  | null;

/** Workbench width below which Details become a bottom sheet (spec §8.3). */
export const DETAILS_BREAKPOINT = 960;

export function detailsMode(workbenchWidth: number): "side" | "sheet" {
  return workbenchWidth > 0 && workbenchWidth < DETAILS_BREAKPOINT ? "sheet" : "side";
}

export function selectSymbol(id: string, filePath?: string): Selection {
  return { kind: "symbol", id, ...(filePath !== undefined && { filePath }) };
}

export function selectMapNode(node: MapNode): { selection: MapSelection; revealPath: string } | null {
  if (node.kind === "more") return null;
  const kind = node.kind === "folder" ? "folder" : "file";
  return { selection: { kind, path: node.path }, revealPath: node.path };
}

export function selectedSymbolId(selection: Selection): string | null {
  return selection?.kind === "symbol" ? selection.id : null;
}

export function selectedMap(selection: Selection): MapSelection | null {
  return selection && selection.kind !== "symbol" ? selection : null;
}

/**
 * The file card, or deepest closed folder card, representing `filePath` in an Overview or Folder view
 * (spec §8.5). Returns null when neither exists.
 */
export function selectionForMapView(view: Pick<MapView, "nodes">, filePath: string): MapSelection | null {
  const fileCard = view.nodes.find((n) => n.kind === "file" && n.path === filePath);
  if (fileCard) return { kind: "file", path: fileCard.path };
  const enclosing = view.nodes
    .filter((n) => n.kind === "folder" && !n.expanded && filePath.startsWith(`${n.path}/`))
    .sort((a, b) => b.path.length - a.path.length)[0];
  return enclosing ? { kind: "folder", path: enclosing.path } : null;
}

export interface NavigateSelectionOptions {
  /** Explicitly clicked/targeted symbol when opening a file view. */
  focusSymbol?: { id: string; filePath?: string } | null;
  /** File path of a Workflow root when entering a trace. */
  rootFilePath?: string;
  /** Loaded map view when moving to Overview or Folder view. */
  mapView?: Pick<MapView, "nodes"> | null;
}

/** What stays selected when moving between views (spec §8.5). */
export function selectionOnNavigate(
  from: View | null,
  to: View,
  selection: Selection,
  options: NavigateSelectionOptions = {},
): Selection {
  if (options.focusSymbol) {
    return selectSymbol(options.focusSymbol.id, options.focusSymbol.filePath);
  }
  switch (to.kind) {
    case "workflow":
      return selectSymbol(to.rootId, options.rootFilePath ?? to.rootFile);
    case "file":
      if (from?.kind === "file" && from.path === to.path) return selection;
      if (from?.kind === "workflow" && selection?.kind === "symbol" && selection.filePath === to.path) {
        return selection;
      }
      return null;
    case "overview":
    case "folder": {
      if (from?.kind === "overview" && to.kind === "overview") return selection;
      if ((from?.kind === "file" || from?.kind === "workflow") && selection?.kind === "symbol") {
        const symFile = selection.filePath ?? (from.kind === "file" ? from.path : undefined);
        if (symFile && options.mapView) return selectionForMapView(options.mapView, symFile);
      }
      return null;
    }
    case "full":
      return from?.kind === "full" ? selection : null;
  }
}

export interface SelectionVisibilityContext {
  viewKind: View["kind"];
  canvasNodes: readonly GroupedNode[];
  railSections?: readonly RailSection[];
}

/** Whether a selected symbol is represented in the current view (canvas, collapsed group, or rail). */
export function isSelectionShown(selection: Selection, ctx: SelectionVisibilityContext): boolean {
  if (selection?.kind !== "symbol") return true;
  if (ctx.viewKind === "overview" || ctx.viewKind === "folder") return false;
  if (ctx.canvasNodes.some((n) => n.id === selection.id)) return true;
  if (collapsedGroupOf(ctx.canvasNodes, selection.id) !== undefined) return true;
  if (
    ctx.viewKind === "file" &&
    ctx.railSections?.some((s) => s.rows.some((r) => "id" in r && r.id === selection.id))
  ) {
    return true;
  }
  return false;
}

export interface FileRevealPlan {
  openInternal: boolean;
  openRail: boolean;
  openDrawer: boolean;
  showAllCompartment?: RailCompartment;
  scrollRailId?: string;
  centerCanvas: boolean;
}

/**
 * Decides what to open inside a File view to reveal `nodeId` (spec §8.3).
 * Never promotes a rail row and never turns "Types" on.
 */
export function revealTargetInFileView(
  nodeId: string,
  model: { nodes: readonly GroupedNode[]; rail: readonly RailSection[] },
  viewNodes: readonly CodeNode[],
  disclosure: { internalOpen: boolean; railOpen: boolean; showAll: readonly RailCompartment[] },
  paneMode: RailMode,
): FileRevealPlan {
  if (model.nodes.some((n) => n.id === nodeId)) {
    return { openInternal: false, openRail: false, openDrawer: false, centerCanvas: true };
  }
  for (const section of model.rail) {
    if (section.compartment === "reExports") continue;
    const index = section.rows.findIndex((r) => "id" in r && r.id === nodeId);
    if (index === -1) continue;
    const showAllCompartment =
      index >= RAIL_LIMIT && !disclosure.showAll.includes(section.compartment) ? section.compartment : undefined;
    return {
      openInternal: false,
      openRail: paneMode === "folded" && !disclosure.railOpen,
      openDrawer: paneMode === "overlay",
      ...(showAllCompartment && { showAllCompartment }),
      scrollRailId: nodeId,
      centerCanvas: false,
    };
  }
  if (viewNodes.some((n) => n.id === nodeId)) {
    return {
      openInternal: !disclosure.internalOpen,
      openRail: false,
      openDrawer: false,
      centerCanvas: true,
    };
  }
  return { openInternal: false, openRail: false, openDrawer: false, centerCanvas: false };
}

function shortSymbolName(node: CodeNode): string {
  return node.displayLabel || node.label;
}

/** Other symbols in the same file sharing the selected symbol's short name (spec §8.3). Disabled in Workflow. */
export function sameNameSiblings(
  fileNodes: readonly CodeNode[],
  selectedNode: CodeNode | undefined,
  viewKind: View["kind"],
): { name: string; tags: Map<string, string>; others: CodeNode[] } {
  const tags = new Map<string, string>();
  if (viewKind === "workflow" || !selectedNode) return { name: "", tags, others: [] };
  const name = shortSymbolName(selectedNode);
  const matching = fileNodes
    .filter((n) => n.filePath === selectedNode.filePath && shortSymbolName(n) === name)
    .sort((a, b) => a.lineRange[0] - b.lineRange[0] || a.id.localeCompare(b.id));
  if (matching.length < 2) return { name, tags, others: [] };
  const others: CodeNode[] = [];
  matching.forEach((node, index) => {
    if (node.id === selectedNode.id) return;
    tags.set(node.id, `${index + 1} of ${matching.length}`);
    others.push(node);
  });
  return { name, tags, others };
}

/** Applies selection highlight (including folded summary group fallback), edge fading, and same-name marks. */
export function applySelectionLook(
  nodes: GroupedNode[],
  edges: Edge[],
  selectionId: string | null,
  options: { dimEdges: boolean; sameNameTags?: ReadonlyMap<string, string> },
): { nodes: GroupedNode[]; edges: Edge[]; activeNodeId: string | null } {
  if (!selectionId) return { nodes, edges, activeNodeId: null };
  const activeNodeId = nodes.some((n) => n.id === selectionId)
    ? selectionId
    : (collapsedGroupOf(nodes, selectionId) ?? null);
  const tags = options.sameNameTags;
  const nextNodes = nodes.map((n): GroupedNode => {
    const selected = activeNodeId !== null && n.id === activeNodeId;
    const sameNameTag =
      (n.type === "code" || n.type === "container") && tags ? tags.get(n.id) : undefined;
    if (!selected && !sameNameTag) return n;
    return {
      ...n,
      ...(selected && { selected: true }),
      ...(sameNameTag && { data: { ...n.data, sameNameTag } }),
    } as GroupedNode;
  });
  if (!options.dimEdges || !activeNodeId) {
    return { nodes: nextNodes, edges, activeNodeId };
  }
  const nextEdges = edges.map((e) => {
    const touching = e.source === activeNodeId || e.target === activeNodeId;
    const mark = touching ? "selection-edge-active" : "selection-edge-dimmed";
    return { ...e, className: e.className ? `${e.className} ${mark}` : mark };
  });
  return { nodes: nextNodes, edges: nextEdges, activeNodeId };
}

/** Double-clicking a symbol in another file opens its File view; in its own File view does nothing extra (spec §8.4). */
export function symbolDoubleClickAction(
  nodeFilePath: string,
  currentView: View,
): { openFile: string } | null {
  if (currentView.kind === "file" && currentView.path === nodeFilePath) return null;
  return { openFile: nodeFilePath };
}

export type ReExportClickAction =
  | { kind: "none" }
  | { kind: "open"; path: string; nodeId?: string; unresolvedNote?: string };

/** One-click target for a re-export row (spec §8.4). Libraries have no target and do nothing. */
export function reExportClickAction(
  entry: ReExportEntry,
  isProjectFile: (path: string) => boolean,
): ReExportClickAction {
  const path = entry.targetPath ?? (isProjectFile(entry.fromPath) ? entry.fromPath : undefined);
  if (!path) return { kind: "none" };
  return {
    kind: "open",
    path,
    ...(entry.targetNodeId && { nodeId: entry.targetNodeId }),
    ...(entry.chainUnresolved && {
      unresolvedNote: `Could not follow re-export "${entry.label}" to its definition; opened ${path}.`,
    }),
  };
}

/** `Esc` closes one thing at a time: drawer, cycle focus, selection (spec §8.3). */
export function resolveEscapeAction(state: {
  drawerOpen: boolean;
  hasCycleFocus: boolean;
  hasSelection: boolean;
}): "drawer" | "cycle" | "selection" | "none" {
  if (state.drawerOpen) return "drawer";
  if (state.hasCycleFocus) return "cycle";
  if (state.hasSelection) return "selection";
  return "none";
}
