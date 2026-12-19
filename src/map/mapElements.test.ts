import { describe, expect, it } from "vitest";
import type { CallEdge, CodeNode } from "../types/graph";
import type { FileView, MapNode, MapView } from "../types/structure";
import { fileViewElements, importTooltip, structuralElements } from "./mapElements";

const mapNode = (over: Partial<MapNode> & Pick<MapNode, "id" | "kind" | "role">): MapNode => ({
  label: over.id,
  path: over.id.split(":")[1],
  fileCount: 0,
  expandable: false,
  expanded: false,
  outside: false,
  ...over,
});

describe("structuralElements", () => {
  const view: MapView = {
    nodes: [
      mapNode({ id: "file:app.ts", kind: "file", role: "entry", column: 0 }),
      mapNode({ id: "dir:routers", kind: "folder", role: "router", column: 2, expandable: true, fileCount: 2 }),
      mapNode({ id: "dir:mix", kind: "folder", role: "mixed" }),
      mapNode({ id: "dir:ctl", kind: "folder", role: "controller", column: 3, expanded: true, fileCount: 3 }),
      mapNode({ id: "file:ctl/a.ts", kind: "file", role: "controller", column: 3, parentId: "dir:ctl" }),
      mapNode({ id: "more:ctl", kind: "more", role: "mixed", parentId: "dir:ctl", fileCount: 2 }),
    ],
    edges: [
      {
        id: "file:app.ts->dir:routers",
        source: "file:app.ts",
        target: "dir:routers",
        names: ["a", "b"],
        mode: "static",
        isTypeOnly: false,
      },
      {
        id: "file:app.ts->dir:mix",
        source: "file:app.ts",
        target: "dir:mix",
        names: [],
        mode: "lazy",
        isTypeOnly: false,
      },
    ],
  };

  it("puts nodes in role columns and lets other/mixed float", () => {
    const { nodes } = structuralElements(view);
    const column = (id: string) => nodes.find((n) => n.id === id)?.data.column;
    expect(column("file:app.ts")).toBe(0);
    expect(column("dir:routers")).toBe(2);
    expect(column("dir:ctl")).toBe(3);
    expect(column("dir:mix")).toBeUndefined();
  });

  it("draws an expanded folder as a group before its members, which carry no column of their own", () => {
    const { nodes } = structuralElements(view);
    const ids = nodes.map((n) => n.id);
    expect(ids.indexOf("dir:ctl")).toBeLessThan(ids.indexOf("file:ctl/a.ts"));
    const group = nodes.find((n) => n.id === "dir:ctl")!;
    expect(group).toMatchObject({ type: "group", data: { collapsible: true, memberCount: 1, role: "controller" } });
    const member = nodes.find((n) => n.id === "file:ctl/a.ts")!;
    expect(member).toMatchObject({ parentId: "dir:ctl", type: "file" });
    expect(member.data.column).toBeUndefined();
    expect(nodes.find((n) => n.id === "more:ctl")?.type).toBe("more");
  });

  it("encodes structural ImportEdge matrix (mode × isTypeOnly) and distinguishes empty-name tooltips", () => {
    const { edges } = structuralElements({
      nodes: view.nodes,
      edges: [
        { id: "e1", source: "file:app.ts", target: "dir:routers", names: ["a"], mode: "static", isTypeOnly: false },
        { id: "e2", source: "file:app.ts", target: "dir:mix", names: [], mode: "lazy", isTypeOnly: false },
        { id: "e3", source: "file:app.ts", target: "dir:ctl", names: [], mode: "mixed", isTypeOnly: false },
        { id: "e4", source: "file:app.ts", target: "dir:routers", names: ["T"], mode: "static", isTypeOnly: true },
        { id: "e5", source: "file:app.ts", target: "dir:mix", names: [], mode: "lazy", isTypeOnly: true },
        { id: "e6", source: "file:app.ts", target: "dir:ctl", names: ["U"], mode: "mixed", isTypeOnly: true },
      ],
    });
    expect(edges[0].style).toMatchObject({ stroke: "var(--import-value)", strokeWidth: 1.8 });
    expect(edges[0].style?.strokeDasharray).toBeUndefined();
    expect(edges[0].markerEnd).toBe("url(#cg-end-filledTriangle-import-value)");

    expect(edges[1].style).toMatchObject({ stroke: "var(--import-value)", strokeWidth: 1.8, strokeDasharray: "6 4" });
    expect(edges[2].style).toMatchObject({ stroke: "var(--import-value)", strokeWidth: 1.8, strokeDasharray: "8 3 2 3" });

    expect(edges[3].style).toMatchObject({
      stroke: "var(--edge-typeRef)",
      strokeWidth: 1.25,
      opacity: 0.78,
      strokeDasharray: "3 4",
    });
    expect(edges[3].markerEnd).toBe("url(#cg-end-hollowTriangle-typeRef)");
    expect(edges[4].style?.strokeDasharray).toBe("1.5 3.5");
    expect(edges[5].style?.strokeDasharray).toBe("5 3 1.5 3");

    expect(importTooltip({ names: ["a", "b"], mode: "static", isTypeOnly: false })).toBe("a, b");
    expect(importTooltip({ names: [], mode: "static", isTypeOnly: false })).toBe("(side effect)");
    expect(importTooltip({ names: [], mode: "lazy", isTypeOnly: false })).toBe("(dynamic module) (lazy)");
    expect(importTooltip({ names: [], mode: "mixed", isTypeOnly: false })).toBe("(side effect + dynamic) (mixed)");
    expect(importTooltip({ names: ["Props"], mode: "mixed", isTypeOnly: true })).toBe("Props (type, mixed)");
  });
});

