import type { NodeProps } from "@xyflow/react";
import { useMapActions } from "../map/MapActions";
import { roleColorVar, roleName } from "../map/roleColors";
import type { GroupFlowNode } from "../layout/grouping";
import type { Role } from "../types/structure";

/** An expanded file, folder, or class group: a box around its members. Double-click collapses it. */
export function GroupNode({ data }: NodeProps<GroupFlowNode>) {
  const { toggleExpand } = useMapActions();
  const side = typeof data.side === "string" ? data.side : undefined;
  const role = typeof data.role === "string" ? (data.role as Role) : undefined;
  const fileCount = typeof data.fileCount === "number" ? data.fileCount : undefined;
  const note = typeof data.note === "string" ? data.note : undefined;
  const title =
    data.collapsible || side === undefined
      ? `${data.label}: double-click to collapse`
      : side === "centre"
        ? data.label
        : `${data.label}: double-click to open its file view`;
  return (
    <div className={["group-node", side && `group-${side}`].filter(Boolean).join(" ")} title={title}>
      <div className="group-node-header">
        {role && (
          <span
            className="role-dot"
            style={{ background: roleColorVar(role) }}
            title={roleName(role)}
            aria-label={roleName(role)}
          />
        )}
        <span className="group-node-label">{data.label}</span>
        {fileCount === undefined ? (
          <span className="count-badge">{data.memberCount}</span>
        ) : (
          <span className="group-node-count">
            · {fileCount} {fileCount === 1 ? "file" : "files"}
          </span>
        )}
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
      {note && <p className="group-note">{note}</p>}
    </div>
  );
}
