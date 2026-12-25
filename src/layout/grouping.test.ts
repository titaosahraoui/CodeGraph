import { describe, expect, it } from "vitest";
import type { CallEdge, CodeNode, GraphData } from "../types/graph";
import {
  FULL_GRAPH_COLLAPSE_THRESHOLD,
  collapsedGroupOf,
  fullGraphGrouping,
  groupDoubleClick,
  groupElements,
  summaryTooltip,
  type AggregatedFlowEdge,
  type GroupMode,
} from "./grouping";
import { layoutLeftToRight } from "./elkLayout";
import { FULL_HEURISTIC_OPACITY } from "../theme/tokens";
import { isPartialHeuristic, toFlowElements } from "./viewModel";

function codeNode(id: string, extra: Partial<CodeNode> = {}): CodeNode {
  return {
    id,
    label: id.split("::").pop()!,
    kind: "function",
    language: "rust",
    filePath: id.split("::")[0],
    lineRange: [1, 1],
    isEntryPoint: false,
    ...extra,
  };
}

function edge(source: string, target: string, order: number, extra: Partial<CallEdge> = {}): CallEdge {
  return {
    id: `${source}->${target}#${order}`,
    source,
    target,
    order,
    edgeKind: "call",
    contexts: [],
    isAwaited: false,
    resolution: "heuristic",
    isBackEdge: false,
    ...extra,
  };
}

// main.rs::main → db.rs::{open, query}; db.rs::query → db.rs::open; main → main.rs::log
const graph: GraphData = {
  nodes: [
    codeNode("src/main.rs::main", { isEntryPoint: true, entryKind: "main" }),
    codeNode("src/main.rs::log"),
    codeNode("src/db.rs::open"),
    codeNode("src/db.rs::query"),
  ],
  edges: [
    edge("src/main.rs::main", "src/db.rs::open", 1),
    edge("src/main.rs::main", "src/db.rs::query", 2),
    edge("src/db.rs::query", "src/db.rs::open", 1),
    edge("src/main.rs::main", "src/main.rs::log", 3),
  ],
  cycles: [],
};

function grouped(g: GraphData, mode: GroupMode, collapsed: string[] = [], rootId?: string) {
  return groupElements(toFlowElements(g, rootId), g, mode, new Set(collapsed));
}

describe("groupElements: file grouping", () => {
  it("wraps each file's nodes in a group node listed before its members", () => {
    const { nodes } = grouped(graph, "file");
    const groups = nodes.filter((n) => n.type === "group");
    expect(groups.map((g) => [g.id, g.data])).toMatchObject([
      ["group:file:src/main.rs", { groupId: "group:file:src/main.rs", path: "src/main.rs", memberCount: 2 }],
      ["group:file:src/db.rs", { groupId: "group:file:src/db.rs", path: "src/db.rs", memberCount: 2 }],
    ]);
    const parentOf = Object.fromEntries(nodes.map((n) => [n.id, n.parentId]));
    expect(parentOf["src/main.rs::main"]).toBe("group:file:src/main.rs");
    expect(parentOf["src/db.rs::query"]).toBe("group:file:src/db.rs");
    const index = (id: string) => nodes.findIndex((n) => n.id === id);
    expect(index("group:file:src/db.rs")).toBeLessThan(index("src/db.rs::open"));
  });

  it("leaves the file name to the group's header, and keeps members qualified: no container is drawn", () => {
    const g: GraphData = {
      ...graph,
      nodes: [codeNode("a.tsx::Comp.save", { language: "typescript", label: "save", ownerLabel: { label: "Comp" } })],
      edges: [],
    };
    const card = grouped(g, "file").nodes.find((n) => n.type === "code")!;
    expect(card.data).toMatchObject({ inFileGroup: true, label: "Comp.save" });
    expect(grouped(g, "none").nodes[0].data).not.toHaveProperty("inFileGroup");
  });

  it("leaves nodes and edges untouched without grouping", () => {
    const flat = toFlowElements(graph);
    expect(groupElements(flat, graph, "none", new Set())).toEqual(flat);
  });
});

