import { useEffect, useState } from "react";
import { getFileDetails, getFolderDetails } from "../api";
import { ROLE_COLORS, roleName } from "../map/roleColors";
import type { FileDetails, FolderDetails } from "../types/structure";

export type MapSelection = { kind: "file"; path: string } | { kind: "folder"; path: string };

interface Props {
  selection: MapSelection;
  onClose: () => void;
  onOpenView: (selection: MapSelection) => void;
  onOpenInEditor: (path: string) => void;
  onReveal: (path: string) => void;
}

/** Details of a file or folder node: path, role, exports and counts, with the ways onward. */
export function MapDetailsPanel({ selection, onClose, onOpenView, onOpenInEditor, onReveal }: Props) {
  const [loaded, setLoaded] = useState<{ key: string; file?: FileDetails; folder?: FolderDetails; error?: string } | null>(
    null,
  );
  const key = `${selection.kind}:${selection.path}`;

  useEffect(() => {
    let cancelled = false;
    const done = (value: Omit<NonNullable<typeof loaded>, "key">) => !cancelled && setLoaded({ key, ...value });
    if (selection.kind === "file") {
      getFileDetails(selection.path).then(
        (file) => done({ file }),
        (e) => done({ error: String(e) }),
      );
    } else {
      getFolderDetails(selection.path).then(
        (folder) => done({ folder }),
        (e) => done({ error: String(e) }),
      );
    }
    return () => {
      cancelled = true;
    };
  }, [key, selection.kind, selection.path]);

  const current = loaded?.key === key ? loaded : null;
  const name = selection.path.slice(selection.path.lastIndexOf("/") + 1) || selection.path;

  return (
    <aside className="details-panel" aria-label={selection.kind === "file" ? "File details" : "Folder details"}>
      <header className="details-header">
        <div className="details-title">
          <span className="details-kind">{selection.kind}</span>
          <span className="details-label">{selection.kind === "folder" ? `${name}/` : name}</span>
        </div>
        <button type="button" className="details-close" onClick={onClose} aria-label="Close details">
          ×
        </button>
      </header>
      <div className="details-location">
        <span title={selection.path}>{selection.path}</span>
      </div>
      {current?.error && <div className="details-error">{current.error}</div>}
      {!current && <div className="details-muted">Reading…</div>}

      {current?.file && (
        <>
          <p>
            <span className="role-dot" style={{ background: ROLE_COLORS[current.file.role] }} />{" "}
            {roleName(current.file.role)}
            {!current.file.reached && <span className="details-muted"> · not reached from any entry</span>}
          </p>
          <p>
            Imports {current.file.valueImportCount}
            {current.file.typeImportCount > 0 && ` (+${current.file.typeImportCount} type)`} · imported by{" "}
            {current.file.valueImporterCount}
            {current.file.typeImporterCount > 0 && ` (+${current.file.typeImporterCount} type)`}
          </p>
          <h2>
            Exports <span className="details-count">{current.file.exports.length}</span>
          </h2>
          {current.file.exports.length === 0 ? (
            <div className="details-muted">Nothing exported that the graph knows.</div>
          ) : (
            <ul className="entry-list">
              {current.file.exports.map((e) => (
                <li key={`${e.label}:${e.line ?? e.fromPath ?? ""}`} className="details-export">
                  {e.label}
                </li>
              ))}
            </ul>
          )}
          <div className="map-details-actions">
            <button type="button" className="toolbar-button" onClick={() => onOpenView(selection)}>
              Open file view
            </button>
            <button type="button" className="toolbar-button" onClick={() => onOpenInEditor(selection.path)}>
              Open in VS Code
            </button>
            <button type="button" className="toolbar-button" onClick={() => onReveal(selection.path)}>
              Reveal in Explorer
            </button>
          </div>
        </>
      )}

      {current?.folder && (
        <>
          <p>
            {current.folder.fileCount} {current.folder.fileCount === 1 ? "file" : "files"}
          </p>
          <h2>Roles inside</h2>
          <ul className="entry-list">
            {current.folder.roles.map(([role, count]) => (
              <li key={role} className="details-export">
                <span className="role-dot" style={{ background: ROLE_COLORS[role] }} /> {roleName(role)}{" "}
                <span className="details-count">{count}</span>
              </li>
            ))}
          </ul>
          <div className="map-details-actions">
            <button type="button" className="toolbar-button" onClick={() => onOpenView(selection)}>
              Open folder view
            </button>
            <button type="button" className="toolbar-button" onClick={() => onReveal(selection.path)}>
              Reveal in Explorer
            </button>
          </div>
        </>
      )}
    </aside>
  );
}
