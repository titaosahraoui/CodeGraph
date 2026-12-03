import { describe, expect, it } from "vitest";
import type { CallEdge, CodeNode, GraphData } from "../types/graph";
import { BACK_EDGE_COLOR, RENDER_EDGE_COLOR, toFlowElements, type CallFlowEdge } from "./viewModel";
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

function edge(source: string, target: string, order: number, extra: Partial<CallEdge> = {}): CallEdge {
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
    ...extra,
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
    if (nodes[0].type === "code") {
      expect(nodes[0].data.node.entryKind).toBe("main");
    }
  });

  it("labels each edge with its step number", () => {
    const { edges } = toFlowElements(graph);
    expect(edges.map((e) => [e.id, e.source, e.target, e.label])).toEqual([
      ["src/main.rs::main->src/main.rs::a", "src/main.rs::main", "src/main.rs::a", "1"],
      ["src/main.rs::a->src/main.rs::b", "src/main.rs::a", "src/main.rs::b", "1"],
      ["src/main.rs::main->src/main.rs::b", "src/main.rs::main", "src/main.rs::b", "2"],
    ]);
  });

  it('creates "+N more" stub nodes and continuation edges for truncated nodes', () => {
    const truncatedGraph: GraphData = {
      nodes: [codeNode("src/main.rs::main", { isEntryPoint: true, entryKind: "main" }), codeNode("src/main.rs::a")],
      edges: [edge("src/main.rs::main", "src/main.rs::a", 1)],
      cycles: [],
      truncated: [
        { nodeId: "src/main.rs::a", hiddenCount: 3 },
        { nodeId: "src/main.rs::missing", hiddenCount: 2 },
        { nodeId: "src/main.rs::main", hiddenCount: 0 },
      ],
    };
    const { nodes, edges } = toFlowElements(truncatedGraph);
    const stubs = nodes.filter((n) => n.type === "stub");
    expect(stubs).toHaveLength(1);
    expect(stubs[0].data).toMatchObject({
      hiddenCount: 3,
      label: "+3 more",
    });

    const stubEdge = edges.find((e) => e.target === stubs[0].id);
    expect(stubEdge).toBeDefined();
    expect(stubEdge?.source).toBe("src/main.rs::a");
    expect(stubEdge?.label).toBeUndefined();
    expect(stubEdge?.style?.strokeDasharray).toBeDefined();
  });

  it("omits unconnected container nodes except the root while keeping connected ones", () => {
    const withContainers: GraphData = {
      nodes: [
        codeNode("src/main.rs::main", { isEntryPoint: true, entryKind: "main" }),
        codeNode("src/main.rs::Repo.work", { kind: "method", parentId: "src/main.rs::Repo" }),
        codeNode("src/main.rs::Repo", { kind: "struct" }),
        codeNode("src/main.rs::Session", { kind: "struct" }),
        codeNode("src/main.rs::Store", { kind: "trait" }),
      ],
      edges: [
        edge("src/main.rs::main", "src/main.rs::Repo.work", 1),
        edge("src/main.rs::Repo.work", "src/main.rs::Session", 1, { edgeKind: "instantiate" }),
      ],
      cycles: [],
    };
    expect(toFlowElements(withContainers, "src/main.rs::main").nodes.map((n) => n.id)).toEqual([
      "src/main.rs::main",
      "src/main.rs::Repo.work",
      "src/main.rs::Session",
    ]);

    const containerRoot: GraphData = {
      nodes: [codeNode("src/main.rs::Repo", { kind: "struct" })],
      edges: [],
      cycles: [],
    };
    expect(toFlowElements(containerRoot, "src/main.rs::Repo").nodes.map((n) => n.id)).toEqual([
      "src/main.rs::Repo",
    ]);
  });
});

