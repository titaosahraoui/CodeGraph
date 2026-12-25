import { describe, expect, it } from "vitest";
import type { CallEdge, CodeNode, GraphData } from "../types/graph";
import {
  BACK_EDGE_COLOR,
  RENDER_EDGE_COLOR,
  edgeTooltip,
  mergeParallelEdges,
  toFlowElements,
  traceGraph,
  type CallFlowEdge,
} from "./viewModel";
import { FILE_HEIGHT, FILE_WIDTH, NODE_HEIGHT, NODE_WIDTH, layoutLeftToRight } from "./elkLayout";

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
      ["src/main.rs::main->src/main.rs::a#call", "src/main.rs::main", "src/main.rs::a", "1"],
      ["src/main.rs::a->src/main.rs::b#call", "src/main.rs::a", "src/main.rs::b", "1"],
      ["src/main.rs::main->src/main.rs::b#call", "src/main.rs::main", "src/main.rs::b", "2"],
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

  it("leaves out every ancestor the trace does not reach, whatever its kind", () => {
    const APP = "src/App.tsx";
    const trace: GraphData = {
      nodes: [
        codeNode(`${APP}::App.save`, { parentId: `${APP}::App` }),
        codeNode(`${APP}::api.post`, { kind: "method", parentId: `${APP}::api` }),
        // Only here because the two above are nested in them.
        codeNode(`${APP}::App`, { archetype: "component" }),
        codeNode(`${APP}::api`, { kind: "value" }),
      ],
      edges: [edge(`${APP}::App.save`, `${APP}::api.post`, 1)],
      cycles: [],
    };
    expect(toFlowElements(trace, `${APP}::App.save`).nodes.map((n) => n.id)).toEqual([
      `${APP}::App.save`,
      `${APP}::api.post`,
    ]);
    // Once the trace reaches the component, it is a card like any other.
    const reached = { ...trace, edges: [...trace.edges, edge(`${APP}::api.post`, `${APP}::App`, 1)] };
    expect(toFlowElements(reached, `${APP}::App.save`).nodes.map((n) => n.id)).toContain(`${APP}::App`);
  });

  it("names cards by their qualified display label, since no container is drawn around them", () => {
    const trace: GraphData = {
      nodes: [
        codeNode("src/App.tsx::App", { archetype: "component" }),
        codeNode("src/App.tsx::App.save", { language: "typescript", label: "save", parentId: "src/App.tsx::App", ownerLabel: { label: "App" } }),
      ],
      edges: [edge("src/App.tsx::App", "src/App.tsx::App.save", 1, { edgeKind: "wire" })],
      cycles: [],
    };
    expect(toFlowElements(trace, "src/App.tsx::App").nodes.map((n) => n.data.label)).toEqual(["App", "App.save"]);
  });
});

