import { BaseEdge, getBezierPath, type Edge, type EdgeProps } from "@xyflow/react";
import {
  BACK_EDGE_COLOR,
  edgeTooltip,
  isPartialHeuristic,
  type CallFlowData,
  type CallFlowEdge,
} from "../layout/viewModel";

function isCallFlowData(data: unknown): data is CallFlowData {
  return typeof data === "object" && data !== null && "edgeKind" in data && "heuristicCount" in data;
}

/** Hollow-dotted `?` ring marking partially heuristic merged edges at full opacity (ADR 0007). */
function PartialHeuristicBadge({ x, y, title }: { x: number; y: number; title: string }) {
  return (
    <g transform={`translate(${x}, ${y})`} className="partial-heuristic-badge">
      <title>{title}</title>
      <circle
        r={7}
        fill="var(--panel)"
        stroke="var(--text)"
        strokeWidth={1.25}
        strokeDasharray="2 2"
      />
      <text y={3} textAnchor="middle" fontSize="9" fontWeight={700} fill="var(--text)">
        ?
      </text>
    </g>
  );
}

/** Forward behavioural edge carrying hover tooltip and optional partial-heuristic `?` midpoint badge. */
export function SemanticEdge({
  source,
  target,
  sourceX,
  sourceY,
  targetX,
  targetY,
  sourcePosition,
  targetPosition,
  label,
  style,
  markerStart,
  markerEnd,
  data,
}: EdgeProps<Edge>) {
  const [path, labelX, labelY] = getBezierPath({
    sourceX,
    sourceY,
    targetX,
    targetY,
    sourcePosition,
    targetPosition,
  });
  const callData = isCallFlowData(data) ? data : undefined;
  const tooltip = callData ? edgeTooltip(source, target, callData) : undefined;
  const showPartial = callData !== undefined && isPartialHeuristic(callData);
  const badgeY = label ? labelY - 14 : labelY;

  return (
    <g>
      {tooltip && <title>{tooltip}</title>}
      <BaseEdge
        path={path}
        labelX={labelX}
        labelY={labelY}
        label={label}
        markerStart={markerStart}
        markerEnd={markerEnd}
        style={style}
        interactionWidth={20}
        labelStyle={{ fill: "var(--text-strong)", fontSize: 11, fontWeight: 600 }}
        labelBgStyle={{ fill: "var(--panel)", fillOpacity: 0.9 }}
        labelBgPadding={[4, 2]}
        labelBgBorderRadius={4}
      />
      {showPartial && (
        <PartialHeuristicBadge
          x={labelX}
          y={badgeY}
          title={`${callData.heuristicCount}/${callData.totalCount} heuristic`}
        />
      )}
    </g>
  );
}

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
  source,
  target,
  sourceX,
  sourceY,
  targetX,
  targetY,
  label,
  style,
  markerStart,
  markerEnd,
  data,
}: EdgeProps<CallFlowEdge>) {
  const { path, labelX, labelY } = backEdgePath(sourceX, sourceY, targetX, targetY);
  const callData = isCallFlowData(data) ? data : undefined;
  const tooltip = callData ? edgeTooltip(source, target, callData) : undefined;
  const showPartial = callData !== undefined && isPartialHeuristic(callData);
  const badgeY = label ? labelY - 14 : labelY;

  return (
    <g>
      {tooltip && <title>{tooltip}</title>}
      <BaseEdge
        path={path}
        labelX={labelX}
        labelY={labelY}
        label={label}
        markerStart={markerStart}
        markerEnd={markerEnd}
        style={style}
        interactionWidth={20}
        labelStyle={{ fill: BACK_EDGE_COLOR, fontWeight: 600 }}
        labelBgStyle={{ fill: "var(--panel)", fillOpacity: 0.92 }}
        labelBgPadding={[4, 2]}
        labelBgBorderRadius={4}
      />
      {showPartial && (
        <PartialHeuristicBadge
          x={labelX}
          y={badgeY}
          title={`${callData.heuristicCount}/${callData.totalCount} heuristic`}
        />
      )}
    </g>
  );
}
