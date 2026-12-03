import { describe, expect, it } from "vitest";
import type { CallEdge, CodeNode, GraphData } from "../types/graph";
import { FULL_GRAPH_COLLAPSE_THRESHOLD, fullGraphGrouping, groupElements, groupIdOf } from "./grouping";
import { layoutLeftToRight } from "./elkLayout";
import { toFlowElements } from "./viewModel";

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

function grouped(g: GraphData, mode: "none" | "file" | "class", collapsed: string[] = []) {
  return groupElements(toFlowElements(g), g, mode, new Set(collapsed));
}

describe("groupElements: file grouping", () => {
  it("wraps each file's nodes in a group node listed before its members", () => {
    const { nodes } = grouped(graph, "file");
    const groups = nodes.filter((n) => n.type === "group");
    expect(groups.map((g) => [g.id, g.data])).toEqual([
      ["group:file:src/main.rs", { groupId: "group:file:src/main.rs", label: "src/main.rs", memberCount: 2 }],
      ["group:file:src/db.rs", { groupId: "group:file:src/db.rs", label: "src/db.rs", memberCount: 2 }],
    ]);
    const parentOf = Object.fromEntries(nodes.map((n) => [n.id, n.parentId]));
    expect(parentOf["src/main.rs::main"]).toBe("group:file:src/main.rs");
    expect(parentOf["src/db.rs::query"]).toBe("group:file:src/db.rs");
    const index = (id: string) => nodes.findIndex((n) => n.id === id);
    expect(index("group:file:src/db.rs")).toBeLessThan(index("src/db.rs::open"));
  });

  it("leaves nodes and edges untouched without grouping", () => {
    const flat = toFlowElements(graph);
    expect(groupElements(flat, graph, "none", new Set())).toEqual(flat);
  });
});

describe("groupElements: class grouping", () => {
  // main → Db::new (instantiates Db), main → Db::query → Db::query::helper (a nested fn)
  const classGraph: GraphData = {
    nodes: [
      codeNode("src/main.rs::main", { isEntryPoint: true, entryKind: "main" }),
      codeNode("src/db.rs::Db", { kind: "struct" }),
      codeNode("src/db.rs::Db::new", { kind: "method", parentId: "src/db.rs::Db" }),
      codeNode("src/db.rs::Db::query", { kind: "method", parentId: "src/db.rs::Db" }),
      codeNode("src/db.rs::Db::query::helper", { parentId: "src/db.rs::Db::query" }),
    ],
    edges: [
      edge("src/main.rs::main", "src/db.rs::Db::new", 1),
      edge("src/db.rs::Db::new", "src/db.rs::Db", 1, { edgeKind: "instantiate" }),
      edge("src/main.rs::main", "src/db.rs::Db::query", 2),
      edge("src/db.rs::Db::query", "src/db.rs::Db::query::helper", 1),
    ],
    cycles: [],
  };

  it("groups methods, their nested functions and the class itself under the class", () => {
    const { nodes } = grouped(classGraph, "class");
    const groups = nodes.filter((n) => n.type === "group");
    expect(groups.map((g) => [g.id, g.data.label, g.data.memberCount])).toEqual([
      ["group:class:src/db.rs::Db", "Db", 4],
    ]);
    const parentOf = Object.fromEntries(nodes.map((n) => [n.id, n.parentId]));
    expect(parentOf).toMatchObject({
      "src/db.rs::Db": "group:class:src/db.rs::Db",
      "src/db.rs::Db::new": "group:class:src/db.rs::Db",
      "src/db.rs::Db::query::helper": "group:class:src/db.rs::Db",
    });
    expect(parentOf["src/main.rs::main"]).toBeUndefined();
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
    expect(nodes[1].data).toEqual({ groupId: DB, label: "src/db.rs", memberCount: 2 });
    expect(nodes[1].parentId).toBeUndefined();
  });

  it("draws one edge per neighbour with a call-count badge and no order labels, dropping edges inside the group", () => {
    const { edges } = grouped(graph, "file", [DB]);
    expect(edges.map((e) => [e.source, e.target, e.label])).toEqual([
      ["src/main.rs::main", DB, "×2"],
      ["src/main.rs::main", "src/main.rs::log", "3"],
    ]);
    expect(edges[0].data).toMatchObject({ aggregated: true, callCount: 2 });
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
    expect(back).toMatchObject({ target: "src/main.rs::main", type: "back", data: { backEdge: true, callCount: 2 } });
    expect(back.label).toBe("↺ ×2");
    const forward = edges.find((e) => e.target === DB)!;
    expect(forward.type).toBeUndefined();
    expect(forward.label).toMatch(/^×\d+$/);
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

describe("groupIdOf", () => {
  it("names the group a node is drawn in, matching groupElements", () => {
    const { nodes } = grouped(graph, "file");
    const query = nodes.find((n) => n.id === "src/db.rs::query")!;
    expect(groupIdOf(graph, "src/db.rs::query", "file")).toBe(query.parentId);
    expect(groupIdOf(graph, "src/db.rs::query", "none")).toBeUndefined();
    expect(groupIdOf(graph, "src/db.rs::missing", "file")).toBeUndefined();
  });

  it("leaves free functions ungrouped under class grouping", () => {
    expect(groupIdOf(graph, "src/main.rs::main", "class")).toBeUndefined();
  });
});
