// The File view (ADR 0004, ADR 0007): one file's symbols in up to six compartments, the files that use it
// on the left, the files it uses on the right, and the rest in the Static declarations rail.

import type { Edge, Node } from "@xyflow/react";
import { displayLabel, qualifiedLabel } from "../details/displayLabel";
import { formatScopedPath, shortestUniqueSuffixes } from "../details/pathSuffix";
import type { MapGroupNode } from "../map/mapElements";
import type { CallEdge, CodeNode, GraphData } from "../types/graph";
import type { FileView, ReExportEntry } from "../types/structure";
import type { FileDisclosure, RailCompartment } from "./disclosure";
import { GROUP_HEADER } from "./elkLayout";
import {
  COMPARTMENT_HEADER,
  CONTAINER_GAP,
  CONTAINER_HEADER,
  HOOKS_HEADER,
  HOOK_ROW,
  RETURNS_ROW,
} from "./fileViewLayout";
import { mergeParallelEdges, type CodeFlowNode, type CodeFlowNodeData } from "./viewModel";

type CanvasCompartment = "entry" | "internal" | "moduleInit" | "types" | "schemas";
export type Compartment = CanvasCompartment | "reExports";

export const COMPARTMENT_TITLES: Record<Compartment, string> = {
  entry: "Entry & Public API",
  internal: "Internal",
  moduleInit: "Module init",
  types: "Types & Contracts",
  schemas: "Schemas, Contexts & Config",
  reExports: "Re-exports",
};

/** Top to bottom in the centre group. */
const CANVAS_COMPARTMENTS: readonly CanvasCompartment[] = ["entry", "internal", "moduleInit", "types", "schemas"];

export interface CompartmentData extends Record<string, unknown> {
  compartment: CanvasCompartment;
  title: string;
  /** Top-level symbols of the compartment on the canvas. */
  count: number;
  /** Internal: how many nodes no visible edge touches, which its toggle hides and shows. */
  foldable: number;
  open: boolean;
  headerHeight: number;
}
export type CompartmentFlowNode = Node<CompartmentData, "compartment">;

export interface ContainerData extends CodeFlowNodeData {
  /** Whether the Hooks & state strip lists its rows. */
  hooksOpen: boolean;
  headerHeight: number;
}
/** A symbol drawn as a frame around the symbols nested in it. */
export type ContainerFlowNode = Node<ContainerData, "container">;

/** The title over a column of neighbouring files. */
export type HeadingFlowNode = Node<{ label: string; side: "left" | "right" }, "heading">;

export type FileViewNode =
  | CodeFlowNode
  | MapGroupNode
  | CompartmentFlowNode
  | ContainerFlowNode
  | HeadingFlowNode;

/** One compartment's compact rows in the Static declarations rail. */
export type RailSection =
  | { compartment: "types" | "schemas"; title: string; rows: CodeNode[] }
  | { compartment: "reExports"; title: string; rows: ReExportEntry[] };

export interface FileViewOptions extends Pick<FileDisclosure, "internalOpen" | "hooksOpen"> {
  /** The "Types" toggle. */
  showTypes: boolean;
}

export interface FileViewModel {
  /** The file only re-exports: `BarrelView` lists that instead of a canvas. */
  barrel: boolean;
  nodes: FileViewNode[];
  edges: Edge[];
  /** Non-empty sections only: no section, no rail. */
  rail: RailSection[];
  /** Type references left out because "Types" is off. */
  hiddenTypeRefs: number;
}

const TYPE_KINDS: ReadonlySet<CodeNode["kind"]> = new Set(["interface", "typeAlias", "enum"]);

/** Which compartment a top-level symbol belongs to, from what it is rather than from its edges. */
function compartmentOf(node: CodeNode, hasMembers: boolean, wiring: ReadonlySet<string>): CanvasCompartment {
  const isPublic = Boolean(node.isExported || node.isDefaultExport || node.entryKind);
  if (node.label === "<module>") return "moduleInit";
  if (node.archetype === "context" || node.archetype === "schema") return "schemas";
  if (TYPE_KINDS.has(node.kind)) return "types";
  if (node.kind === "value") {
    if (wiring.has(node.id)) return isPublic ? "entry" : "moduleInit";
    if (!node.archetype && !hasMembers) return "schemas";
  } else if (node.isAmbient) {
    // `declare function f(): void` has no code here: it is a contract.
    return "types";
  }
  return isPublic ? "entry" : "internal";
}

