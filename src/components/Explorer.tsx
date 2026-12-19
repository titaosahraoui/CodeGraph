import { useEffect, useMemo, useRef, useState } from "react";
import { ancestorsOf, buildTree, defaultOpen, visibleRows } from "../explorer/tree";
import { roleColorVar, roleName } from "../map/roleColors";
import type { Theme } from "../theme/theme";
import type { TreeEntry } from "../types/structure";
import { isDeclarationFile } from "../details/pathSuffix";
import { FileIcon } from "./FileIcon";

export interface RevealRequest {
  path: string;
  /** Increments per request, so revealing the same path again scrolls again. */
  trigger: number;
}

/** Pixels per tree level, as VS Code's default indent. */
const INDENT = 12;

interface Props {
  entries: TreeEntry[];
  theme: Theme;
  /** The file or folder whose view is on the canvas, or the node selected there. */
  highlightPath: string | null;
  reveal: RevealRequest | null;
  /** Increments per "Collapse Folders" click. */
  collapseTrigger: number;
  onOpenFolder: (path: string) => void;
  onOpenFile: (path: string) => void;
  /** Double-click: open the file in VS Code. */
  onOpenInEditor: (path: string) => void;
}

/** The project's folders and files, VS Code/Cursor-style: file-type icons, role dots, unreached files dimmed. */
export function Explorer({
  entries,
  theme,
  highlightPath,
  reveal,
  collapseTrigger,
  onOpenFolder,
  onOpenFile,
  onOpenInEditor,
}: Props) {
  const tree = useMemo(() => buildTree(entries), [entries]);
  const [open, setOpen] = useState<ReadonlySet<string>>(() => defaultOpen(entries));
  const rowRefs = useRef(new Map<string, HTMLElement>());

  // A new project lists new folders.
  useEffect(() => setOpen(defaultOpen(entries)), [entries]);

  useEffect(() => {
    if (collapseTrigger > 0) setOpen(new Set());
  }, [collapseTrigger]);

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
      {rows.map(({ node, depth, open: isOpen }) => {
        const isAmbient = node.isSource && isDeclarationFile(node.path);
        const isUnreached = node.dimmed && !isAmbient;
        return (
        <li key={node.path} role="treeitem" aria-expanded={node.isDir ? isOpen : undefined}>
          <div
            ref={(el) => {
              if (el) rowRefs.current.set(node.path, el);
              else rowRefs.current.delete(node.path);
            }}
            className={[
              "explorer-row",
              node.path === highlightPath && "selected",
              isUnreached && "dimmed",
              node.role === "entry" && "entry-file",
            ]
              .filter(Boolean)
              .join(" ")}
            style={{ paddingLeft: 8 + depth * INDENT }}
            title={
              isAmbient
                ? `${node.path}\nambient declaration file`
                : isUnreached
                  ? `${node.path}\nnot reached from any entry`
                  : node.path
            }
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
            {Array.from({ length: depth }, (_, level) => (
              <span key={level} className="indent-guide" style={{ left: 8 + level * INDENT + 7 }} />
            ))}
            <span
              className={[
                "explorer-twisty",
                "codicon",
                node.isDir && (isOpen ? "codicon-chevron-down" : "codicon-chevron-right"),
              ]
                .filter(Boolean)
                .join(" ")}
            />
            <FileIcon name={node.name} isDir={node.isDir} open={isOpen} theme={theme} />
            <span className="explorer-name">{node.name}</span>
            {isAmbient ? (
              <span className="explorer-hint">ambient</span>
            ) : (
              isUnreached && <span className="explorer-hint">not reached</span>
            )}
            {node.role && (
              <span
                className="role-dot"
                style={{ background: roleColorVar(node.role) }}
                title={roleName(node.role)}
                aria-label={roleName(node.role)}
              />
            )}
          </div>
        </li>
        );
      })}
    </ul>
  );
}
