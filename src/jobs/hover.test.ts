import { expect, it } from "vitest";
import type { CodeNode } from "../types/graph";
import { hoverTargets, enrich, enrichCards } from "./hover";

const f: CodeNode = { id: "a::f", label: "f", filePath: "a", kind: "function", language: "typescript",
  lineRange: [1, 2], isEntryPoint: false, signature: "(cb: (x: number) => string)" };

it("upgrades a placed card without changing its parent, geometry or baseline signature", () => {
  const card = { id: f.id, type: "code" as const, parentId: "internal", position: { x: 45, y: 123 },
    width: 224, height: 72, data: { node: f } };
  const upgrade: CodeNode = { ...f, archetype: "handler", archetypeConfidence: "lsp" };
  const metadata = new Map([[f.id, upgrade]]);
  const [next] = enrichCards([card], node => enrich(node, metadata, { [f.id]: "→ boolean" }));
  expect(next).toEqual({ ...card, data: { node: { ...upgrade, signature: "(cb: (x: number) => string) → boolean" } } });
  expect(card.data.node.signature).toBe("(cb: (x: number) => string)");
});

it("batches only undocumented inferred TypeScript symbols and appends a return type once", () => {
  const nodes: CodeNode[] = [f, { ...f, id: "doc", summary: "Prose" },
    { ...f, id: "typed", signature: f.signature + ": string" },
    { ...f, id: "value", kind: "value", signature: "42" },
    { ...f, id: "cfg", kind: "value", signature: ": Config" },
    { ...f, id: "class", kind: "class" }, { ...f, id: "rust", language: "rust" }];
  expect(hoverTargets(nodes, f)).toEqual(["a::f", "value"]);
  expect(hoverTargets([], f)).toEqual(["a::f"]);
  const signatures = { "a::f": "→ string", doc: "→ string" };
  expect(enrich(f, undefined, signatures).signature).toBe("(cb: (x: number) => string) → string");
  expect(enrich(nodes[1], undefined, signatures)).toBe(nodes[1]);
});
