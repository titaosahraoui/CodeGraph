import { describe, expect, it } from "vitest";
import type { TreeEntry } from "../types/structure";
import { ancestorsOf, buildTree, defaultOpen, visibleRows } from "./tree";

const dir = (path: string): TreeEntry => ({ path, isDir: true, isSource: false, reached: false });
const src = (path: string, role: TreeEntry["role"], reached: boolean): TreeEntry => ({
  path,
  isDir: false,
  isSource: true,
  role,
  reached,
});
const plain = (path: string): TreeEntry => ({ path, isDir: false, isSource: false, reached: false });

const ENTRIES: TreeEntry[] = [
  plain("package.json"),
  dir("src"),
  src("src/main.ts", "entry", true),
  src("src/Zeta.ts", "other", true),
  dir("src/services"),
  src("src/services/mail.service.ts", "service", true),
  src("src/orphan.ts", "other", false),
  dir("docs"),
  plain("docs/README.md"),
];

describe("buildTree", () => {
  it("nests entries, folders before files, alphabetical ignoring case", () => {
    const tree = buildTree(ENTRIES);
    expect(tree.map((n) => n.name)).toEqual(["docs", "src", "package.json"]);
    const src = tree[1];
    expect(src.children.map((n) => n.name)).toEqual(["services", "main.ts", "orphan.ts", "Zeta.ts"]);
  });

  it("gives source files a role dot and marks the ones no entry reaches", () => {
    const [, srcDir] = buildTree(ENTRIES);
    const byName = Object.fromEntries(srcDir.children.map((n) => [n.name, n]));
    expect(byName["main.ts"]).toMatchObject({ role: "entry", hint: undefined });
    expect(byName["orphan.ts"]).toMatchObject({ role: "other", hint: "not reached" });
    const readme = buildTree(ENTRIES)[0].children[0];
    expect(readme).toMatchObject({ role: undefined, hint: undefined, isSource: false });
  });

  it("tags ambient declaration files as ambient, not as unreached", () => {
    const tree = buildTree([
      src("globals.d.ts", "types", false),
      src("env.d.mts", "types", false),
      src("types.ts", "types", false),
    ]);
    expect(Object.fromEntries(tree.map((n) => [n.name, n.hint]))).toEqual({
      "globals.d.ts": "ambient",
      "env.d.mts": "ambient",
      "types.ts": "not reached",
    });
  });
});

describe("visibleRows", () => {
  it("shows a folder's children only while it is open", () => {
    const tree = buildTree(ENTRIES);
    expect(visibleRows(tree, new Set()).map((r) => r.node.path)).toEqual(["docs", "src", "package.json"]);
    const rows = visibleRows(tree, new Set(["src", "src/services"]));
    expect(rows.map((r) => [r.node.path, r.depth])).toContainEqual(["src/services/mail.service.ts", 2]);
    expect(rows.find((r) => r.node.path === "docs")?.open).toBe(false);
  });
});

describe("paths", () => {
  it("lists a path's folders outermost first", () => {
    expect(ancestorsOf("a/b/c.ts")).toEqual(["a", "a/b"]);
    expect(ancestorsOf("c.ts")).toEqual([]);
  });

  it("opens the folders leading to entry files first", () => {
    expect([...defaultOpen(ENTRIES)]).toEqual(["src"]);
  });

  it("opens the top-level folders when no file is an entry", () => {
    const noEntry = ENTRIES.map((e) => (e.role === "entry" ? { ...e, role: "other" as const } : e));
    expect([...defaultOpen(noEntry)].sort()).toEqual(["docs", "src"]);
  });
});
