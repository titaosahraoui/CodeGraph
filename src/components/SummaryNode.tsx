import { Handle, Position, type NodeProps } from "@xyflow/react";
import { SUMMARY_HEIGHT, SUMMARY_WIDTH } from "../layout/elkLayout";
import type { SummaryFlowNode } from "../layout/grouping";

/** A collapsed group standing for all its members. Double-click expands it. */
export function SummaryNode({ data }: NodeProps<SummaryFlowNode>) {
  return (
    <div
      className="summary-node"
      style={{ width: SUMMARY_WIDTH, height: SUMMARY_HEIGHT }}
      title={`${data.label}: double-click to expand`}
    >
      <Handle type="target" position={Position.Left} />
      <span className="summary-node-label">{data.label}</span>
      <span className="count-badge">{data.memberCount}</span>
      <Handle type="source" position={Position.Right} />
    </div>
  );
}
