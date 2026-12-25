import { describe, expect, it } from "vitest";
import type { CallEdge, CodeNode, GraphData } from "../types/graph";
import { nodeDetails, panelNodeIn } from "./nodeDetails";

function codeNode(id: string, line = 1): CodeNode {
  return {
    id,
    label: id.split("::").pop()!,
    kind: "function",
    language: "rust",
    filePath: id.split("::")[0],
    lineRange: [line, line + 2],
    isEntryPoint: false,
  };
}

function edge(source: string, target: string, order: number): CallEdge {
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
  };
}

// main → greet (1), main → name (2), main → greet (3); test → greet; greet → shout
const graph: GraphData = {
  nodes: [
    codeNode("src/main.rs::main", 1),
    codeNode("src/main.rs::greet", 5),
    codeNode("src/main.rs::name", 9),
    codeNode("src/main.rs::shout", 13),
    codeNode("src/lib.rs::test_greet", 1),
  ],
  edges: [
    edge("src/main.rs::main", "src/main.rs::greet", 1),
    edge("src/main.rs::main", "src/main.rs::name", 2),
    edge("src/main.rs::main", "src/main.rs::greet", 3),
    edge("src/lib.rs::test_greet", "src/main.rs::greet", 1),
    edge("src/main.rs::greet", "src/main.rs::shout", 1),
  ],
  cycles: [],
};

const ids = (calls: { node: CodeNode }[]) => calls.map((c) => c.node.id);

describe("nodeDetails", () => {
  it("keeps project relationships even for a symbol absent from the workflow", () => {
    const greet = "src/main.rs::greet";
    const workflow = { nodes: [graph.nodes[0]], edges: [], cycles: [] };
    const details = nodeDetails(graph, greet, workflow)!;
    expect(details.incoming).toHaveLength(2);
    expect(details.outgoing).toHaveLength(1);
    expect([...details.incoming, ...details.outgoing].every(row => row.outsideTrace)).toBe(true);
  });

  it("matches trace sites by edge identity and updates confidence with the project", () => {
    const [call, , repeated] = graph.edges;
    const workflow = { ...graph, edges: [call, repeated] };
    const details = nodeDetails(graph, call.target, workflow)!;
    expect(details.incoming).toMatchObject([
      { outsideTrace: true, guessed: true },
      { outsideTrace: false, orders: [1, 3], guessed: true },
    ]);
    const upgraded: GraphData = { ...graph, edges: [{ ...call, resolution: "lsp" }] };
    const updated = nodeDetails(upgraded, call.target, workflow)!;
    expect(updated.incoming).toHaveLength(1);
    expect(updated.incoming[0].guessed).toBeFalsy();
    expect(updated.outgoing).toEqual([]);
  });

  it("lists callees in call order, with every step number of repeated calls", () => {
    const details = nodeDetails(graph, "src/main.rs::main")!;
    expect(details.outgoing.map((c) => [c.node.id, c.orders])).toEqual([
      ["src/main.rs::greet", [1, 3]],
      ["src/main.rs::name", [2]],
    ]);
    expect(details.incoming).toEqual([]);
  });

  it("lists callers once each, by file then line", () => {
    const details = nodeDetails(graph, "src/main.rs::greet")!;
    expect(ids(details.incoming)).toEqual(["src/lib.rs::test_greet", "src/main.rs::main"]);
    expect(ids(details.outgoing)).toEqual(["src/main.rs::shout"]);
    expect(details.node.id).toBe("src/main.rs::greet");
  });

  it("lists a neighbour once per edge kind, with its call sites and what they are for", () => {
    const [MAIN, GREET] = ["src/main.rs::main", "src/main.rs::greet"];
    const wired: GraphData = {
      ...graph,
      edges: [
        edge(MAIN, GREET, 2),
        { ...edge(MAIN, GREET, 1), edgeKind: "wire", detail: "onClick" },
        { ...edge(MAIN, GREET, 4), edgeKind: "wire", detail: "onBlur" },
        { ...edge(MAIN, GREET, 5), edgeKind: "wire", detail: "onClick" },
      ],
    };
    const rows = [
      { edgeKind: "wire", orders: [1, 4, 5], details: ["onBlur", "onClick"] },
      { edgeKind: "call", orders: [2], details: [] },
    ];
    expect(nodeDetails(wired, MAIN)!.outgoing).toMatchObject(rows);
    expect(nodeDetails(wired, GREET)!.incoming).toHaveLength(2);
  });

  it("is undefined for a node that is not in the graph", () => {
    expect(nodeDetails(graph, "src/main.rs::nope")).toBeUndefined();
  });

  it("lists owned methods separately from variant rows, sorted by file then line", () => {
    const owner: CodeNode = { ...codeNode("src/repo.rs::Repo", 1), kind: "struct" };
    const m2: CodeNode = { ...codeNode("src/b.rs::Repo.save", 4), kind: "method", parentId: owner.id };
    const m1: CodeNode = { ...codeNode("src/a.rs::Repo.load", 2), kind: "method", parentId: owner.id };
    const details = nodeDetails({ nodes: [owner, m2, m1], edges: [], cycles: [] }, owner.id)!;
    expect(details.methods?.map((m) => m.id)).toEqual([m1.id, m2.id]);
    expect(details.rows).toBeUndefined();
  });
});

describe("panelNodeIn", () => {
  const view = { nodes: [codeNode("src/main.rs::main"), codeNode("src/main.rs::greet")] };

  it("keeps the symbol in the panel when it lives in the file opened", () => {
    expect(panelNodeIn(view, "src/main.rs::greet", null)).toBe("src/main.rs::greet");
  });

  it("lets go of a symbol of another file", () => {
    expect(panelNodeIn(view, "src/lib.rs::test_greet", null)).toBeNull();
    expect(panelNodeIn(view, null, null)).toBeNull();
  });

  it("prefers the symbol the file was opened for", () => {
    expect(panelNodeIn(view, "src/main.rs::greet", "src/main.rs::main")).toBe("src/main.rs::main");
  });
});
