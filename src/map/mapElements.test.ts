import { describe, expect, it } from "vitest";
import type { MapEdge, MapNode, MapView } from "../types/structure";
import { importTooltip, mapInView, structuralElements } from "./mapElements";

const mapNode = (over: Partial<MapNode> & Pick<MapNode, "id" | "kind" | "role">): MapNode => ({
  label: over.id,
  path: over.id.split(":")[1],
  fileCount: 0,
  expandable: false,
  expanded: false,
  outside: false,
  typeOnly: false,
  unreached: false,
  ...over,
});

const importEdge = (source: string, target: string, isTypeOnly = false): MapEdge => ({
  id: `${source}->${target}${isTypeOnly ? "#type" : ""}`,
  source,
  target,
  names: ["x"],
  mode: "static",
  isTypeOnly,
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
    expect(group).toMatchObject({ type: "group", data: { collapsible: true, memberCount: 3, role: "controller" } });
    const member = nodes.find((n) => n.id === "file:ctl/a.ts")!;
    expect(member).toMatchObject({ parentId: "dir:ctl", type: "file" });
    expect(member.data.column).toBeUndefined();
    expect(nodes.find((n) => n.id === "more:ctl")?.type).toBe("more");
  });

  it("draws a type-only edge beside the value edge between the same two nodes", () => {
    const { edges } = structuralElements({
      nodes: view.nodes,
      edges: [
        importEdge("file:app.ts", "dir:routers"),
        importEdge("file:app.ts", "dir:routers", true),
        importEdge("file:app.ts", "dir:mix", true),
      ],
    });
    expect(edges.map((e) => e.data?.beside)).toEqual([false, true, false]);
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
    expect(edges[0].markerEnd).toBe("cg-end-filledTriangle-import-value");

    expect(edges[1].style).toMatchObject({ stroke: "var(--import-value)", strokeWidth: 1.8, strokeDasharray: "6 4" });
    expect(edges[2].style).toMatchObject({ stroke: "var(--import-value)", strokeWidth: 1.8, strokeDasharray: "8 3 2 3" });

    expect(edges[3].style).toMatchObject({
      stroke: "var(--edge-typeRef)",
      strokeWidth: 1.25,
      opacity: 0.78,
      strokeDasharray: "3 4",
    });
    expect(edges[3].markerEnd).toBe("cg-end-hollowTriangle-typeRef");
    expect(edges[4].style?.strokeDasharray).toBe("1.5 3.5");
    expect(edges[5].style?.strokeDasharray).toBe("5 3 1.5 3");

    expect(importTooltip({ names: ["a", "b"], mode: "static", isTypeOnly: false })).toBe("a, b");
    expect(importTooltip({ names: [], mode: "static", isTypeOnly: false })).toBe("(side effect)");
    expect(importTooltip({ names: [], mode: "lazy", isTypeOnly: false })).toBe("(dynamic module) (lazy)");
    expect(importTooltip({ names: [], mode: "mixed", isTypeOnly: false })).toBe("(side effect + dynamic) (mixed)");
    expect(importTooltip({ names: ["Props"], mode: "mixed", isTypeOnly: true })).toBe("Props (type, mixed)");
  });
});

describe("mapInView: the Types toggle", () => {
  const overview: MapView = {
    nodes: [
      mapNode({ id: "file:main.ts", kind: "file", role: "entry" }),
      mapNode({ id: "dir:lib", kind: "folder", role: "mixed", expanded: true, fileCount: 5 }),
      mapNode({ id: "file:lib/save.ts", kind: "file", role: "other", parentId: "dir:lib" }),
      mapNode({ id: "file:lib/user.types.ts", kind: "file", role: "types", parentId: "dir:lib", typeOnly: true }),
      mapNode({ id: "file:lib/clock.ts", kind: "file", role: "other", parentId: "dir:lib", typeOnly: true }),
      mapNode({ id: "dir:time", kind: "folder", role: "mixed", typeOnly: true }),
      mapNode({ id: "more:lib", kind: "more", role: "mixed", label: "+2 more", parentId: "dir:lib", fileCount: 2 }),
    ],
    edges: [
      importEdge("file:main.ts", "file:lib/save.ts"),
      importEdge("file:main.ts", "file:lib/save.ts", true),
      importEdge("file:main.ts", "file:lib/user.types.ts", true),
      importEdge("file:main.ts", "file:lib/clock.ts", true),
      importEdge("file:lib/clock.ts", "dir:time"),
    ],
  };
  const ids = (view: MapView) => view.nodes.map((n) => n.id);

  it("shows everything while on, with nothing to hint at", () => {
    expect(mapInView(overview, true)).toEqual({ view: overview, hiddenTypeEdges: 0 });
  });

  it("overview, off: hides type-only edges and all that only they bring in, and counts the edges", () => {
    const { view, hiddenTypeEdges } = mapInView(overview, false);
    expect(ids(view)).toEqual(["file:main.ts", "dir:lib", "file:lib/save.ts", "more:lib"]);
    expect(view.edges.map((e) => e.id)).toEqual(["file:main.ts->file:lib/save.ts"]);
    expect(hiddenTypeEdges).toBe(3);
  });

  it("overview, off: '+N more' takes in hidden code files but never hidden types files", () => {
    const more = mapInView(overview, false).view.nodes.find((n) => n.id === "more:lib");
    expect(more).toMatchObject({ fileCount: 3, label: "+3 more" });
  });

  it("overview, off: a folder with nothing else left out still gets its '+N more'", () => {
    const { view } = mapInView({ ...overview, nodes: overview.nodes.filter((n) => n.kind !== "more") }, false);
    expect(view.nodes.find((n) => n.id === "more:lib")).toMatchObject({
      kind: "more",
      label: "+1 more",
      fileCount: 1,
      parentId: "dir:lib",
    });
  });

  it("folder view, off: keeps the folder's own types and barrel files, hides type-only outside folders", () => {
    const folder: MapView = {
      nodes: [
        mapNode({ id: "file:ui/index.ts", kind: "file", role: "barrel" }),
        mapNode({ id: "file:ui/types.ts", kind: "file", role: "types" }),
        mapNode({ id: "file:ui/Card.tsx", kind: "file", role: "component" }),
        mapNode({ id: "dir:lib", kind: "folder", role: "util", outside: true }),
        mapNode({ id: "dir:contracts", kind: "folder", role: "types", outside: true, typeOnly: true }),
      ],
      edges: [
        importEdge("file:ui/Card.tsx", "file:ui/types.ts", true),
        importEdge("file:ui/Card.tsx", "dir:lib"),
        importEdge("file:ui/Card.tsx", "dir:contracts", true),
      ],
    };
    const { view, hiddenTypeEdges } = mapInView(folder, false);
    expect(ids(view)).toEqual(["file:ui/index.ts", "file:ui/types.ts", "file:ui/Card.tsx", "dir:lib"]);
    expect(view.edges.map((e) => e.target)).toEqual(["dir:lib"]);
    expect(hiddenTypeEdges).toBe(2);
  });
});
