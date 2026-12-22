import { describe, expect, it } from "vitest";
import { hookCounts } from "./hookCounts";

const hooks = (...names: string[]) => names.map((name, line) => ({ name, label: name, line }));

describe("hookCounts", () => {
  it("counts React's own hooks by kind and the project's together, last", () => {
    expect(hookCounts(hooks("useState", "useAuth", "useState", "useMemo", "useTeam"))).toBe(
      "2 state · 1 memo · 2 custom",
    );
  });

  it("knows every built-in hook the engine lists as a row", () => {
    expect(hookCounts(hooks("useInsertionEffect", "use"))).toBe("1 insertion effect · 1 use");
  });

  it("reads namespaced hooks as React's own", () => {
    expect(hookCounts(hooks("React.useRef"))).toBe("1 ref");
  });
});
