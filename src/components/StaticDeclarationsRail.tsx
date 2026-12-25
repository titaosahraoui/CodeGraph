import { useEffect, useRef, useState } from "react";
import { displayLabel, qualifiedLabel } from "../details/displayLabel";
import { exportRow, relativeSpecifier } from "../details/exportRow";
import type { RailCompartment, RailMode } from "../layout/disclosure";
import { railRows, type RailSection } from "../layout/fileView";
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
  onSelectNode: (nodeId: string) => void;
  isProjectFile: (path: string) => boolean;
  onOpenFile: (path: string) => void;
}

/**
 * The declarations no visible edge touches, as compact rows beside the canvas (ADR 0007): docked, or a
 * `Decl · N` chip that docks it again or, in a narrow pane, opens it as a drawer over the canvas.
 */
export function StaticDeclarationsRail({ mode, onToggle, ...list }: Props) {
  const [drawerOpen, setDrawerOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);
  const drawerShown = mode === "overlay" && drawerOpen;

  // A pane that grew wide enough docks the rail: narrowing it again starts from the chip.
  useEffect(() => {
    if (mode !== "overlay") setDrawerOpen(false);
  }, [mode]);

  useEffect(() => {
    if (!drawerShown) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setDrawerOpen(false);
    };
    const onPointer = (e: PointerEvent) => {
      if (!rootRef.current?.contains(e.target as Element)) setDrawerOpen(false);
    };
    window.addEventListener("keydown", onKey);
    // Capturing: the canvas keeps pointer events on it to itself.
    window.addEventListener("pointerdown", onPointer, true);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("pointerdown", onPointer, true);
    };
  }, [drawerShown]);

  const count = list.sections.reduce((sum, s) => sum + s.rows.length, 0);
  if (count === 0) return null;

  if (mode === "docked") {
    return (
      <aside className="declarations-rail" aria-label="Static declarations">
        <RailHeader count={count} action="Collapse" onClose={onToggle} />
        <RailSections {...list} />
      </aside>
    );
  }
  return (
    <div className="rail-overlay" ref={rootRef}>
      {drawerShown && (
        <aside className="declarations-rail rail-drawer" id="declarations-drawer" aria-label="Static declarations">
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
}: Omit<Props, "mode" | "onToggle">) {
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
                <DeclarationRow key={row.id} node={row} selected={row.id === rows.selectedNodeId} onSelect={rows.onSelectNode} />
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
  onSelect,
}: {
  node: CodeNode;
  selected: boolean;
  onSelect: (nodeId: string) => void;
}) {
  const chips = [...(node.rust?.cfg ?? []), node.isDefaultExport ? "default" : node.isExported && "export"];
  return (
    <MiniSymbolRow
      label={node.rust ? qualifiedLabel(node) : displayLabel(node)}
      kind={node.kind}
      archetype={node.archetype}
      archetypeConfidence={node.archetypeConfidence}
      isAmbient={node.isAmbient}
      detail={node.rust ? "Line " + node.lineRange[0] : node.summary || node.signature}
      chips={chips.filter((c): c is string => Boolean(c))}
      selected={selected}
      title={`${node.rust ? qualifiedLabel(node) : node.id}\n${node.archetype ?? node.kind} · line ${node.lineRange[0]}`}
      onClick={() => onSelect(node.id)}
    />
  );
}

/** `name ← ./source`: opens the source's file view when it is a file of the project. */
export function ReExportRow({
  entry,
  filePath,
  isProjectFile,
  onOpenFile,
}: { entry: ReExportEntry } & Pick<Props, "filePath" | "isProjectFile" | "onOpenFile">) {
  const from = entry.fromPath;
  const isFile = isProjectFile(from);
  const { label, detail, chips } = exportRow(entry, isFile ? relativeSpecifier(filePath, from) : from);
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
      title={isFile ? `Open ${from}` : `${from} is not a file of this project`}
      onClick={isFile ? () => onOpenFile(from) : undefined}
    />
  );
}
