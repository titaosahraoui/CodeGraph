import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { CodeNode, ProjectSummary } from "../types/graph";
import { Sidebar } from "./Sidebar";

const entryFn: CodeNode = {
  id: "src/main.rs::main",
  label: "main",
  kind: "function",
  language: "rust",
  filePath: "src/main.rs",
  lineRange: [1, 3],
  isEntryPoint: true,
  entryKind: "main",
};

const entryStruct: CodeNode = {
  id: "src/lib.rs::Config",
  label: "Config",
  kind: "struct",
  language: "rust",
  filePath: "src/lib.rs",
  lineRange: [1, 5],
  isEntryPoint: true,
  entryKind: "module",
};

const project: ProjectSummary = {
  rootPath: "C:/repo",
  fileCount: 2,
  skipped: [],
  entryPoints: [entryFn, entryStruct],
  nodeCount: 2,
  edgeCount: 0,
  heuristicEdgeCount: 0,
  trusted: false,
};

function renderSidebar(over: Partial<Parameters<typeof Sidebar>[0]> = {}): string {
  return renderToStaticMarkup(
    <Sidebar
      project={project}
      job={null}
      onCancelJob={() => {}}
      resolution={null}
      recentProjects={[]}
      onOpenRecent={() => {}}
      selectedId={null}
      traceRootId={null}
      cycles={[]}
      focusedCycleIds={null}
      onOpenFolder={() => {}}
      onSelect={() => {}}
      onTrace={() => {}}
      onSelectCycle={() => {}}
      searchNodes={() => Promise.resolve([])}
      servers={[]}
      installing={null}
      canInstall
      onInstallServer={() => {}}
      tree={[]}
      highlightPath={null}
      reveal={null}
      onOpenFolderView={() => {}}
      onOpenFile={() => {}}
      onOpenInEditor={() => {}}
      theme="dark"
      onToggleTheme={() => {}}
      onReanalyze={null}
      initialTab="entries"
      {...over}
    />,
  );
}

describe("Sidebar (spec §8.2)", () => {
  it("gives traceable rows a Trace button and omits it on non-traceable symbols", () => {
    const html = renderSidebar();
    expect(html.match(/class="row-trace-button"/g)).toHaveLength(1);
    expect(html).toContain('aria-label="Trace main"');
    expect(html).not.toContain('aria-label="Trace Config"');
  });

  it("wires the search box as a combobox with Ctrl+K hint", () => {
    const html = renderSidebar();
    expect(html).toContain('role="combobox"');
    expect(html).toContain("Ctrl+K");
  });

  it("uses traceRootId rather than selectedId for the Cycles tab empty state", () => {
    const html = renderSidebar({ initialTab: "cycles", selectedId: entryFn.id, traceRootId: null });
    expect(html).toContain("Trace a symbol to inspect cycles.");
  });
});
