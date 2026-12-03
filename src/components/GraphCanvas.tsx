import { Background, Controls, MiniMap, ReactFlow, useReactFlow, type Edge } from "@xyflow/react";
import { useEffect, useMemo } from "react";
import type { CodeFlowNode } from "../layout/viewModel";
import { BackEdge } from "./BackEdge";
import { FlowNode } from "./FlowNode";

const nodeTypes = { code: FlowNode };
const edgeTypes = { back: BackEdge };

export interface CycleFocus {
  ids: string[];
  /** Increments per click so re-clicking the active cycle re-centers the viewport. */
  trigger: number;
}

interface Props {
  nodes: CodeFlowNode[];
  edges: Edge[];
  focusedCycle: CycleFocus | null;
  onClearFocus: () => void;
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
export function GraphCanvas({ nodes, edges, focusedCycle, onClearFocus }: Props) {
  const displayNodes = useMemo(() => {
    if (!focusedCycle) return nodes;
    const focused = new Set(focusedCycle.ids);
    if (!nodes.some((n) => focused.has(n.id))) return nodes;
    return nodes.map((n) => ({
      ...n,
      data: { ...n.data, focused: focused.has(n.id), dimmed: !focused.has(n.id) },
    }));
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
      minZoom={0.1}
      onPaneClick={onClearFocus}
    >
      <CycleViewportFocus focusedCycle={focusedCycle} />
      <Background />
      <Controls showInteractive={false} />
      <MiniMap pannable zoomable />
    </ReactFlow>
  );
}
