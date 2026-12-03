import { Handle, Position, type NodeProps } from "@xyflow/react";
import { STUB_HEIGHT, STUB_WIDTH } from "../layout/elkLayout";
import type { StubFlowNode } from "../layout/viewModel";

/** "+N more" stub node shown where the depth limit cut off direct callees. */
export function StubNode({ data }: NodeProps<StubFlowNode>) {
  const className = ["stub-node", data.dimmed && "cycle-dimmed"].filter(Boolean).join(" ");
  return (
    <div className={className} style={{ width: STUB_WIDTH, height: STUB_HEIGHT }}>
      <Handle type="target" position={Position.Left} />
      <button
        type="button"
        className="stub-node-button"
        title={`Expand ${data.hiddenCount} hidden ${data.hiddenCount === 1 ? "callee" : "callees"} (raise depth)`}
      >
        {data.label}
      </button>
    </div>
  );
}
