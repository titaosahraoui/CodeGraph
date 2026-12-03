import { open } from "@tauri-apps/plugin-dialog";
import type { Edge } from "@xyflow/react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { analyzeProject, getFullGraph, getWorkflow, openInEditor, readSnippet, searchNodes } from "./api";
import { DetailsPanel } from "./components/DetailsPanel";
import { GraphCanvas, type CenterRequest, type CycleFocus } from "./components/GraphCanvas";
import { Sidebar } from "./components/Sidebar";
import { nodeDetails } from "./details/nodeDetails";
import { layoutLeftToRight } from "./layout/elkLayout";
import { fullGraphGrouping, groupElements, groupIdOf, type GroupedNode, type GroupMode } from "./layout/grouping";
import { toFlowElements } from "./layout/viewModel";
import type { CodeNode, GraphData, ProjectSummary } from "./types/graph";
import "./App.css";

const DEFAULT_DEPTH = 5;

/** The graph on the canvas: a workflow from `rootId`, or the full graph when there is no root. */
interface GraphView {
  graph: GraphData;
  rootId?: string;
}

interface WorkflowState {
  nodes: GroupedNode[];
  edges: Edge[];
  cycles: string[][];
}

const EMPTY_FLOW: WorkflowState = { nodes: [], edges: [], cycles: [] };

export default function App() {
  const [project, setProject] = useState<ProjectSummary | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [depthLimit, setDepthLimit] = useState(DEFAULT_DEPTH);
  const [unlimited, setUnlimited] = useState(false);
  const [view, setView] = useState<GraphView | null>(null);
  const [groupMode, setGroupMode] = useState<GroupMode>("none");
  const [collapsed, setCollapsed] = useState<ReadonlySet<string>>(new Set());
  // Nodes, edges and cycles change together, so they live in one state.
  const [flow, setFlow] = useState<WorkflowState>(EMPTY_FLOW);
  const [focusedCycle, setFocusedCycle] = useState<CycleFocus | null>(null);
  // The node in the details panel, and a pending request to centre the canvas on one.
  const [panelNodeId, setPanelNodeId] = useState<string | null>(null);
  const [centerRequest, setCenterRequest] = useState<CenterRequest | null>(null);
  // Only the latest workflow request may update the canvas.
  const latestRequest = useRef(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const effectiveDepth = unlimited ? undefined : depthLimit;
  const fullGraphShown = view !== null && view.rootId === undefined;

  // Group and lay out whenever the graph, grouping or collapsed set changes.
  useEffect(() => {
    if (!view) {
      setFlow(EMPTY_FLOW);
      return;
    }
    let cancelled = false;
    const { nodes, edges } = groupElements(toFlowElements(view.graph, view.rootId), view.graph, groupMode, collapsed);
    layoutLeftToRight(nodes, edges).then(
      (laidOut) => {
        if (!cancelled) setFlow({ nodes: laidOut, edges, cycles: view.graph.cycles });
      },
      (e) => {
        if (!cancelled) setError(String(e));
      },
    );
    return () => {
      cancelled = true;
    };
  }, [view, groupMode, collapsed]);

  async function openFolder() {
    const folder = await open({ directory: true, title: "Open a project folder" });
    if (typeof folder !== "string") return;
    setBusy(true);
    setError(null);
    try {
      const summary = await analyzeProject(folder);
      setProject(summary);
      latestRequest.current++;
      setView(null);
      setCollapsed(new Set());
      setPanelNodeId(null);
      setCenterRequest(null);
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
      const graph = await getWorkflow(rootId, maxDepth);
      if (request === latestRequest.current) {
        // Groups collapsed for the full graph would hide most of a workflow.
        if (fullGraphShown) setCollapsed(new Set());
        setView({ graph, rootId });
        setFocusedCycle(null);
      }
    } catch (e) {
      if (request === latestRequest.current) setError(String(e));
    }
  }

  async function loadFullGraph() {
    const request = ++latestRequest.current;
    setSelectedId(null);
    setFocusedCycle(null);
    setError(null);
    try {
      const graph = await getFullGraph();
      if (request !== latestRequest.current) return;
      // Too big to read node by node: open collapsed by file.
      const initial = fullGraphGrouping(graph);
      if (initial.mode !== "none") {
        setGroupMode(initial.mode);
        setCollapsed(initial.collapsed);
      }
      setView({ graph });
    } catch (e) {
      if (request === latestRequest.current) setError(String(e));
    }
  }

  function toggleGroup(groupId: string) {
    setCollapsed((prev) => {
      const next = new Set(prev);
      if (!next.delete(groupId)) next.add(groupId);
      return next;
    });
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

  // Shown only while the node is in the graph on the canvas.
  const panelDetails = useMemo(
    () => (view && panelNodeId ? nodeDetails(view.graph, panelNodeId) : undefined),
    [view, panelNodeId],
  );

  /** From the details panel: show `nodeId`, expanding its collapsed group first. */
  function selectAndCenter(nodeId: string) {
    setPanelNodeId(nodeId);
    const groupId = view && groupIdOf(view.graph, nodeId, groupMode);
    if (groupId && collapsed.has(groupId)) toggleGroup(groupId);
    setCenterRequest((prev) => ({ id: nodeId, trigger: (prev?.trigger ?? 0) + 1 }));
  }

  const clearCenterRequest = useCallback(() => setCenterRequest(null), []);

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
              disabled={unlimited || fullGraphShown}
              onChange={(e) => handleDepthChange(Number(e.target.value))}
            />
            <span className="depth-value">{unlimited ? "∞" : depthLimit}</span>
          </label>
          <label className="unlimited-toggle">
            <input
              type="checkbox"
              checked={unlimited}
              disabled={fullGraphShown}
              onChange={(e) => handleUnlimitedChange(e.target.checked)}
            />
            <span>Unlimited</span>
          </label>
          <label className="group-control" htmlFor="group-mode">
            <span className="toolbar-label">Group</span>
            <select
              id="group-mode"
              className="toolbar-select"
              value={groupMode}
              onChange={(e) => setGroupMode(e.target.value as GroupMode)}
              title="Double-click a group to collapse or expand it"
            >
              <option value="none">None</option>
              <option value="file">File</option>
              <option value="class">Class</option>
            </select>
          </label>
          <button
            type="button"
            className={["toolbar-button", fullGraphShown && "active"].filter(Boolean).join(" ")}
            disabled={!project}
            onClick={() => void loadFullGraph()}
          >
            View full graph
          </button>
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
              onToggleGroup={toggleGroup}
              selectedNodeId={panelDetails ? panelNodeId : null}
              onSelectNode={setPanelNodeId}
              centerRequest={centerRequest}
              onCentered={clearCenterRequest}
            />
          ) : (
            <div className="empty-state">{project ? "Pick an entry point to see its workflow." : "Open a Rust project folder to begin."}</div>
          )}
        </div>
      </main>
      {panelDetails && (
        <DetailsPanel
          details={panelDetails}
          onSelect={selectAndCenter}
          onClose={() => setPanelNodeId(null)}
          readSnippet={readSnippet}
          openInEditor={openInEditor}
        />
      )}
    </div>
  );
}