describe("groupElements: container grouping", () => {
  const membersOf = (nodes: ReturnType<typeof grouped>["nodes"], groupId: string) =>
    nodes.filter((n) => n.parentId === groupId).map((n) => n.id);

  // main → Db.new (instantiates Db), main → Db.query → Db.query.helper (a nested fn), main → Session
  const classGraph: GraphData = {
    nodes: [
      codeNode("src/main.rs::main", { isEntryPoint: true, entryKind: "main" }),
      codeNode("src/db.rs::Db", { kind: "struct" }),
      codeNode("src/db.rs::Db.new", { kind: "method", parentId: "src/db.rs::Db" }),
      codeNode("src/db.rs::Db.query", { kind: "method", parentId: "src/db.rs::Db" }),
      codeNode("src/db.rs::Db.query.helper", { parentId: "src/db.rs::Db.query" }),
      codeNode("src/auth.rs::Session", { kind: "struct" }),
    ],
    edges: [
      edge("src/main.rs::main", "src/db.rs::Db.new", 1),
      edge("src/db.rs::Db.new", "src/db.rs::Db", 1, { edgeKind: "instantiate" }),
      edge("src/main.rs::main", "src/db.rs::Db.query", 2),
      edge("src/db.rs::Db.query", "src/db.rs::Db.query.helper", 1),
      edge("src/main.rs::main", "src/auth.rs::Session", 3, { edgeKind: "instantiate" }),
    ],
    cycles: [],
  };

  it("groups methods, their nested functions and the class itself under the class", () => {
    const { nodes } = grouped(classGraph, "container");
    const groups = nodes.filter((n) => n.type === "group");
    expect(groups.map((g) => [g.id, g.data.label, g.data.memberCount])).toEqual([
      ["group:container:src/db.rs::Db", "Db", 4],
    ]);
    expect(membersOf(nodes, "group:container:src/db.rs::Db")).toEqual([
      "src/db.rs::Db",
      "src/db.rs::Db.new",
      "src/db.rs::Db.query",
      "src/db.rs::Db.query.helper",
    ]);
    // Session has no member in the trace: a card, not a box around itself.
    expect(nodes.find((n) => n.id === "src/auth.rs::Session")?.parentId).toBeUndefined();
  });

  const UI = "src/Comp.tsx";
  const API = "src/api.ts";
  const ts = (id: string, extra: Partial<CodeNode> = {}) =>
    codeNode(id, { language: "typescript", label: id.split(/[:.]+/).pop()!, ...extra });
  // Comp wires its effect and its handler; the handler calls a method of the object literal `api`.
  const uiGraph: GraphData = {
    nodes: [
      ts(`${UI}::Comp`, { archetype: "component" }),
      ts(`${UI}::Comp.@effect`, {
        displayLabel: "effect (on id)",
        archetype: "effect",
        parentId: `${UI}::Comp`,
        ownerLabel: { label: "Comp" },
      }),
      ts(`${UI}::Comp.save`, { archetype: "handler", parentId: `${UI}::Comp`, ownerLabel: { label: "Comp" } }),
      ts(`${API}::api.post`, { kind: "method", parentId: `${API}::api`, ownerLabel: { label: "api" } }),
      ts(`${API}::api`, { kind: "value" }),
      ts("src/useIds.ts::useIds", { archetype: "hook" }),
    ],
    edges: [
      edge(`${UI}::Comp`, `${UI}::Comp.@effect`, 1, { edgeKind: "wire" }),
      edge(`${UI}::Comp`, `${UI}::Comp.save`, 2, { edgeKind: "wire" }),
      edge(`${UI}::Comp`, "src/useIds.ts::useIds", 3),
      edge(`${UI}::Comp.save`, `${API}::api.post`, 1),
    ],
    cycles: [],
  };

  it("puts a component beside its effect and handlers inside one box, so no edge runs from a box to its member", async () => {
    const { nodes, edges } = grouped(uiGraph, "container", [], `${UI}::Comp`);
    const box = `group:container:${UI}::Comp`;
    expect(membersOf(nodes, box)).toEqual([`${UI}::Comp`, `${UI}::Comp.@effect`, `${UI}::Comp.save`]);
    expect(edges.flatMap((e) => [e.source, e.target]).filter((id) => id.startsWith("group:"))).toEqual([]);
    const laid = await layoutLeftToRight(nodes, edges);
    const x = Object.fromEntries(laid.map((n) => [n.id, n.position.x]));
    expect(x[`${UI}::Comp`]).toBeLessThan(x[`${UI}::Comp.@effect`]);
  });

  it("leaves a container a plain card when all it holds is in a box of its own", () => {
    const nested: GraphData = {
      nodes: [
        ts(`${UI}::Comp`, { archetype: "component" }),
        ts(`${UI}::Comp.useInner`, { archetype: "hook", parentId: `${UI}::Comp` }),
        ts(`${UI}::Comp.useInner.@effect`, { archetype: "effect", parentId: `${UI}::Comp.useInner` }),
      ],
      edges: [
        edge(`${UI}::Comp`, `${UI}::Comp.useInner`, 1),
        edge(`${UI}::Comp.useInner`, `${UI}::Comp.useInner.@effect`, 1, { edgeKind: "wire" }),
      ],
      cycles: [],
    };
    const { nodes } = grouped(nested, "container", [], `${UI}::Comp`);
    expect(nodes.map((n) => [n.id, n.parentId])).toEqual([
      [`group:container:${UI}::Comp.useInner`, undefined],
      [`${UI}::Comp`, undefined],
      [`${UI}::Comp.useInner`, `group:container:${UI}::Comp.useInner`],
      [`${UI}::Comp.useInner.@effect`, `group:container:${UI}::Comp.useInner`],
    ]);
  });

  it("names members without their owner inside its box, and with it everywhere else", () => {
    const labels = (mode: GroupMode) =>
      grouped(uiGraph, mode, [], `${UI}::Comp`).nodes.flatMap((n) => (n.type === "code" ? [n.data.label] : []));
    expect(labels("container")).toEqual(["Comp", "effect (on id)", "save", "post", "useIds"]);
    expect(labels("none")).toEqual(["Comp", "Comp › effect (on id)", "Comp.save", "api.post", "useIds"]);
  });

  it("draws an ancestor the trace does not reach as a box only, and not at all in the other modes", () => {
    const { nodes } = grouped(uiGraph, "container", [], `${UI}::Comp`);
    expect(membersOf(nodes, `group:container:${API}::api`)).toEqual([`${API}::api.post`]);
    for (const mode of ["none", "file", "container"] as const) {
      const ids = grouped(uiGraph, mode, [], `${UI}::Comp`).nodes.map((n) => n.id);
      expect(ids).not.toContain(`${API}::api`);
    }
  });
});

