import { expect, it } from "vitest";
import type { CodeNode } from "../types/graph";
import { hoverTargets, enrich } from "./hover";

const f: CodeNode = { id: "a::f", label: "f", filePath: "a", kind: "function", language: "typescript",
  lineRange: [1, 2], isEntryPoint: false, signature: "(cb: (x: number) => string)" };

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
