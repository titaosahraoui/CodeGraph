import { open } from "@tauri-apps/plugin-dialog";
import type { Edge } from "@xyflow/react";
import { useCallback, useEffect, useLayoutEffect, useMemo, useReducer, useRef, useState } from "react";
import {
  analyzeProject,
  cancelAnalysis,
  getFullGraph,
  getWorkflow,
  installLanguageServer,
  listLanguageServers,
  listRecentProjects,
  onInstallProgress,
  onJobEvents,
  openInEditor,
  readSnippet,
  reanalyze,
  saveExport,
  searchNodes,
  setProjectTrust,
} from "./api";
import { DetailsPanel } from "./components/DetailsPanel";
import { GraphCanvas, type CanvasExporter, type CenterRequest, type CycleFocus } from "./components/GraphCanvas";
import { Sidebar } from "./components/Sidebar";
import { nodeDetails } from "./details/nodeDetails";
import { exportFileName, graphJson, type ExportFormat } from "./export/exportGraph";
import { IDLE, jobReducer, type JobKind } from "./jobs/analysisJob";
import { resolutionReducer } from "./jobs/serverResolution";
import { layoutLeftToRight } from "./layout/elkLayout";
import { fullGraphGrouping, groupElements, groupIdOf, type GroupedNode, type GroupMode } from "./layout/grouping";
import { toFlowElements } from "./layout/viewModel";
import { browserStorage, loadTheme, saveTheme, type Theme } from "./theme/theme";
import type { CodeNode, GraphData, InstallProgress, Language, ProjectSummary, ServerInfo } from "./types/graph";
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
  const [job, dispatchJob] = useReducer(jobReducer, IDLE);
  // The job's language-server stage, after its snapshot opened the project.
  const [resolution, dispatchResolution] = useReducer(resolutionReducer, null);
  const [fallbackNoticeDismissed, setFallbackNoticeDismissed] = useState(false);
  const [servers, setServers] = useState<ServerInfo[]>([]);
  const [installing, setInstalling] = useState<InstallProgress | null>(null);
  const [recentProjects, setRecentProjects] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [heuristicNoticeDismissed, setHeuristicNoticeDismissed] = useState(false);
  const [theme, setTheme] = useState<Theme>(() => loadTheme(browserStorage()));
  const exporterRef = useRef<CanvasExporter | null>(null);
  const [exporting, setExporting] = useState(false);

  const otherTheme: Theme = theme === "dark" ? "light" : "dark";

  // Before the first paint, so a light theme does not flash dark at start-up.
  useLayoutEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  function toggleTheme() {
    setTheme(otherTheme);
    saveTheme(browserStorage(), otherTheme);
  }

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

  useEffect(
    () =>
      onJobEvents((event) => {
        dispatchJob({ type: "event", event });
        dispatchResolution({ type: "event", event });
      }),
    [],
  );
  useEffect(() => onInstallProgress(setInstalling), []);

  // Language servers changed edges: show the open graph again, and the new counts.
  const resolutionRevision = resolution?.revision ?? 0;
  useEffect(() => {
    if (resolutionRevision === 0 || !resolution) return;
    const { edgeCount, heuristicEdgeCount } = resolution;
    if (edgeCount !== null && heuristicEdgeCount !== null) {
      setProject((p) => p && { ...p, edgeCount, heuristicEdgeCount });
    }
    void refreshView({ keepFocus: true });
    // Runs once per batch; the handlers read the latest state then.
  }, [resolutionRevision]);

  // Which servers are installed, and which can be installed from here.
  const refreshServers = useCallback(() => {
    listLanguageServers().then(setServers, () => setServers([]));
  }, []);
  useEffect(refreshServers, [refreshServers]);
  // A server went missing since (uninstalled meanwhile): look again.
  const missingServer = resolution?.fallbacks.some((f) => f.fallback?.reason === "missing") ?? false;
  useEffect(() => {
    if (missingServer) refreshServers();
  }, [missingServer, refreshServers]);

  const refreshRecentProjects = useCallback(() => {
    listRecentProjects().then(setRecentProjects, () => setRecentProjects([]));
  }, []);
  useEffect(refreshRecentProjects, [refreshRecentProjects]);

  async function startJob(kind: JobKind, start: () => Promise<number>) {
    dispatchJob({ type: "start", kind });
    dispatchResolution({ type: "reset" });
    setFallbackNoticeDismissed(false);
    setError(null);
    try {
      dispatchJob({ type: "started", jobId: await start() });
    } catch (e) {
      dispatchJob({ type: "startFailed", message: String(e) });
    }
  }

  async function openFolder() {
    const folder = await open({ directory: true, title: "Open a project folder" });
    if (typeof folder === "string") void startJob("open", () => analyzeProject(folder));
  }

  // Act on how the job ended, once.
  const jobResult = job?.result ?? null;
  const jobKind = job?.kind;
  useEffect(() => {
    if (!jobResult) return;
    dispatchJob({ type: "dismiss" });
    if (jobResult.type === "error") setError(jobResult.message);
    if (jobResult.type !== "snapshot") return;
    if (jobKind === "open") {
      showNewProject(jobResult.project);
      refreshRecentProjects();
    } else {
      setProject(jobResult.project);
      void refreshView();
    }
    // Runs only when a job ends; the handlers read the latest state then.
  }, [jobResult]);

  /** The open project was replaced: start from its `main`, if any. */
  function showNewProject(summary: ProjectSummary) {
    setProject(summary);
    setHeuristicNoticeDismissed(false);
    latestRequest.current++;
    setView(null);
    setCollapsed(new Set());
    setPanelNodeId(null);
    setCenterRequest(null);
    setFocusedCycle(null);
    setSelectedId(null);
    const main = summary.entryPoints.find((n) => n.entryKind === "main");
    if (main) void loadWorkflow(main.id, effectiveDepth);
  }

  /**
   * The open project was re-analyzed, or servers changed its edges: show the same graph again, from the
   * new analysis. With `keepFocus`, a focused cycle stays focused.
   */
  async function refreshView({ keepFocus = false } = {}) {
    if (!view) return;
    const request = ++latestRequest.current;
    try {
      const graph = view.rootId === undefined ? await getFullGraph() : await getWorkflow(view.rootId, effectiveDepth);
      if (request !== latestRequest.current) return;
      setView({ graph, rootId: view.rootId });
      if (!keepFocus) setFocusedCycle(null);
    } catch {
      // The root is gone from the project.
      if (request !== latestRequest.current || keepFocus) return;
      setView(null);
      setSelectedId(null);
      setPanelNodeId(null);
    }
  }

  /** Saves the graph on the canvas: as drawn (SVG, PNG) or as its data (JSON). */
  async function exportGraph(format: ExportFormat) {
    if (!view || !project) return;
    const rootLabel =
      view.rootId === undefined ? null : (view.graph.nodes.find((n) => n.id === view.rootId)?.label ?? "workflow");
    setExporting(true);
    try {
      let contents;
      if (format === "json") {
        contents = { text: graphJson(view.graph) };
      } else {
        const exporter = exporterRef.current;
        if (!exporter) throw new Error("the graph is still being laid out");
        contents = await exporter(format);
      }
      await saveExport(exportFileName(project.rootPath, rootLabel, format), contents);
    } catch (e) {
      setError(`Export failed: ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      setExporting(false);
    }
  }

  /** Cancels the running job, or its language-server stage once the project is open. */
  function cancelJob() {
    const jobId = job ? job.jobId : resolution && !resolution.finished ? resolution.jobId : null;
    if (jobId != null) void cancelAnalysis(jobId);
  }

  /** Installs a missing server, then re-analyzes so it resolves the calls. */
  async function installServer(language: Language) {
    setInstalling({ language, message: "Starting the install…" });
    try {
      await installLanguageServer(language);
      setInstalling(null);
      refreshServers();
      // A project is open: re-analyze so the new server resolves its calls.
      if (project) void startJob("reanalyze", reanalyze);
    } catch (e) {
      setInstalling(null);
      setError(`Install failed: ${String(e)}`);
    }
  }

  function toggleTrust(trusted: boolean) {
    void startJob("reanalyze", () => setProjectTrust(trusted));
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
        job={job}
        resolution={resolution}
        onCancelJob={cancelJob}
        recentProjects={recentProjects}
        onOpenRecent={(root) => void startJob("open", () => analyzeProject(root))}
        selectedId={selectedId}
        cycles={flow.cycles}
        focusedCycleIds={focusedCycle?.ids ?? null}
        onOpenFolder={openFolder}
        onSelect={handleSelectEntry}
        onSelectCycle={focusCycle}
        searchNodes={searchNodes}
        servers={servers}
        installing={installing}
        canInstall={job === null}
        onInstallServer={(language) => void installServer(language)}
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
          <button
            type="button"
            className="toolbar-button"
            disabled={!project || job !== null}
            onClick={() => void startJob("reanalyze", reanalyze)}
            title="Re-parse the files changed since the last analysis"
          >
            Re-analyze
          </button>
          <select
            className="toolbar-select"
            aria-label="Export"
            value=""
            disabled={flow.nodes.length === 0 || exporting}
            onChange={(e) => void exportGraph(e.target.value as ExportFormat)}
            title="Save the graph on the canvas"
          >
            <option value="" disabled>
              {exporting ? "Exporting…" : "Export…"}
            </option>
            <option value="svg">Image (SVG)</option>
            <option value="png">Image (PNG)</option>
            <option value="json">Graph data (JSON)</option>
          </select>
          <label
            className="trust-toggle"
            title={
              "Lets language servers run this project's own code: rust-analyzer build scripts and proc macros. " +
              "Resolves macro-heavy code better. Only for code you trust."
            }
          >
            <input
              type="checkbox"
              checked={project?.trusted ?? false}
              disabled={!project || job !== null}
              onChange={(e) => toggleTrust(e.target.checked)}
            />
            <span>
              {project?.trusted
                ? "Trusted: build scripts & proc macros on"
                : "Trust this project (runs its build scripts & proc macros)"}
            </span>
          </label>
          <button
            type="button"
            className="toolbar-button theme-toggle"
            onClick={toggleTheme}
            aria-label={`Switch to ${otherTheme} theme`}
            title={`Switch to ${otherTheme} theme`}
          >
            {otherTheme === "light" ? "☀ Light" : "☾ Dark"}
          </button>
        </header>
        <div className="canvas-body">
          <div className="banners">
            {error && (
              <div className="banner error-banner" role="alert">
                <span>{error}</span>
                <button type="button" className="banner-close" aria-label="Dismiss" onClick={() => setError(null)}>
                  ×
                </button>
              </div>
            )}
            {installing && (
              <div className="banner info-banner" role="status">
                <span>{installing.message}</span>
                {installing.fraction !== undefined && <progress max={1} value={installing.fraction} />}
              </div>
            )}
            {resolution && resolution.fallbacks.length > 0 && !fallbackNoticeDismissed && (
              <div className="banner info-banner" role="status">
                <ul className="fallback-list">
                  {resolution.fallbacks.map((status) => {
                    const server = servers.find((s) => s.language === status.language);
                    const installable = status.fallback?.reason === "missing" && server && !server.path;
                    return (
                      <li key={status.language}>
                        <span>
                          {languageName(status.language)} calls are matched by name: {status.fallback?.message}.
                        </span>
                        {installable &&
                          (server.installBlocker ? (
                            <span className="fallback-blocker">{server.installBlocker}</span>
                          ) : (
                            <button
                              type="button"
                              className="toolbar-button"
                              disabled={installing !== null || job !== null}
                              onClick={() => void installServer(status.language)}
                            >
                              Install {server.name}
                            </button>
                          ))}
                      </li>
                    );
                  })}
                </ul>
                <button
                  type="button"
                  className="banner-close"
                  aria-label="Dismiss"
                  onClick={() => setFallbackNoticeDismissed(true)}
                >
                  ×
                </button>
              </div>
            )}
            {project && project.heuristicEdgeCount > 0 && !heuristicNoticeDismissed && (resolution?.finished ?? true) && (
              <div className="banner info-banner" role="status">
                <span>
                  {project.heuristicEdgeCount === project.edgeCount ? "All" : `${project.heuristicEdgeCount} of ${project.edgeCount}`} call
                  edges are heuristic: matched by name, not confirmed by a language server, so some may be missing or wrong.
                </span>
                <button
                  type="button"
                  className="banner-close"
                  aria-label="Dismiss"
                  onClick={() => setHeuristicNoticeDismissed(true)}
                >
                  ×
                </button>
              </div>
            )}
          </div>
          {flow.nodes.length > 0 ? (
            <GraphCanvas
              theme={theme}
              exporterRef={exporterRef}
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

const LANGUAGE_NAMES: Record<Language, string> = { rust: "Rust", python: "Python", typescript: "TypeScript" };

function languageName(language: Language): string {
  return LANGUAGE_NAMES[language];
}