describe("groupElements: collapsed groups", () => {
  const DB = "group:file:src/db.rs";
  const MAIN = "group:file:src/main.rs";

  it("replaces a collapsed group with one summary node carrying its member count", () => {
    const { nodes } = grouped(graph, "file", [DB]);
    expect(nodes.map((n) => [n.id, n.type])).toEqual([
      [MAIN, "group"],
      [DB, "summary"],
      ["src/main.rs::main", "code"],
      ["src/main.rs::log", "code"],
    ]);
    expect(nodes[1].data).toMatchObject({
      groupId: DB,
      label: "src/db.rs",
      memberCount: 2,
      memberIds: ["src/db.rs::open", "src/db.rs::query"],
    });
    expect(nodes[1].parentId).toBeUndefined();
  });

  it("draws one edge per neighbour with a call-count badge and no order labels, dropping edges inside the group", () => {
    const { edges } = grouped(graph, "file", [DB]);
    expect(edges.map((e) => [e.source, e.target, e.label])).toEqual([
      ["src/main.rs::main", DB, "×2"],
      ["src/main.rs::main", "src/main.rs::log", "3"],
    ]);
    expect(edges[0].data).toMatchObject({ aggregated: true, totalCount: 2 });
  });

  it("aggregates edges between two collapsed groups into one", () => {
    const { nodes, edges } = grouped(graph, "file", [DB, MAIN]);
    expect(nodes.map((n) => n.id)).toEqual([MAIN, DB]);
    expect(edges.map((e) => [e.id, e.source, e.target, e.label])).toEqual([[`${MAIN}->${DB}`, MAIN, DB, "×2"]]);
  });

  it("draws an aggregated edge as a return arc only when every merged call is a back-edge", () => {
    const cyclic: GraphData = {
      ...graph,
      edges: [
        ...graph.edges,
        edge("src/db.rs::open", "src/main.rs::main", 1, { isBackEdge: true }),
        edge("src/db.rs::query", "src/main.rs::main", 2, { isBackEdge: true }),
      ],
    };
    const { edges } = grouped(cyclic, "file", [DB]);
    const back = edges.find((e) => e.source === DB)!;
    expect(back).toMatchObject({ target: "src/main.rs::main", type: "back", data: { backEdge: true, totalCount: 2 } });
    expect(back.label).toBe("↺ ×2");
    const forward = edges.find((e) => e.target === DB)!;
    expect(forward.type).toBeUndefined();
    expect(forward.label).toMatch(/^×\d+$/);
  });

  it("fades a summary edge that is all guesses, as any other edge, and tells a partly guessed one apart", () => {
    const [MAIN_FN, OPEN, QUERY] = ["src/main.rs::main", "src/db.rs::open", "src/db.rs::query"];
    const summaryOf = (...resolutions: CallEdge["resolution"][]) => {
      const edges = resolutions.map((resolution, i) => edge(MAIN_FN, i ? QUERY : OPEN, i + 1, { resolution }));
      return grouped({ ...graph, edges }, "file", [DB]).edges[0] as AggregatedFlowEdge;
    };
    const opacityAndRing = (e: AggregatedFlowEdge) => [e.style?.opacity, isPartialHeuristic(e.data!)];
    expect(opacityAndRing(summaryOf("heuristic", "heuristic"))).toEqual([FULL_HEURISTIC_OPACITY, false]);
    expect(opacityAndRing(summaryOf("heuristic", "lsp"))).toEqual([undefined, true]);
    expect(opacityAndRing(summaryOf("lsp", "lsp"))).toEqual([undefined, false]);
  });

  it("merges every edge kind between two ends into one neutral edge, and breaks the count down on hover", () => {
    const [MAIN_FN, OPEN, QUERY] = ["src/main.rs::main", "src/db.rs::open", "src/db.rs::query"];
    const mixed: GraphData = {
      ...graph,
      edges: [
        edge(MAIN_FN, OPEN, 1),
        edge(MAIN_FN, OPEN, 2, { edgeKind: "wire" }),
        edge(MAIN_FN, QUERY, 3, { edgeKind: "render" }),
        edge(MAIN_FN, QUERY, 4),
        edge(MAIN_FN, QUERY, 5, { edgeKind: "dispatch", isBackEdge: true }),
        edge(MAIN_FN, QUERY, 6, { edgeKind: "instantiate", resolution: "lsp" }),
      ],
    };
    const { edges } = grouped(mixed, "file", [DB]);
    expect(edges).toHaveLength(1);
    const summary = edges[0] as AggregatedFlowEdge;
    expect(summary).toMatchObject({ source: MAIN_FN, target: DB, label: "×6" });
    expect(summary.style?.stroke).toBe("var(--import-value)");
    expect(summary.type).toBeUndefined();
    expect(summaryTooltip(summary.data!)).toBe(
      "main → src/db.rs\n2 call · 1 render · 1 instantiate · 1 dispatch · 1 wire\n1/6 back-edge\n5/6 heuristic",
    );
  });

  it("hides the +N more stubs of collapsed members", () => {
    const truncated: GraphData = { ...graph, truncated: [{ nodeId: "src/db.rs::open", hiddenCount: 4 }] };
    const expanded = grouped(truncated, "file");
    expect(expanded.nodes.find((n) => n.id === "stub:src/db.rs::open")?.parentId).toBe(DB);
    const { nodes, edges } = grouped(truncated, "file", [DB]);
    expect(nodes.some((n) => n.type === "stub")).toBe(false);
    expect(edges.some((e) => e.target.startsWith("stub:"))).toBe(false);
  });
});

