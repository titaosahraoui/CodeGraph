import { describe, expect, it } from "vitest";
import {
  INITIAL_DISCLOSURE,
  disclosureReducer,
  fileDisclosure,
  railMode,
  type Disclosure,
  type DisclosureAction,
} from "./disclosure";

const run = (actions: DisclosureAction[], from: Disclosure = INITIAL_DISCLOSURE): Disclosure =>
  actions.reduce(disclosureReducer, from);
const open = (path: string, internalCount = 0, hookRows: Record<string, number> = {}): DisclosureAction => ({
  type: "openFile",
  path,
  internalCount,
  hookRows,
});

describe("defaults", () => {
  it("starts with Types off and the rail open", () => {
    expect(INITIAL_DISCLOSURE).toMatchObject({ showTypes: false, railOpen: true });
  });

  it("shows everything in a file nothing was decided about yet", () => {
    expect(fileDisclosure(INITIAL_DISCLOSURE, "a.ts")).toEqual({ internalOpen: true, hooksOpen: {}, showAll: [] });
  });
});

describe("auto-collapse on first open", () => {
  it("collapses Internal above 8 unpromoted nodes, not at 8", () => {
    const state = run([open("eight.ts", 8), open("nine.ts", 9)]);
    expect(fileDisclosure(state, "eight.ts").internalOpen).toBe(true);
    expect(fileDisclosure(state, "nine.ts").internalOpen).toBe(false);
  });

  it("collapses each Hooks & state strip above 6 rows, not at 6", () => {
    const state = run([open("a.tsx", 0, { "a.tsx::Six": 6, "a.tsx::Seven": 7 })]);
    expect(fileDisclosure(state, "a.tsx").hooksOpen).toEqual({ "a.tsx::Six": true, "a.tsx::Seven": false });
  });
});

describe("manual overrides", () => {
  it("are remembered for that file when it is opened again", () => {
    const state = run([
      open("big.ts", 20, { "big.ts::C": 9 }),
      { type: "toggleInternal", path: "big.ts" },
      { type: "toggleHooks", path: "big.ts", nodeId: "big.ts::C" },
      open("other.ts", 20),
      open("big.ts", 20, { "big.ts::C": 9 }),
    ]);
    expect(fileDisclosure(state, "big.ts")).toMatchObject({ internalOpen: true, hooksOpen: { "big.ts::C": true } });
    expect(fileDisclosure(state, "other.ts").internalOpen).toBe(false);
  });

  it("are not undone when language servers change the counts under an open file", () => {
    const state = run([open("a.ts", 3), open("a.ts", 12)]);
    expect(fileDisclosure(state, "a.ts").internalOpen).toBe(true);
  });

  it("still decide about a component that appears in a file already opened", () => {
    const state = run([open("a.tsx", 0, { "a.tsx::A": 2 }), open("a.tsx", 0, { "a.tsx::A": 9, "a.tsx::New": 9 })]);
    expect(fileDisclosure(state, "a.tsx").hooksOpen).toEqual({ "a.tsx::A": true, "a.tsx::New": false });
  });

  it("opens a folded rail or Internal idempotently", () => {
    const folded = run([open("big.ts", 20), { type: "toggleRail" }]);
    expect(folded.railOpen).toBe(false);
    expect(fileDisclosure(folded, "big.ts").internalOpen).toBe(false);
    const revealed = run([{ type: "openRail" }, { type: "openInternal", path: "big.ts" }], folded);
    expect(revealed.railOpen).toBe(true);
    expect(fileDisclosure(revealed, "big.ts").internalOpen).toBe(true);
    expect(disclosureReducer(revealed, { type: "openRail" })).toBe(revealed);
    expect(disclosureReducer(revealed, { type: "openInternal", path: "big.ts" })).toBe(revealed);
  });

  it("remembers which rail compartments show every row", () => {
    const state = run([open("a.ts"), { type: "showAllRows", path: "a.ts", compartment: "types" }, open("a.ts")]);
    expect(fileDisclosure(state, "a.ts").showAll).toEqual(["types"]);
    expect(fileDisclosure(state, "b.ts").showAll).toEqual([]);
  });
});

describe("session-sticky state", () => {
  it("keeps Types and the rail state while moving between files", () => {
    const state = run([open("a.ts"), { type: "toggleTypes" }, { type: "toggleRail" }, open("b.ts")]);
    expect(state).toMatchObject({ showTypes: true, railOpen: false });
  });

  it("forgets per-file choices when another project opens, since paths can repeat", () => {
    const state = run([open("src/index.ts", 20), { type: "toggleTypes" }, { type: "newProject" }]);
    expect(state.showTypes).toBe(true);
    expect(fileDisclosure(state, "src/index.ts").internalOpen).toBe(true);
  });
});

describe("railMode", () => {
  it("docks from 1100px of pane width and becomes an overlay below, open or not", () => {
    expect(railMode(1100, true)).toBe("docked");
    expect(railMode(1099, true)).toBe("overlay");
    expect(railMode(800, false)).toBe("overlay");
  });

  it("stays folded in a wide pane once the user folded it", () => {
    expect(railMode(1600, false)).toBe("folded");
  });
});
