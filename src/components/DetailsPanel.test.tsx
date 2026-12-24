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