describe("fullGraphGrouping", () => {
  function bigGraph(nodeCount: number): GraphData {
    const nodes = Array.from({ length: nodeCount }, (_, i) => codeNode(`src/f${i % 3}.rs::fn${i}`));
    return { nodes, edges: [], cycles: [] };
  }

  it("opens small graphs ungrouped", () => {
    expect(fullGraphGrouping(graph)).toEqual({ mode: "none", collapsed: new Set() });
    expect(fullGraphGrouping(bigGraph(FULL_GRAPH_COLLAPSE_THRESHOLD)).mode).toBe("none");
  });

  it("opens graphs above about 1,500 nodes collapsed by file", () => {
    expect(FULL_GRAPH_COLLAPSE_THRESHOLD).toBe(1500);
    expect(fullGraphGrouping(bigGraph(1501))).toEqual({
      mode: "file",
      collapsed: new Set(["group:file:src/f0.rs", "group:file:src/f1.rs", "group:file:src/f2.rs"]),
    });
  });
});

describe("layoutLeftToRight with groups", () => {
  /** Absolute positions: React Flow places children relative to their parent. */
  function absolute(nodes: { id: string; parentId?: string; position: { x: number; y: number } }[]) {
    const byId = new Map(nodes.map((n) => [n.id, n]));
    const at = (id: string): { x: number; y: number } => {
      const n = byId.get(id)!;
      const parent = n.parentId ? at(n.parentId) : { x: 0, y: 0 };
      return { x: parent.x + n.position.x, y: parent.y + n.position.y };
    };
    return Object.fromEntries(nodes.map((n) => [n.id, at(n.id)]));
  }

  it("lays groups out as compound nodes that still read left to right", async () => {
    const { nodes, edges } = grouped(graph, "file");
    const laid = await layoutLeftToRight(nodes, edges);
    const pos = absolute(laid);
    expect(pos["src/main.rs::main"].x).toBeLessThan(pos["src/db.rs::query"].x);
    expect(pos["src/db.rs::query"].x).toBeLessThan(pos["src/db.rs::open"].x);
    expect(pos["src/main.rs::main"].x).toBeLessThan(pos["src/main.rs::log"].x);

    const db = laid.find((n) => n.id === "group:file:src/db.rs")!;
    expect(db.width).toBeGreaterThan(0);
    expect(db.height).toBeGreaterThan(0);
    for (const child of laid.filter((n) => n.parentId === db.id)) {
      expect(child.position.x).toBeGreaterThanOrEqual(0);
      expect(child.position.y).toBeGreaterThanOrEqual(0);
      expect(child.position.x).toBeLessThan(db.width!);
      expect(child.position.y).toBeLessThan(db.height!);
    }
  });

  it("places a collapsed group to the right of its caller", async () => {
    const { nodes, edges } = grouped(graph, "file", ["group:file:src/db.rs"]);
    const pos = absolute(await layoutLeftToRight(nodes, edges));
    expect(pos["src/main.rs::main"].x).toBeLessThan(pos["group:file:src/db.rs"].x);
  });
});

