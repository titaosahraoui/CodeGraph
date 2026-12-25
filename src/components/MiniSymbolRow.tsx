import type { ReactNode } from "react";
import { edgeKindColorVar, familyColorVar, symbolFamily, type SemanticFamily } from "../theme/tokens";
import type { Archetype, ArchetypeConfidence, EdgeKind, NodeKind } from "../types/graph";
import type { Role } from "../types/structure";

const ARCHETYPE_ICON: Record<Archetype, string> = {
  component: "layout",
  hook: "plug",
  effect: "zap",
  handler: "symbol-event",
  route: "globe",
  middleware: "shield",
  context: "layers",
  schema: "database",
  test: "beaker",
};

const KIND_ICON: Record<NodeKind, string> = {
  function: "symbol-function",
  macro: "symbol-function",
  method: "symbol-method",
  class: "symbol-class",
  struct: "symbol-structure",
  trait: "symbol-interface",
  interface: "symbol-interface",
  typeAlias: "symbol-type-parameter",
  enum: "symbol-enum",
  value: "symbol-variable",
  module: "symbol-module",
  external: "link-external",
};

const ROLE_ICON: Partial<Record<Role, string>> = {
  barrel: "export",
  types: "symbol-type-parameter",
  config: "gear",
  schema: "database",
  page: "layout",
  layout: "layout",
  component: "layout",
  hook: "plug",
  router: "globe",
  middleware: "shield",
  api: "radio-tower",
};

/** Monochrome codicon glyph for a code symbol (`archetype` preferred over `kind`). */
export function SymbolGlyph({
  kind,
  archetype,
  className,
}: {
  kind: NodeKind;
  archetype?: Archetype;
  className?: string;
}) {
  const icon = (archetype && ARCHETYPE_ICON[archetype]) || KIND_ICON[kind];
  return (
    <span
      className={["codicon", `codicon-${icon}`, "symbol-glyph", className].filter(Boolean).join(" ")}
      aria-hidden="true"
    />
  );
}

/** Monochrome codicon glyph for a structural file or folder node. */
export function RoleGlyph({
  role,
  kind,
  className,
}: {
  role: Role;
  kind: "file" | "folder";
  className?: string;
}) {
  const icon = kind === "folder" ? "folder" : (ROLE_ICON[role] ?? "file-code");
  return (
    <span
      className={["codicon", `codicon-${icon}`, "symbol-glyph", className].filter(Boolean).join(" ")}
      aria-hidden="true"
    />
  );
}

/** Hollow dotted ring indicating a heuristic archetype classification without fading the card/row. */
export function HeuristicRing({ title = "Heuristic archetype" }: { title?: string }) {
  return <span className="heuristic-ring" title={title} aria-label={title} />;
}

export interface MiniSymbolRowProps {
  label: string;
  kind: NodeKind;
  archetype?: Archetype;
  archetypeConfidence?: ArchetypeConfidence;
  family?: SemanticFamily;
  /** Optional leading indicator (e.g., call order numbers). */
  leading?: ReactNode;
  /** How the symbol is linked to the one whose neighbours are listed. */
  edgeKind?: EdgeKind;
  /** Optional secondary line (e.g., scoped path:line, re-export target). */
  detail?: string;
  /** Optional bounded modifier chips (e.g., `default`, `type`, `async`). */
  chips?: string[];
  /** Show the strict entry marker glyph (`▶`). */
  isEntry?: boolean;
  /** Render dashed left bar for ambient declarations. */
  isAmbient?: boolean;
  selected?: boolean;
  title?: string;
  onClick?: () => void;
  className?: string;
}

/**
 * Shared compact mini symbol row (ADR 0003), reused across Search,
 * `MapDetailsPanel` exports, and `DetailsPanel` `Called by` / `Calls`.
 */
export function MiniSymbolRow({
  label,
  kind,
  archetype,
  archetypeConfidence,
  family,
  leading,
  edgeKind,
  detail,
  chips,
  isEntry,
  isAmbient,
  selected,
  title,
  onClick,
  className,
}: MiniSymbolRowProps) {
  const resolvedFamily = family ?? symbolFamily({ kind, archetype });
  const style = { borderLeftColor: familyColorVar(resolvedFamily) };
  const classes = [
    "mini-symbol-row",
    isAmbient && "is-ambient",
    selected && "selected",
    onClick && "interactive",
    className,
  ]
    .filter(Boolean)
    .join(" ");

  const content = (
    <>
      <span className="mini-symbol-main">
        {leading && <span className="mini-symbol-leading">{leading}</span>}
        {edgeKind && (
          <span className="edge-kind-tag" style={{ color: edgeKindColorVar(edgeKind) }}>
            {edgeKind}
          </span>
        )}
        {isEntry && (
          <span className="entry-marker codicon codicon-play" aria-label="Entry point" title="Entry point" />
        )}
        <SymbolGlyph kind={kind} archetype={archetype} />
        <span className="mini-symbol-label">{label}</span>
        {archetypeConfidence === "heuristic" && <HeuristicRing />}
        {chips && chips.length > 0 && (
          <span className="mini-symbol-chips">
            {chips.slice(0, 3).map((chip) => (
              <span key={chip} className="node-chip">
                {chip}
              </span>
            ))}
          </span>
        )}
      </span>
      {detail && <span className="mini-symbol-detail">{detail}</span>}
    </>
  );

  if (onClick) {
    return (
      <button type="button" className={classes} style={style} onClick={onClick} title={title}>
        {content}
      </button>
    );
  }
  return (
    <div className={classes} style={style} title={title}>
      {content}
    </div>
  );
}
