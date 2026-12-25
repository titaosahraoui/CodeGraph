import type { Edge } from "@xyflow/react";
import { describe, expect, it } from "vitest";
import type { RailSection } from "../layout/fileView";
import type { GroupedNode } from "../layout/grouping";
import type { CodeNode } from "../types/graph";
import type { MapNode, ReExportEntry } from "../types/structure";
import {
  DETAILS_BREAKPOINT,
  applySelectionLook,
  detailsMode,
  isSelectionShown,
  reExportClickAction,
  resolveEscapeAction,
  revealTargetInFileView,
  sameNameSiblings,
  selectMapNode,
  selectSymbol,
  selectedMap,
  selectedSymbolId,
  selectionForMapView,
  selectionOnNavigate,
  symbolDoubleClickAction,
} from "./selection";

function codeNode(id: string, over: Partial<CodeNode> = {}): CodeNode {
  const [filePath, label] = id.split("::");
  return {
    id,
    label: label ?? id,
    kind: "function",
    language: "rust",
    filePath: filePath ?? "src/a.rs",
    lineRange: [1, 2],
    isEntryPoint: false,
    ...over,
  };
}

function mapNode(kind: MapNode["kind"], path: string, expanded = false): MapNode {
  return {
    id: `${kind}:${path}`,
    kind,
    label: path,
    path,
    role: "other",
    fileCount: 1,
    expandable: kind === "folder",
    expanded,
    outside: false,
    typeOnly: false,
    unreached: false,
  };
}

function flowCard(node: CodeNode): GroupedNode {
  return {
    id: node.id,
    type: "code",
    position: { x: 0, y: 0 },
    data: { node },
  };
}

function summaryNode(id: string, memberIds: string[]): GroupedNode {
  return {
    id,
    type: "summary",
    position: { x: 0, y: 0 },
    data: { groupId: id, label: id, memberCount: memberIds.length, memberIds },
  };
}

describe("selection helpers", () => {
  it("keeps symbol, file, and folder selections mutually exclusive", () => {
    const sym = selectSymbol("src/a.ts::foo", "src/a.ts");
    expect(selectedSymbolId(sym)).toBe("src/a.ts::foo");
    expect(selectedMap(sym)).toBeNull();

    const file = selectMapNode(mapNode("file", "src/a.ts"));
    expect(file).toEqual({ selection: { kind: "file", path: "src/a.ts" }, revealPath: "src/a.ts" });
    expect(selectedSymbolId(file!.selection)).toBeNull();
    expect(selectedMap(file!.selection)).toEqual({ kind: "file", path: "src/a.ts" });
    expect(selectMapNode(mapNode("more", "src"))).toBeNull();
  });

  it("switches Details to a bottom sheet when the workbench pane is narrow", () => {
    expect(detailsMode(0)).toBe("side");
    expect(detailsMode(DETAILS_BREAKPOINT)).toBe("side");
    expect(detailsMode(DETAILS_BREAKPOINT - 1)).toBe("sheet");
  });
});

