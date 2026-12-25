import { describe, expect, it } from "vitest";
import {
  back,
  breadcrumbs,
  canBack,
  canForward,
  currentView,
  forward,
  initialHistory,
  push,
  sameView,
  toggleExpanded,
  traceOf,
  type View,
} from "./history";

const file = (path: string): View => ({ kind: "file", path });

describe("history", () => {
  it("starts at the overview with nothing to go back or forward to", () => {
    const h = initialHistory();
    expect(currentView(h)).toEqual({ kind: "overview", expanded: [] });
    expect([canBack(h), canForward(h)]).toEqual([false, false]);
  });

  it("goes back and forward over pushed views", () => {
    let h = push(initialHistory(), { kind: "folder", path: "src" });
    h = push(h, file("src/a.ts"));
    expect(currentView(h)).toEqual(file("src/a.ts"));
    h = back(h);
    expect(currentView(h)).toEqual({ kind: "folder", path: "src" });
    expect(canForward(h)).toBe(true);
    expect(currentView(forward(h))).toEqual(file("src/a.ts"));
  });

  it("drops the forward history when a new view is pushed after going back", () => {
    let h = push(push(initialHistory(), file("a.ts")), file("b.ts"));
    h = push(back(h), file("c.ts"));
    expect(h.entries.map((v) => (v.kind === "file" ? v.path : v.kind))).toEqual(["overview", "a.ts", "c.ts"]);
    expect(canForward(h)).toBe(false);
  });

  it("ignores pushing the view already shown, and back/forward at the ends", () => {
    const h = push(initialHistory(), file("a.ts"));
    expect(push(h, file("a.ts"))).toBe(h);
    expect(back(back(h)).index).toBe(0);
    expect(forward(h)).toBe(h);
  });

  it("expands and collapses in place without adding a step", () => {
    let h = toggleExpanded(initialHistory(), "dir:a");
    h = toggleExpanded(h, "file:b.ts");
    expect(currentView(h)).toEqual({ kind: "overview", expanded: ["dir:a", "file:b.ts"] });
    h = toggleExpanded(h, "dir:a");
    expect(currentView(h)).toEqual({ kind: "overview", expanded: ["file:b.ts"] });
    expect(h.entries).toHaveLength(1);
  });

  it("takes a trace from the same root for the same view, whatever the root is called by now", () => {
    const id = "a.tsx::Comp.@effect";
    expect(sameView(traceOf({ id, label: "effect (on a)" }), traceOf({ id, label: "effect (on a, b)" }))).toBe(true);
  });

  it("does not expand outside the overview", () => {
    const h = push(initialHistory(), file("a.ts"));
    expect(toggleExpanded(h, "dir:a")).toBe(h);
  });
});

describe("breadcrumbs", () => {
  it("climbs from the overview through folders to a file and a trace", () => {
    const crumbs = breadcrumbs(traceOf({ id: "server/controllers/admin.controller.ts::list", label: "list" }));
    expect(crumbs.map((c) => c.label)).toEqual([
      "Overview",
      "server/",
      "controllers/",
      "admin.controller.ts",
      "trace: list",
    ]);
    expect(crumbs[2].view).toEqual({ kind: "folder", path: "server/controllers" });
    expect(crumbs[3].view).toEqual({ kind: "file", path: "server/controllers/admin.controller.ts" });
  });

  it("names the trace as its card is, without pretending everything is a function", () => {
    const last = (root: Parameters<typeof traceOf>[0]) => breadcrumbs(traceOf(root)).pop()!.label;
    expect(last({ id: "src/index.ts::<module>", label: "<module>", displayLabel: "module init" })).toBe(
      "trace: module init",
    );
    expect(last({ id: "app/users/route.ts::GET", label: "GET", displayLabel: "GET /users" })).toBe("trace: GET /users");
    expect(
      last({ id: "a.tsx::Comp.@effect", label: "@effect", displayLabel: "effect (on id)", ownerLabel: { label: "Comp" } }),
    ).toBe("trace: Comp › effect (on id)");
  });

  it("is just the overview for the overview and the folder chain for a folder", () => {
    expect(breadcrumbs({ kind: "overview", expanded: ["dir:x"] }).map((c) => c.label)).toEqual(["Overview"]);
    expect(breadcrumbs({ kind: "folder", path: "a/b" }).map((c) => c.label)).toEqual(["Overview", "a/", "b/"]);
  });
});

it("uses file facts and disambiguates duplicate Rust labels by line", () => {
  const rust = { visibility: null, receiver: null, isUnsafe: false, isConst: false, abi: null,
    cfg: ["cfg(windows)"], derives: [], traitName: null, implType: null, row: null, fields: [] };
  const root = { language: "rust" as const, filePath: "src/lib.rs", id: "opaque@L9", label: "sep", rust };
  expect(breadcrumbs(traceOf(root)).map((item) => item.label)).toEqual(["Overview", "src/", "lib.rs", "trace: sep"]);
  const duplicate = traceOf({ ...root, lineRange: [9, 9], rust: { ...rust, duplicateLabel: true } });
  expect(breadcrumbs(duplicate).pop()?.label).toBe("trace: sep:9");
});
