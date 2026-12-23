import { Handle, Position, type NodeProps } from "@xyflow/react";
import { directiveLabel } from "../details/displayLabel";
import type { SummaryFlowNode } from "../layout/grouping";
import { SUMMARY_HEIGHT, SUMMARY_WIDTH } from "../layout/nodeGeometry";
import { RoleDot } from "./RoleDot";

/** A collapsed group standing for all its members. Double-click expands it. */
export function SummaryNode({ data }: NodeProps<SummaryFlowNode>) {
  const { label, path, role, directive, memberCount, dimmed } = data;
  return (
    <div
      className={["summary-node", dimmed && "cycle-dimmed"].filter(Boolean).join(" ")}
      style={{ width: SUMMARY_WIDTH, height: SUMMARY_HEIGHT }}
      title={`${path ?? label}: double-click to expand`}
    >
      <Handle type="target" position={Position.Left} />
      {role && <RoleDot role={role} />}
      <span className="summary-node-label">{label}</span>
      {directive && <span className="node-chip">{directiveLabel(directive)}</span>}
      <span className="count-badge">{memberCount}</span>
      <Handle type="source" position={Position.Right} />
    </div>
  );
}
