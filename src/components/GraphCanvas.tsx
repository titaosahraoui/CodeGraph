import { Background, Controls, MiniMap, ReactFlow, useReactFlow, type Edge } from "@xyflow/react";
import { useEffect, useMemo } from "react";
import type { WorkflowNode } from "../layout/viewModel";
import { BackEdge } from "./BackEdge";
import { FlowNode } from "./FlowNode";
import { StubNode } from "./StubNode";

const nodeTypes = { code: FlowNode, stub: StubNode };
const edgeTypes = { back: BackEdge };

export interface CycleFocus {
  ids: string[];
  /** Increments per click so re-clicking the active cycle re-centers the viewport. */
  trigger: number;
}

interface Props {
  nodes: WorkflowNode[];
  edges: Edge[];
  focusedCycle: CycleFocus | null;
  onClearFocus: () => void;
  onStubClick: () => void;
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
export function GraphCanvas({ nodes, edges, focusedCycle, onClearFocus, onStubClick }: Props) {
  const displayNodes = useMemo(() => {
    if (!focusedCycle) return nodes;
    const focused = new Set(focusedCycle.ids);
    if (!nodes.some((n) => focused.has(n.id))) return nodes;
    return nodes.map((n): WorkflowNode => {
      if (n.type === "stub") {
        return { ...n, data: { ...n.data, dimmed: true } };
      }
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
      minZoom={0.1}
      onPaneClick={onClearFocus}
      onNodeClick={(_event, node) => {
        if (node.type === "stub") onStubClick();
      }}
    >
      <CycleViewportFocus focusedCycle={focusedCycle} />
      <Background />
      <Controls showInteractive={false} />
      <MiniMap pannable zoomable />
    </ReactFlow>
  );
}
