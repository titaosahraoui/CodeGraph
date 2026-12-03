import { open } from "@tauri-apps/plugin-dialog";
import type { Edge } from "@xyflow/react";
import { useRef, useState } from "react";
import { analyzeProject, getWorkflow, searchNodes } from "./api";
import { GraphCanvas, type CycleFocus } from "./components/GraphCanvas";
import { Sidebar } from "./components/Sidebar";
import { layoutLeftToRight } from "./layout/elkLayout";
import { toFlowElements, type WorkflowNode } from "./layout/viewModel";
import type { CodeNode, ProjectSummary } from "./types/graph";
import "./App.css";

const DEFAULT_DEPTH = 5;

interface WorkflowState {
  nodes: WorkflowNode[];
  edges: Edge[];
  cycles: string[][];
}

const EMPTY_FLOW: WorkflowState = { nodes: [], edges: [], cycles: [] };

export default function App() {
  const [project, setProject] = useState<ProjectSummary | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [depthLimit, setDepthLimit] = useState(DEFAULT_DEPTH);
  const [unlimited, setUnlimited] = useState(false);
  // Nodes, edges and cycles change together, so they live in one state.
  const [flow, setFlow] = useState<WorkflowState>(EMPTY_FLOW);
  const [focusedCycle, setFocusedCycle] = useState<CycleFocus | null>(null);
  // Only the latest workflow request may update the canvas.
  const latestRequest = useRef(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const effectiveDepth = unlimited ? undefined : depthLimit;

  async function openFolder() {
    const folder = await open({ directory: true, title: "Open a project folder" });
    if (typeof folder !== "string") return;
    setBusy(true);
    setError(null);
    try {
      const summary = await analyzeProject(folder);
      setProject(summary);
      latestRequest.current++;
      setFlow(EMPTY_FLOW);
      setFocusedCycle(null);
      setSelectedId(null);
      const main = summary.entryPoints.find((n) => n.entryKind === "main");
      if (main) await loadWorkflow(main.id, effectiveDepth);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function loadWorkflow(rootId: string, maxDepth: number | undefined) {
    const request = ++latestRequest.current;
    setSelectedId(rootId);
    setFocusedCycle(null);
    setError(null);
    try {
      const graphData = await getWorkflow(rootId, maxDepth);
      const { nodes, edges } = toFlowElements(graphData, rootId);
      const laidOut = await layoutLeftToRight(nodes, edges);
      if (request === latestRequest.current) {
        setFlow({ nodes: laidOut, edges, cycles: graphData.cycles });
        setFocusedCycle(null);
      }
    } catch (e) {
      if (request === latestRequest.current) setError(String(e));
    }
  }

  function handleSelectEntry(root: CodeNode) {
    void loadWorkflow(root.id, effectiveDepth);
  }

  function handleDepthChange(nextDepth: number) {
    setDepthLimit(nextDepth);
    setUnlimited(false);
    if (selectedId) void loadWorkflow(selectedId, nextDepth);
  }

  function handleUnlimitedChange(nextUnlimited: boolean) {
    setUnlimited(nextUnlimited);
    if (selectedId) void loadWorkflow(selectedId, nextUnlimited ? undefined : depthLimit);
  }

  function handleStubClick() {
    if (unlimited) return;
    handleDepthChange(depthLimit + 1);
  }

  function focusCycle(cycle: string[]) {
    setFocusedCycle((prev) => ({ ids: cycle, trigger: (prev?.trigger ?? 0) + 1 }));
  }

  return (
    <div className="app">
      <Sidebar
        project={project}
        busy={busy}
        selectedId={selectedId}
        cycles={flow.cycles}
        focusedCycleIds={focusedCycle?.ids ?? null}
        onOpenFolder={openFolder}
        onSelect={handleSelectEntry}
        onSelectCycle={focusCycle}
        searchNodes={searchNodes}
      />
      <main className="canvas">
        <header className="toolbar">
          <label className="depth-control" htmlFor="depth-slider">
            <span className="toolbar-label">Depth</span>
            <input
              id="depth-slider"
              type="range"
              min={1}
              max={Math.max(12, depthLimit)}
              value={depthLimit}
              disabled={unlimited}
              onChange={(e) => handleDepthChange(Number(e.target.value))}
            />
            <span className="depth-value">{unlimited ? "∞" : depthLimit}</span>
          </label>
          <label className="unlimited-toggle">
            <input
              type="checkbox"
              checked={unlimited}
              onChange={(e) => handleUnlimitedChange(e.target.checked)}
            />
            <span>Unlimited</span>
          </label>
        </header>
        <div className="canvas-body">
          {error && <div className="error-banner">{error}</div>}
          {flow.nodes.length > 0 ? (
            <GraphCanvas
              nodes={flow.nodes}
              edges={flow.edges}
              focusedCycle={focusedCycle}
              onClearFocus={() => setFocusedCycle(null)}
              onStubClick={handleStubClick}
            />
          ) : (
            <div className="empty-state">{project ? "Pick an entry point to see its workflow." : "Open a Rust project folder to begin."}</div>
          )}
        </div>
      </main>
    </div>
  );
}
