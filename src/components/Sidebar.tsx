import type { CodeNode, ProjectSummary } from "../types/graph";

interface Props {
  project: ProjectSummary | null;
  busy: boolean;
  selectedId: string | null;
  cycles: string[][];
  focusedCycleIds: string[] | null;
  onOpenFolder: () => void;
  onSelect: (node: CodeNode) => void;
  onSelectCycle: (cycle: string[]) => void;
}

function splitNodeId(id: string): [string, string] {
  const sep = id.indexOf("::");
  return sep === -1 ? [id, id] : [id.slice(0, sep), id.slice(sep + 2)];
}

function sameCycle(a: string[] | null, b: string[]): boolean {
  return a !== null && a.length === b.length && a.every((id, i) => id === b[i]);
}

function formatCycleLabel(cycle: string[]): string {
  const names = cycle.map((id) => splitNodeId(id)[1]);
  return names.length === 1 ? `${names[0]} (self)` : names.join(" ↔ ");
}

function formatCycleMeta(cycle: string[]): string {
  const files = new Set(cycle.map((id) => splitNodeId(id)[0]));
  if (files.size === 1) {
    const [file] = files;
    return `${file} · ${cycle.length} ${cycle.length === 1 ? "node" : "nodes"}`;
  }
  return `${cycle.length} nodes · ${files.size} files`;
}

export function Sidebar({
  project,
  busy,
  selectedId,
  cycles,
  focusedCycleIds,
  onOpenFolder,
  onSelect,
  onSelectCycle,
}: Props) {
  return (
    <aside className="sidebar">
      <button className="open-button" onClick={onOpenFolder} disabled={busy}>
        {busy ? "Analyzing…" : "Open folder…"}
      </button>

      {project && (
        <>
          <div className="project-root" title={project.rootPath}>
            {project.rootPath}
          </div>
          <div className="project-stats">
            {project.fileCount} files
            {project.skipped.length > 0 && ` · ${project.skipped.length} skipped`}
          </div>

          <h2>Entry points</h2>
          {project.entryPoints.length === 0 && <p className="muted">No entry points found.</p>}
          <ul className="entry-list">
            {project.entryPoints.map((node) => (
              <li key={node.id}>
                <button
                  className={node.id === selectedId ? "entry selected" : "entry"}
                  onClick={() => onSelect(node)}
                  title={`${node.filePath}:${node.lineRange[0]}`}
                >
                  <span className="entry-kind">{node.entryKind}</span>
                  <span className="entry-label">{node.label}</span>
                  <span className="entry-file">{node.filePath}</span>
                </button>
              </li>
            ))}
          </ul>

          <h2>Cycles</h2>
          {!selectedId ? (
            <p className="muted">Select an entry point to inspect cycles.</p>
          ) : cycles.length === 0 ? (
            <p className="muted">No cycles in this workflow.</p>
          ) : (
            <ul className="cycle-list">
              {cycles.map((cycle) => (
                <li key={cycle.join("\0")}>
                  <button
                    className={sameCycle(focusedCycleIds, cycle) ? "cycle selected" : "cycle"}
                    onClick={() => onSelectCycle(cycle)}
                    title={cycle.join("\n")}
                  >
                    <span className="cycle-badge">↺</span>
                    <span className="cycle-label">{formatCycleLabel(cycle)}</span>
                    <span className="cycle-meta">{formatCycleMeta(cycle)}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </>
      )}
    </aside>
  );
}
