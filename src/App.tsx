import { open } from "@tauri-apps/plugin-dialog";
import type { Edge } from "@xyflow/react";
import { useRef, useState } from "react";
import { analyzeProject, getWorkflow } from "./api";
import { GraphCanvas } from "./components/GraphCanvas";
import { Sidebar } from "./components/Sidebar";
import { layoutLeftToRight } from "./layout/elkLayout";
import { toFlowElements, type CodeFlowNode } from "./layout/viewModel";
import type { CodeNode, ProjectSummary } from "./types/graph";
import "./App.css";

export default function App() {
  const [project, setProject] = useState<ProjectSummary | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  // Nodes and edges change together, so they live in one state.
  const [flow, setFlow] = useState<{ nodes: CodeFlowNode[]; edges: Edge[] }>({ nodes: [], edges: [] });
  // Only the latest workflow request may update the canvas.
  const latestRequest = useRef(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function openFolder() {
    const folder = await open({ directory: true, title: "Open a project folder" });
    if (typeof folder !== "string") return;
    setBusy(true);
    setError(null);
    try {
      const summary = await analyzeProject(folder);
      setProject(summary);
      latestRequest.current++;
      setFlow({ nodes: [], edges: [] });
      setSelectedId(null);
      const main = summary.entryPoints.find((n) => n.entryKind === "main");
      if (main) await showWorkflow(main);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function showWorkflow(root: CodeNode) {
    const request = ++latestRequest.current;
    setSelectedId(root.id);
    setError(null);
    try {
      const { nodes, edges } = toFlowElements(await getWorkflow(root.id));
      const laidOut = await layoutLeftToRight(nodes, edges);
      if (request === latestRequest.current) setFlow({ nodes: laidOut, edges });
    } catch (e) {
      if (request === latestRequest.current) setError(String(e));
    }
  }

  return (
    <div className="app">
      <Sidebar project={project} busy={busy} selectedId={selectedId} onOpenFolder={openFolder} onSelect={showWorkflow} />
      <main className="canvas">
        {error && <div className="error-banner">{error}</div>}
        {flow.nodes.length > 0 ? (
          <GraphCanvas nodes={flow.nodes} edges={flow.edges} />
        ) : (
          <div className="empty-state">{project ? "Pick an entry point to see its workflow." : "Open a Rust project folder to begin."}</div>
        )}
      </main>
    </div>
  );
}