describe("selectionOnNavigate (spec §8.5)", () => {
  it("selects the workflow root when starting a Trace", () => {
    expect(
      selectionOnNavigate(
        { kind: "file", path: "src/a.ts" },
        { kind: "workflow", rootId: "src/a.ts::main", rootLabel: "main" },
        selectSymbol("src/a.ts::other", "src/a.ts"),
        { rootFilePath: "src/a.ts" },
      ),
    ).toEqual({ kind: "symbol", id: "src/a.ts::main", filePath: "src/a.ts" });
  });

  it("keeps a selected symbol when moving from Workflow to that symbol's File view (J3)", () => {
    const sel = selectSymbol("src/service.py::UserService.create", "src/service.py");
    expect(
      selectionOnNavigate(
        { kind: "workflow", rootId: "src/api.py::router", rootLabel: "router" },
        { kind: "file", path: "src/service.py" },
        sel,
      ),
    ).toEqual(sel);
  });

  it("clears selection when opening a different file without a clicked symbol", () => {
    const sel = selectSymbol("src/a.ts::foo", "src/a.ts");
    expect(selectionOnNavigate({ kind: "file", path: "src/a.ts" }, { kind: "file", path: "src/b.ts" }, sel)).toBeNull();
    expect(selectionOnNavigate({ kind: "folder", path: "src" }, { kind: "file", path: "src/a.ts" }, { kind: "file", path: "src/a.ts" })).toBeNull();
  });

  it("uses an explicitly clicked symbol when opening a file view", () => {
    expect(
      selectionOnNavigate(
        { kind: "workflow", rootId: "src/a.ts::main", rootLabel: "main" },
        { kind: "file", path: "src/b.ts" },
        selectSymbol("src/a.ts::main", "src/a.ts"),
        { focusSymbol: { id: "src/b.ts::helper", filePath: "src/b.ts" } },
      ),
    ).toEqual({ kind: "symbol", id: "src/b.ts::helper", filePath: "src/b.ts" });
  });

  it("selects the file card or deepest closed folder card when moving to Folder view or Overview (J10)", () => {
    const mapWithFile = { nodes: [mapNode("file", "src/report.rs"), mapNode("folder", "src/sub", false)] };
    expect(selectionForMapView(mapWithFile, "src/report.rs")).toEqual({ kind: "file", path: "src/report.rs" });

    const mapWithClosedFolder = {
      nodes: [mapNode("folder", "src", true), mapNode("folder", "src/sub", false), mapNode("folder", "src/sub/deep", false)],
    };
    expect(selectionForMapView(mapWithClosedFolder, "src/sub/deep/a.rs")).toEqual({
      kind: "folder",
      path: "src/sub/deep",
    });
    expect(selectionForMapView({ nodes: [] }, "src/missing.rs")).toBeNull();

    expect(
      selectionOnNavigate(
        { kind: "file", path: "src/report.rs" },
        { kind: "folder", path: "src" },
        selectSymbol("opaque-id", "src/report.rs"),
        { mapView: mapWithFile },
      ),
    ).toEqual({ kind: "file", path: "src/report.rs" });
  });

  it("keeps the selection when expanding nodes in place on Overview", () => {
    const sel = { kind: "file" as const, path: "src/index.ts" };
    expect(
      selectionOnNavigate({ kind: "overview", expanded: [] }, { kind: "overview", expanded: ["dir:src"] }, sel),
    ).toEqual(sel);
  });
});

describe("visibility and reveal (spec §8.3)", () => {
  const row = codeNode("src/report.rs::Row", { kind: "struct" });
  const fmt = codeNode("src/report.rs::fmt");
  const extraRows = Array.from({ length: 14 }, (_, i) => codeNode(`src/report.rs::Type${i}`, { kind: "struct" }));
  const rail: RailSection[] = [{ compartment: "types", title: "Types & Contracts", rows: [row, ...extraRows] }];

  it("treats canvas nodes, collapsed summary members, and rail rows as shown", () => {
    const canvas = [flowCard(fmt), summaryNode("group:file:src/b.rs", ["src/b.rs::hidden"])];
    expect(isSelectionShown(selectSymbol(fmt.id), { viewKind: "file", canvasNodes: canvas, railSections: rail })).toBe(true);
    expect(isSelectionShown(selectSymbol("src/b.rs::hidden"), { viewKind: "workflow", canvasNodes: canvas })).toBe(true);
    expect(isSelectionShown(selectSymbol(row.id), { viewKind: "file", canvasNodes: canvas, railSections: rail })).toBe(true);
    expect(isSelectionShown(selectSymbol("src/missing.rs::x"), { viewKind: "workflow", canvasNodes: canvas })).toBe(false);
    expect(isSelectionShown(selectSymbol(fmt.id), { viewKind: "folder", canvasNodes: [] })).toBe(false);
  });

  it("reveals hidden rail rows, folded rail/drawer, Show N more, and folded Internal without promoting", () => {
    expect(
      revealTargetInFileView(
        row.id,
        { nodes: [], rail },
        [row, fmt],
        { internalOpen: true, railOpen: false, showAll: [] },
        "folded",
      ),
    ).toEqual({
      openInternal: false,
      openRail: true,
      openDrawer: false,
      scrollRailId: row.id,
      centerCanvas: false,
    });

    expect(
      revealTargetInFileView(
        extraRows[13].id,
        { nodes: [], rail },
        [row, ...extraRows],
        { internalOpen: true, railOpen: true, showAll: [] },
        "overlay",
      ),
    ).toEqual({
      openInternal: false,
      openRail: false,
      openDrawer: true,
      showAllCompartment: "types",
      scrollRailId: extraRows[13].id,
      centerCanvas: false,
    });

    expect(
      revealTargetInFileView(
        fmt.id,
        { nodes: [], rail: [] },
        [fmt],
        { internalOpen: false, railOpen: true, showAll: [] },
        "docked",
      ),
    ).toEqual({
      openInternal: true,
      openRail: false,
      openDrawer: false,
      centerCanvas: true,
    });
  });
});

