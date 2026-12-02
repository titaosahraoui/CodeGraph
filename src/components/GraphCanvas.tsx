import { Background, Controls, MiniMap, ReactFlow, type Edge } from "@xyflow/react";
import type { CodeFlowNode } from "../layout/viewModel";
import { FlowNode } from "./FlowNode";

const nodeTypes = { code: FlowNode };

interface Props {
  nodes: CodeFlowNode[];
  edges: Edge[];
}

/** Pan, zoom, fit-view (Controls) and a minimap over the laid-out workflow. */
export function GraphCanvas({ nodes, edges }: Props) {
  return (
    <ReactFlow
      // Remount per workflow so fitView applies to each new graph.
      key={nodes.map((n) => n.id).join("|")}
      nodes={nodes}
      edges={edges}
      nodeTypes={nodeTypes}
      forceColorMode="dark"
      fitView
      nodesConnectable={false}
      minZoom={0.1}
    >
      <Background />
      <Controls showInteractive={false} />
      <MiniMap pannable zoomable />
    </ReactFlow>
  );
}
