import { describe, expect, it } from "vitest";
import type { CodeNode, GraphData } from "../types/graph";
import { toFlowElements } from "./viewModel";
import { layoutLeftToRight } from "./elkLayout";

function codeNode(id: string, extra: Partial<CodeNode> = {}): CodeNode {
  return {
    id,
    label: id.split("::")[1],
    kind: "function",
    language: "rust",
    filePath: id.split("::")[0],
    lineRange: [1, 1],
    isEntryPoint: false,
    ...extra,
  };
}

function edge(source: string, target: string, order: number) {
  return {
    id: `${source}->${target}#${order}`,
    source,
    target,
    order,
    edgeKind: "call" as const,
    contexts: [],
    isAwaited: false,
    resolution: "heuristic" as const,
    isBackEdge: false,
  };
}

const graph: GraphData = {
  nodes: [
    codeNode("src/main.rs::main", { isEntryPoint: true, entryKind: "main" }),
    codeNode("src/main.rs::a"),
    codeNode("src/main.rs::b"),
  ],
  edges: [edge("src/main.rs::main", "src/main.rs::a", 1), edge("src/main.rs::a", "src/main.rs::b", 1), edge("src/main.rs::main", "src/main.rs::b", 2)],
  cycles: [],
};

describe("toFlowElements", () => {
  it("makes one flow node per code node, carrying the code node", () => {
    const { nodes } = toFlowElements(graph);
    expect(nodes.map((n) => n.id)).toEqual(["src/main.rs::main", "src/main.rs::a", "src/main.rs::b"]);
    expect(nodes[0].type).toBe("code");
    expect(nodes[0].data.node.entryKind).toBe("main");
  });

  it("labels each edge with its step number", () => {
    const { edges } = toFlowElements(graph);
    expect(edges.map((e) => [e.id, e.source, e.target, e.label])).toEqual([
      ["src/main.rs::main->src/main.rs::a#1", "src/main.rs::main", "src/main.rs::a", "1"],
      ["src/main.rs::a->src/main.rs::b#1", "src/main.rs::a", "src/main.rs::b", "1"],
      ["src/main.rs::main->src/main.rs::b#2", "src/main.rs::main", "src/main.rs::b", "2"],
    ]);
  });
});

describe("layoutLeftToRight", () => {
  it("places callers left of their callees", async () => {
    const { nodes, edges } = toFlowElements(graph);
    const laid = await layoutLeftToRight(nodes, edges);
    const x = Object.fromEntries(laid.map((n) => [n.id, n.position.x]));
    expect(x["src/main.rs::main"]).toBeLessThan(x["src/main.rs::a"]);
    expect(x["src/main.rs::a"]).toBeLessThan(x["src/main.rs::b"]);
  });

  it("keeps every node", async () => {
    const { nodes, edges } = toFlowElements(graph);
    expect((await layoutLeftToRight(nodes, edges)).map((n) => n.id).sort()).toEqual(nodes.map((n) => n.id).sort());
  });
});