describe("same-name siblings and visual look (spec §8.3, J1)", () => {
  const first = codeNode("src/report.rs::Report.fmt", {
    label: "fmt",
    filePath: "src/report.rs",
    lineRange: [9, 11],
  });
  const second = codeNode("src/report.rs::Display.fmt", {
    label: "fmt",
    filePath: "src/report.rs",
    lineRange: [13, 15],
  });
  const other = codeNode("src/report.rs::normalize", {
    label: "normalize",
    filePath: "src/report.rs",
    lineRange: [18, 20],
  });

  it("tags other symbols with the same name in File view and omits marks in Workflow", () => {
    const fileRes = sameNameSiblings([second, first, other], first, "file");
    expect(fileRes.name).toBe("fmt");
    expect(fileRes.others).toEqual([second]);
    expect(fileRes.tags.get(second.id)).toBe("2 of 2");
    expect(fileRes.tags.has(first.id)).toBe(false);

    const wfRes = sameNameSiblings([first, second], first, "workflow");
    expect(wfRes.others).toEqual([]);
    expect(wfRes.tags.size).toBe(0);
  });

  it("highlights the selected node or its collapsed group, dims unrelated edges, and marks siblings", () => {
    const edges: Edge[] = [
      { id: "e1", source: first.id, target: other.id },
      { id: "e2", source: second.id, target: other.id },
    ];
    const tags = new Map([[second.id, "2 of 2"]]);
    const styled = applySelectionLook([flowCard(first), flowCard(second), flowCard(other)], edges, first.id, {
      dimEdges: true,
      sameNameTags: tags,
    });
    expect(styled.activeNodeId).toBe(first.id);
    expect(styled.nodes.find((n) => n.id === first.id)?.selected).toBe(true);
    expect(styled.nodes.find((n) => n.id === second.id)?.data).toMatchObject({ sameNameTag: "2 of 2" });
    expect(styled.edges.map((e) => e.className)).toEqual(["selection-edge-active", "selection-edge-dimmed"]);

    const summary = summaryNode("group:file:src/report.rs", [first.id]);
    const collapsed = applySelectionLook([summary], [], first.id, { dimEdges: false });
    expect(collapsed.activeNodeId).toBe(summary.id);
    expect(collapsed.nodes[0].selected).toBe(true);
  });
});

describe("clicks and Escape ordering (spec §8.3, §8.4)", () => {
  it("opens File view only when double-clicking a symbol from another file", () => {
    expect(symbolDoubleClickAction("src/a.rs", { kind: "file", path: "src/a.rs" })).toBeNull();
    expect(symbolDoubleClickAction("src/b.rs", { kind: "file", path: "src/a.rs" })).toEqual({ openFile: "src/b.rs" });
    expect(symbolDoubleClickAction("src/a.rs", { kind: "workflow", rootId: "src/a.rs::main", rootLabel: "main" })).toEqual({
      openFile: "src/a.rs",
    });
  });

  it("handles re-export targets, wildcards, libraries, and unresolved chains", () => {
    const base: ReExportEntry = {
      label: "Button",
      kind: "function",
      isDefault: false,
      isTypeOnly: false,
      isAmbient: false,
      fromPath: "src/ui/index.ts",
    };
    const isFile = (p: string) => p.startsWith("src/");
    expect(
      reExportClickAction({ ...base, targetPath: "src/ui/Button.tsx", targetNodeId: "src/ui/Button.tsx::Button" }, isFile),
    ).toEqual({ kind: "open", path: "src/ui/Button.tsx", nodeId: "src/ui/Button.tsx::Button" });
    expect(reExportClickAction({ ...base, label: "*", targetPath: "src/ui/store.ts" }, isFile)).toEqual({
      kind: "open",
      path: "src/ui/store.ts",
    });
    expect(reExportClickAction({ ...base, fromPath: "react" }, isFile)).toEqual({ kind: "none" });
    expect(
      reExportClickAction({ ...base, targetPath: "src/mid.ts", chainUnresolved: true }, isFile),
    ).toMatchObject({ kind: "open", path: "src/mid.ts", unresolvedNote: expect.stringContaining("src/mid.ts") });
  });

  it("closes drawer, then cycle focus, then selection on Escape", () => {
    expect(resolveEscapeAction({ drawerOpen: true, hasCycleFocus: true, hasSelection: true })).toBe("drawer");
    expect(resolveEscapeAction({ drawerOpen: false, hasCycleFocus: true, hasSelection: true })).toBe("cycle");
    expect(resolveEscapeAction({ drawerOpen: false, hasCycleFocus: false, hasSelection: true })).toBe("selection");
    expect(resolveEscapeAction({ drawerOpen: false, hasCycleFocus: false, hasSelection: false })).toBe("none");
  });
});
