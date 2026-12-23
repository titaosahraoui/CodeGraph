import { Handle, Position, type NodeProps } from "@xyflow/react";
import { directiveLabel } from "../details/displayLabel";
import { isDeclarationFile } from "../details/pathSuffix";
import { FILE_HEIGHT, FILE_WIDTH, STUB_HEIGHT, STUB_WIDTH } from "../layout/elkLayout";
import { useMapActions } from "../map/MapActions";
import type { FileFlowNode, FolderFlowNode, MoreFlowNode } from "../map/mapElements";
import { roleColorVar, roleName } from "../map/roleColors";
import type { MapNode } from "../types/structure";
import { RoleGlyph } from "./MiniSymbolRow";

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

/** Role and reachability as the card's second band says them. */
const roleTag = (map: MapNode) => roleName(map.role) + (map.unreached ? " · not reached" : "");

const cardTitle = (name: string, map: MapNode) => [name, roleTag(map), map.summary].filter(Boolean).join("\n");

/** Bands 2 and 3 of a file or folder card. */
function CardFacts({ map }: { map: MapNode }) {
  return (
    <>
      <div className="node-band node-band-2">
        <span className="map-node-role">{roleTag(map)}</span>
      </div>
      {map.summary && <div className="node-band node-band-3">{map.summary}</div>}
    </>
  );
}

/** A project file rendered as a fixed 224×72 3-band card, accented by its role's semantic family. */
export function FileNode({ data }: NodeProps<FileFlowNode>) {
  const { map } = data;
  const isEntry = map.role === "entry";
  const isAmbient = isDeclarationFile(map.path);
  return (
    <div
      className={[
        "map-node",
        isEntry && "entry-point",
        isAmbient && "is-ambient",
        map.outside && "map-outside",
      ]
        .filter(Boolean)
        .join(" ")}
      style={{
        width: FILE_WIDTH,
        height: FILE_HEIGHT,
        ["--node-accent" as string]: roleColorVar(map.role),
      }}
      title={cardTitle(map.path, map)}
    >
      <Handle type="target" position={Position.Left} />
      <div className="map-node-main">
        <div className="node-band node-band-1">
          {isEntry && (
            <span className="entry-marker codicon codicon-play" aria-label="Entry file" title="Entry file" />
          )}
          <RoleGlyph role={map.role} kind="file" />
          <span className="map-node-label">{map.label}</span>
          {map.directive && <span className="node-chip">{directiveLabel(map.directive)}</span>}
          {isAmbient && <span className="node-chip">ambient</span>}
        </div>
        <CardFacts map={map} />
      </div>
      {map.expandable && <Chevron id={map.id} expanded={map.expanded} />}
      <Handle type="source" position={Position.Right} />
    </div>
  );
}

/** A folder standing in for its files, rendered as a fixed 224×72 3-band card with a dashed right border. */
export function FolderNode({ data }: NodeProps<FolderFlowNode>) {
  const { map } = data;
  return (
    <div
      className={["map-node", "map-folder", map.outside && "map-outside"].filter(Boolean).join(" ")}
      style={{
        width: FILE_WIDTH,
        height: FILE_HEIGHT,
        ["--node-accent" as string]: roleColorVar(map.role),
      }}
      title={cardTitle(`${map.path}/`, map)}
    >
      <Handle type="target" position={Position.Left} />
      <div className="map-node-main">
        <div className="node-band node-band-1">
          <RoleGlyph role={map.role} kind="folder" />
          <span className="map-node-label">{map.label}</span>
        </div>
        <CardFacts map={map} />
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