describe("groupDoubleClick", () => {
  const box = (mode: GroupMode) => grouped(uiTrace, mode).nodes.find((n) => n.type === "group")!.data;
  const uiTrace: GraphData = {
    nodes: [
      codeNode("src/Comp.tsx::Comp", { archetype: "component" }),
      codeNode("src/Comp.tsx::Comp.save", { parentId: "src/Comp.tsx::Comp" }),
    ],
    edges: [edge("src/Comp.tsx::Comp", "src/Comp.tsx::Comp.save", 1)],
    cycles: [],
  };

  it("opens the file from a file group's header, and collapses the group from the rest of its box", () => {
    expect(groupDoubleClick(box("file"), true)).toEqual({ openFile: "src/Comp.tsx" });
    expect(groupDoubleClick(box("file"), false)).toBe("toggle");
  });

  it("collapses a container group from anywhere, as it does an expanded folder of the overview", () => {
    expect(groupDoubleClick(box("container"), true)).toBe("toggle");
    expect(groupDoubleClick({ path: "src/ui", collapsible: true }, true)).toBe("toggle");
  });

  it("opens a neighbouring file of a file view, but not the file already shown", () => {
    expect(groupDoubleClick({ side: "left", path: "src/a.ts" }, false)).toEqual({ openFile: "src/a.ts" });
    expect(groupDoubleClick({ side: "centre", path: "src/b.ts" }, true)).toBeNull();
  });
});

describe("collapsedGroupOf", () => {
  it("finds the collapsed group a node is hidden in", () => {
    const { nodes } = grouped(graph, "file", ["group:file:src/db.rs"]);
    expect(collapsedGroupOf(nodes, "src/db.rs::query")).toBe("group:file:src/db.rs");
    expect(collapsedGroupOf(nodes, "src/main.rs::log")).toBeUndefined();
    expect(collapsedGroupOf(nodes, "src/db.rs::missing")).toBeUndefined();
  });
});
