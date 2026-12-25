import { useEffect, useRef, useState } from "react";
import { displayLabel, qualifiedLabel } from "../details/displayLabel";
import { exportRow, relativeSpecifier } from "../details/exportRow";
import type { RailCompartment, RailMode } from "../layout/disclosure";
import { railRows, type RailSection } from "../layout/fileView";
import { reExportClickAction } from "../nav/selection";
import { symbolFamily } from "../theme/tokens";
import type { CodeNode } from "../types/graph";
import type { ReExportEntry } from "../types/structure";
import { MiniSymbolRow } from "./MiniSymbolRow";

interface Props {
  /** The file whose declarations these are. */
  filePath: string;
  sections: RailSection[];
  mode: RailMode;
  /** Compartments showing every row. */
  showAll: readonly RailCompartment[];
  onShowAll: (compartment: RailCompartment) => void;
  /** Docks or folds the rail, for every file of the session. */
  onToggle: () => void;
  selectedNodeId: string | null;
  sameNameTags?: ReadonlyMap<string, string>;
  onSelectNode: (nodeId: string, node?: CodeNode) => void;
  isProjectFile: (path: string) => boolean;
  onOpenFile: (path: string) => void;
  onOpenReExport?: (entry: ReExportEntry) => void;
  revealRequest?: { id: string; trigger: number } | null;
  onRevealed?: () => void;
  onDrawerOpenChange?: (open: boolean) => void;
  drawerCloseTrigger?: number;
}

/**
 * The declarations no visible edge touches, as compact rows beside the canvas (ADR 0007): docked, or a
 * `Decl · N` chip that docks it again or, in a narrow pane, opens it as a drawer over the canvas.
 */
export function StaticDeclarationsRail({
  mode,
  onToggle,
  revealRequest,
  onRevealed,
  onDrawerOpenChange,
  drawerCloseTrigger = 0,
  ...list
}: Props) {
  const [drawerOpen, setDrawerOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);
  const railRef = useRef<HTMLElement>(null);
  const drawerShown = mode === "overlay" && drawerOpen;

  useEffect(() => {
    onDrawerOpenChange?.(drawerShown);
  }, [drawerShown, onDrawerOpenChange]);

  useEffect(() => () => onDrawerOpenChange?.(false), [onDrawerOpenChange]);

  // A pane that grew wide enough docks the rail: narrowing it again starts from the chip.
  useEffect(() => {
    if (mode !== "overlay") setDrawerOpen(false);
  }, [mode]);

  useEffect(() => {
    if (drawerCloseTrigger > 0) setDrawerOpen(false);
  }, [drawerCloseTrigger]);

  useEffect(() => {
    if (!revealRequest) return;
    if (mode === "overlay") setDrawerOpen(true);
    const frame = requestAnimationFrame(() => {
      const container = railRef.current ?? rootRef.current;
      const escaped = typeof CSS !== "undefined" && CSS.escape ? CSS.escape(revealRequest.id) : revealRequest.id;
      const target = container?.querySelector<HTMLElement>(`[data-symbol-id="${escaped}"]`);
      target?.scrollIntoView({ block: "nearest" });
      onRevealed?.();
    });
    return () => cancelAnimationFrame(frame);
  }, [revealRequest, mode, onRevealed]);

  useEffect(() => {
    if (!drawerShown) return;
    const onPointer = (e: PointerEvent) => {
      if (!rootRef.current?.contains(e.target as Element)) setDrawerOpen(false);
    };
    // Capturing: the canvas keeps pointer events on it to itself.
    window.addEventListener("pointerdown", onPointer, true);
    return () => {
      window.removeEventListener("pointerdown", onPointer, true);
    };
  }, [drawerShown]);

  const count = list.sections.reduce((sum, s) => sum + s.rows.length, 0);
  if (count === 0) return null;

  if (mode === "docked") {
    return (
      <aside ref={railRef} className="declarations-rail" aria-label="Static declarations">
        <RailHeader count={count} action="Collapse" onClose={onToggle} />
        <RailSections {...list} />
      </aside>
    );
  }
  return (
    <div className="rail-overlay" ref={rootRef}>
      {drawerShown && (
        <aside ref={railRef} className="declarations-rail rail-drawer" id="declarations-drawer" aria-label="Static declarations">
          <RailHeader count={count} action="Close" onClose={() => setDrawerOpen(false)} />
          <RailSections {...list} />
        </aside>
      )}
      <button
        type="button"
        className="rail-chip"
        aria-expanded={drawerShown}
        aria-controls={drawerShown ? "declarations-drawer" : undefined}
        title={`${drawerShown ? "Hide" : "Show"} the ${count} static declarations of this file`}
        onClick={() => (mode === "folded" ? onToggle() : setDrawerOpen(!drawerOpen))}
      >
        Decl · {count}
      </button>
    </div>
  );
}

