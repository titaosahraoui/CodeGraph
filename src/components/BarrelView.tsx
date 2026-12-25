import type { FileView, ReExportEntry } from "../types/structure";
import { RoleDot } from "./RoleDot";
import { ReExportRow } from "./StaticDeclarationsRail";

interface Props {
  view: FileView;
  isProjectFile: (path: string) => boolean;
  onOpenFile: (path: string) => void;
  onOpenReExport?: (entry: ReExportEntry) => void;
}

/** The file view of a pure barrel: its re-exports, full width, since it has no code to draw (ADR 0004). */
export function BarrelView({ view, ...rows }: Props) {
  const role = view.role ?? "barrel";
  return (
    <section className="barrel-view" aria-label="Re-exports">
      <header className="barrel-header">
        <RoleDot role={role} />
        <span className="barrel-path">{view.filePath} (this file)</span>
      </header>
      <h2 className="compartment-title">
        Re-exports <span className="compartment-count">{view.reExports.length}</span>
      </h2>
      <p className="barrel-note">
        This file only passes symbols on. Imports through it are drawn straight to the files below.
      </p>
      <div className="barrel-rows">
        {view.reExports.map((entry, i) => (
          <ReExportRow key={`${entry.fromPath}:${entry.label}:${i}`} entry={entry} filePath={view.filePath} {...rows} />
        ))}
      </div>
    </section>
  );
}
