import type { NodeProps } from "@xyflow/react";
import { useMapActions } from "../map/MapActions";
import type { GroupFlowNode } from "../layout/grouping";

/** An expanded file or class group: a box around its members. Double-click collapses it. */
export function GroupNode({ data }: NodeProps<GroupFlowNode>) {
  const { toggleExpand } = useMapActions();
  const side = typeof data.side === "string" ? data.side : undefined;
  const title =
    data.collapsible || side === undefined
      ? `${data.label}: double-click to collapse`
      : side === "centre"
        ? data.label
        : `${data.label}: double-click to open its file view`;
  return (
    <div className={["group-node", side && `group-${side}`].filter(Boolean).join(" ")} title={title}>
      <div className="group-node-header">
        <span className="group-node-label">{data.label}</span>
        <span className="count-badge">{data.memberCount}</span>
        {data.collapsible === true && (
          <button
            type="button"
            className="map-chevron nodrag group-collapse"
            title="Collapse"
            aria-label="Collapse"
            onClick={(e) => {
              e.stopPropagation();
              toggleExpand(data.groupId);
            }}
          >
            ▾
          </button>
        )}
      </div>
    </div>
  );
}
