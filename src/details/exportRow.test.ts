import { describe, expect, it } from "vitest";
import { exportRow, relativeSpecifier } from "./exportRow";

const entry = { label: "Bar", kind: "function" as const, isDefault: false, isTypeOnly: false, isAmbient: false };

describe("relativeSpecifier", () => {
  it("writes a project path as the file would import it", () => {
    expect(relativeSpecifier("src/ui/index.ts", "src/ui/Button.tsx")).toBe("./Button");
    expect(relativeSpecifier("src/ui/index.ts", "src/lib/date/format.ts")).toBe("../lib/date/format");
    expect(relativeSpecifier("index.ts", "types.d.ts")).toBe("./types");
  });
});

describe("exportRow", () => {
  it("shows an alias with its original name and where it comes from", () => {
    expect(exportRow({ ...entry, originalName: "Foo", fromPath: "src/foo.ts" }, "./foo")).toEqual({
      label: "Bar (from Foo)",
      detail: "← ./foo",
      chips: [],
    });
  });

  it("marks type-only and default re-exports, and gives local exports their line", () => {
    expect(exportRow({ ...entry, isTypeOnly: true, isDefault: true, line: 7 })).toEqual({
      label: "Bar",
      detail: ":7",
      chips: ["default", "type"],
    });
  });
});
