import { describe, expect, it } from "vitest";
import { qualifiedLabel } from "./displayLabel";

describe("qualifiedLabel", () => {
  it("puts the owner in front of a member, and leaves a top-level symbol alone", () => {
    expect(qualifiedLabel({ label: "handleClick", ownerLabel: { label: "Comp" } })).toBe("Comp.handleClick");
    expect(qualifiedLabel({ label: "@effect", displayLabel: "effect (on id)", ownerLabel: { label: "Comp" } })).toBe(
      "Comp › effect (on id)",
    );
    expect(qualifiedLabel({ label: "<module>", displayLabel: "module init" })).toBe("module init");
  });

  it("names the owner after the parent where the engine gives no owner label, as for Rust and Python", () => {
    expect(qualifiedLabel({ label: "close", parentId: "src/auth.rs::Session" })).toBe("Session.close");
    expect(qualifiedLabel({ label: "local", parentId: "src/defs.rs::Foo.run@L35" })).toBe("Foo.run.local");
  });
});
