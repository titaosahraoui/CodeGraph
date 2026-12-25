import { Handle, Position, type NodeProps } from "@xyflow/react";
import { directiveLabel, displayLabel, qualifiedLabel } from "../details/displayLabel";
import { formatScopedPath } from "../details/pathSuffix";
import { IN_RIGHT, NODE_HEIGHT, NODE_WIDTH, OUT_LEFT } from "../layout/nodeGeometry";
import { CONTAINER_KINDS, type CodeFlowNode, type CodeFlowNodeData } from "../layout/viewModel";
import { familyColorVar, symbolFamily } from "../theme/tokens";
import type { CodeNode } from "../types/graph";
import { HeuristicRing, SymbolGlyph } from "./MiniSymbolRow";

/** The shape a node kind is drawn as: modules are pills, containers get a header frame. */
function shapeClass(node: CodeNode, isContainer?: boolean): string {
  // A namespace is a module too, but it holds members: a frame once they are drawn in it.
  if (isContainer || CONTAINER_KINDS.has(node.kind)) return "kind-container";
  if (node.kind === "module") return "kind-module";
  return "kind-leaf";
}

function nodeAccentVar(node: CodeNode): string {
  if (node.language === "typescript") {
    return familyColorVar(symbolFamily(node));
  }
  return `var(--${node.language})`;
}

function modifierChips({ node, directive, label }: CodeFlowNodeData): string[] {
  const chips: string[] = [...(node.rust?.cfg ?? [])];
  if (node.rust?.traitName && label === node.label) chips.unshift(node.rust.traitName);
  if (node.isDefaultExport) chips.push("default");
  if (node.isAsync) chips.push("async");
  if ((node.overloadCount ?? 0) >= 2) chips.push(`${node.overloadCount} overloads`);
  // A boundary takes the room of two.
  return directive ? [directiveLabel(directive), ...chips.slice(0, 1)] : chips.slice(0, 3);
}

/** Class, accent and tooltip of a node card, flat or a frame around nested ones. */
export function cardProps(data: CodeFlowNodeData) {
  const { node, focused, dimmed, isContainer, promotedBy, sameNameTag } = data;
  const className = [
    "flow-node",
    `lang-${node.language}`,
    node.language === "typescript" && `family-${symbolFamily(node)}`,
    shapeClass(node, isContainer),
    node.entryKind && "entry-point",
    node.isAmbient && "is-ambient",
    promotedBy && "promoted",
    sameNameTag && "same-name-sibling",
    focused && "cycle-focused",
    dimmed && "cycle-dimmed",
  ]
    .filter(Boolean)
    .join(" ");
  const title = [
    node.language === "rust" ? qualifiedLabel(node) : node.id,
    `${node.archetype ?? node.kind} · ${node.filePath}:${node.lineRange[0]}`,
    promotedBy && `Shown here because of ${promotedBy}`,
    // A frame lists these itself.
    !isContainer && node.hooks?.length && `Hooks & state: ${node.hooks.map((h) => h.label).join(", ")}`,
    !isContainer && node.returns && `Returns ${node.returns}`,
  ]
    .filter(Boolean)
    .join("\n");
  return { className, title, style: { ["--node-accent" as string]: nodeAccentVar(node) } };
}

/** The three bands of the canonical node card (ADR 0003): name, identity and place, summary. */
export function CardBands({ data }: { data: CodeFlowNodeData }) {
  const { node, pathSuffixes, inFileGroup } = data;
  const location = inFileGroup
    ? `:${node.lineRange[0]}`
    : formatScopedPath(node.filePath, pathSuffixes, node.lineRange[0]);
  const chips = modifierChips(data);
  const summary = node.summary || node.signature;
  return (
    <>
      <div className="node-band node-band-1">
        {node.entryKind && (
          <span className="entry-marker codicon codicon-play" aria-label="Entry point" title="Entry point" />
        )}
        <SymbolGlyph kind={node.kind} archetype={node.archetype} />
        <span className="flow-node-label">{data.label ?? (node.language === "rust" ? qualifiedLabel(node) : displayLabel(node))}</span>
        {(chips.length > 0 || data.sameNameTag) && (
          <span className="node-chips">
            {data.sameNameTag && (
              <span className="node-chip same-name-tag">{data.sameNameTag}</span>
            )}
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
          <span>{node.archetype ?? node.kind}</span>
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
    </>
  );
}

/**
 * Where edges meet a card. The left-in and right-out pair comes first: an edge that names no handle
 * takes the first of its type.
 */
export function CardHandles({ sideHandles, top }: { sideHandles?: boolean; top?: number }) {
  const style = top === undefined ? undefined : { top };
  return (
    <>
      <Handle type="target" position={Position.Left} style={style} />
      <Handle type="source" position={Position.Right} style={style} />
      {sideHandles && (
        <>
          <Handle type="target" position={Position.Right} id={IN_RIGHT} style={style} />
          <Handle type="source" position={Position.Left} id={OUT_LEFT} style={style} />
        </>
      )}
    </>
  );
}

/**
 * Fixed 224×72 3-band canonical node card (ADR 0003, ADR 0007).
 * TypeScript nodes use the 7 WCAG-AA semantic color families; Rust and Python keep language colors.
 */
export function FlowNode({ data }: NodeProps<CodeFlowNode>) {
  const { className, title, style } = cardProps(data);
  return (
    <div className={className} style={{ ...style, width: NODE_WIDTH, height: NODE_HEIGHT }} title={title}>
      <CardBands data={data} />
      <CardHandles sideHandles={data.sideHandles} />
    </div>
  );
}
