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

  it("names the owner after the parent where the engine gives no owner label, for legacy data", () => {
    expect(qualifiedLabel({ label: "close", parentId: "src/auth.rs::Session" })).toBe("Session.close");
    expect(qualifiedLabel({ label: "local", parentId: "src/defs.rs::Foo.run@L35" })).toBe("Foo.run.local");
  });
});

it("uses Rust ownership facts even with opaque and suffixed IDs", () => {
  const node = { language: "rust" as const, label: "from", parentId: "opaque@L9", ownerLabel: { label: "Report" } };
  const rust = { visibility: null, receiver: null, isUnsafe: false, isConst: false, abi: null,
    cfg: [], derives: [], traitName: "From<Row>", implType: "Report", row: null, fields: [] };
  expect(qualifiedLabel({ ...node, rust })).toBe("<Report as From<Row>>::from");
  expect(qualifiedLabel({ ...node, label: "fmt", rust: { ...rust, traitName: "Display" } })).toBe("<Report as Display>::fmt");
  expect(qualifiedLabel({ ...node, label: "fmt" })).toBe("Report::fmt");
  expect(qualifiedLabel({ ...node, label: "new" })).toBe("Report::new");
  expect(qualifiedLabel({ ...node, ownerLabel: undefined })).toBe("from");
  expect(qualifiedLabel({ ...node, label: "Fast", ownerLabel: { label: "Mode" } })).toBe("Mode::Fast");
  expect(qualifiedLabel({ ...node, label: "push", ownerLabel: { label: "inner::Stack<u8>" } })).toBe("inner::Stack<u8>::push");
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
