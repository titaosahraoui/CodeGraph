// The Explorer: the project's flat file listing as a sorted, collapsible tree.

import { isDeclarationFile } from "../details/pathSuffix";
import type { Role, TreeEntry } from "../types/structure";

export interface TreeNode {
  name: string;
  path: string;
  isDir: boolean;
  isSource: boolean;
  /** Role-coloured dot, source files only. */
  role?: Role;
  /** Source files: `not reached` by any entry (shown dimmed), or `ambient`, which need not be. */
  hint?: "not reached" | "ambient";
  children: TreeNode[];
}

/** Folders before files, each alphabetical (case ignored). */
export function buildTree(entries: TreeEntry[]): TreeNode[] {
  const byPath = new Map<string, TreeNode>();
  const roots: TreeNode[] = [];
  const sorted = [...entries].sort((a, b) => a.path.localeCompare(b.path));
  for (const entry of sorted) {
    const node: TreeNode = {
      name: entry.path.slice(entry.path.lastIndexOf("/") + 1),
      path: entry.path,
      isDir: entry.isDir,
      isSource: entry.isSource,
      role: entry.isSource ? entry.role : undefined,
      hint: hintOf(entry),
      children: [],
    };
    byPath.set(entry.path, node);
    const parent = byPath.get(parentOf(entry.path));
    (parent ? parent.children : roots).push(node);
  }
  const order = (nodes: TreeNode[]) => {
    nodes.sort(
      (a, b) => Number(b.isDir) - Number(a.isDir) || a.name.toLowerCase().localeCompare(b.name.toLowerCase()),
    );
    nodes.forEach((n) => order(n.children));
  };
  order(roots);
  return roots;
}

function hintOf(entry: TreeEntry): TreeNode["hint"] {
  if (!entry.isSource) return undefined;
  if (isDeclarationFile(entry.path)) return "ambient";
  return entry.reached ? undefined : "not reached";
}

export interface TreeRow {
  node: TreeNode;
  depth: number;
  open: boolean;
}

/** The rows to draw: a folder's children only while it is open. */
export function visibleRows(roots: TreeNode[], open: ReadonlySet<string>): TreeRow[] {
  const rows: TreeRow[] = [];
  const walk = (nodes: TreeNode[], depth: number) => {
    for (const node of nodes) {
      const isOpen = node.isDir && open.has(node.path);
      rows.push({ node, depth, open: isOpen });
      if (isOpen) walk(node.children, depth + 1);
    }
  };
  walk(roots, 0);
  return rows;
}

/** `a/b/c.ts` → `["a", "a/b"]`. */
export function ancestorsOf(path: string): string[] {
  const parts = path.split("/").slice(0, -1);
  return parts.map((_, i) => parts.slice(0, i + 1).join("/"));
}

/** Folders to show open at first: the ones leading to an entry file. */
export function defaultOpen(entries: TreeEntry[]): Set<string> {
  const toEntries = entries.filter((e) => e.role === "entry").flatMap((e) => ancestorsOf(e.path));
  // No entry file to lead the way: open the top-level folders.
  if (toEntries.length === 0) return new Set(entries.filter((e) => e.isDir && !e.path.includes("/")).map((e) => e.path));
  return new Set(toEntries);
}

function parentOf(path: string): string {
  const i = path.lastIndexOf("/");
  return i === -1 ? "" : path.slice(0, i);
}
