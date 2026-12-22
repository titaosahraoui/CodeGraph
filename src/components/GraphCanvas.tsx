import {
  Background,
  Controls,
  MiniMap,
  Panel,
  ReactFlow,
  useNodesInitialized,
  useReactFlow,
  useReactFlowStoreApi,
  type Edge,
} from "@xyflow/react";
import { useEffect, useMemo, type RefObject } from "react";
import { shortestUniqueSuffixes } from "../details/pathSuffix";
import { renderImage, type ExportContents, type ImageFormat } from "../export/exportGraph";
import type { GroupedNode } from "../layout/grouping";
import type { Theme } from "../theme/theme";
import { BackEdge, GutterEdge, NestEdge, SemanticEdge } from "./BackEdge";
import { CompartmentNode, ContainerNode, HeadingNode } from "./FileViewNodes";
import { FlowNode } from "./FlowNode";
import { GroupNode } from "./GroupNode";
import { ImportEdge } from "./ImportEdge";
import { LegendPopover, type LegendVariant } from "./LegendPopover";
import { FileNode, FolderNode, MoreNode } from "./MapNodes";
import { StubNode } from "./StubNode";
import { SummaryNode } from "./SummaryNode";
import type { MapNode } from "../types/structure";

const nodeTypes = {
  code: FlowNode,
  stub: StubNode,
  group: GroupNode,
  summary: SummaryNode,
  file: FileNode,
  folder: FolderNode,
  more: MoreNode,
  compartment: CompartmentNode,
  container: ContainerNode,
  heading: HeadingNode,
};
const edgeTypes = { default: SemanticEdge, back: BackEdge, gutter: GutterEdge, nest: NestEdge, import: ImportEdge };

const MARKER_COLORS = [
  { key: "call", color: "var(--edge-call)" },
  { key: "render", color: "var(--edge-render)" },
  { key: "instantiate", color: "var(--edge-instantiate)" },
  { key: "dispatch", color: "var(--edge-dispatch)" },
  { key: "wire", color: "var(--edge-wire)" },
  { key: "typeRef", color: "var(--edge-typeRef)" },
  { key: "back", color: "var(--back-edge)" },
  { key: "import-value", color: "var(--import-value)" },
] as const;

/** Shared SVG `<marker>` definitions matching ADR 0007 / ADR 0008 edge encodings. */
function EdgeMarkerDefs() {
  return (
    <svg className="edge-marker-defs" aria-hidden="true" width={0} height={0}>
      <defs>
        {MARKER_COLORS.map(({ key, color }) => (
          <g key={key}>
            <marker
              id={`cg-end-filledTriangle-${key}`}
              viewBox="0 0 10 10"
              refX="9"
              refY="5"
              markerWidth="7"
              markerHeight="7"
              markerUnits="strokeWidth"
              orient="auto"
            >
              <path d="M 0 1 L 10 5 L 0 9 z" fill={color} />
            </marker>
            <marker
              id={`cg-end-hollowTriangle-${key}`}
              viewBox="0 0 10 10"
              refX="9"
              refY="5"
              markerWidth="8"
              markerHeight="8"
              markerUnits="strokeWidth"
              orient="auto"
            >
              <path d="M 1 1 L 9 5 L 1 9 z" fill="var(--bg)" stroke={color} strokeWidth="1.25" />
            </marker>
            <marker
              id={`cg-end-openChevron-${key}`}
              viewBox="0 0 10 10"
              refX="8.5"
              refY="5"
              markerWidth="7"
              markerHeight="7"
              markerUnits="strokeWidth"
              orient="auto"
            >
              <path
                d="M 1.5 1.5 L 8.5 5 L 1.5 8.5"
                fill="none"
                stroke={color}
                strokeWidth="1.6"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </marker>
            <marker
              id={`cg-start-hollowDiamond-${key}`}
              viewBox="0 0 12 10"
              refX="2"
              refY="5"
              markerWidth="8"
              markerHeight="7"
              markerUnits="strokeWidth"
              orient="auto"
            >
              <path d="M 1 5 L 6 1.5 L 11 5 L 6 8.5 z" fill="var(--bg)" stroke={color} strokeWidth="1.35" />
            </marker>
            <marker
              id={`cg-start-hollowCircle-${key}`}
              viewBox="0 0 10 10"
              refX="2"
              refY="5"
              markerWidth="6.5"
              markerHeight="6.5"
              markerUnits="strokeWidth"
              orient="auto"
            >
              <circle cx="5" cy="5" r="3.4" fill="var(--bg)" stroke={color} strokeWidth="1.35" />
            </marker>
          </g>
        ))}
      </defs>
    </svg>
  );
}

