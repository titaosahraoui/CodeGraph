import { describe, expect, it } from "vitest";
import { isTraceableRoot, type Archetype, type CodeNode, type NodeKind } from "./graph";

const node = (kind: NodeKind, extra: Partial<CodeNode> = {}): CodeNode => ({
  id: "src/app.ts::x",
  label: "x",
  kind,
  language: "typescript",
  filePath: "src/app.ts",
  lineRange: [1, 1],
  isEntryPoint: false,
  ...extra,
});

describe("isTraceableRoot", () => {
  it("matches the shared Rust predicate for kinds, archetypes, and value edge flags", () => {
    for (const kind of ["function", "method", "module"] as NodeKind[]) {
      expect(isTraceableRoot(node(kind))).toBe(true);
    }
    for (const kind of ["typeAlias", "interface", "enum", "struct", "trait", "external", "class"] as NodeKind[]) {
      expect(isTraceableRoot(node(kind))).toBe(false);
    }
    for (const archetype of ["component", "hook", "effect", "handler", "route", "middleware", "test"] as Archetype[]) {
      expect(isTraceableRoot(node("value", { archetype }))).toBe(true);
    }
    for (const archetype of ["context", "schema"] as Archetype[]) {
      expect(isTraceableRoot(node("function", { archetype }))).toBe(false);
    }
    expect(isTraceableRoot(node("class", { archetype: "component" }))).toBe(true);
    expect(isTraceableRoot(node("value"))).toBe(false);
    expect(isTraceableRoot(node("value", { hasOutgoingTraversableEdge: false }))).toBe(false);
    expect(isTraceableRoot(node("value", { hasOutgoingTraversableEdge: true }))).toBe(true);
    expect(
      isTraceableRoot(
        node("value", {
          hasOutgoingTraversableEdge: true,
          rust: {
            visibility: null,
            receiver: null,
            isUnsafe: false,
            isConst: false,
            abi: null,
            cfg: [],
            derives: [],
            traitName: null,
            implType: null,
            row: "variant",
            fields: [],
          },
        }),
      ),
    ).toBe(false);
    expect(
      isTraceableRoot(
        node("value", {
          hasOutgoingTraversableEdge: true,
          python: {
            nonPublic: false,
            isGenerator: false,
            isAbstract: false,
            isFinal: false,
            isOverload: false,
            isProperty: true,
          },
        }),
      ),
    ).toBe(false);
  });
});
