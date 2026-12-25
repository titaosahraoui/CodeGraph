import { open } from "@tauri-apps/plugin-dialog";
import type { Edge } from "@xyflow/react";
import { useCallback, useEffect, useLayoutEffect, useMemo, useReducer, useRef, useState } from "react";
import {
  analyzeProject,
  cancelAnalysis,
  getFileView,
  getFolderView,
  getFullGraph,
  getHoverSignatures,
  getOverview,
  getProjectTree,
  getSymbolDetails,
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
import { BarrelView } from "./components/BarrelView";
import { DetailsPanel } from "./components/DetailsPanel";
import type { RevealRequest } from "./components/Explorer";
import { MapDetailsPanel } from "./components/MapDetailsPanel";
import { GraphCanvas, type CanvasExporter, type CenterRequest, type CycleFocus } from "./components/GraphCanvas";
import { Sidebar } from "./components/Sidebar";
import { StaticDeclarationsRail } from "./components/StaticDeclarationsRail";
import { qualifiedLabel } from "./details/displayLabel";
import { nodeDetails } from "./details/nodeDetails";
import { exportFileName, graphJson, type ExportFormat } from "./export/exportGraph";
import { IDLE, jobReducer, type JobKind } from "./jobs/analysisJob";
import { fallbackMessage, resolutionReducer } from "./jobs/serverResolution";
import { enrich, enrichCards, hoverTargets } from "./jobs/hover";
import { INITIAL_DISCLOSURE, disclosureReducer, fileDisclosure, railMode } from "./layout/disclosure";
import { layoutLeftToRight } from "./layout/elkLayout";
import { fileFolds, fileViewModel, type FileViewModel } from "./layout/fileView";
import { layoutFileView } from "./layout/fileViewLayout";
import { fullGraphGrouping, groupElements, type GroupedNode, type GroupMode } from "./layout/grouping";
import { locateNodes, projectFiles } from "./layout/locate";
import { useElementWidth } from "./layout/useElementWidth";
import { toFlowElements, traceGraph } from "./layout/viewModel";
import { MapActionsContext, type MapActions } from "./map/MapActions";
import { mapInView, structuralElements } from "./map/mapElements";
import {
  breadcrumbs,
  canBack,
  canForward,
  currentView,
  initialHistory,
  navReducer,
  traceOf,
  viewKey,
  type View,
} from "./nav/history";
import {
  selectAndCenterState,
  selectMapNodeState,
  selectSymbolState,
  structuralSelectionState,
  type MapSelection,
} from "./nav/selection";
import { DEFAULT_DEPTH, toolbarFor } from "./nav/toolbar";
import { cycleRows } from "./sidebar/cycleRows";
import { browserStorage, loadTheme, saveTheme, type Theme } from "./theme/theme";
import type { CodeNode, GraphData, InstallProgress, Language, ProjectSummary, ServerInfo } from "./types/graph";
import type { FileView, MapNode, MapView, TreeEntry } from "./types/structure";
import "@vscode/codicons/dist/codicon.css";
import "./App.css";

/** The graph on the canvas: a workflow from `rootId`, or the full graph when there is no root. */
interface GraphView {
  graph: GraphData;
  rootId?: string;
  /** The full graph has its own grouping, by size; a workflow is grouped by the toolbar. */
  grouping?: GroupMode;
}

interface WorkflowState {
  nodes: GroupedNode[];
  edges: Edge[];
  cycles: string[][];
  /** Type references or type-only imports left out because "Types" is off. */
  hiddenTypes: number;
  /** Set for a file view: what is shown beside its canvas, or instead of one for a barrel. */
  file?: { view: FileView; model: FileViewModel };
  /** Set for a workflow or the full graph: the graph drawn, before grouping. */
  trace?: GraphData;
}

const EMPTY_FLOW: WorkflowState = { nodes: [], edges: [], cycles: [], hiddenTypes: 0 };

/** The overview, folder view or file view on the canvas (instead of a workflow). */
type Structural = { kind: "overview" | "folder"; view: MapView } | { kind: "file"; view: FileView };

export default function App() {
  const [project, setProject] = useState<ProjectSummary | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [depthLimit, setDepthLimit] = useState(DEFAULT_DEPTH);
  const [unlimited, setUnlimited] = useState(false);
  const [view, setView] = useState<GraphView | null>(null);
  const [history, dispatchNav] = useReducer(navReducer, undefined, () => initialHistory());
  const current = currentView(history);
  const currentKey = viewKey(current);
  const [structural, setStructural] = useState<Structural | null>(null);
  const [tree, setTree] = useState<TreeEntry[]>([]);
  const [mapPanel, setMapPanel] = useState<MapSelection | null>(null);
  const [reveal, setReveal] = useState<RevealRequest | null>(null);
  // What is folded in file views, for this session.
  const [disclosure, dispatchDisclosure] = useReducer(disclosureReducer, INITIAL_DISCLOSURE);
  const viewPaneRef = useRef<HTMLDivElement>(null);
  const paneWidth = useElementWidth(viewPaneRef);
  // Bumped when the open project's analysis changed under the view.
  const [reloadTick, setReloadTick] = useState(0);
  const [groupMode, setGroupMode] = useState<GroupMode>("none");
  // The full graph may open with every file collapsed, which would hide most of a workflow: kept apart.
  const [workflowCollapsed, setWorkflowCollapsed] = useState<ReadonlySet<string>>(new Set());
  const [fullGraphCollapsed, setFullGraphCollapsed] = useState<ReadonlySet<string>>(new Set());
  // Nodes, edges and cycles change together, so they live in one state.
  const [flow, setFlow] = useState<WorkflowState>(EMPTY_FLOW);
  const [focusedCycle, setFocusedCycle] = useState<CycleFocus | null>(null);
  // The node in the details panel, and a pending request to centre the canvas on one.
  const [panelNodeId, setPanelNodeId] = useState<string | null>(null);
  const latestPanelNodeId = useRef(panelNodeId);
  latestPanelNodeId.current = panelNodeId;
  const [centerRequest, setCenterRequest] = useState<CenterRequest | null>(null);
  // Only the latest workflow request may update the canvas.
  const latestRequest = useRef(0);
  const pendingFocusNodeId = useRef<string | null>(null);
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
  const grouping = view?.grouping ?? groupMode;
  const [collapsed, setCollapsed] = fullGraphShown
    ? [fullGraphCollapsed, setFullGraphCollapsed]
    : [workflowCollapsed, setWorkflowCollapsed];
  const trace = useMemo(() => view && traceGraph(view.graph, view.rootId), [view]);
  const toolbar = toolbarFor(current.kind);
  const filePath = structural?.kind === "file" ? structural.view.filePath : null;
  const { showTypes } = disclosure;
  const { internalOpen, hooksOpen, showAll } = fileDisclosure(disclosure, filePath ?? "");

  // Group and lay out whenever the graph, grouping or what is folded changes.
  useEffect(() => {
    if (!view && !structural) {
      setFlow(EMPTY_FLOW);
      return;
    }
    let cancelled = false;
    let laidOut: Promise<WorkflowState>;
    if (structural?.kind === "file") {
      const model = fileViewModel(structural.view, { showTypes, internalOpen, hooksOpen });
      const file = { view: structural.view, model };
      const hiddenTypes = model.hiddenTypeRefs;
      laidOut = model.barrel
        ? Promise.resolve({ ...EMPTY_FLOW, file })
        : layoutFileView(model.nodes, model.edges).then((placed) => ({ ...placed, cycles: [], hiddenTypes, file }));
    } else {
      let elements: { nodes: GroupedNode[]; edges: Edge[] };
      let cycles: string[][] = [];
      let hiddenTypes = 0;
      if (structural) {
        const map = mapInView(structural.view, showTypes);
        elements = structuralElements(map.view) as typeof elements;
        hiddenTypes = map.hiddenTypeOnlyEdges;
      } else if (view) {
        elements = groupElements(toFlowElements(view.graph, view.rootId), view.graph, grouping, collapsed);
        cycles = view.graph.cycles;
      } else {
        return;
      }
      const { nodes, edges } = elements;
      laidOut = layoutLeftToRight(nodes, edges).then((placed) => ({
        nodes: placed,
        edges,
        cycles,
        hiddenTypes,
        ...(trace && { trace }),
      }));
    }
    laidOut.then(
      (next) => {
        if (!cancelled) setFlow(next);
      },
      (e) => {
        if (!cancelled) setError(String(e));
      },
    );
    return () => {
      cancelled = true;
    };
  }, [view, trace, structural, grouping, collapsed, showTypes, internalOpen, hooksOpen]);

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
  const resolutionRevision = resolution?.edgeRevision ?? 0;
  const importRevision = resolution?.importRevision ?? 0;
  const metadata = resolution?.metadata;
  const signatures = resolution?.signatures;
  useEffect(() => {
    if (resolutionRevision === 0 || !resolution) return;
    const { edgeCount, heuristicEdgeCount } = resolution;
    if (edgeCount !== null && heuristicEdgeCount !== null) {
      setProject((p) => p && { ...p, edgeCount, heuristicEdgeCount });
    }
    if (current.kind === "file" || current.kind === "workflow" || current.kind === "full") {
      void refreshView({ keepFocus: true });
    }
    // Runs once per batch; the handlers read the latest state then.
  }, [resolutionRevision]);

  useEffect(() => {
    if (importRevision && (current.kind === "overview" || current.kind === "folder")) {
      void loadStructural(current, true);
    }
  }, [importRevision]);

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

  /** The open project was replaced: start from its overview. */
  function showNewProject(summary: ProjectSummary) {
    setProject(summary);
    setHeuristicNoticeDismissed(false);
    latestRequest.current++;
    setView(null);
    setStructural(null);
    setWorkflowCollapsed(new Set());
    dispatchDisclosure({ type: "newProject" });
    setPanelNodeId(null);
    setMapPanel(null);
    setCenterRequest(null);
    setFocusedCycle(null);
    setSelectedId(null);
    dispatchNav({ type: "reset" });
    setReloadTick((t) => t + 1);
  }

  /**
   * The open project was re-analyzed, or servers changed its edges: show the same graph again, from the
   * new analysis. With `keepFocus`, a focused cycle stays focused.
   */
  async function refreshView({ keepFocus = false } = {}) {
    if (!view) {
      // An overview, folder or file view: ask the new analysis again.
      if (structural) setReloadTick((t) => t + 1);
      return;
    }
    void getProjectTree().then(setTree, () => setTree([]));
    const request = ++latestRequest.current;
    try {
      const graph = view.rootId === undefined ? await getFullGraph() : await getWorkflow(view.rootId, effectiveDepth);
      if (request !== latestRequest.current) return;
      setView({ ...view, graph });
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
    if ((!view && !structural) || !project) return;
    const root = view?.graph.nodes.find((n) => n.id === view.rootId);
    const rootLabel = !view || view.rootId === undefined ? null : root ? qualifiedLabel(root) : "workflow";
    setExporting(true);
    try {
      let contents;
      if (format === "json") {
        // Containers the trace does not reach are only drawn, as boxes, when grouped by container.
        const graph = view && grouping === "container" ? view.graph : trace;
        contents = { text: graph ? graphJson(graph) : JSON.stringify(structural?.view, null, 2) };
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
        setStructural(null);
        setMapPanel(null);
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
      setFullGraphCollapsed(initial.collapsed);
      setStructural(null);
      setMapPanel(null);
      setView({ graph, grouping: initial.mode });
    } catch (e) {
      if (request === latestRequest.current) setError(String(e));
    }
  }

  /** Shows the overview, a folder view or a file view in place of whatever is on the canvas. */
  async function loadStructural(target: View, refreshingMap = false) {
    const request = ++latestRequest.current;
    setError(null);
    try {
      let next: Structural;
      if (target.kind === "overview") next = { kind: "overview", view: await getOverview(target.expanded) };
      else if (target.kind === "folder") next = { kind: "folder", view: await getFolderView(target.path) };
      else if (target.kind === "file") next = { kind: "file", view: await getFileView(target.path) };
      else return;
      if (request !== latestRequest.current) return;
      setView(null);
      const focusNodeId = target.kind === "file" ? pendingFocusNodeId.current : null;
      pendingFocusNodeId.current = null;
      const nextSelection = structuralSelectionState(
        next.kind,
        next.kind === "file" ? next.view.nodes : null,
        filePath,
        next.kind === "file" ? next.view.filePath : null,
        latestPanelNodeId.current,
        focusNodeId,
        refreshingMap,
      );
      setSelectedId(nextSelection.selectedId);
      setFocusedCycle(null);
      if (!nextSelection.keepPanel) {
        setPanelNodeId(nextSelection.panelNodeId);
        if (nextSelection.centerOnId && next.kind === "file") {
          centerOn(nextSelection.centerOnId, fileViewId(next.view.filePath));
        } else {
          setCenterRequest(null);
        }
      }
      if (nextSelection.clearMapPanel) setMapPanel(null);
      if (next.kind === "file") {
        dispatchDisclosure({ type: "openFile", path: next.view.filePath, ...fileFolds(next.view) });
      }
      setStructural(next);
    } catch (e) {
      if (request === latestRequest.current) setError(String(e));
    }
  }

  /** Goes to `target`, a step Back returns over. */
  function navigate(target: View) {
    dispatchNav({ type: "push", view: target });
  }

  // The canvas shows whatever view the history is at.
  useEffect(() => {
    if (!project) return;
    if (current.kind === "workflow") void loadWorkflow(current.rootId, effectiveDepth);
    else if (current.kind === "full") void loadFullGraph();
    else void loadStructural(current);
    // Re-run when the view changes or the analysis under it did.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [currentKey, project?.rootPath, reloadTick]);

  // The Explorer lists the files of the open project.
  useEffect(() => {
    if (!project) {
      setTree([]);
      return;
    }
    let stale = false;
    getProjectTree().then(
      (entries) => !stale && setTree(entries),
      () => !stale && setTree([]),
    );
    return () => {
      stale = true;
    };
  }, [project?.rootPath, reloadTick, importRevision]);

  // Back/Forward: toolbar, mouse side buttons, Alt+←/→.
  useEffect(() => {
    const onMouse = (e: MouseEvent) => {
      if (e.button === 3) dispatchNav({ type: "back" });
      else if (e.button === 4) dispatchNav({ type: "forward" });
      else return;
      e.preventDefault();
    };
    const onKey = (e: KeyboardEvent) => {
      if (!e.altKey) return;
      if (e.key === "ArrowLeft") dispatchNav({ type: "back" });
      else if (e.key === "ArrowRight") dispatchNav({ type: "forward" });
      else return;
      e.preventDefault();
    };
    window.addEventListener("mouseup", onMouse);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mouseup", onMouse);
      window.removeEventListener("keydown", onKey);
    };
  }, []);

  function selectMapNode(node: MapNode) {
    const next = selectMapNodeState(node);
    if (!next) return;
    setPanelNodeId(next.panelNodeId);
    setMapPanel(next.mapPanel);
    setReveal((prev) => ({ path: next.revealPath, trigger: (prev?.trigger ?? 0) + 1 }));
  }

  function openMapNode(node: MapNode) {
    if (node.kind === "folder") navigate({ kind: "folder", path: node.path });
    else if (node.kind === "file") navigate({ kind: "file", path: node.path });
  }

  function openMapSelection(selection: MapSelection, focusNodeId?: string) {
    pendingFocusNodeId.current = selection.kind === "file" ? (focusNodeId ?? null) : null;
    navigate({ kind: selection.kind, path: selection.path });
  }

  function revealInExplorer(path: string) {
    setReveal((prev) => ({ path, trigger: (prev?.trigger ?? 0) + 1 }));
  }

  const inStructuralView = structural !== null;
  const toggleGroup = useCallback(
    (groupId: string) => {
      if (inStructuralView) {
        dispatchNav({ type: "toggle", nodeId: groupId });
        return;
      }
      setCollapsed((prev) => {
        const next = new Set(prev);
        if (!next.delete(groupId)) next.add(groupId);
        return next;
      });
    },
    [inStructuralView, setCollapsed],
  );

  function handleSelectEntry(root: CodeNode) {
    navigate(traceOf(root));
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

  const files = useMemo(() => projectFiles(tree), [tree]);
  const decorate = useCallback((node: CodeNode) => enrich(node, metadata, signatures), [metadata, signatures]);
  const canvasNodes = useMemo(() => {
    const nodes = flow.trace ? locateNodes(flow.nodes, flow.trace, files) : flow.nodes;
    return enrichCards(nodes, decorate);
  }, [flow, files, decorate]);
  const cycles = useMemo(() => cycleRows(flow.cycles, flow.trace?.nodes ?? [], files.suffixes), [flow, files]);

  // A selection can outlive its card. Refresh even when the open view has no graph.
  const jobId = resolution?.jobId;
  const [symbol, setSymbol] = useState<{ nodeId: string; jobId?: number; graph: GraphData }>();
  useEffect(() => {
    if (!panelNodeId) {
      setSymbol(undefined);
      return;
    }
    let cancelled = false;
    void getSymbolDetails(panelNodeId).then(
      graph => {
        if (!cancelled) setSymbol({ nodeId: panelNodeId, jobId, graph });
      },
      error => {
        if (cancelled) return;
        setSymbol(undefined);
        setError(String(error));
      },
    );
    return () => { cancelled = true; };
  }, [panelNodeId, jobId, resolutionRevision]);
  const workflow = current.kind === "workflow" ? trace ?? undefined : undefined;
  const panelDetails = useMemo(() => {
    if (!symbol || symbol.nodeId !== panelNodeId || symbol.jobId !== jobId) return undefined;
    const { graph } = symbol;
    const nodes = graph.nodes.map(node => enrich(node, metadata));
    return nodeDetails({ ...graph, nodes }, panelNodeId, workflow);
  }, [symbol, panelNodeId, jobId, metadata, workflow]);

  /** From the details panel: show `nodeId`, expanding its collapsed group first. */
  function selectAndCenter(nodeId: string) {
    const next = selectAndCenterState(flow.nodes, nodeId);
    setPanelNodeId(next.panelNodeId);
    setMapPanel(null);
    if (next.groupId) toggleGroup(next.groupId);
    centerOn(nodeId, shownFile && fileViewId(shownFile.view.filePath));
  }

  /** Centres the canvas of `viewId` on `nodeId`, once both are there. */
  function centerOn(nodeId: string, viewId: string | undefined) {
    setCenterRequest((prev) => ({ id: nodeId, viewId, trigger: (prev?.trigger ?? 0) + 1 }));
  }

  /** A symbol was clicked, on the canvas or in the rail: show its details. */
  function selectNode(nodeId: string) {
    const next = selectSymbolState(nodeId, tree);
    setMapPanel(next.mapPanel);
    setPanelNodeId(next.panelNodeId);
    if (next.revealPath) revealInExplorer(next.revealPath);
  }

  function isProjectFile(path: string): boolean {
    return tree.some((e) => e.path === path);
  }

  const openFileView = (path: string) => navigate({ kind: "file", path });

  const mapActions = useMemo<MapActions>(
    () => ({
      toggleExpand: toggleGroup,
      toggleHooks: (nodeId) => filePath && dispatchDisclosure({ type: "toggleHooks", path: filePath, nodeId }),
      toggleInternal: () => filePath && dispatchDisclosure({ type: "toggleInternal", path: filePath }),
    }),
    [filePath, toggleGroup],
  );

  const clearCenterRequest = useCallback(() => setCenterRequest(null), []);

  function focusCycle(cycle: string[]) {
    setFocusedCycle((prev) => ({ ids: cycle, trigger: (prev?.trigger ?? 0) + 1 }));
  }

  const shownFile = flow.file;
  const fileNodes = structural?.kind === "file" ? structural.view.nodes : undefined;
  const revision = resolution?.serverRevision;
  const unavailable = resolution?.fallbacks.some(s => s.language === "typescript");
  // Retry unanswered requests after a pass, including a file opened during indexing.
  const requested = useMemo(() => new Set<string>(), [jobId, revision]);
  useEffect(() => {
    if (jobId === undefined || unavailable || job) return;
    const ids = hoverTargets(fileNodes ?? [], panelDetails?.node)
      .filter(id => !signatures?.[id] && !requested.has(id));
    if (!ids.length) return;
    ids.forEach(id => requested.add(id));
    void getHoverSignatures(ids).then(
      answer => {
        if (Object.keys(answer.signatures).length) dispatchResolution({ type: "hover", jobId, ...answer });
      },
      () => ids.forEach(id => requested.delete(id)),
    );
  }, [fileNodes, panelDetails, jobId, job, unavailable, requested, signatures]);
  const barrelShown = shownFile?.model.barrel ?? false;
  const selectedNodeId = panelNodeId;
  // The root as the graph shown names it: an effect's name follows its dependencies.
  const root = current.kind === "workflow" ? view?.graph.nodes.find((n) => n.id === current.rootId) : undefined;

  return (
    <div className="app">
      <div className="workbench">
      <Sidebar
        project={project}
        job={job}
        resolution={resolution}
        onCancelJob={cancelJob}
        recentProjects={recentProjects}
        onOpenRecent={(root) => void startJob("open", () => analyzeProject(root))}
        selectedId={selectedId}
        cycles={cycles}
        focusedCycleIds={focusedCycle?.ids ?? null}
        onOpenFolder={openFolder}
        onSelect={handleSelectEntry}
        onSelectCycle={focusCycle}
        searchNodes={searchNodes}
        servers={servers}
        installing={installing}
        canInstall={job === null}
        onInstallServer={(language) => void installServer(language)}
        tree={tree}
        highlightPath={mapPanel?.path ?? (current.kind === "folder" || current.kind === "file" ? current.path : null)}
        reveal={reveal}
        onOpenFolderView={(path) => navigate({ kind: "folder", path })}
        onOpenFile={openFileView}
        onOpenInEditor={(path) => void openInEditor(path, 1).catch((e) => setError(String(e)))}
        theme={theme}
        onToggleTheme={toggleTheme}
        onReanalyze={project && job === null ? () => void startJob("reanalyze", reanalyze) : null}
      />
      <main className="canvas">
        <header className="toolbar">
          <div className="history-buttons">
            <button
              type="button"
              className="toolbar-button"
              disabled={!canBack(history)}
              onClick={() => dispatchNav({ type: "back" })}
              title="Back (Alt+←)"
              aria-label="Back"
            >
              <span className="codicon codicon-arrow-left" />
            </button>
            <button
              type="button"
              className="toolbar-button"
              disabled={!canForward(history)}
              onClick={() => dispatchNav({ type: "forward" })}
              title="Forward (Alt+→)"
              aria-label="Forward"
            >
              <span className="codicon codicon-arrow-right" />
            </button>
          </div>
          <label className="depth-control" htmlFor="depth-slider">
            <span className="toolbar-label">Depth</span>
            <input
              id="depth-slider"
              type="range"
              min={1}
              max={Math.max(12, depthLimit)}
              value={depthLimit}
              disabled={unlimited || !toolbar.workflowControls}
              onChange={(e) => handleDepthChange(Number(e.target.value))}
            />
            <span className="depth-value">{unlimited ? "∞" : depthLimit}</span>
          </label>
          <label className="unlimited-toggle">
            <input
              type="checkbox"
              checked={unlimited}
              disabled={!toolbar.workflowControls}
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
              disabled={!toolbar.workflowControls}
              onChange={(e) => setGroupMode(e.target.value as GroupMode)}
              title="Double-click a group to collapse or expand it"
            >
              <option value="none">None</option>
              <option value="file">File</option>
              <option value="container">Container</option>
            </select>
          </label>
          <button
            type="button"
            className={["toolbar-button", fullGraphShown && "active"].filter(Boolean).join(" ")}
            disabled={!project}
            onClick={() => navigate({ kind: "full" })}
          >
            <span className="codicon codicon-type-hierarchy" /> Full graph
          </button>
          <button
            type="button"
            className={["toolbar-button", showTypes && "active"].filter(Boolean).join(" ")}
            aria-pressed={showTypes}
            disabled={!project || !toolbar.types}
            onClick={() => dispatchDisclosure({ type: "toggleTypes" })}
            title={toolbar.typesTitle}
          >
            <span className="codicon codicon-symbol-interface" /> Types
            {structural && flow.hiddenTypes > 0 && <span className="toolbar-hint">{flow.hiddenTypes} hidden</span>}
          </button>
          <span className="toolbar-spacer" />
          <select
            className="toolbar-select"
            aria-label="Export"
            value=""
            disabled={(flow.nodes.length === 0 && !barrelShown) || exporting}
            onChange={(e) => void exportGraph(e.target.value as ExportFormat)}
            title="Save the graph on the canvas"
          >
            <option value="" disabled>
              {exporting ? "Exporting…" : "Export…"}
            </option>
            <option value="svg" disabled={barrelShown}>
              Image (SVG)
            </option>
            <option value="png" disabled={barrelShown}>
              Image (PNG)
            </option>
            <option value="json">Graph data (JSON)</option>
          </select>
        </header>
        {project && (
          <nav className="breadcrumb-bar" aria-label="Breadcrumbs">
            <ol className="breadcrumbs">
              {breadcrumbs(root ? traceOf(root) : current).map((crumb, i, all) => (
                <li key={`${i}:${crumb.label}`}>
                  {i > 0 && <span className="breadcrumb-sep"> › </span>}
                  {i === all.length - 1 ? (
                    <span className="breadcrumb current" aria-current="page">
                      {crumb.label}
                    </span>
                  ) : (
                    <button type="button" className="breadcrumb" onClick={() => navigate(crumb.view)}>
                      {crumb.label}
                    </button>
                  )}
                </li>
              ))}
            </ol>
          </nav>
        )}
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
                          {languageName(status.language)} · {fallbackMessage(status)}
                        </span>
                        {status.fallback?.reason === "untrusted" && project && !project.trusted && (
                          <button
                            type="button"
                            className="toolbar-button"
                            disabled={installing !== null || job !== null}
                            title="Allow language servers to run project code and reanalyze"
                            onClick={() => toggleTrust(true)}
                          >
                            Trust project
                          </button>
                        )}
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
          <div className="view-pane" ref={viewPaneRef}>
            <div className="view-canvas">
              {shownFile && barrelShown ? (
                <BarrelView view={shownFile.view} isProjectFile={isProjectFile} onOpenFile={openFileView} />
              ) : flow.nodes.length > 0 ? (
                <MapActionsContext.Provider value={mapActions}>
                  <GraphCanvas
                    theme={theme}
                    exporterRef={exporterRef}
                    viewId={shownFile && fileViewId(shownFile.view.filePath)}
                    nodes={canvasNodes}
                    edges={flow.edges}
                    focusedCycle={focusedCycle}
                    onClearFocus={() => setFocusedCycle(null)}
                    onStubClick={handleStubClick}
                    onToggleGroup={toggleGroup}
                    selectedNodeId={selectedNodeId}
                    onSelectNode={selectNode}
                    onSelectMap={selectMapNode}
                    onOpenMap={openMapNode}
                    onOpenFile={openFileView}
                    centerRequest={centerRequest}
                    onCentered={clearCenterRequest}
                  />
                </MapActionsContext.Provider>
              ) : (
                <div className="empty-state">{project ? "Nothing to show yet." : "Open a project folder to begin."}</div>
              )}
            </div>
            {shownFile && (
              <StaticDeclarationsRail
                // A drawer left open belongs to the file it was opened for.
                key={shownFile.view.filePath}
                filePath={shownFile.view.filePath}
                sections={shownFile.model.rail.map(section => section.compartment === "reExports"
                  ? section : { ...section, rows: section.rows.map(decorate) })}
                mode={railMode(paneWidth, disclosure.railOpen)}
                showAll={showAll}
                onShowAll={(compartment) =>
                  dispatchDisclosure({ type: "showAllRows", path: shownFile.view.filePath, compartment })
                }
                onToggle={() => dispatchDisclosure({ type: "toggleRail" })}
                selectedNodeId={selectedNodeId}
                onSelectNode={selectNode}
                isProjectFile={isProjectFile}
                onOpenFile={openFileView}
              />
            )}
          </div>
        </div>
      </main>
      {mapPanel && (
        <MapDetailsPanel
          revision={resolution?.revision}
          selection={mapPanel}
          onClose={() => setMapPanel(null)}
          onOpenView={openMapSelection}
          onOpenInEditor={(path) => void openInEditor(path, 1).catch((e) => setError(String(e)))}
          onReveal={revealInExplorer}
          isProjectFile={isProjectFile}
        />
      )}
      {!mapPanel && panelDetails && (
        <DetailsPanel
          onTrace={() => navigate(traceOf(panelDetails.node))}
          onOpenFile={panelDetails.node.filePath === filePath ? undefined : openFileView}
          pathSuffixes={files.suffixes}
          showOrder={current.kind === "workflow"}
          details={panelDetails}
          inferred={signatures?.[panelDetails.node.id]}
          onSelect={selectAndCenter}
          onClose={() => setPanelNodeId(null)}
          readSnippet={readSnippet}
          openInEditor={openInEditor}
        />
      )}
      </div>
      <footer className="status-bar">
        {project ? (
          <>
            <span className="status-item" title={project.rootPath}>
              <span className="codicon codicon-root-folder" /> {project.rootPath.split(/[\\/]/).filter(Boolean).pop()}
            </span>
            <span className="status-item">
              <span className="codicon codicon-file" /> {project.fileCount} files
              {project.skipped.length > 0 && ` · ${project.skipped.length} skipped`}
            </span>
            <span
              className="status-item"
              title={`${project.heuristicEdgeCount} of ${project.edgeCount} call edges matched by name, not confirmed by a language server`}
            >
              <span className="codicon codicon-git-compare" /> {project.edgeCount} edges
              {project.heuristicEdgeCount > 0 && ` · ${project.heuristicEdgeCount} heuristic`}
            </span>
            {(job || (resolution && !resolution.finished)) && (
              <span className="status-item">
                <span className="codicon codicon-loading codicon-modifier-spin" />{" "}
                {job ? (job.kind === "reanalyze" ? "Re-analyzing" : "Analyzing") : "Resolving with language servers"}
              </span>
            )}
          </>
        ) : (
          <span className="status-item">No folder opened</span>
        )}
        <span className="toolbar-spacer" />
        {project && (
          <button
            type="button"
            className={["status-item", "status-button", project.trusted && "trusted"].filter(Boolean).join(" ")}
            disabled={job !== null}
            onClick={() => toggleTrust(!project.trusted)}
            title={
              project.trusted
                ? "Language servers may run project code. Click to restrict."
                : "Restricted Mode limits language servers. Click to trust this project and allow it to run code."
            }
          >
            <span className={`codicon codicon-${project.trusted ? "unlock" : "shield"}`} />{" "}
            {project.trusted ? "Trusted" : "Restricted Mode"}
          </button>
        )}
        <button type="button" className="status-item status-button" onClick={toggleTheme} title={`Switch to ${otherTheme} theme`}>
          <span className="codicon codicon-color-mode" /> {theme === "dark" ? "Dark" : "Light"}
        </button>
      </footer>
    </div>
  );
}

/** Names the canvas of a file view. */
function fileViewId(path: string): string {
  return `file:${path}`;
}

const LANGUAGE_NAMES: Record<Language, string> = { rust: "Rust", python: "Python", typescript: "TypeScript" };

function languageName(language: Language): string {
  return LANGUAGE_NAMES[language];
}
