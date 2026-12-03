import { Handle, Position, type NodeProps } from "@xyflow/react";
import { NODE_HEIGHT, NODE_WIDTH } from "../layout/elkLayout";
import type { CodeFlowNode } from "../layout/viewModel";

/** A function or method on the canvas. Entry points get an accent border and ▶. */
export function FlowNode({ data }: NodeProps<CodeFlowNode>) {
  const { node, focused, dimmed } = data;
  const className = [
    "flow-node",
    node.isEntryPoint && "entry-point",
    focused && "cycle-focused",
    dimmed && "cycle-dimmed",
  ]
    .filter(Boolean)
    .join(" ");
  return (
    <div
      className={className}
      style={{ width: NODE_WIDTH, height: NODE_HEIGHT }}
      title={node.id}
    >
      <Handle type="target" position={Position.Left} />
      <div className="flow-node-label">
        {node.isEntryPoint && <span className="entry-marker">▶ </span>}
        {node.label}
      </div>
      <div className="flow-node-file">
        {node.filePath}:{node.lineRange[0]}
      </div>
      <Handle type="source" position={Position.Right} />
    </div>
  );
}
