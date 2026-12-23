import type { Node, NodeProps } from "@xyflow/react";
import { directiveLabel } from "../details/displayLabel";
import { groupDoubleClick, type GroupData } from "../layout/grouping";
import type { MapGroupData } from "../map/mapElements";
import { useMapActions } from "../map/MapActions";
import { RoleDot } from "./RoleDot";

/** Says what double-clicking a group does, on its header or elsewhere in its box. */
function hint(name: string, data: Record<string, unknown>, onHeader: boolean): string {
  const action = groupDoubleClick(data, onHeader);
  if (!action) return name;
  return `${name}: double-click to ${action === "toggle" ? "collapse" : "open its file view"}`;
}

/** An expanded file, folder, or container group: a box around its members. */
export function GroupNode({ data }: NodeProps<Node<GroupData, "group"> | Node<MapGroupData, "group">>) {
  const { toggleExpand } = useMapActions();
  const { groupId, label, path, memberCount, role, directive, side, fileCount, note, memberIds, collapsible, dimmed } =
    data as Partial<GroupData & MapGroupData> & Pick<GroupData, "groupId" | "label" | "memberCount">;
  // A workflow's file group shows a short path.
  const name = (memberIds && path) || label;
  const className = ["group-node", side && `group-${side}`, dimmed && "cycle-dimmed"].filter(Boolean).join(" ");
  return (
    <div className={className} title={hint(name, data, false)}>
      <div className="group-node-header" title={hint(name, data, true)}>
        {role && <RoleDot role={role} />}
        <span className="group-node-label">{label}</span>
        {directive && <span className="node-chip">{directiveLabel(directive)}</span>}
        {fileCount === undefined ? (
          <span className="count-badge">{memberCount}</span>
        ) : (
          <span className="group-node-count">
            · {fileCount} {fileCount === 1 ? "file" : "files"}
          </span>
        )}
        {(collapsible || memberIds) && (
          <button
            type="button"
            className="map-chevron nodrag group-collapse"
            title="Collapse"
            aria-label="Collapse"
            onClick={(e) => {
              e.stopPropagation();
              toggleExpand(groupId);
            }}
            onDoubleClick={(e) => e.stopPropagation()}
          >
            ▾
          </button>
        )}
      </div>
      {note && <p className="group-note">{note}</p>}
    </div>
  );
}
