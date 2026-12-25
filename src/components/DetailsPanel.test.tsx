import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, test } from "vitest";
import type { NodeDetails } from "../details/nodeDetails";
import type { CodeNode } from "../types/graph";
import { DetailsPanel } from "./DetailsPanel";

const node = {
  id: "src/main.rs::main",
  label: "main",
  kind: "function",
  language: "rust",
  filePath: "src/main.rs",
  lineRange: [6, 15],
} as unknown as CodeNode;

type PanelProps = Parameters<typeof DetailsPanel>[0];

function render(props: Partial<PanelProps> = {}): string {
  return renderToStaticMarkup(
    <DetailsPanel
      details={{ node, incoming: [], outgoing: [] }}
      onSelect={() => {}}
      onClose={() => {}}
      readSnippet={() => Promise.resolve("")}
      {...props}
    />,
  );
}

test("adds an inferred return type while preserving documented signatures", () => {
  const panel = (summary?: string) => render({
    details: { node: { ...node, language: "typescript", summary }, incoming: [], outgoing: [] },
    inferred: "→ string",
  });
  expect(panel()).toContain("→ string");
  expect(panel("Loads users")).toContain("Loads users");
  expect(panel("Loads users")).not.toContain("→ string");
});

test("offers the editor when it can open one", () => {
  expect(render({ openInEditor: () => Promise.resolve() })).toContain("Open in VS Code");
});

test("leaves the editor button out where there is no editor to open, as on the website", () => {
  expect(render()).not.toContain("Open in VS Code");
});

test("offers the file view where there is one to open", () => {
  expect(render({ onOpenFile: () => {} })).toContain("Open file view");
  expect(render()).not.toContain("Open file view");
});

test("offers a trace from every traceable symbol, and from no other", () => {
  const offers = (over: Partial<CodeNode>) =>
    render({ onTrace: () => {}, details: { node: { ...node, ...over }, incoming: [], outgoing: [] } }).includes(
      "Trace from here",
    );
  expect(offers({ kind: "module" })).toBe(true);
  expect(offers({ kind: "value", archetype: "component" })).toBe(true);
  expect(offers({ kind: "value", hasOutgoingTraversableEdge: true })).toBe(true);
  expect(offers({ kind: "value", hasOutgoingTraversableEdge: false })).toBe(false);
  expect(offers({ kind: "interface" })).toBe(false);
});

describe("callers and callees", () => {
  const save: CodeNode = {
    ...node,
    language: "typescript",
    id: "src/ui/form/index.tsx::Form.save",
    label: "save",
    ownerLabel: { label: "Form" },
    filePath: "src/ui/form/index.tsx",
    lineRange: [12, 14],
  };
  const details: NodeDetails = {
    node,
    incoming: [],
    outgoing: [{ node: save, edgeKind: "wire", orders: [2, 5], details: ["onBlur", "onClick"] }],
  };
  it("separates types and breaks down guesses, candidates and distinct test callers", () => {
    const test = { ...save, entryKind: "test" as const };
    const call = { ...details.outgoing[0], node: test };
    const html = render({ details: { node, incoming: [
      { ...call, guessed: true },
      { ...call, edgeKind: "dispatch", candidate: true },
      { ...call, edgeKind: "typeRef" },
    ], outgoing: [] } });
    expect(html).toContain('Called by <span class="details-count">2</span>');
    expect(html).toContain("1 guess · 1 possible · 1 test caller");
    expect(html).toContain('Type references to this symbol <span class="details-count">1</span>');
    expect(render({ details: { node, incoming: [{ ...call, edgeKind: "typeRef" }], outgoing: [] } }))
      .toContain("No callers found");
  });

  it("shows only workflow sites with step numbers before other project calls", () => {
    const outside = { ...details.outgoing[0], node: { ...node, id: "other", label: "other" },
      orders: [97], outsideTrace: true };
    const html = render({ showOrder: true, details: { ...details, incoming: [outside], outgoing: [outside, ...details.outgoing] } });
    expect(html.match(/Not in this trace/g)).toHaveLength(1);
    expect(html).toMatch(/2, 5.*Form.save.*Not in this trace.*Called by.*other.*Calls.*other/s);
    expect(html).not.toContain("97");
  });

  /** The text of the one row, tags dropped. */
  const row = (props: Partial<PanelProps>) => {
    const html = render({ details, ...props });
    return html.slice(html.indexOf("mini-symbol-row")).replace(/^[^>]*>/, "").replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").trim();
  };

  it("say how they are linked, their qualified name and their short path", () => {
    const pathSuffixes = new Map([["src/ui/form/index.tsx", "form/index.tsx"]]);
    expect(row({ showOrder: true, pathSuffixes })).toBe("2, 5 wire Form.save form/index.tsx:12");
    expect(render({ details })).toContain("src/ui/form/index.tsx:12");
  });

  it("count call sites and name what they are for instead of steps outside a workflow", () => {
    expect(row({ showOrder: false })).toBe("wire Form.save ×2 onBlur, onClick index.tsx:12");
  });
});