/** Rows a rail compartment shows before "Show N more". */
const RAIL_LIMIT = 12;

/** The rows of `section` to list, and how many "Show N more" would add. */
export function railRows(
  section: RailSection,
  showAll: readonly RailCompartment[],
): { rows: RailSection["rows"]; hidden: number } {
  const { rows } = section;
  if (showAll.includes(section.compartment) || rows.length <= RAIL_LIMIT) return { rows, hidden: 0 };
  return { rows: rows.slice(0, RAIL_LIMIT), hidden: rows.length - RAIL_LIMIT };
}

/** The file's edges the canvas draws: type references only while "Types" is on. */
function visibleEdges(view: FileView, showTypes: boolean): CallEdge[] {
  return showTypes ? view.edges : view.edges.filter((e) => e.edgeKind !== "typeRef");
}

/** A file view as graph data, for the details panel: the file's symbols, and the neighbours and edges in view. */
export function fileGraph(view: FileView, showTypes: boolean): GraphData {
  const edges = visibleEdges(view, showTypes);
  const { left, right } = neighbours(view, edges, nodesById(view));
  return { nodes: [...view.nodes, ...left, ...right], edges, cycles: [] };
}

/**
 * What decides whether parts of the file open folded: how many Internal nodes no edge touches, and the
 * rows of each Hooks & state strip by container id. Type references never count, so a file opens the
 * same way whether "Types" is on or off at the time.
 */
export function fileFolds(view: FileView): { internalCount: number; hookRows: Record<string, number> } {
  const own = nodesById(view);
  const { compartments, nested } = planCentre(view, visibleEdges(view, false), own, true);
  const strips = [...nested.keys()].map((id) => [id, own.get(id)!.hooks?.length ?? 0] as const);
  return {
    internalCount: compartments.find((c) => c.compartment === "internal")?.foldable ?? 0,
    hookRows: Object.fromEntries(strips.filter(([, rows]) => rows > 0)),
  };
}

function nodesById(view: FileView): ReadonlyMap<string, CodeNode> {
  return new Map(view.nodes.map((n) => [n.id, n]));
}

const AT_ORIGIN = { position: { x: 0, y: 0 } };