describe("edge flags and merging", () => {
  const A = "src/main.rs::a";
  const B = "src/main.rs::b";
  const flowEdgesFor = (calls: CallEdge[]): CallFlowEdge[] =>
    toFlowElements({ nodes: [codeNode(A), codeNode(B)], edges: calls, cycles: [] }).edges.filter(
      (e): e is CallFlowEdge => e.data !== undefined && "orders" in e.data,
    );
  const flowEdgeFor = (call: CallEdge) => flowEdgesFor([call])[0];

  it("draws sequential calls solid and without badges", () => {
    const e = flowEdgeFor(edge(A, B, 1, { resolution: "lsp" }));
    expect(e.label).toBe("1");
    expect(e.style?.strokeDasharray).toBeUndefined();
    expect(e.type).toBeUndefined();
    expect(e.data).toEqual({
      orders: [1],
      conditional: false,
      dispatch: false,
      render: false,
      loop: false,
      awaited: false,
      heuristic: false,
      backEdge: false,
    });
  });

  it("de-emphasizes heuristic edges and draws language-server edges at full strength", () => {
    const guessed = flowEdgeFor(edge(A, B, 1, { resolution: "heuristic" }));
    expect(guessed.data?.heuristic).toBe(true);
    expect(guessed.style?.opacity).toBeLessThan(1);
    const confirmed = flowEdgeFor(edge(A, B, 1, { resolution: "lsp" }));
    expect(confirmed.style?.opacity).toBeUndefined();
  });

  it("keeps dashes on de-emphasized conditional edges", () => {
    const e = flowEdgeFor(edge(A, B, 1, { contexts: ["conditional"], resolution: "heuristic" }));
    expect(e.style?.strokeDasharray).toBeDefined();
    expect(e.style?.opacity).toBeLessThan(1);
  });

  it("de-emphasizes a merged edge only when every call was resolved heuristically", () => {
    const mixed = flowEdgesFor([edge(A, B, 1, { resolution: "heuristic" }), edge(A, B, 2, { resolution: "lsp" })])[0];
    expect(mixed.data?.heuristic).toBe(false);
    expect(mixed.style?.opacity).toBeUndefined();
  });

  it("dashes conditional calls, including ones nested in a loop", () => {
    expect(flowEdgeFor(edge(A, B, 1, { contexts: ["conditional"] })).style?.strokeDasharray).toBeDefined();
    const nested = flowEdgeFor(edge(A, B, 1, { contexts: ["loop", "conditional"] }));
    expect(nested.style?.strokeDasharray).toBeDefined();
    expect(nested.data?.conditional).toBe(true);
  });

  it("dots dispatch edges so dynamic dispatch differs from direct and conditional calls", () => {
    const direct = flowEdgeFor(edge(A, B, 1)).style?.strokeDasharray;
    const conditional = flowEdgeFor(edge(A, B, 1, { contexts: ["conditional"] })).style?.strokeDasharray;
    const dispatch = flowEdgeFor(edge(A, B, 1, { edgeKind: "dispatch" }));
    expect(dispatch.data?.dispatch).toBe(true);
    expect(dispatch.style?.strokeDasharray).toBeDefined();
    expect(dispatch.style?.strokeDasharray).not.toBe(conditional);
    expect(direct).toBeUndefined();
    const conditionalDispatch = flowEdgeFor(edge(A, B, 1, { edgeKind: "dispatch", contexts: ["conditional"] }));
    expect(conditionalDispatch.style?.strokeDasharray).toBeDefined();
    expect([conditional, dispatch.style?.strokeDasharray]).not.toContain(conditionalDispatch.style?.strokeDasharray);
  });

  it("colours render edges so a component tree differs from calls, keeping the dash patterns", () => {
    const render = flowEdgeFor(edge(A, B, 1, { edgeKind: "render", resolution: "lsp" }));
    expect(render.data?.render).toBe(true);
    expect(render.style?.stroke).toBe(RENDER_EDGE_COLOR);
    expect(render.style?.strokeDasharray).toBeUndefined();
    expect(flowEdgeFor(edge(A, B, 1)).style?.stroke).toBeUndefined();

    const conditionalRender = flowEdgeFor(edge(A, B, 1, { edgeKind: "render", contexts: ["conditional"] }));
    expect(conditionalRender.style?.stroke).toBe(RENDER_EDGE_COLOR);
    expect(conditionalRender.style?.strokeDasharray).toBeDefined();

    const mixed = flowEdgesFor([edge(A, B, 1, { edgeKind: "render" }), edge(A, B, 2)])[0];
    expect(mixed.data?.render).toBe(false);
  });

  it("draws a render back-edge in the back-edge colour", () => {
    const e = flowEdgeFor(edge(A, B, 1, { edgeKind: "render", isBackEdge: true }));
    expect(e.style?.stroke).toBe(BACK_EDGE_COLOR);
  });

  it("dots a merged edge only when every call is a dispatch", () => {
    const mixed = flowEdgesFor([edge(A, B, 1, { edgeKind: "dispatch" }), edge(A, B, 2)])[0];
    expect(mixed.data?.dispatch).toBe(false);
    expect(mixed.style?.strokeDasharray).toBeUndefined();
  });

  it("badges loop and awaited calls", () => {
    expect(flowEdgeFor(edge(A, B, 3, { contexts: ["loop"] })).label).toBe("3 ⟳");
    expect(flowEdgeFor(edge(A, B, 3, { isAwaited: true })).label).toBe("3 ⏱");
    expect(flowEdgeFor(edge(A, B, 3, { contexts: ["loop"], isAwaited: true })).label).toBe("3 ⟳ ⏱");
  });

  it("does not badge or dash callback-only context", () => {
    const e = flowEdgeFor(edge(A, B, 2, { contexts: ["callback"] }));
    expect(e.label).toBe("2");
    expect(e.style?.strokeDasharray).toBeUndefined();
  });

  it("merges parallel calls between the same pair into one edge labelled in order", () => {
    const edges = flowEdgesFor([edge(A, B, 7), edge(A, B, 1), edge(B, A, 2), edge(A, B, 4)]);
    expect(edges.map((e) => [e.id, e.label])).toEqual([
      ["src/main.rs::a->src/main.rs::b", "1, 4, 7"],
      ["src/main.rs::b->src/main.rs::a", "2"],
    ]);
  });

  it("dashes a merged edge only when every call is conditional, badges it when any call loops or awaits", () => {
    const mixedEdge = flowEdgesFor([edge(A, B, 1, { contexts: ["conditional"] }), edge(A, B, 2, { isAwaited: true }), edge(A, B, 3, { contexts: ["loop"] })])[0];
    expect(mixedEdge.style?.strokeDasharray).toBeUndefined();
    expect(mixedEdge.label).toBe("1, 2, 3 ⟳ ⏱");
    const allConditionalEdge = flowEdgesFor([edge(A, B, 1, { contexts: ["conditional"] }), edge(A, B, 2, { contexts: ["loop", "conditional"] })])[0];
    expect(allConditionalEdge.style?.strokeDasharray).toBeDefined();
  });

  it("marks back-edges as return arrows with a ↺ badge", () => {
    const back = flowEdgeFor(edge(B, A, 2, { isBackEdge: true, contexts: ["loop"] }));
    expect(back.type).toBe("back");
    expect(back.data?.backEdge).toBe(true);
    expect(back.label).toBe("2 ⟳ ↺");
    expect(back.markerEnd).toBeDefined();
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

  it("excludes back-edges from ELK layering so cycles stay left to right", async () => {
    const cyclic: GraphData = {
      nodes: [
        codeNode("src/main.rs::main", { isEntryPoint: true, entryKind: "main" }),
        codeNode("src/main.rs::a"),
        codeNode("src/main.rs::b"),
      ],
      edges: [
        edge("src/main.rs::main", "src/main.rs::a", 1),
        edge("src/main.rs::a", "src/main.rs::b", 1),
        edge("src/main.rs::b", "src/main.rs::a", 1, { isBackEdge: true }),
        edge("src/main.rs::b", "src/main.rs::b", 2, { isBackEdge: true }),
      ],
      cycles: [["src/main.rs::a", "src/main.rs::b"]],
    };
    const { nodes, edges } = toFlowElements(cyclic);
    const laid = await layoutLeftToRight(nodes, edges);
    const x = Object.fromEntries(laid.map((n) => [n.id, n.position.x]));
    expect(x["src/main.rs::main"]).toBeLessThan(x["src/main.rs::a"]);
    expect(x["src/main.rs::a"]).toBeLessThan(x["src/main.rs::b"]);
  });

  it("keeps every node", async () => {
    const { nodes, edges } = toFlowElements(graph);
    expect((await layoutLeftToRight(nodes, edges)).map((n) => n.id).sort()).toEqual(nodes.map((n) => n.id).sort());
  });

  it("places +N more stubs to the right of their truncated callers", async () => {
    const truncated: GraphData = {
      nodes: [codeNode("src/main.rs::main", { isEntryPoint: true, entryKind: "main" }), codeNode("src/main.rs::a")],
      edges: [edge("src/main.rs::main", "src/main.rs::a", 1)],
      cycles: [],
      truncated: [{ nodeId: "src/main.rs::a", hiddenCount: 4 }],
    };
    const { nodes, edges } = toFlowElements(truncated);
    const laid = await layoutLeftToRight(nodes, edges);
    const x = Object.fromEntries(laid.map((n) => [n.id, n.position.x]));
    const stub = laid.find((n) => n.type === "stub");
    expect(stub).toBeDefined();
    expect(x["src/main.rs::main"]).toBeLessThan(x["src/main.rs::a"]);
    expect(x["src/main.rs::a"]).toBeLessThan(x[stub!.id]);
  });
});
