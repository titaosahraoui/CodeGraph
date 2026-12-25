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

  it("names the owner after the parent where the engine gives no owner label, as for Rust", () => {
    expect(qualifiedLabel({ label: "close", parentId: "src/auth.rs::Session" })).toBe("Session.close");
    expect(qualifiedLabel({ label: "local", parentId: "src/defs.rs::Foo.run@L35" })).toBe("Foo.run.local");
  });
});

describe("Python labels", () => {
  const python = {
    nonPublic: false,
    isGenerator: false,
    isAbstract: false,
    isFinal: false,
    isOverload: false,
    isProperty: false,
  };

  it("uses recorded owners even for accessors and nested members", () => {
    const member = { python, parentId: "opaque", ownerLabel: { label: "Outer.User" } };
    expect(qualifiedLabel({ ...member, label: "email", displayLabel: "email (set)" })).toBe("Outer.User.email (set)");
    expect(qualifiedLabel({ ...member, label: "helper" })).toBe("Outer.User.helper");
    expect(qualifiedLabel({ python, label: "inner", ownerLabel: { label: "top" } })).toBe("top.inner");
  });

  it("keeps each startup label with its filename", () => {
    for (const displayLabel of ["module init", "main block"]) {
      expect(qualifiedLabel({ python, kind: "module", filePath: "pkg/worker.py", label: "internal", displayLabel }))
        .toBe(`${displayLabel} · worker.py`);
    }
  });
});