/** What to draw for `view`, unpositioned: `layoutFileView` places the nodes. Parents come before their children. */
export function fileViewModel(view: FileView, options: FileViewOptions): FileViewModel {
  if (view.isBarrel) return { barrel: true, nodes: [], edges: [], rail: [], hiddenTypeRefs: 0 };
  const visible = visibleEdges(view, options.showTypes);
  const edges = mergeParallelEdges(visible, { mode: "file" });
  const own = nodesById(view);
  const { left, right } = neighbours(view, visible, own);
  const suffixes = shortestUniqueSuffixes([view, ...left, ...right].map((n) => n.filePath));
  const plan = planCentre(view, visible, own, options.internalOpen);

  const nodes: FileViewNode[] = [];
  const addGroup = (side: "left" | "centre" | "right", filePath: string, over: Partial<MapGroupNode["data"]>) => {
    const id = `${side}:${filePath}`;
    const label = formatScopedPath(filePath, suffixes);
    nodes.push({
      id,
      type: "group",
      ...AT_ORIGIN,
      data: { groupId: id, label, memberCount: 0, path: filePath, side, headerHeight: GROUP_HEADER, ...over },
    });
    return id;
  };
  /** A card, or a frame around the symbols nested in it when there are any. */
  const addSymbol = (node: CodeNode, parentId: string, over: Partial<CodeFlowNodeData> = {}) => {
    const data: CodeFlowNodeData = { node, pathSuffixes: suffixes, inFileGroup: true, sideHandles: true, ...over };
    const base = { id: node.id, ...AT_ORIGIN, parentId };
    const nested = plan.nested.get(node.id);
    if (!nested) {
      nodes.push({ ...base, type: "code", data });
      return;
    }
    const hooksOpen = options.hooksOpen[node.id] ?? true;
    const headerHeight = containerHeader(node, hooksOpen);
    nodes.push({ ...base, type: "container", data: { ...data, isContainer: true, hooksOpen, headerHeight } });
    for (const child of nested) addSymbol(child, node.id, { label: displayLabel(child) });
  };
  const addSide = (side: "left" | "right", label: string, symbols: CodeNode[]) => {
    if (symbols.length === 0) return;
    nodes.push({ id: `heading:${side}`, type: "heading", ...AT_ORIGIN, data: { label, side } });
    for (const [filePath, members] of groupBy(symbols, (n) => n.filePath)) {
      const group = addGroup(side, filePath, { memberCount: members.length });
      for (const node of members) addSymbol(node, group, { label: qualifiedLabel(node) });
    }
  };

  addSide("left", "Used by", left);
  const centre = addGroup("centre", view.filePath, {
    label: `${formatScopedPath(view.filePath, suffixes)} (this file)`,
    memberCount: view.nodes.length,
    ...(view.role && { role: view.role }),
    ...(plan.note && { note: plan.note }),
  });
  for (const node of plan.flat) addSymbol(node, centre);
  const nameOf = new Map([...view.nodes, ...left, ...right].map((n) => [n.id, qualifiedLabel(n)]));
  for (const { symbols, ...compartment } of plan.compartments) {
    const id = `compartment:${compartment.compartment}`;
    nodes.push({
      id,
      type: "compartment",
      ...AT_ORIGIN,
      parentId: centre,
      data: { ...compartment, count: symbols.length, headerHeight: COMPARTMENT_HEADER },
    });
    for (const node of symbols) {
      const promotedBy = isDeclarations(compartment.compartment) && describeEdges(plan.edgesAt.get(node.id)!, nameOf);
      addSymbol(node, id, promotedBy ? { promotedBy } : {});
    }
  }
  addSide("right", "Callees", right);

  return {
    barrel: false,
    nodes,
    edges,
    rail: plan.rail,
    hiddenTypeRefs: options.showTypes ? 0 : mergeParallelEdges(view.edges).length - edges.length,
  };
}

interface CentrePlan {
  /** Drawn straight in the centre group, without compartments. */
  flat: CodeNode[];
  compartments: (Pick<CompartmentData, "compartment" | "title" | "foldable" | "open"> & { symbols: CodeNode[] })[];
  rail: RailSection[];
  /** Symbols by the symbol they are nested in. */
  nested: ReadonlyMap<string, CodeNode[]>;
  /** The visible edges at each top-level symbol or anything nested in it. */
  edgesAt: ReadonlyMap<string, CallEdge[]>;
  note?: string;
}

