import { describe, expect, it } from "vitest";
import type { CallEdge, CodeNode, NodeKind } from "../types/graph";
import type { FileView } from "../types/structure";
import { fileViewModel, type FileViewNode } from "./fileView";
import { layoutFileView } from "./fileViewLayout";

const FILE = "a.ts";
const sym = (name: string, over: Partial<CodeNode> = {}): CodeNode => {
  const filePath = over.filePath ?? FILE;
  return {
    id: `${filePath}::${name}`,
    label: name,
    kind: "function" as NodeKind,
    language: "typescript",
    filePath,
    lineRange: [1, 2],
    isEntryPoint: false,
    ...over,
  };
};
const edge = (source: CodeNode, target: CodeNode, over: Partial<CallEdge> = {}): CallEdge => ({
  id: `${source.id}->${target.id}#1`,
  source: source.id,
  target: target.id,
  order: 1,
  edgeKind: "call",
  contexts: [],
  isAwaited: false,
  resolution: "lsp",
  isBackEdge: false,
  ...over,
});

const card = sym("Card", { isExported: true, archetype: "component" });
const effect = sym("effect", { parentId: card.id, archetype: "effect" });
const save = sym("save", { parentId: card.id, archetype: "handler" });
const other = sym("Other", { isExported: true });
const helper = sym("helper");
const format = sym("format");
const theme = sym("Theme", { kind: "value", archetype: "context" });
const init = sym("<module>", { kind: "module" });
const page = sym("Page", { filePath: "page.ts" });
const api = sym("api", { filePath: "api.ts" });

const view: FileView = {
  filePath: FILE,
  nodes: [card, effect, save, other, helper, format, theme, init],
  incoming: [page],
  outgoing: [api],
  edges: [
    edge(page, card, { edgeKind: "render" }),
    edge(card, effect, { edgeKind: "wire" }),
    edge(card, other),
    edge(card, helper),
    edge(helper, format),
    edge(save, api),
    edge(card, theme, { edgeKind: "wire" }),
    edge(api, card),
    edge(format, format, { isBackEdge: true }),
  ],
  isBarrel: false,
  reExports: [],
  wiringValues: [],
};

async function laidOut(from: FileView = view) {
  const model = fileViewModel(from, { showTypes: false, internalOpen: true, hooksOpen: {} });
  const { nodes, edges } = await layoutFileView(model.nodes, model.edges);
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const box = (id: string) => {
    let n: FileViewNode | undefined = byId.get(id)!;
    const { width = 0, height = 0 } = n;
    let [x, y] = [0, 0];
    for (; n; n = n.parentId ? byId.get(n.parentId) : undefined) {
      x += n.position.x;
      y += n.position.y;
    }
    return { x, y, right: x + width, bottom: y + height, width, height };
  };
  const route = (source: CodeNode, target: CodeNode) => edges.find((e) => e.source === source.id && e.target === target.id)!;
  return { nodes, box, route };
}

describe("layoutFileView", () => {
  it("puts Used by left of the file and Callees right of it, each under its heading", async () => {
    const { box } = await laidOut();
    const centre = box(`centre:${FILE}`);
    expect(box("left:page.ts").right).toBeLessThan(centre.x);
    expect(box("right:api.ts").x).toBeGreaterThan(centre.right);
    expect(box("heading:left").bottom).toBeLessThanOrEqual(box("left:page.ts").y);
    expect(box("heading:right").bottom).toBeLessThanOrEqual(box("right:api.ts").y);
  });

  it("stacks compartments in order at one width, promoted declarations last", async () => {
    const { box } = await laidOut();
    const stack = ["entry", "internal", "moduleInit", "schemas"].map((c) => box(`compartment:${c}`));
    for (let i = 1; i < stack.length; i++) expect(stack[i].y).toBeGreaterThan(stack[i - 1].bottom);
    expect(new Set(stack.map((b) => b.width)).size).toBe(1);
  });

  it("keeps every node inside its parent, below the parent's header, and off its siblings", async () => {
    const { nodes, box } = await laidOut();
    for (const n of nodes) {
      const parent = nodes.find((p) => p.id === n.parentId);
      if (parent) {
        const [inner, outer] = [box(n.id), box(parent.id)];
        const header = (parent.data as { headerHeight: number }).headerHeight;
        expect(inner.y, n.id).toBeGreaterThanOrEqual(outer.y + header);
        expect(inner.x, n.id).toBeGreaterThanOrEqual(outer.x);
        expect(inner.right, n.id).toBeLessThanOrEqual(outer.right);
        expect(inner.bottom, n.id).toBeLessThanOrEqual(outer.bottom);
      }
      for (const m of nodes) {
        if (m.id === n.id || m.parentId !== n.parentId) continue;
        const [a, b] = [box(n.id), box(m.id)];
        const apart = a.right <= b.x || b.right <= a.x || a.bottom <= b.y || b.bottom <= a.y;
        expect(apart, `${n.id} / ${m.id}`).toBe(true);
      }
    }
  });

  it("reads left to right inside a compartment", async () => {
    const { box } = await laidOut();
    expect(box(helper.id).right).toBeLessThan(box(format.id).x);
    expect(box(card.id).right).toBeLessThan(box(other.id).x);
  });

  it("gives cards with edges a row of their own, so no edge runs behind an unrelated card", async () => {
    const [a, b, c, chained, next] = ["a", "b", "c", "chained", "next"].map((name) => sym(name, { isExported: true }));
    const idle = ["x", "y"].map((name) => sym(name, { isExported: true }));
    const { box } = await laidOut({
      ...view,
      nodes: [idle[0], a, b, chained, next, idle[1], c],
      incoming: [page],
      outgoing: [api],
      edges: [edge(page, b), edge(page, c), edge(a, api), edge(chained, next)],
    });
    const rows = [a, b, chained, c].map((n) => box(n.id)).sort((p, q) => p.y - q.y);
    for (let i = 1; i < rows.length; i++) expect(rows[i].y).toBeGreaterThanOrEqual(rows[i - 1].bottom);
    // Cards nothing touches fill the space below, side by side.
    const [x, y] = idle.map((n) => box(n.id));
    expect(x.y).toBeGreaterThanOrEqual(rows[3].bottom);
    expect(x.y).toBe(y.y);
  });

  it("routes each edge by where its ends landed", async () => {
    const { route } = await laidOut();
    // Left to right: the usual right-to-left handles.
    expect(route(page, card)).not.toHaveProperty("sourceHandle");
    // Down the stack: a loop on the right of both cards.
    expect(route(card, helper)).toMatchObject({ type: "gutter", targetHandle: "in-right" });
    // From a frame to what it holds.
    expect(route(card, effect)).toMatchObject({ type: "nest", sourceHandle: "out-inner" });
    // Back from the right column.
    expect(route(api, card)).toMatchObject({ sourceHandle: "out-left", targetHandle: "in-right" });
    // Return arcs keep their own shape.
    expect(route(format, format)).toMatchObject({ type: "back" });
  });

  it("gives an empty group and a fully folded compartment a size", async () => {
    const empty = await laidOut({ ...view, nodes: [], incoming: [], outgoing: [], edges: [] });
    expect(empty.box(`centre:${FILE}`).height).toBeGreaterThan(0);
    const model = fileViewModel(
      { ...view, nodes: [helper], incoming: [], outgoing: [], edges: [] },
      { showTypes: false, internalOpen: false, hooksOpen: {} },
    );
    const { nodes } = await layoutFileView(model.nodes, model.edges);
    expect(nodes.find((n) => n.id === "compartment:internal")!.height).toBeGreaterThan(0);
  });
});
