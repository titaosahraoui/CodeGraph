import {
  Background,
  Controls,
  MiniMap,
  Panel,
  ReactFlow,
  useInternalNode,
  useReactFlow,
  useReactFlowStoreApi,
  type Edge,
} from "@xyflow/react";
import { useEffect, useMemo, type RefObject } from "react";
import { renderImage, type ExportContents, type ImageFormat } from "../export/exportGraph";
import { dimOutsideCycle } from "../layout/cycleFocus";
import { groupDoubleClick, type GroupedNode } from "../layout/grouping";
import { applySelectionLook } from "../nav/selection";
import type { Theme } from "../theme/theme";
import type { CodeNode } from "../types/graph";
import { BackEdge, GutterEdge, NestEdge, SemanticEdge } from "./BackEdge";
import { CompartmentNode, ContainerNode, HeadingNode } from "./FileViewNodes";
import { EdgeMarkerDefs } from "./EdgeMarkerDefs";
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

/** A node to centre the viewport on; `trigger` increments per request. */
export interface CenterRequest {
  id: string;
  /** The `viewId` of the canvas to centre it on, which may not be laid out yet. */
  viewId?: string;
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
  /** Other symbols sharing the selected symbol's name in a File view (`id -> "1 of 2"`). */
  sameNameTags?: ReadonlyMap<string, string>;
  onSelectNode: (nodeId: string, node?: CodeNode) => void;
  /** Double-click on a symbol card: opens its file view when it belongs to another file (spec §8.4). */
  onOpenSymbol?: (node: CodeNode) => void;
  /** A file or folder node was clicked (structural views). */
  onSelectMap: (node: MapNode) => void;
  /** A file or folder node was double-clicked: open its view. */
  onOpenMap: (node: MapNode) => void;
  /** The header of a workflow's file group was double-clicked, or a neighbouring file's group in the file view. */
  onOpenFile: (path: string) => void;
  centerRequest: CenterRequest | null;
  /** The centre request was carried out, so it does not replay on the next remount. */
  onCentered: () => void;
  /** Optional explicit legend variant; defaults to structural if file/folder/more nodes are present. */
  legendVariant?: LegendVariant;
}

/** Fits the viewport to the cycle in focus: `focusIds` are the nodes that show it. */
function CycleViewportFocus({ focusedCycle, focusIds }: { focusedCycle: CycleFocus | null; focusIds: string[] }) {
  const { fitView, viewportInitialized } = useReactFlow();
  useEffect(() => {
    if (!focusedCycle || focusIds.length === 0 || !viewportInitialized) return;
    void fitView({
      nodes: focusIds.map((id) => ({ id })),
      padding: 0.35,
      duration: 250,
    });
    // Once per click on a cycle, not whenever the nodes that show it are drawn again.
  }, [focusedCycle, viewportInitialized, fitView]);
  return null;
}

/**
 * Centres the viewport on a node at the current zoom once it is measured.
 * A node not on the canvas yet (its group is being expanded) keeps the request
 * pending until a re-laid-out canvas shows it.
 */
function NodeCenter({ request, viewId, onCentered }: Pick<Props, "viewId" | "onCentered"> & { request: CenterRequest | null }) {
  const { getZoom, setCenter, viewportInitialized } = useReactFlow();
  // Not `useNodesInitialized`: it stays false, as the nodes passed in do not carry their measured sizes.
  const node = useInternalNode(request?.id ?? "");
  const { width, height } = node?.measured ?? {};
  useEffect(() => {
    if (!request || request.viewId !== viewId || !viewportInitialized) return;
    if (!node || width === undefined || height === undefined) return;
    const { x, y } = node.internals.positionAbsolute;
    void setCenter(x + width / 2, y + height / 2, { zoom: Math.max(getZoom(), 0.8), duration: 250 });
    onCentered();
  }, [request, viewId, viewportInitialized, node, width, height, getZoom, setCenter, onCentered]);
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
  sameNameTags,
  onSelectNode,
  onOpenSymbol,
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

  const hasCycleFocus = focusedCycle !== null && focusedCycle.ids.length > 0;
  const shown = useMemo(() => dimOutsideCycle(nodes, edges, focusedCycle?.ids ?? []), [nodes, edges, focusedCycle]);
  const styled = useMemo(
    () =>
      applySelectionLook(shown.nodes, shown.edges, selectedNodeId, {
        dimEdges: !hasCycleFocus,
        sameNameTags,
      }),
    [shown, selectedNodeId, hasCycleFocus, sameNameTags],
  );

  return (
    <ReactFlow
      // Remount per workflow or file so fitView applies to each new graph.
      key={viewId ?? nodes.map((n) => n.id).join("|")}
      nodes={styled.nodes}
      edges={styled.edges}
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
        else if (node.type === "code" || node.type === "container") {
          onSelectNode(node.id, (node.data as { node?: CodeNode }).node);
        } else if (node.type === "file" || node.type === "folder") {
          onSelectMap((node.data as { map: MapNode }).map);
        }
      }}
      onNodeDoubleClick={(event, node) => {
        if (node.type === "file" || node.type === "folder") onOpenMap((node.data as { map: MapNode }).map);
        else if ((node.type === "code" || node.type === "container") && onOpenSymbol) {
          const code = (node.data as { node?: CodeNode }).node;
          if (code) onOpenSymbol(code);
        } else if (node.type === "group") {
          const onHeader = event.target instanceof Element && event.target.closest(".group-node-header") !== null;
          const action = groupDoubleClick(node.data, onHeader);
          if (action === "toggle") onToggleGroup(node.id);
          else if (action) onOpenFile(action.openFile);
        } else if (node.type === "summary") onToggleGroup(node.id);
      }}
    >
      <EdgeMarkerDefs />
      <CycleViewportFocus focusedCycle={focusedCycle} focusIds={shown.focusIds} />
      <NodeCenter request={centerRequest} viewId={viewId} onCentered={onCentered} />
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
