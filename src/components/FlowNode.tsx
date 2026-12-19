import { Handle, Position, type NodeProps } from "@xyflow/react";
import { formatScopedPath } from "../details/pathSuffix";
import { NODE_HEIGHT, NODE_WIDTH } from "../layout/elkLayout";
import { CONTAINER_KINDS, type CodeFlowNode } from "../layout/viewModel";
import { familyColorVar, symbolFamily } from "../theme/tokens";
import type { CodeNode } from "../types/graph";
import { HeuristicRing, SymbolGlyph } from "./MiniSymbolRow";

/** The shape a node kind is drawn as: modules are pills, containers get a header frame. */
function shapeClass(node: CodeNode, isContainer?: boolean): string {
  if (node.kind === "module") return "kind-module";
  if (isContainer || CONTAINER_KINDS.has(node.kind)) return "kind-container";
  return "kind-leaf";
}

function nodeAccentVar(node: CodeNode): string {
  if (node.language === "typescript") {
    return familyColorVar(symbolFamily(node));
  }
  return `var(--${node.language})`;
}

function modifierChips(node: CodeNode): string[] {
  const chips: string[] = [];
  if (node.isDefaultExport) chips.push("default");
  if (node.isAsync) chips.push("async");
  if ((node.overloadCount ?? 0) >= 2) chips.push(`${node.overloadCount} overloads`);
  return chips.slice(0, 3);
}

/**
 * Fixed 224×72 3-band canonical node card (ADR 0003, ADR 0007).
 * TypeScript nodes use the 7 WCAG-AA semantic color families; Rust and Python keep language colors.
 */
export function FlowNode({ data }: NodeProps<CodeFlowNode>) {
  const { node, focused, dimmed, pathSuffixes, inFileGroup, isContainer } = data;
  const label = node.displayLabel || node.label;
  const identity = node.archetype ?? node.kind;
  const location = inFileGroup
    ? `:${node.lineRange[0]}`
    : formatScopedPath(node.filePath, pathSuffixes, node.lineRange[0]);
  const chips = modifierChips(node);
  const summary = node.summary || node.signature;

  const className = [
    "flow-node",
    `lang-${node.language}`,
    node.language === "typescript" && `family-${symbolFamily(node)}`,
    shapeClass(node, isContainer),
    node.entryKind && "entry-point",
    node.isAmbient && "is-ambient",
    focused && "cycle-focused",
    dimmed && "cycle-dimmed",
  ]
    .filter(Boolean)
    .join(" ");

  return (
    <div
      className={className}
      style={{
        width: NODE_WIDTH,
        height: NODE_HEIGHT,
        ["--node-accent" as string]: nodeAccentVar(node),
      }}
      title={`${node.id}\n${identity} · ${node.filePath}:${node.lineRange[0]}`}
    >
      <Handle type="target" position={Position.Left} />

      <div className="node-band node-band-1">
        {node.entryKind && (
          <span className="entry-marker codicon codicon-play" aria-label="Entry point" title="Entry point" />
        )}
        <SymbolGlyph kind={node.kind} archetype={node.archetype} />
        <span className="flow-node-label">{label}</span>
        {chips.length > 0 && (
          <span className="node-chips">
            {chips.map((chip) => (
              <span key={chip} className="node-chip">
                {chip}
              </span>
            ))}
          </span>
        )}
      </div>

      <div className="node-band node-band-2">
        <span className="node-identity">
          <span>{identity}</span>
          {node.archetypeConfidence === "heuristic" && <HeuristicRing />}
        </span>
        <span className="flow-node-file" title={`${node.filePath}:${node.lineRange[0]}`}>
          {location}
        </span>
      </div>

      {summary && (
        <div className="node-band node-band-3" title={summary}>
          {summary}
        </div>
      )}

      <Handle type="source" position={Position.Right} />
    </div>
  );
}
