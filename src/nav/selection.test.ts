import { describe, expect, it } from "vitest";
import type { GroupedNode } from "../layout/grouping";
import type { MapNode } from "../types/structure";
import {
  selectAndCenterState,
  selectMapNodeState,
  selectSymbolState,
  structuralSelectionState,
} from "./selection";

const mapNode = (kind: MapNode["kind"], path: string): MapNode => ({
  id: `${kind}:${path}`,
  kind,
  label: path,
  path,
  role: "other",
  fileCount: 1,
  expandable: false,
  expanded: false,
  outside: false,
  typeOnly: false,
  unreached: false,
});

describe("extracted selection behavior (baseline)", () => {
  it("ignores more nodes and selects file/folder map nodes", () => {
    expect(selectMapNodeState(mapNode("more", "src"))).toBeNull();
    expect(selectMapNodeState(mapNode("file", "src/a.ts"))).toEqual({
      mapPanel: { kind: "file", path: "src/a.ts" },
      panelNodeId: null,
      revealPath: "src/a.ts",
    });
    expect(selectMapNodeState(mapNode("folder", "src"))).toEqual({
      mapPanel: { kind: "folder", path: "src" },
      panelNodeId: null,
      revealPath: "src",
    });
  });

  it("reveals the owning file when it exists in the project tree", () => {
    const tree = [{ path: "src/a.ts" }];
    expect(selectSymbolState("src/a.ts::foo", tree)).toEqual({
      mapPanel: null,
      panelNodeId: "src/a.ts::foo",
      revealPath: "src/a.ts",
    });
    expect(selectSymbolState("src/missing.ts::foo", tree)).toEqual({
      mapPanel: null,
      panelNodeId: "src/missing.ts::foo",
      revealPath: null,
    });
  });

  it("identifies a collapsed summary group hiding a target symbol", () => {
    const summary: GroupedNode = {
      id: "group:file:src/a.ts",
      type: "summary",
      position: { x: 0, y: 0 },
      data: { groupId: "group:file:src/a.ts", label: "src/a.ts", memberCount: 1, memberIds: ["src/a.ts::foo"] },
    };
    expect(selectAndCenterState([summary], "src/a.ts::foo")).toEqual({
      mapPanel: null,
      panelNodeId: "src/a.ts::foo",
      groupId: "group:file:src/a.ts",
    });
  });

  it("preserves current file panel on reload and keeps focus node on open", () => {
    expect(
      structuralSelectionState("file", [{ id: "src/a.ts::x" }], "src/a.ts", "src/a.ts", "src/a.ts::x", null, false),
    ).toEqual({
      selectedId: null,
      panelNodeId: "src/a.ts::x",
      keepPanel: true,
      centerOnId: null,
      clearMapPanel: false,
    });
    expect(
      structuralSelectionState("file", [{ id: "src/b.ts::y" }], "src/a.ts", "src/b.ts", "src/a.ts::x", "src/b.ts::y", false),
    ).toEqual({
      selectedId: "src/b.ts::y",
      panelNodeId: "src/b.ts::y",
      keepPanel: false,
      centerOnId: "src/b.ts::y",
      clearMapPanel: true,
    });
  });
});