/** Sorts the file's symbols into compartments, and each compartment's into canvas and rail. */
function planCentre(
  view: FileView,
  visible: CallEdge[],
  own: ReadonlyMap<string, CodeNode>,
  internalOpen: boolean,
): CentrePlan {
  const compartments: CentrePlan["compartments"] = [];
  const rail: RailSection[] = [];
  // Compartments come from TypeScript facts; other languages stay one flat group.
  if (view.nodes.some((n) => n.language !== "typescript")) {
    const rows = view.nodes.filter((n) => n.rust?.row);
    if (rows.length) rail.push({ compartment: "types", title: "Variants & associated constants", rows });
    return { flat: view.nodes.filter((n) => !n.rust?.row), compartments, rail, nested: new Map(), edgesAt: new Map() };
  }

  const nested = groupBy(
    view.nodes.filter((n) => isNested(n, own)),
    (n) => n.parentId!,
  );
  const wiring = new Set(view.wiringValues);
  const byCompartment = groupBy(
    view.nodes.filter((n) => !isNested(n, own)),
    (n) => compartmentOf(n, nested.has(n.id), wiring),
  );
  const edgesAt = new Map<string, CallEdge[]>();
  for (const edge of visible) {
    const ends = [edge.source, edge.target].filter((id) => own.has(id)).map((id) => rootId(id, own));
    for (const id of new Set(ends)) edgesAt.set(id, [...(edgesAt.get(id) ?? []), edge]);
  }
  const sizeOf = (node: CodeNode): number =>
    1 + (nested.get(node.id) ?? []).reduce((sum, child) => sum + sizeOf(child), 0);

  for (const compartment of CANVAS_COMPARTMENTS) {
    const all = byCompartment.get(compartment);
    if (!all) continue;
    const title = COMPARTMENT_TITLES[compartment];
    const connected = all.filter((n) => edgesAt.has(n.id));
    const idle = all.filter((n) => !edgesAt.has(n.id));
    if (isDeclarations(compartment)) {
      if (idle.length > 0) rail.push({ compartment, title, rows: idle });
      if (connected.length > 0) compartments.push({ compartment, title, symbols: connected, foldable: 0, open: true });
      continue;
    }
    const foldable = compartment === "internal" ? idle.reduce((sum, n) => sum + sizeOf(n), 0) : 0;
    const open = foldable === 0 || internalOpen;
    compartments.push({ compartment, title, symbols: open ? all : connected, foldable, open });
  }
  if (view.reExports.length > 0) {
    rail.push({ compartment: "reExports", title: COMPARTMENT_TITLES.reExports, rows: view.reExports });
  }
  if (compartments.length > 0) return { flat: [], compartments, rail, nested, edgesAt };
  const note =
    rail.length > 0
      ? "Nothing connected in this view. The rest of the file is in the Static declarations rail."
      : "This file defines no symbols the graph shows.";
  return { flat: [], compartments, rail, nested, edgesAt, note };
}

/** The compartments whose symbols wait in the rail until an edge promotes them. */
function isDeclarations(compartment: CanvasCompartment): compartment is "types" | "schemas" {
  return compartment === "types" || compartment === "schemas";
}

/** Room for a container's card bands, its Hooks & state strip and its Returns line. */
function containerHeader(node: CodeNode, hooksOpen: boolean): number {
  const hooks = node.hooks?.length ?? 0;
  const strip = hooks > 0 ? HOOKS_HEADER + (hooksOpen ? hooks * HOOK_ROW : 0) : 0;
  return CONTAINER_HEADER + strip + (node.returns ? RETURNS_ROW : 0) + CONTAINER_GAP;
}

/** Symbols of other files at the far end of a visible edge; one on both sides stays on the right. */
function neighbours(view: FileView, visible: CallEdge[], own: ReadonlyMap<string, CodeNode>) {
  const callees = new Set(visible.filter((e) => own.has(e.source)).map((e) => e.target));
  const callers = new Set(visible.filter((e) => own.has(e.target)).map((e) => e.source));
  const right = view.outgoing.filter((n) => !own.has(n.id) && callees.has(n.id));
  const left = view.incoming.filter((n) => !own.has(n.id) && callers.has(n.id) && !callees.has(n.id));
  return { left, right };
}

function isNested(node: CodeNode, own: ReadonlyMap<string, CodeNode>): boolean {
  return node.parentId !== undefined && own.has(node.parentId);
}

/** The top-level symbol `id` is nested in, or `id` itself. */
function rootId(id: string, own: ReadonlyMap<string, CodeNode>): string {
  const node = own.get(id)!;
  return isNested(node, own) ? rootId(node.parentId!, own) : id;
}

/** Names the first of `edges`, for a promoted card's tooltip. */
function describeEdges(edges: CallEdge[], nameOf: ReadonlyMap<string, string>): string {
  const [first] = edges;
  const name = (id: string) => nameOf.get(id) ?? id;
  const detail = first.detail ? ` (${first.detail})` : "";
  const more = edges.length > 1 ? `, and ${edges.length - 1} more` : "";
  return `${name(first.source)} → ${name(first.target)} · ${first.edgeKind}${detail}${more}`;
}

function groupBy<T, K>(items: readonly T[], keyOf: (item: T) => K): Map<K, T[]> {
  const groups = new Map<K, T[]>();
  for (const item of items) {
    const key = keyOf(item);
    const group = groups.get(key);
    if (group) group.push(item);
    else groups.set(key, [item]);
  }
  return groups;
}
