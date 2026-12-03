import {
  Background,
  Controls,
  MiniMap,
  ReactFlow,
  useNodesInitialized,
  useReactFlow,
  useReactFlowStoreApi,
  type Edge,
} from "@xyflow/react";
import { useEffect, useMemo, type RefObject } from "react";
import { renderImage, type ExportContents, type ImageFormat } from "../export/exportGraph";
import type { GroupedNode } from "../layout/grouping";
import type { Theme } from "../theme/theme";
import { BackEdge } from "./BackEdge";
import { FlowNode } from "./FlowNode";
import { GroupNode } from "./GroupNode";
import { ImportEdge } from "./ImportEdge";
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
};
const edgeTypes = { back: BackEdge, import: ImportEdge };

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
}: Props) {
  const displayNodes = useMemo(() => {
    const selected = selectedNodeId
      ? nodes.map((n): GroupedNode => (n.id === selectedNodeId ? { ...n, selected: true } : n))
      : nodes;
    if (!focusedCycle) return selected;
    const focused = new Set(focusedCycle.ids);
    if (!nodes.some((n) => focused.has(n.id))) return selected;
    return selected.map((n): GroupedNode => {
      if (n.type === "stub") {
        return { ...n, data: { ...n.data, dimmed: true } };
      }
      if (n.type !== "code") return n;
      return {
        ...n,
        data: { ...n.data, focused: focused.has(n.id), dimmed: !focused.has(n.id) },
      };
    });
  }, [nodes, focusedCycle, selectedNodeId]);

  return (
    <ReactFlow
      // Remount per workflow so fitView applies to each new graph.
      key={nodes.map((n) => n.id).join("|")}
      nodes={displayNodes}
      edges={edges}
      nodeTypes={nodeTypes}
      edgeTypes={edgeTypes}
      forceColorMode={theme}
      fitView
      nodesConnectable={false}
      minZoom={0.05}
      // Double-click toggles groups; it does not zoom.
      zoomOnDoubleClick={false}
      onPaneClick={onClearFocus}
      onNodeClick={(_event, node) => {
        if (node.type === "stub") onStubClick();
        else if (node.type === "code") onSelectNode(node.id);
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
      <CycleViewportFocus focusedCycle={focusedCycle} />
      <NodeCenter request={centerRequest} onCentered={onCentered} />
      <ExportBridge exporterRef={exporterRef} />
      <Background />
      <Controls showInteractive={false} />
      <MiniMap pannable zoomable />
    </ReactFlow>
  );
}
