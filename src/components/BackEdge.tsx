import { BaseEdge, type EdgeProps } from "@xyflow/react";
import { BACK_EDGE_COLOR, type CallFlowEdge } from "../layout/viewModel";

/** Curved return arc routed above nodes so back-edges stay legible in a left-to-right layout. */
function backEdgePath(sourceX: number, sourceY: number, targetX: number, targetY: number) {
  const dx = Math.max(40, Math.abs(sourceX - targetX));
  const arch = Math.min(420, 56 + dx * 0.22);
  const flare = Math.min(80, Math.max(40, dx * 0.2));
  const topY = Math.min(sourceY, targetY) - arch;
  const cx1 = sourceX + flare;
  const cx2 = targetX - flare;
  const path = `M ${sourceX} ${sourceY} C ${cx1} ${topY}, ${cx2} ${topY}, ${targetX} ${targetY}`;
  const labelX = (sourceX + targetX) / 2;
  const labelY = 0.125 * (sourceY + targetY) + 0.75 * topY;
  return { path, labelX, labelY };
}

export function BackEdge({
  sourceX,
  sourceY,
  targetX,
  targetY,
  label,
  style,
  markerEnd,
}: EdgeProps<CallFlowEdge>) {
  const { path, labelX, labelY } = backEdgePath(sourceX, sourceY, targetX, targetY);
  return (
    <BaseEdge
      path={path}
      labelX={labelX}
      labelY={labelY}
      label={label}
      markerEnd={markerEnd}
      style={style}
      labelStyle={{ fill: BACK_EDGE_COLOR, fontWeight: 600 }}
      labelBgPadding={[4, 2]}
      labelBgBorderRadius={4}
    />
  );
}
