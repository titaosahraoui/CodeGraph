import { Handle, Position, type NodeProps } from "@xyflow/react";
import { FILE_HEIGHT, FILE_WIDTH, STUB_HEIGHT, STUB_WIDTH } from "../layout/elkLayout";
import { useMapActions } from "../map/MapActions";
import type { FileFlowNode, FolderFlowNode, MoreFlowNode } from "../map/mapElements";
import { ROLE_COLORS, roleName } from "../map/roleColors";

/** The ▸ chevron: a click expands only this node and does not select it. */
function Chevron({ id, expanded }: { id: string; expanded: boolean }) {
  const { toggleExpand } = useMapActions();
  const label = expanded ? "Collapse" : "Expand";
  return (
    <button
      type="button"
      className="map-chevron nodrag"
      title={label}
      aria-label={label}
      onClick={(e) => {
        e.stopPropagation();
        toggleExpand(id);
      }}
    >
      {expanded ? "▾" : "▸"}
    </button>
  );
}

/** A project file, accented by its role. */
export function FileNode({ data }: NodeProps<FileFlowNode>) {
  const { map } = data;
  return (
    <div
      className={["map-node", map.outside && "map-outside"].filter(Boolean).join(" ")}
      style={{ width: FILE_WIDTH, height: FILE_HEIGHT, borderLeftColor: ROLE_COLORS[map.role] }}
      title={`${map.path}\n${roleName(map.role)}`}
    >
      <Handle type="target" position={Position.Left} />
      <div className="map-node-main">
        <div className="map-node-label">{map.label}</div>
        <div className="map-node-role">{roleName(map.role)}</div>
      </div>
      {map.expandable && <Chevron id={map.id} expanded={map.expanded} />}
      <Handle type="source" position={Position.Right} />
    </div>
  );
}

/** A folder standing in for its files. */
export function FolderNode({ data }: NodeProps<FolderFlowNode>) {
  const { map } = data;
  return (
    <div
      className={["map-node", "map-folder", map.outside && "map-outside"].filter(Boolean).join(" ")}
      style={{ width: FILE_WIDTH, height: FILE_HEIGHT, borderLeftColor: ROLE_COLORS[map.role] }}
      title={`${map.path}/\n${roleName(map.role)} · ${map.fileCount} files`}
    >
      <Handle type="target" position={Position.Left} />
      <div className="map-node-main">
        <div className="map-node-label">{map.label}</div>
        <div className="map-node-role">
          {roleName(map.role)} · {map.fileCount} {map.fileCount === 1 ? "file" : "files"}
        </div>
      </div>
      {map.expandable && <Chevron id={map.id} expanded={map.expanded} />}
      <Handle type="source" position={Position.Right} />
    </div>
  );
}

/** "+N more" files of an expanded folder that nothing visible reaches. */
export function MoreNode({ data }: NodeProps<MoreFlowNode>) {
  const { map } = data;
  return (
    <div
      className="stub-node"
      style={{ width: STUB_WIDTH, height: STUB_HEIGHT }}
      title={`${map.fileCount} more files in ${map.path}/ that nothing shown reaches`}
    >
      <div className="stub-node-button">{map.label}</div>
    </div>
  );
}
