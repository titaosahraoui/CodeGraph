import { BaseEdge, getBezierPath, type Edge, type EdgeProps } from "@xyflow/react";
import type { CSSProperties } from "react";
import { isAggregated, summaryTooltip } from "../layout/grouping";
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

interface Route {
  path: string;
  labelX: number;
  labelY: number;
}

const LABEL_STYLE: CSSProperties = { fill: "var(--text-strong)", fontSize: 11, fontWeight: 600 };
const BACK_LABEL_STYLE: CSSProperties = { fill: BACK_EDGE_COLOR, fontWeight: 600 };

/** A behavioural edge along `route`, with its hover tooltip and optional partial-heuristic `?` badge. */
function RoutedEdge({
  edge,
  route: { path, labelX, labelY },
  labelStyle = LABEL_STYLE,
}: {
  edge: EdgeProps<Edge>;
  route: Route;
  labelStyle?: CSSProperties;
}) {
  const { source, target, label, style, markerStart, markerEnd, data } = edge;
  const callData = isCallFlowData(data) ? data : undefined;
  const tooltip = callData
    ? edgeTooltip(source, target, callData)
    : isAggregated(data)
      ? summaryTooltip(data)
      : undefined;
  const counts = callData ?? (isAggregated(data) ? data : undefined);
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
        labelStyle={labelStyle}
        labelBgStyle={{ fill: "var(--panel)", fillOpacity: 0.9 }}
        labelBgPadding={[4, 2]}
        labelBgBorderRadius={4}
      />
      {counts && isPartialHeuristic(counts) && (
        <PartialHeuristicBadge
          x={labelX}
          y={badgeY}
          title={`${counts.heuristicCount}/${counts.totalCount} heuristic`}
        />
      )}
    </g>
  );
}

/** Forward behavioural edge. */
export function SemanticEdge(edge: EdgeProps<Edge>) {
  const [path, labelX, labelY] = getBezierPath(edge);
  return <RoutedEdge edge={edge} route={{ path, labelX, labelY }} />;
}

/** Curved return arc routed above nodes so back-edges stay legible in a left-to-right layout. */
function backEdgePath(sourceX: number, sourceY: number, targetX: number, targetY: number): Route {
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

export function BackEdge(edge: EdgeProps<CallFlowEdge>) {
  const route = backEdgePath(edge.sourceX, edge.sourceY, edge.targetX, edge.targetY);
  return <RoutedEdge edge={edge} route={route} labelStyle={BACK_LABEL_STYLE} />;
}

/** File view: between cards one above the other, a loop out and back on their right. */
export function GutterEdge(edge: EdgeProps<Edge>) {
  const { sourceX, sourceY, targetX, targetY } = edge;
  const bend = Math.max(sourceX, targetX) + Math.min(90, 32 + Math.abs(targetY - sourceY) * 0.12);
  // A symbol that refers to itself starts and ends at one handle: open the curve up.
  const spread = edge.source === edge.target ? 24 : 0;
  const path = `M ${sourceX} ${sourceY} C ${bend} ${sourceY - spread}, ${bend} ${targetY + spread}, ${targetX} ${targetY}`;
  const labelX = 0.125 * (sourceX + targetX) + 0.75 * bend + spread;
  return <RoutedEdge edge={edge} route={{ path, labelX, labelY: (sourceY + targetY) / 2 }} />;
}

/** File view: from a frame's header down its left margin to a symbol nested in it. */
export function NestEdge(edge: EdgeProps<Edge>) {
  const { sourceX, sourceY, targetX, targetY } = edge;
  const radius = Math.min(6, Math.abs(targetY - sourceY), Math.abs(targetX - sourceX));
  const path = `M ${sourceX} ${sourceY} V ${targetY - radius} Q ${sourceX} ${targetY} ${sourceX + radius} ${targetY} H ${targetX}`;
  return <RoutedEdge edge={edge} route={{ path, labelX: sourceX, labelY: targetY - 18 }} />;
}
