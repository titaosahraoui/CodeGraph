import type { CodeNode, ProjectSummary } from "../types/graph";

interface Props {
  project: ProjectSummary | null;
  busy: boolean;
  selectedId: string | null;
  onOpenFolder: () => void;
  onSelect: (node: CodeNode) => void;
}

export function Sidebar({ project, busy, selectedId, onOpenFolder, onSelect }: Props) {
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
        </>
      )}
    </aside>
  );
}