test("shows conditional Rust owners and candidate locations without exposing IDs", () => {
  const panel = render({
    details: {
      node: {
        ...node, id: "opaque@L6", label: "start", ownerLabel: { label: "Other" },
        ownerStatus: "unresolved",
        ownerCandidates: [
          { id: "win-owner", filePath: "win.rs", line: 3 },
          { id: "unix-owner", filePath: "unix.rs", line: 5 },
        ],
        rust: { visibility: null, receiver: "&self", isUnsafe: false, isConst: false, abi: null,
          cfg: ["cfg(unix)"], derives: [], traitName: null, implType: "Other", row: null, fields: [] },
      },
      incoming: [], outgoing: [],
    },
  });
  for (const fact of ["Other::start", "cfg(unix)", "Owner unresolved", "win.rs:3", "unix.rs:5"]) {
    expect(panel).toContain(fact);
  }
  expect(panel).not.toContain("@L6");
});

test("shows Not shown in this view with Open file view when absent from canvas", () => {
  const html = render({ notShownInView: true, onOpenFile: () => {} });
  expect(html).toContain("Not shown in this view");
  expect(html).toContain("Open file view");
});

test("lists same-name siblings under Also named", () => {
  const sibling = { ...node, id: "src/main.rs::other_main", lineRange: [20, 25] as [number, number] };
  const html = render({ sameName: { name: "main", others: [sibling] } });
  expect(html).toContain("Also named main");
  expect(html).toContain("src/main.rs:20");
});

test("omits Trace on a type and gives each owned method its own Trace button", () => {
  const owner: CodeNode = { ...node, kind: "struct", label: "Repo" };
  const method: CodeNode = { ...node, id: "src/main.rs::Repo.save", kind: "method", label: "save", parentId: owner.id };
  const html = render({ onTrace: () => {}, details: { node: owner, methods: [method], incoming: [], outgoing: [] } });
  expect(html).not.toContain("Trace from here");
  expect(html).toContain("Methods");
  expect(html).toContain(">Trace</button>");
});

test("explains that uses of constants and unit variants are not tracked", () => {
  const rustBase = {
    visibility: "pub", receiver: null, isUnsafe: false, isConst: true, abi: null,
    cfg: [], derives: [], traitName: null, implType: null, row: null, fields: [],
  };
  const constant: CodeNode = { ...node, kind: "value", label: "MAX", rust: rustBase };
  const staticWithCalls: CodeNode = {
    ...node, kind: "value", label: "POOL", hasOutgoingTraversableEdge: true,
    rust: { ...rustBase, isConst: false },
  };
  const unitVariant: CodeNode = {
    ...node, kind: "value", label: "Idle",
    rust: { ...rustBase, isConst: false, row: "variant", fields: [] },
  };
  const payloadVariant: CodeNode = {
    ...node, kind: "value", label: "Fast",
    rust: { ...rustBase, isConst: false, row: "variant", fields: ["u32"] },
  };
  const caller: CodeNode = { ...node, id: "src/main.rs::pick", label: "pick" };
  for (const sym of [constant, staticWithCalls, unitVariant]) {
    expect(render({ details: { node: sym, incoming: [], outgoing: [] } }))
      .toContain("Uses of constants and unit variants are not tracked");
  }
  expect(render({ details: { node: payloadVariant, incoming: [], outgoing: [] } }))
    .toContain("No callers found");
  const fastHtml = render({
    details: {
      node: payloadVariant,
      incoming: [{ node: caller, edgeKind: "instantiate", orders: [1], details: ["Fast"] }],
      outgoing: [],
    },
  });
  expect(fastHtml).toContain("pick");
  expect(fastHtml).not.toContain("Uses of constants and unit variants are not tracked");
});

test("marks only guesses with ? and not syntax-proven edges", () => {
  const callee: CodeNode = { ...node, id: "src/main.rs::helper", label: "helper" };
  const html = render({
    details: {
      node,
      incoming: [],
      outgoing: [{ node: callee, edgeKind: "call", orders: [1], details: [] }],
    },
  });
  expect(html).not.toContain("guess");
  expect(html).not.toContain(">?<");
  const guessed = render({
    details: {
      node,
      incoming: [],
      outgoing: [{ node: callee, edgeKind: "call", orders: [1], details: [], guessed: true }],
    },
  });
  expect(guessed).toContain("1 guess");
  expect(guessed).toContain(">?<");
});
