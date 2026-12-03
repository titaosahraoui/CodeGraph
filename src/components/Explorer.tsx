import { useEffect, useMemo, useRef, useState } from "react";
import { ancestorsOf, buildTree, defaultOpen, visibleRows } from "../explorer/tree";
import { ROLE_COLORS, roleName } from "../map/roleColors";
import type { TreeEntry } from "../types/structure";

export interface RevealRequest {
  path: string;
  /** Increments per request, so revealing the same path again scrolls again. */
  trigger: number;
}

interface Props {
  entries: TreeEntry[];
  /** The file or folder whose view is on the canvas, or the node selected there. */
  highlightPath: string | null;
  reveal: RevealRequest | null;
  onOpenFolder: (path: string) => void;
  onOpenFile: (path: string) => void;
  /** Double-click: open the file in VS Code. */
  onOpenInEditor: (path: string) => void;
}

/** The project's folders and files, Cursor-style: role dots on source files, unreached files dimmed. */
export function Explorer({ entries, highlightPath, reveal, onOpenFolder, onOpenFile, onOpenInEditor }: Props) {
  const tree = useMemo(() => buildTree(entries), [entries]);
  const [open, setOpen] = useState<ReadonlySet<string>>(() => defaultOpen(entries));
  const rowRefs = useRef(new Map<string, HTMLElement>());

  // A new project lists new folders.
  useEffect(() => setOpen(defaultOpen(entries)), [entries]);

  // Reveal: open the folders above the item, then scroll it into view.
  useEffect(() => {
    if (!reveal) return;
    setOpen((prev) => new Set([...prev, ...ancestorsOf(reveal.path)]));
    const frame = requestAnimationFrame(() => rowRefs.current.get(reveal.path)?.scrollIntoView({ block: "nearest" }));
    return () => cancelAnimationFrame(frame);
  }, [reveal]);

  const rows = useMemo(() => visibleRows(tree, open), [tree, open]);

  function toggle(path: string) {
    setOpen((prev) => {
      const next = new Set(prev);
      if (!next.delete(path)) next.add(path);
      return next;
    });
  }

  return (
    <ul className="explorer" role="tree">
      {rows.map(({ node, depth, open: isOpen }) => (
        <li key={node.path} role="treeitem" aria-expanded={node.isDir ? isOpen : undefined}>
          <div
            ref={(el) => {
              if (el) rowRefs.current.set(node.path, el);
              else rowRefs.current.delete(node.path);
            }}
            className={[
              "explorer-row",
              node.path === highlightPath && "selected",
              node.dimmed && "dimmed",
              node.role === "entry" && "entry-file",
            ]
              .filter(Boolean)
              .join(" ")}
            style={{ paddingLeft: 8 + depth * 14 }}
            title={node.dimmed ? `${node.path}\nnot reached from any entry` : node.path}
            onClick={(e) => {
              // The clicks of a double-click do not navigate: it opens the editor.
              if (e.detail > 1) return;
              if (node.isDir) {
                toggle(node.path);
                onOpenFolder(node.path);
              } else if (node.isSource) {
                onOpenFile(node.path);
              }
            }}
            onDoubleClick={() => {
              if (!node.isDir) onOpenInEditor(node.path);
            }}
          >
            <span className="explorer-twisty">{node.isDir ? (isOpen ? "▾" : "▸") : ""}</span>
            {node.role && (
              <span
                className="role-dot"
                style={{ background: ROLE_COLORS[node.role] }}
                title={roleName(node.role)}
                aria-label={roleName(node.role)}
              />
            )}
            <span className="explorer-name">{node.name}</span>
            {node.dimmed && <span className="explorer-hint">not reached</span>}
          </div>
        </li>
      ))}
    </ul>
  );
}
