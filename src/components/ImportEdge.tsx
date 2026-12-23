import { BaseEdge, getBezierPath, type EdgeProps } from "@xyflow/react";
import { importTooltip, type ImportFlowEdge } from "../map/mapElements";

/** How far below its value edge a type-only edge between the same nodes runs. */
const BESIDE_OFFSET = 12;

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
  const down = data?.beside ? BESIDE_OFFSET : 0;
  const [path] = getBezierPath({
    sourceX,
    sourceY: sourceY + down,
    targetX,
    targetY: targetY + down,
    sourcePosition,
    targetPosition,
  });
  return (
    <g>
      <title>{data ? importTooltip(data) : ""}</title>
      <BaseEdge path={path} markerEnd={markerEnd} style={style} interactionWidth={20} />
    </g>
  );
}
