import { Handle, Position, type NodeProps } from "@xyflow/react";
import { hookCounts } from "../details/hookCounts";
import type { CompartmentFlowNode, ContainerFlowNode, HeadingFlowNode } from "../layout/fileView";
import {
  CONTAINER_GAP,
  CONTAINER_HEADER,
  HOOKS_HEADER,
  HOOK_ROW,
  OUT_INNER,
  RETURNS_ROW,
} from "../layout/fileViewLayout";
import { useMapActions } from "../map/MapActions";
import type { HookEntry } from "../types/graph";
import { CardBands, CardHandles, cardProps } from "./FlowNode";

/** A symbol drawn as a frame around the symbols nested in it, with its hooks and return shape (ADR 0004). */
export function ContainerNode({ data }: NodeProps<ContainerFlowNode>) {
  const { node, headerHeight, hooksOpen } = data;
  const { className, title, style } = cardProps(data);
  return (
    <div className={`${className} container-frame`} style={style}>
      <div className="container-header" style={{ height: CONTAINER_HEADER }} title={title}>
        <CardBands data={data} />
      </div>
      {node.hooks && node.hooks.length > 0 && <HooksStrip nodeId={node.id} hooks={node.hooks} open={hooksOpen} />}
      {node.returns && (
        <div className="container-returns" style={{ height: RETURNS_ROW }} title={`Returns ${node.returns}`}>
          <span className="container-returns-label">Returns</span> {node.returns}
        </div>
      )}
      <CardHandles sideHandles top={CONTAINER_HEADER / 2} />
      <Handle
        type="source"
        position={Position.Bottom}
        id={OUT_INNER}
        className="inner-handle"
        style={{ top: headerHeight - CONTAINER_GAP, bottom: "auto" }}
      />
    </div>
  );
}

/** The non-effect hooks a component or hook calls: rows when open, counts when folded. */
function HooksStrip({ nodeId, hooks, open }: { nodeId: string; hooks: HookEntry[]; open: boolean }) {
  const { toggleHooks } = useMapActions();
  return (
    <div className="hooks-strip">
      <button
        type="button"
        className="hooks-toggle nodrag"
        style={{ height: HOOKS_HEADER }}
        aria-expanded={open}
        title={open ? "Fold Hooks & state" : "Show Hooks & state"}
        onClick={(e) => {
          e.stopPropagation();
          toggleHooks(nodeId);
        }}
      >
        <span className={`codicon codicon-chevron-${open ? "down" : "right"}`} aria-hidden="true" />
        <span>Hooks &amp; state</span>
        <span className="hooks-counts">{hookCounts(hooks)}</span>
      </button>
      {open &&
        hooks.map((hook, i) => (
          <div
            key={i}
            className="hook-row"
            style={{ height: HOOK_ROW }}
            title={`${hook.label} · ${hook.name}${hook.deps ? ` (${hook.deps})` : ""} · line ${hook.line}`}
          >
            <span className="hook-label">{hook.label}</span>
            {hook.label !== hook.name && <span className="hook-name">{hook.name}</span>}
          </div>
        ))}
    </div>
  );
}

/** One of the file's compartments. Internal can hide the nodes no visible edge touches. */
export function CompartmentNode({ data }: NodeProps<CompartmentFlowNode>) {
  const { toggleInternal } = useMapActions();
  const { compartment, title, count, foldable, open, headerHeight } = data;
  return (
    <div className={`compartment compartment-${compartment}`}>
      <div className="compartment-header" style={{ height: headerHeight }}>
        <span className="compartment-title">{open ? title : `${title} (${foldable})`}</span>
        {open && <span className="compartment-count">{count}</span>}
        {foldable > 0 && (
          <button
            type="button"
            className="compartment-toggle nodrag"
            aria-expanded={open}
            title={open ? `Hide the ${foldable} symbols no visible edge touches` : `Show ${foldable} unconnected symbols`}
            onClick={(e) => {
              e.stopPropagation();
              toggleInternal();
            }}
          >
            {open ? "Hide unconnected" : "Show"}
          </button>
        )}
      </div>
    </div>
  );
}

/** The title over the files on one side. */
export function HeadingNode({ data }: NodeProps<HeadingFlowNode>) {
  return <div className="column-heading">{data.label}</div>;
}
