import { renderToStaticMarkup } from "react-dom/server";
import { expect, test } from "vitest";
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

function render(openInEditor?: () => Promise<void>): string {
  return renderToStaticMarkup(
    <DetailsPanel
      details={{ node, incoming: [], outgoing: [] }}
      onSelect={() => {}}
      onClose={() => {}}
      readSnippet={() => Promise.resolve("")}
      openInEditor={openInEditor}
    />,
  );
}

test("offers the editor when it can open one", () => {
  expect(render(() => Promise.resolve())).toContain("Open in VS Code");
});

test("leaves the editor button out where there is no editor to open, as on the website", () => {
  expect(render()).not.toContain("Open in VS Code");
});