/** A node to centre the viewport on; `trigger` increments per request. */
export interface CenterRequest {
  id: string;
  trigger: number;
}

export interface CycleFocus {
  ids: string[];
  /** Increments per click so re-clicking the active cycle re-centers the viewport. */
  trigger: number;
}

/** Renders the whole graph on the canvas as an image. */
export type CanvasExporter = (format: ImageFormat) => Promise<ExportContents>;

interface Props {
  theme: Theme;
  /** Set while the canvas is mounted. */
  exporterRef: RefObject<CanvasExporter | null>;
  /** Names what is shown when its nodes can change in place, so the viewport stays where it is. */
  viewId?: string;
  nodes: GroupedNode[];
  edges: Edge[];
  focusedCycle: CycleFocus | null;
  onClearFocus: () => void;
  onStubClick: () => void;
  /** Double-click on a group or its summary node. */
  onToggleGroup: (groupId: string) => void;
  /** The node shown in the details panel. */
  selectedNodeId: string | null;
  onSelectNode: (nodeId: string) => void;
  /** A file or folder node was clicked (structural views). */
  onSelectMap: (node: MapNode) => void;
  /** A file or folder node was double-clicked: open its view. */
  onOpenMap: (node: MapNode) => void;
  /** A neighbouring file's group was double-clicked in the file view. */
  onOpenFile: (path: string) => void;
  centerRequest: CenterRequest | null;
  /** The centre request was carried out, so it does not replay on the next remount. */
  onCentered: () => void;
  /** Optional explicit legend variant; defaults to structural if file/folder/more nodes are present. */
  legendVariant?: LegendVariant;
}

function CycleViewportFocus({ focusedCycle }: { focusedCycle: CycleFocus | null }) {
  const { fitView, viewportInitialized } = useReactFlow();
  useEffect(() => {
    if (!focusedCycle || !viewportInitialized) return;
    void fitView({
      nodes: focusedCycle.ids.map((id) => ({ id })),
      padding: 0.35,
      duration: 250,
    });
  }, [focusedCycle, viewportInitialized, fitView]);
  return null;
}

/**
 * Centres the viewport on a node at the current zoom once nodes are measured.
 * A node not on the canvas yet (its group is being expanded) keeps the request
 * pending until a re-laid-out canvas shows it.
 */
function NodeCenter({ request, onCentered }: { request: CenterRequest | null; onCentered: () => void }) {
  const { getInternalNode, getZoom, setCenter, viewportInitialized } = useReactFlow();
  const nodesInitialized = useNodesInitialized();
  useEffect(() => {
    if (!request || !viewportInitialized || !nodesInitialized) return;
    const node = getInternalNode(request.id);
    if (!node) return;
    const { x, y } = node.internals.positionAbsolute;
    const width = node.measured.width ?? 0;
    const height = node.measured.height ?? 0;
    void setCenter(x + width / 2, y + height / 2, { zoom: Math.max(getZoom(), 0.8), duration: 250 });
    onCentered();
  }, [request, viewportInitialized, nodesInitialized, getInternalNode, getZoom, setCenter, onCentered]);
  return null;
}

/** Hands the parent a way to render this canvas's nodes as an image. */
function ExportBridge({ exporterRef }: { exporterRef: RefObject<CanvasExporter | null> }) {
  const { getNodes, getNodesBounds } = useReactFlow();
  const store = useReactFlowStoreApi();
  useEffect(() => {
    exporterRef.current = (format) => {
      const viewport = store.optionsStore.getState().domNode?.querySelector<HTMLElement>(".react-flow__viewport");
      if (!viewport) return Promise.reject(new Error("the canvas is not ready"));
      // The page background of the current theme.
      const background = getComputedStyle(document.documentElement).getPropertyValue("--bg").trim();
      return renderImage(viewport, getNodesBounds(getNodes()), format, background);
    };
    return () => {
      exporterRef.current = null;
    };
  }, [exporterRef, getNodes, getNodesBounds, store]);
  return null;
}

