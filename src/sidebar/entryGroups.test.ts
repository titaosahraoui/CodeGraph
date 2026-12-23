import { describe, expect, it } from "vitest";
import type { CodeNode, EntryKind, Language } from "../types/graph";
import {
  DEFAULT_ENTRY_FILTER,
  filterSymbolHits,
  groupEntryPoints,
  hiddenTestCount,
  type EntryFilter,
} from "./entryGroups";

function entry(id: string, entryKind: EntryKind, line: number, language: Language = "rust"): CodeNode {
  const [filePath, label] = id.split("::");
  return { id, label, kind: "function", language, filePath, lineRange: [line, line], isEntryPoint: true, entryKind };
}

const ALL: EntryFilter = { query: "", showTests: true, language: "all" };

/** `language > kind: id, id | kind: id` — a compact view of the groups. */
function outline(groups: ReturnType<typeof groupEntryPoints>): string[] {
  return groups.map(
    (g) => `${g.language} > ${g.kinds.map((k) => `${k.kind}: ${k.entries.map((e) => e.id).join(", ")}`).join(" | ")}`,
  );
}

describe("groupEntryPoints", () => {
  it("groups by language then kind, sorted by file and line", () => {
    const entries = [
      entry("web/app.ts::render", "reactRoot", 3, "typescript"),
      entry("src/routes.rs::index", "route", 9),
      entry("src/main.rs::t", "test", 4),
      entry("src/b.rs::b_route", "route", 2),
      entry("src/routes.rs::about", "route", 2),
      entry("src/main.rs::main", "main", 1),
      entry("tools/run.py::main", "main", 7, "python"),
    ];
    expect(outline(groupEntryPoints(entries, ALL))).toEqual([
      "rust > main: src/main.rs::main | route: src/b.rs::b_route, src/routes.rs::about, src/routes.rs::index | test: src/main.rs::t",
      "python > main: tools/run.py::main",
      "typescript > reactRoot: web/app.ts::render",
    ]);
  });

  const mixed = [
    entry("src/main.rs::main", "main", 1),
    entry("src/routes.rs::login", "route", 3),
    entry("src/auth.rs::logout", "route", 8),
    entry("src/main.rs::login_works", "test", 20),
    entry("web/app.ts::render", "reactRoot", 3, "typescript"),
  ];

  it("filters by a case-insensitive query on label or file path", () => {
    expect(outline(groupEntryPoints(mixed, { ...ALL, query: "  LOG " }))).toEqual([
      "rust > route: src/auth.rs::logout, src/routes.rs::login | test: src/main.rs::login_works",
    ]);
    expect(outline(groupEntryPoints(mixed, { ...ALL, query: "auth.rs" }))).toEqual([
      "rust > route: src/auth.rs::logout",
    ]);
    expect(groupEntryPoints(mixed, { ...ALL, query: "nothing-matches" })).toEqual([]);
  });

  it("matches the name shown, alone or behind its owner, as the engine's search does", () => {
    const init = { ...entry("src/index.ts::<module>", "module", 1, "typescript"), displayLabel: "module init" };
    const greet = { ...entry("src/user.ts::greet", "command", 4, "typescript"), ownerLabel: { label: "User" } };
    const renders = {
      ...entry("src/App.test.ts::renders", "test", 2, "typescript"),
      displayLabel: "renders rows",
      archetype: "test" as const,
      ownerLabel: { label: "App" },
    };
    const found = (query: string) =>
      groupEntryPoints([init, greet, renders], { ...ALL, query }).flatMap((g) => g.kinds.flatMap((k) => k.entries));
    expect(found("Module Init")).toEqual([init]);
    expect(found("user.greet")).toEqual([greet]);
    expect(found("App.renders")).toEqual([renders]);
    expect(found("app › renders")).toEqual([renders]);
    expect(found("<module>")).toEqual([]);
  });

  it("hides tests by default and shows them on request", () => {
    expect(outline(groupEntryPoints(mixed, DEFAULT_ENTRY_FILTER))).toEqual([
      "rust > main: src/main.rs::main | route: src/auth.rs::logout, src/routes.rs::login",
      "typescript > reactRoot: web/app.ts::render",
    ]);
    expect(outline(groupEntryPoints(mixed, { ...DEFAULT_ENTRY_FILTER, showTests: true }))[0]).toContain(
      "test: src/main.rs::login_works",
    );
  });

  it("keeps only the chosen language", () => {
    expect(outline(groupEntryPoints(mixed, { ...ALL, language: "typescript" }))).toEqual([
      "typescript > reactRoot: web/app.ts::render",
    ]);
  });

  it("counts the tests that Show tests would reveal under the other filters", () => {
    const tests = [...mixed, entry("web/app.test.ts::renders", "test", 1, "typescript")];
    expect(hiddenTestCount(tests, DEFAULT_ENTRY_FILTER)).toBe(2);
    expect(hiddenTestCount(tests, { ...DEFAULT_ENTRY_FILTER, language: "typescript" })).toBe(1);
    expect(hiddenTestCount(tests, { ...DEFAULT_ENTRY_FILTER, query: "login" })).toBe(1);
    expect(hiddenTestCount(tests, { ...DEFAULT_ENTRY_FILTER, showTests: true })).toBe(0);
  });
});

describe("filterSymbolHits", () => {
  const fn = (id: string, language: Language = "rust"): CodeNode => ({
    ...entry(id, "main", 1, language),
    isEntryPoint: false,
    entryKind: undefined,
  });

  it("drops entry points (already listed above) and other languages", () => {
    const hits = [
      fn("src/a.rs::login_user"),
      entry("src/routes.rs::login", "route", 3),
      entry("src/main.rs::login_works", "test", 20),
      fn("web/a.ts::login", "typescript"),
    ];
    expect(filterSymbolHits(hits, { ...ALL, language: "rust" }).map((n) => n.id)).toEqual(["src/a.rs::login_user"]);
    expect(filterSymbolHits(hits, ALL).map((n) => n.id)).toEqual(["src/a.rs::login_user", "web/a.ts::login"]);
  });
});
