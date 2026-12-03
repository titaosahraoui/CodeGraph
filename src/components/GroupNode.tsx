import type { NodeProps } from "@xyflow/react";
import type { GroupFlowNode } from "../layout/grouping";

/** An expanded file or class group: a box around its members. Double-click collapses it. */
export function GroupNode({ data }: NodeProps<GroupFlowNode>) {
  return (
    <div className="group-node" title={`${data.label}: double-click to collapse`}>
      <div className="group-node-header">
        <span className="group-node-label">{data.label}</span>
        <span className="count-badge">{data.memberCount}</span>
      </div>
    </div>
  );
}
