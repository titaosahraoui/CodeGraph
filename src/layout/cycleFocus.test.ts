import { describe, expect, it } from "vitest";
import type { CallEdge, CodeNode, GraphData } from "../types/graph";
import { dimOutsideCycle } from "./cycleFocus";
import { groupElements, type GroupMode } from "./grouping";
import { BACK_EDGE_COLOR, toFlowElements } from "./viewModel";

const node = (id: string): CodeNode => ({
  id,
  label: id.split("::")[1],
  kind: "function",
  language: "typescript",
  filePath: id.split("::")[0],
  lineRange: [1, 1],
  isEntryPoint: false,
});
const edge = (source: string, target: string, isBackEdge = false): CallEdge => ({
  id: `${source}->${target}#1`,
  source,
  target,
  order: 1,
  edgeKind: "call",
  contexts: [],
  isAwaited: false,
  resolution: "lsp",
  isBackEdge,
});

const [MAIN, PING, PONG, LOG] = ["main.ts::main", "ping.ts::ping", "pong.ts::pong", "log.ts::log"];
// main → ping ⇄ pong → log; pong.ts also holds a function outside the cycle that ping calls.
const HELPER = "pong.ts::helper";
const graph: GraphData = {
  nodes: [MAIN, PING, PONG, HELPER, LOG].map(node),
  edges: [edge(MAIN, PING), edge(PING, PONG), edge(PONG, PING, true), edge(PING, HELPER), edge(PONG, LOG)],
  cycles: [[PING, PONG]],
  truncated: [{ nodeId: PING, hiddenCount: 1 }],
};

function focused(mode: GroupMode, collapsed: string[] = [], cycle = graph.cycles[0]) {
  const { nodes, edges } = groupElements(toFlowElements(graph, MAIN), graph, mode, new Set(collapsed));
  const focus = dimOutsideCycle(nodes, edges, cycle);
  return {
    ...focus,
    dimNodes: focus.nodes.filter((n) => "dimmed" in n.data && n.data.dimmed).map((n) => n.id),
    clearEdges: focus.edges.filter((e) => e.className !== "cycle-dimmed").map((e) => `${e.source}->${e.target}`),
  };
}

describe("dimOutsideCycle", () => {
  it("dims every node outside the cycle, and every edge with an end outside it", () => {
    const { dimNodes, clearEdges, focusIds } = focused("none");
    expect(dimNodes).toEqual([MAIN, HELPER, LOG, `stub:${PING}`]);
    expect(clearEdges).toEqual([`${PING}->${PONG}`, `${PONG}->${PING}`]);
    expect(focusIds).toEqual([PING, PONG]);
  });

  it("dims the boxes holding no member of the cycle and keeps the others readable", () => {
    expect(focused("file").dimNodes.filter((id) => id.startsWith("group:"))).toEqual([
      "group:file:main.ts",
      "group:file:log.ts",
    ]);
  });

  it("follows the cycle into collapsed groups: only an edge that carries it stays clear", () => {
    const pong = "group:file:pong.ts";
    const { dimNodes, clearEdges, focusIds } = focused("file", [pong, "group:file:log.ts", "group:file:main.ts"]);
    expect(dimNodes).toEqual(["group:file:main.ts", "group:file:log.ts", `stub:${PING}`]);
    expect(clearEdges).toEqual([`${PING}->${pong}`, `${pong}->${PING}`]);
    expect(new Set(focusIds)).toEqual(new Set([PING, pong]));
  });

  it("leaves the colour of return arcs alone, dimmed or not", () => {
    const backOf = (cycle: string[]) => focused("none", [], cycle).edges.find((e) => e.type === "back")!;
    expect(backOf([PING, PONG])).toMatchObject({ style: { stroke: BACK_EDGE_COLOR } });
    expect(backOf([MAIN])).toMatchObject({ className: "cycle-dimmed", style: { stroke: BACK_EDGE_COLOR } });
  });

  it("dims nothing when the cycle is not on the canvas", () => {
    const { dimNodes, edges, focusIds } = focused("none", [], ["other.ts::x"]);
    expect([dimNodes, focusIds, edges.some((e) => e.className)]).toEqual([[], [], false]);
  });
});