function RailHeader({ count, action, onClose }: { count: number; action: string; onClose: () => void }) {
  return (
    <header className="rail-header">
      <h2>Static declarations</h2>
      <span className="compartment-count">{count}</span>
      <button
        type="button"
        className="icon-button"
        aria-label={`${action} static declarations`}
        title={action}
        onClick={onClose}
      >
        <span className="codicon codicon-chevron-right" />
      </button>
    </header>
  );
}

function RailSections({
  sections,
  showAll,
  onShowAll,
  ...rows
}: Omit<Props, "mode" | "onToggle" | "revealRequest" | "onRevealed" | "onDrawerOpenChange" | "drawerCloseTrigger">) {
  return (
    <div className="rail-body">
      {sections.map((section) => {
        const shown = railRows(section, showAll);
        return (
          <section key={section.compartment} aria-label={section.title}>
            <h3 className="rail-section-title">
              {section.title} <span className="compartment-count">{section.rows.length}</span>
            </h3>
            {shown.rows.map((row, i) =>
              "id" in row ? (
                <DeclarationRow
                  key={row.id}
                  node={row}
                  selected={row.id === rows.selectedNodeId}
                  sameNameTag={rows.sameNameTags?.get(row.id)}
                  onSelect={rows.onSelectNode}
                />
              ) : (
                <ReExportRow key={`${row.fromPath}:${row.label}:${i}`} entry={row} {...rows} />
              ),
            )}
            {shown.hidden > 0 && (
              <button type="button" className="rail-more" onClick={() => onShowAll(section.compartment)}>
                Show {shown.hidden} more
              </button>
            )}
          </section>
        );
      })}
    </div>
  );
}

function DeclarationRow({
  node,
  selected,
  sameNameTag,
  onSelect,
}: {
  node: CodeNode;
  selected: boolean;
  sameNameTag?: string;
  onSelect: (nodeId: string, node?: CodeNode) => void;
}) {
  const chips = [
    ...(sameNameTag ? [sameNameTag] : []),
    ...(node.rust?.cfg ?? []),
    node.isDefaultExport ? "default" : node.isExported && "export",
  ];
  return (
    <div data-symbol-id={node.id}>
      <MiniSymbolRow
        label={node.rust ? qualifiedLabel(node) : displayLabel(node)}
        kind={node.kind}
        archetype={node.archetype}
        archetypeConfidence={node.archetypeConfidence}
        isAmbient={node.isAmbient}
        detail={node.rust ? "Line " + node.lineRange[0] : node.summary || node.signature}
        chips={chips.filter((c): c is string => Boolean(c))}
        selected={selected}
        className={sameNameTag ? "same-name-sibling" : undefined}
        title={`${node.rust ? qualifiedLabel(node) : node.id}\n${node.archetype ?? node.kind} · line ${node.lineRange[0]}`}
        onClick={() => onSelect(node.id, node)}
      />
    </div>
  );
}

/**
 * `name ← ./source`: opens the defining file with the declaration selected (or the referenced file
 * for `*` / `mod`), with the full chain in the tooltip. Library re-exports are plain text without an
 * arrow (spec §8.4).
 */
export function ReExportRow({
  entry,
  filePath,
  isProjectFile,
  onOpenFile,
  onOpenReExport,
}: { entry: ReExportEntry } & Pick<Props, "filePath" | "isProjectFile" | "onOpenFile" | "onOpenReExport">) {
  const action = reExportClickAction(entry, isProjectFile);
  const isProject = action.kind === "open";
  const targetPath = isProject ? action.path : entry.fromPath;
  const { label, detail, chips } = exportRow(
    entry,
    isProject ? relativeSpecifier(filePath, targetPath) : null,
  );
  const chainText = entry.chain && entry.chain.length > 1 ? entry.chain.join(" → ") : undefined;
  const title = !isProject
    ? `${entry.fromPath} (library)`
    : [
        chainText ?? `Open ${targetPath}`,
        entry.chainUnresolved ? "Re-export chain could not be followed to the end." : undefined,
      ]
        .filter(Boolean)
        .join("\n");

  const handleClick = isProject
    ? () => {
        if (onOpenReExport) onOpenReExport(entry);
        else onOpenFile(action.path);
      }
    : undefined;

  return (
    <MiniSymbolRow
      label={label}
      kind={entry.kind}
      archetype={entry.archetype}
      archetypeConfidence={entry.archetypeConfidence}
      // Coloured as what it is here, a re-export of a type or of code, not as its target (ADR 0007).
      family={entry.isTypeOnly || symbolFamily(entry) === "contract" ? "contract" : "module"}
      isAmbient={entry.isAmbient}
      detail={detail}
      chips={chips}
      title={title}
      onClick={handleClick}
    />
  );
}