describe("fileViewElements", () => {
  const fn = (id: string, filePath: string): CodeNode => ({
    id,
    label: id.split("::")[1],
    kind: "function",
    language: "typescript",
    filePath,
    lineRange: [1, 2],
    isEntryPoint: false,
  });
  const call = (source: string, target: string): CallEdge => ({
    id: `${source}->${target}#1`,
    source,
    target,
    order: 1,
    edgeKind: "call",
    contexts: [],
    isAwaited: false,
    resolution: "heuristic",
    isBackEdge: false,
  });
  const view: FileView = {
    filePath: "ctl.ts",
    nodes: [fn("ctl.ts::list", "ctl.ts"), fn("ctl.ts::helper", "ctl.ts")],
    outgoing: [fn("svc.ts::getAdmins", "svc.ts")],
    incoming: [fn("router.ts::wire", "router.ts")],
    edges: [
      call("ctl.ts::list", "ctl.ts::helper"),
      call("ctl.ts::list", "svc.ts::getAdmins"),
      call("router.ts::wire", "ctl.ts::list"),
    ],
  };

  it("groups used-by files on the left, the focused file in the centre and called files on the right", () => {
    const { nodes } = fileViewElements(view);
    const group = (id: string) => nodes.find((n) => n.id === id)!;
    expect(group("left:router.ts").data).toMatchObject({ side: "left", column: 0, memberCount: 1 });
    expect(group("centre:ctl.ts").data).toMatchObject({ side: "centre", column: 1, memberCount: 2 });
    expect(group("right:svc.ts").data).toMatchObject({ side: "right", column: 2, path: "svc.ts" });
    expect(nodes.find((n) => n.id === "svc.ts::getAdmins")).toMatchObject({ parentId: "right:svc.ts" });
  });

  it("draws every call, internal and crossing, keyed by edgeKind and without step numbers", () => {
    const { edges } = fileViewElements(view);
    expect(edges.map((e) => e.id).sort()).toEqual([
      "ctl.ts::list->ctl.ts::helper#call",
      "ctl.ts::list->svc.ts::getAdmins#call",
      "router.ts::wire->ctl.ts::list#call",
    ]);
    expect(edges.every((e) => e.label === "")).toBe(true);
  });

  it("uses shortest unique trailing path suffixes on file-view group headers", () => {
    const collided: FileView = {
      filePath: "src/a/index.ts",
      nodes: [fn("src/a/index.ts::list", "src/a/index.ts")],
      outgoing: [fn("src/b/index.ts::get", "src/b/index.ts")],
      incoming: [],
      edges: [],
    };
    const { nodes } = fileViewElements(collided);
    expect(nodes.find((n) => n.id === "centre:src/a/index.ts")?.data).toMatchObject({
      label: "a/index.ts (this file)",
    });
    expect(nodes.find((n) => n.id === "right:src/b/index.ts")?.data).toMatchObject({
      label: "b/index.ts",
    });
  });

  it("keeps a function both used by and called on the right only once", () => {
    const both = fn("b.ts::f", "b.ts");
    const { nodes } = fileViewElements({ ...view, incoming: [both], outgoing: [both] });
    expect(nodes.filter((n) => n.id === "b.ts::f")).toHaveLength(1);
  });
});