describe("traceGraph", () => {
  it("is the workflow without unreached ancestors, for exports that do not group by container", () => {
    const graph: GraphData = {
      nodes: [codeNode("a.ts::Comp.save", { parentId: "a.ts::Comp" }), codeNode("a.ts::Comp", { archetype: "component" })],
      edges: [],
      cycles: [],
      truncated: [{ nodeId: "a.ts::Comp.save", hiddenCount: 1 }],
    };
    expect(traceGraph(graph, "a.ts::Comp.save")).toEqual({ ...graph, nodes: [graph.nodes[0]] });
  });

  it("keeps every node of the full graph", () => {
    expect(traceGraph(graph, undefined)).toBe(graph);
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
    expect(e.style?.strokeWidth).toBe(1.8);
    expect(e.type).toBeUndefined();
    expect(e.markerStart).toBeUndefined();
    expect(e.markerEnd).toBe("cg-end-filledTriangle-call");
    expect(e.data).toEqual({
      edgeKind: "call",
      orders: [1],
      conditional: false,
      dispatch: false,
      render: false,
      loop: false,
      awaited: false,
      heuristic: false,
      heuristicCount: 0,
      totalCount: 1,
      details: [],
      backEdge: false,
    });
  });

  it("de-emphasizes full-heuristic edges at 0.6 opacity and draws language-server edges at full strength", () => {
    const guessed = flowEdgeFor(edge(A, B, 1, { resolution: "heuristic" }));
    expect(guessed.data?.heuristic).toBe(true);
    expect(guessed.data?.heuristicCount).toBe(1);
    expect(guessed.data?.totalCount).toBe(1);
    expect(guessed.style?.opacity).toBe(0.6);
    const confirmed = flowEdgeFor(edge(A, B, 1, { resolution: "lsp" }));
    expect(confirmed.style?.opacity).toBeUndefined();
    const syntax = flowEdgeFor(edge(A, B, 1, { resolution: "syntax" }));
    expect(syntax.data?.heuristic).toBe(false);
    expect(syntax.data?.heuristicCount).toBe(0);
    expect(syntax.style?.opacity).toBeUndefined();
  });

  it("keeps dashes on de-emphasized conditional edges", () => {
    const e = flowEdgeFor(edge(A, B, 1, { contexts: ["conditional"], resolution: "heuristic" }));
    expect(e.style?.strokeDasharray).toBe("6 4");
    expect(e.style?.opacity).toBe(0.6);
  });

  it("keeps full opacity on partially heuristic merged edges and tracks heuristicCount/totalCount", () => {
    const mixed = flowEdgesFor([edge(A, B, 1, { resolution: "heuristic" }), edge(A, B, 2, { resolution: "lsp" })])[0];
    expect(mixed.data?.heuristic).toBe(true);
    expect(mixed.data?.heuristicCount).toBe(1);
    expect(mixed.data?.totalCount).toBe(2);
    expect(mixed.style?.opacity).toBeUndefined();
  });

  it("dashes conditional calls, including ones nested in a loop", () => {
    expect(flowEdgeFor(edge(A, B, 1, { contexts: ["conditional"] })).style?.strokeDasharray).toBe("6 4");
    const nested = flowEdgeFor(edge(A, B, 1, { contexts: ["loop", "conditional"] }));
    expect(nested.style?.strokeDasharray).toBe("6 4");
    expect(nested.data?.conditional).toBe(true);
  });

  it("encodes all 6 EdgeKinds with collision-free dashes, widths, opacity, and markers", () => {
    const call = flowEdgeFor(edge(A, B, 1, { edgeKind: "call", resolution: "lsp" }));
    const render = flowEdgeFor(edge(A, B, 1, { edgeKind: "render", resolution: "lsp" }));
    const inst = flowEdgeFor(edge(A, B, 1, { edgeKind: "instantiate", resolution: "lsp" }));
    const dispatch = flowEdgeFor(edge(A, B, 1, { edgeKind: "dispatch", resolution: "lsp" }));
    const wire = flowEdgeFor(edge(A, B, 1, { edgeKind: "wire", resolution: "lsp" }));
    const typeRef = flowEdgeFor(edge(A, B, 1, { edgeKind: "typeRef", resolution: "lsp" }));

    expect(call.style).toMatchObject({ stroke: "var(--edge-call)", strokeWidth: 1.8 });
    expect(call.style?.strokeDasharray).toBeUndefined();
    expect(call.markerStart).toBeUndefined();
    expect(call.markerEnd).toBe("cg-end-filledTriangle-call");

    expect(render.style).toMatchObject({ stroke: RENDER_EDGE_COLOR, strokeWidth: 1.8 });
    expect(render.style?.strokeDasharray).toBeUndefined();
    expect(render.markerStart).toBeUndefined();
    expect(render.markerEnd).toBe("cg-end-filledTriangle-render");

    expect(inst.style).toMatchObject({ stroke: "var(--edge-instantiate)", strokeWidth: 1.8 });
    expect(inst.style?.strokeDasharray).toBeUndefined();
    expect(inst.markerStart).toBe("cg-start-hollowDiamond-instantiate");
    expect(inst.markerEnd).toBe("cg-end-filledTriangle-instantiate");

    expect(dispatch.style).toMatchObject({
      stroke: "var(--edge-dispatch)",
      strokeWidth: 1.8,
      strokeDasharray: "1.5 4",
      strokeLinecap: "round",
    });
    expect(dispatch.markerStart).toBeUndefined();
    expect(dispatch.markerEnd).toBe("cg-end-openChevron-dispatch");

    expect(wire.style).toMatchObject({
      stroke: "var(--edge-wire)",
      strokeWidth: 1.7,
      strokeDasharray: "4 3",
    });
    expect(wire.markerStart).toBe("cg-start-hollowCircle-wire");
    expect(wire.markerEnd).toBe("cg-end-openChevron-wire");

    expect(typeRef.style).toMatchObject({
      stroke: "var(--edge-typeRef)",
      strokeWidth: 1.25,
      strokeDasharray: "3 4",
      opacity: 0.78,
    });
    expect(typeRef.markerStart).toBeUndefined();
    expect(typeRef.markerEnd).toBe("cg-end-hollowTriangle-typeRef");

    const condDispatch = flowEdgeFor(edge(A, B, 1, { edgeKind: "dispatch", contexts: ["conditional"], resolution: "lsp" }));
    expect(condDispatch.style?.strokeDasharray).toBe("6 3 1.5 3");
    expect(condDispatch.style?.strokeLinecap).toBe("round");

    const condInst = flowEdgeFor(edge(A, B, 1, { edgeKind: "instantiate", contexts: ["conditional"], resolution: "lsp" }));
    expect(condInst.style?.strokeDasharray).toBe("6 4");
  });

  it("keeps parallel edges of different edgeKinds separate", () => {
    const edges = flowEdgesFor([
      edge(A, B, 1, { edgeKind: "call", resolution: "lsp" }),
      edge(A, B, 2, { edgeKind: "render", resolution: "lsp" }),
      edge(A, B, 3, { edgeKind: "wire", detail: "onClick", resolution: "lsp" }),
      edge(A, B, 4, { edgeKind: "typeRef", detail: "Props", resolution: "lsp" }),
    ]);
    expect(edges.map((e) => e.data?.edgeKind)).toEqual(["call", "render", "wire", "typeRef"]);
    expect(edges.map((e) => e.id)).toEqual([
      `${A}->${B}#call`,
      `${A}->${B}#render`,
      `${A}->${B}#wire`,
      `${A}->${B}#typeRef`,
    ]);
  });

  it("keeps wire and typeRef free of conditional/loop/awaited cues", () => {
    const wire = flowEdgeFor(
      edge(A, B, 2, {
        edgeKind: "wire",
        contexts: ["conditional", "loop"],
        isAwaited: true,
        resolution: "lsp",
      }),
    );
    expect(wire.data?.conditional).toBe(false);
    expect(wire.data?.loop).toBe(false);
    expect(wire.data?.awaited).toBe(false);
    expect(wire.style?.strokeDasharray).toBe("4 3");
    expect(wire.label).toBe("2");

    const typeRef = flowEdgeFor(
      edge(A, B, 3, {
        edgeKind: "typeRef",
        contexts: ["conditional", "loop"],
        isAwaited: true,
        resolution: "lsp",
      }),
    );
    expect(typeRef.data?.conditional).toBe(false);
    expect(typeRef.data?.loop).toBe(false);
    expect(typeRef.data?.awaited).toBe(false);
    expect(typeRef.style?.strokeDasharray).toBe("3 4");
    expect(typeRef.label).toBe("3");
  });

  it("preserves underlying EdgeKind dash and markers on back-edges while applying back-edge color", () => {
    const wireBack = flowEdgeFor(edge(B, A, 2, { edgeKind: "wire", isBackEdge: true, resolution: "lsp" }));
    expect(wireBack.type).toBe("back");
    expect(wireBack.style?.stroke).toBe(BACK_EDGE_COLOR);
    expect(wireBack.style?.strokeDasharray).toBe("4 3");
    expect(wireBack.markerStart).toBe("cg-start-hollowCircle-back");
    expect(wireBack.markerEnd).toBe("cg-end-openChevron-back");

    const renderBack = flowEdgeFor(edge(B, A, 1, { edgeKind: "render", isBackEdge: true, resolution: "lsp" }));
    expect(renderBack.style?.stroke).toBe(BACK_EDGE_COLOR);
    expect(renderBack.markerStart).toBeUndefined();
    expect(renderBack.markerEnd).toBe("cg-end-filledTriangle-back");
  });

  it("collects deduplicated sorted details and formats informative hover tooltips", () => {
    const merged = flowEdgesFor([
      edge(A, B, 1, { edgeKind: "wire", detail: "use", resolution: "heuristic" }),
      edge(A, B, 3, { edgeKind: "wire", detail: "onClick", resolution: "lsp" }),
      edge(A, B, 2, { edgeKind: "wire", detail: "onClick", resolution: "lsp" }),
    ])[0];
    expect(merged.data?.details).toEqual(["onClick", "use"]);
    expect(edgeTooltip(A, B, merged.data!)).toBe(
      `${A} → ${B} · wire\ndetails: onClick, use\n1/3 heuristic`,
    );

    const flagged = flowEdgesFor([
      edge(A, B, 1, {
        edgeKind: "call",
        contexts: ["conditional", "loop"],
        isAwaited: true,
        isBackEdge: true,
        resolution: "lsp",
      }),
    ])[0];
    expect(edgeTooltip(A, B, flagged.data!)).toBe(
      `${A} → ${B} · call\nconditional, loop, awaited, backEdge`,
    );
  });

  it("uses ×N multiplicity labels without step numbers in file mode", () => {
    const single = mergeParallelEdges([edge(A, B, 5, { resolution: "lsp" })], { mode: "file" })[0];
    expect(single.label).toBe("");

    const multi = mergeParallelEdges(
      [
        edge(A, B, 1, { contexts: ["loop"], resolution: "lsp" }),
        edge(A, B, 4, { isAwaited: true, resolution: "lsp" }),
      ],
      { mode: "file" },
    )[0];
    expect(multi.label).toBe("×2 ⟳ ⏱");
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

  it("merges parallel calls between the same pair and edgeKind into one edge labelled in order", () => {
    const edges = flowEdgesFor([edge(A, B, 7), edge(A, B, 1), edge(B, A, 2), edge(A, B, 4)]);
    expect(edges.map((e) => [e.id, e.label])).toEqual([
      ["src/main.rs::a->src/main.rs::b#call", "1, 4, 7"],
      ["src/main.rs::b->src/main.rs::a#call", "2"],
    ]);
  });

  it("dashes a merged edge only when every call is conditional, badges it when any call loops or awaits", () => {
    const mixedEdge = flowEdgesFor([
      edge(A, B, 1, { contexts: ["conditional"] }),
      edge(A, B, 2, { isAwaited: true }),
      edge(A, B, 3, { contexts: ["loop"] }),
    ])[0];
    expect(mixedEdge.style?.strokeDasharray).toBeUndefined();
    expect(mixedEdge.label).toBe("1, 2, 3 ⟳ ⏱");
    const allConditionalEdge = flowEdgesFor([
      edge(A, B, 1, { contexts: ["conditional"] }),
      edge(A, B, 2, { contexts: ["loop", "conditional"] }),
    ])[0];
    expect(allConditionalEdge.style?.strokeDasharray).toBe("6 4");
  });

  it("marks back-edges as return arrows with a ↺ badge", () => {
    const back = flowEdgeFor(edge(B, A, 2, { isBackEdge: true, contexts: ["loop"] }));
    expect(back.type).toBe("back");
    expect(back.data?.backEdge).toBe(true);
    expect(back.label).toBe("2 ⟳ ↺");
    expect(back.markerEnd).toBeDefined();
  });

  it("uses fixed 224×72 layout dimensions for code, file, and folder cards", () => {
    expect(NODE_WIDTH).toBe(224);
    expect(NODE_HEIGHT).toBe(72);
    expect(FILE_WIDTH).toBe(224);
    expect(FILE_HEIGHT).toBe(72);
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
