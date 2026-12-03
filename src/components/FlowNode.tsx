import { Handle, Position, type NodeProps } from "@xyflow/react";
import { NODE_HEIGHT, NODE_WIDTH } from "../layout/elkLayout";
import { CONTAINER_KINDS, type CodeFlowNode } from "../layout/viewModel";
import type { CodeNode } from "../types/graph";

/** The shape a node kind is drawn as: modules are pills, classes get a header. */
function shapeClass(node: CodeNode): string {
  if (node.kind === "module") return "kind-module";
  if (CONTAINER_KINDS.has(node.kind)) return "kind-container";
  return "kind-function";
}

/**
 * A code node on the canvas, colored by language and shaped by kind.
 * Entry points get an accent border and ▶.
 */
export function FlowNode({ data }: NodeProps<CodeFlowNode>) {
  const { node, focused, dimmed } = data;
  const className = [
    "flow-node",
    `lang-${node.language}`,
    shapeClass(node),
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
