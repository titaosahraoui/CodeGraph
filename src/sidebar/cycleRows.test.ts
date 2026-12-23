import { describe, expect, it } from "vitest";
import type { CodeNode } from "../types/graph";
import { cycleRows } from "./cycleRows";

const node = (id: string, extra: Partial<CodeNode> = {}): CodeNode => ({
  id,
  label: id.split(/[:.]+/).pop()!,
  kind: "function",
  language: "typescript",
  filePath: id.split("::")[0],
  lineRange: [1, 1],
  isEntryPoint: false,
  ...extra,
});

const A = node("src/list/index.tsx::Comp.a", { ownerLabel: { label: "Comp" } });
const B = node("src/list/index.tsx::Comp.b", { ownerLabel: { label: "Comp" } });
const FETCH = node("src/api.ts::fetchUser");
const SUFFIXES = new Map([
  ["src/list/index.tsx", "list/index.tsx"],
  ["src/api.ts", "api.ts"],
]);

const rows = (...cycles: CodeNode[][]) =>
  cycleRows(
    cycles.map((c) => c.map((n) => n.id)),
    [A, B, FETCH],
    SUFFIXES,
  );

describe("cycleRows", () => {
  it("names a cycle by its members' qualified labels, and its file when they share one", () => {
    expect(rows([A, B])).toMatchObject([{ label: "Comp.a ↔ Comp.b", meta: "list/index.tsx · 2 nodes" }]);
  });

  it("marks a function that calls itself", () => {
    expect(rows([FETCH])).toMatchObject([{ label: "fetchUser (self)", meta: "api.ts · 1 node" }]);
  });

  it("counts the files of a cycle across several, and lists the full ids on hover", () => {
    expect(rows([A, FETCH])).toEqual([
      { ids: [A.id, FETCH.id], label: "Comp.a ↔ fetchUser", meta: "2 nodes · 2 files", title: `${A.id}\n${FETCH.id}` },
    ]);
  });
});
