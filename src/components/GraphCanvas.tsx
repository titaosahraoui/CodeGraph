import { Background, Controls, MiniMap, ReactFlow, useReactFlow, type Edge } from "@xyflow/react";
import { useEffect, useMemo } from "react";
import type { GroupedNode } from "../layout/grouping";
import { BackEdge } from "./BackEdge";
import { FlowNode } from "./FlowNode";
import { GroupNode } from "./GroupNode";
import { StubNode } from "./StubNode";
import { SummaryNode } from "./SummaryNode";

const nodeTypes = { code: FlowNode, stub: StubNode, group: GroupNode, summary: SummaryNode };
const edgeTypes = { back: BackEdge };

export interface CycleFocus {
  ids: string[];
  /** Increments per click so re-clicking the active cycle re-centers the viewport. */
  trigger: number;
}

interface Props {
  nodes: GroupedNode[];
  edges: Edge[];
  focusedCycle: CycleFocus | null;
  onClearFocus: () => void;
  onStubClick: () => void;
  /** Double-click on a group or its summary node. */
  onToggleGroup: (groupId: string) => void;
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

/** Pan, zoom, fit-view (Controls) and a minimap over the laid-out workflow. */
export function GraphCanvas({ nodes, edges, focusedCycle, onClearFocus, onStubClick, onToggleGroup }: Props) {
  const displayNodes = useMemo(() => {
    if (!focusedCycle) return nodes;
    const focused = new Set(focusedCycle.ids);
    if (!nodes.some((n) => focused.has(n.id))) return nodes;
    return nodes.map((n): GroupedNode => {
      if (n.type === "stub") {
        return { ...n, data: { ...n.data, dimmed: true } };
      }
      if (n.type !== "code") return n;
      return {
        ...n,
        data: { ...n.data, focused: focused.has(n.id), dimmed: !focused.has(n.id) },
      };
    });
  }, [nodes, focusedCycle]);

  return (
    <ReactFlow
      // Remount per workflow so fitView applies to each new graph.
      key={nodes.map((n) => n.id).join("|")}
      nodes={displayNodes}
      edges={edges}
      nodeTypes={nodeTypes}
      edgeTypes={edgeTypes}
      forceColorMode="dark"
      fitView
      nodesConnectable={false}
      minZoom={0.05}
      // Double-click toggles groups; it does not zoom.
      zoomOnDoubleClick={false}
      onPaneClick={onClearFocus}
      onNodeClick={(_event, node) => {
        if (node.type === "stub") onStubClick();
      }}
      onNodeDoubleClick={(_event, node) => {
        if (node.type === "group" || node.type === "summary") onToggleGroup(node.id);
      }}
    >
      <CycleViewportFocus focusedCycle={focusedCycle} />
      <Background />
      <Controls showInteractive={false} />
      <MiniMap pannable zoomable />
    </ReactFlow>
  );
}
