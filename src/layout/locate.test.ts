import { describe, expect, it } from "vitest";
import type { CodeNode, Directive, GraphData } from "../types/graph";
import type { TreeEntry } from "../types/structure";
import { groupElements, type GroupMode } from "./grouping";
import { locateNodes, projectFiles } from "./locate";
import { toFlowElements } from "./viewModel";

const file = (path: string, directive?: Directive, role: TreeEntry["role"] = "component"): TreeEntry => ({
  path,
  isDir: false,
  isSource: true,
  role,
  reached: true,
  directive,
});

function symbol(id: string, extra: Partial<CodeNode> = {}): CodeNode {
  const [filePath, label] = id.split("::");
  return { id, label, kind: "function", language: "typescript", filePath, lineRange: [7, 9], isEntryPoint: false, ...extra };
}

const FILES = projectFiles([
  { path: "src", isDir: true, isSource: false, reached: false },
  file("src/users/index.tsx", "client"),
  file("src/orders/index.tsx", undefined, "page"),
  file("src/actions.ts", "server", "service"),
  { path: "README/actions.ts", isDir: false, isSource: false, reached: false },
]);

/** The located nodes of a trace through `nodes`, in order. */
function located(nodes: CodeNode[], mode: GroupMode, collapsed: string[] = []) {
  const edges = nodes.slice(1).map((n, i) => ({
    id: `${i}`,
    source: nodes[0].id,
    target: n.id,
    order: i + 1,
    edgeKind: "call" as const,
    contexts: [],
    isAwaited: false,
    resolution: "lsp" as const,
    isBackEdge: false,
  }));
  const graph: GraphData = { nodes, edges, cycles: [] };
  const elements = groupElements(toFlowElements(graph, nodes[0].id), graph, mode, new Set(collapsed));
  return locateNodes(elements.nodes, graph, FILES);
}

/** `id: "use …"` for each node with a boundary chip. */
const chips = (nodes: ReturnType<typeof located>) =>
  nodes.flatMap((n) => ("directive" in n.data && n.data.directive ? [`${n.id}: ${n.data.directive}`] : []));

describe("projectFiles", () => {
  it("shortens each source file to a path no other source file of the project ends in", () => {
    expect(Object.fromEntries(FILES.suffixes)).toEqual({
      "src/users/index.tsx": "users/index.tsx",
      "src/orders/index.tsx": "orders/index.tsx",
      "src/actions.ts": "actions.ts",
    });
  });
});

describe("locateNodes", () => {
  const users = symbol("src/users/index.tsx::Users", { directive: "client" });
  const orders = symbol("src/orders/index.tsx::Orders");
  const save = symbol("src/actions.ts::save", { directive: "server" });

  it("gives a file group its short path and role, collapsed or not", () => {
    const collapsed = "group:file:src/orders/index.tsx";
    const groups = located([users, orders], "file", [collapsed]).filter((n) => n.id.startsWith("group:"));
    expect(groups.map((g) => [g.type, g.data])).toMatchObject([
      ["group", { label: "users/index.tsx", role: "component", path: "src/users/index.tsx" }],
      ["summary", { label: "orders/index.tsx", role: "page", path: "src/orders/index.tsx" }],
    ]);
  });

  it("tells cards the project's short paths, not just this trace's", () => {
    const [card] = located([users], "none");
    expect(card.type === "code" && card.data.pathSuffixes?.get("src/users/index.tsx")).toBe("users/index.tsx");
  });

  it("marks file directives on cards only when the trace crosses from one to another", () => {
    expect(chips(located([users, orders], "none"))).toEqual([]);
    for (const mode of ["none", "container"] as const) {
      expect(chips(located([users, orders, save], mode))).toEqual([`${users.id}: client`, `${save.id}: server`]);
    }
  });

  it("leaves file directives to the group headers when grouped by file", () => {
    expect(chips(located([users, save], "file"))).toEqual([
      "group:file:src/users/index.tsx: client",
      "group:file:src/actions.ts: server",
    ]);
  });

  it("always marks a function that opens with its own directive", () => {
    const inline = symbol("src/orders/index.tsx::submit", { directive: "server" });
    for (const mode of ["none", "file", "container"] as const) {
      expect(chips(located([orders, inline], mode))).toEqual([`${inline.id}: server`]);
    }
  });
});
