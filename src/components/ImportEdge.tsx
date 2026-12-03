import { BaseEdge, getBezierPath, type EdgeProps } from "@xyflow/react";
import { importTooltip, type ImportFlowEdge } from "../map/mapElements";

/** An import edge: no label on the canvas, the names imported show on hover. */
export function ImportEdge({
  sourceX,
  sourceY,
  targetX,
  targetY,
  sourcePosition,
  targetPosition,
  style,
  markerEnd,
  data,
}: EdgeProps<ImportFlowEdge>) {
  const [path] = getBezierPath({ sourceX, sourceY, targetX, targetY, sourcePosition, targetPosition });
  return (
    <g>
      <title>{data ? importTooltip(data) : ""}</title>
      <BaseEdge path={path} markerEnd={markerEnd} style={style} interactionWidth={20} />
    </g>
  );
}