/** Pan, zoom, fit-view (Controls) and a minimap over the laid-out workflow. */
export function GraphCanvas({
  theme,
  exporterRef,
  viewId,
  nodes,
  edges,
  focusedCycle,
  onClearFocus,
  onStubClick,
  onToggleGroup,
  selectedNodeId,
  onSelectNode,
  onSelectMap,
  onOpenMap,
  onOpenFile,
  centerRequest,
  onCentered,
  legendVariant,
}: Props) {
  const effectiveLegendVariant: LegendVariant = useMemo(() => {
    if (legendVariant) return legendVariant;
    return nodes.some((n) => n.type === "file" || n.type === "folder" || n.type === "more")
      ? "structural"
      : "behavioural";
  }, [legendVariant, nodes]);

  const workflowPathSuffixes = useMemo(() => {
    const codePaths: string[] = [];
    for (const n of nodes) {
      if (n.type === "code" && !n.data.pathSuffixes) {
        codePaths.push(n.data.node.filePath);
      }
    }
    return codePaths.length > 0 ? shortestUniqueSuffixes(codePaths) : undefined;
  }, [nodes]);

  const displayNodes = useMemo(() => {
    const focused = focusedCycle ? new Set(focusedCycle.ids) : null;
    const applyFocus = focused !== null && nodes.some((n) => focused.has(n.id));
    return nodes.map((n): GroupedNode => {
      let next: GroupedNode = n.id === selectedNodeId ? { ...n, selected: true } : n;
      if (next.type === "code" && !next.data.pathSuffixes && workflowPathSuffixes) {
        next = { ...next, data: { ...next.data, pathSuffixes: workflowPathSuffixes } };
      }
      if (!applyFocus || !focused) return next;
      if (next.type === "stub") {
        return { ...next, data: { ...next.data, dimmed: true } };
      }
      if (next.type !== "code") return next;
      return {
        ...next,
        data: { ...next.data, focused: focused.has(next.id), dimmed: !focused.has(next.id) },
      };
    });
  }, [nodes, focusedCycle, selectedNodeId, workflowPathSuffixes]);

  return (
    <ReactFlow
      // Remount per workflow or file so fitView applies to each new graph.
      key={viewId ?? nodes.map((n) => n.id).join("|")}
      nodes={displayNodes}
      edges={edges}
      nodeTypes={nodeTypes}
      edgeTypes={edgeTypes}
      forceColorMode={theme}
      fitView
      // A file with next to nothing to draw is not blown up to fill the canvas.
      fitViewOptions={viewId ? { maxZoom: 1 } : undefined}
      nodesConnectable={false}
      minZoom={0.05}
      // Double-click toggles groups; it does not zoom.
      zoomOnDoubleClick={false}
      onPaneClick={onClearFocus}
      onNodeClick={(_event, node) => {
        if (node.type === "stub") onStubClick();
        else if (node.type === "code" || node.type === "container") onSelectNode(node.id);
        else if (node.type === "file" || node.type === "folder") onSelectMap((node.data as { map: MapNode }).map);
      }}
      onNodeDoubleClick={(_event, node) => {
        if (node.type === "file" || node.type === "folder") onOpenMap((node.data as { map: MapNode }).map);
        else if (node.type === "group") {
          const { side, path } = node.data as { side?: string; path?: string };
          if (side && path && side !== "centre") onOpenFile(path);
          else if (!side) onToggleGroup(node.id);
        } else if (node.type === "summary") onToggleGroup(node.id);
      }}
    >
      <EdgeMarkerDefs />
      <CycleViewportFocus focusedCycle={focusedCycle} />
      <NodeCenter request={centerRequest} onCentered={onCentered} />
      <ExportBridge exporterRef={exporterRef} />
      <Background />
      <Controls showInteractive={false} />
      <Panel position="bottom-left" className="legend-panel">
        <LegendPopover variant={effectiveLegendVariant} />
      </Panel>
      <MiniMap pannable zoomable />
    </ReactFlow>
  );
}
