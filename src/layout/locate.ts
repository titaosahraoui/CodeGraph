// Says where the nodes of a workflow live: short paths, file roles and runtime boundaries (ADR 0009).

import { shortestUniqueSuffixes } from "../details/pathSuffix";
import type { CodeNode, GraphData } from "../types/graph";
import type { TreeEntry } from "../types/structure";
import type { GroupedNode } from "./grouping";

/** The project's source files, by path. */
export interface ProjectFiles {
  entries: ReadonlyMap<string, TreeEntry>;
  /** The shortest trailing path that names each file alone. */
  suffixes: ReadonlyMap<string, string>;
}

export function projectFiles(tree: readonly TreeEntry[]): ProjectFiles {
  const entries = new Map(tree.filter((e) => e.isSource).map((e) => [e.path, e]));
  return { entries, suffixes: shortestUniqueSuffixes(entries.keys()) };
}

/**
 * Adds to the nodes of `trace` what the project's files say about them. None of it changes a node's size,
 * so it can follow the layout.
 */
export function locateNodes(nodes: readonly GroupedNode[], trace: GraphData, files: ProjectFiles): GroupedNode[] {
  const crossesBoundary = new Set(trace.nodes.flatMap((n) => n.directive ?? [])).size > 1;
  /** The function opens with a directive of its own, unlike its file. */
  const isInline = ({ filePath, directive }: CodeNode) => {
    const file = files.entries.get(filePath);
    return file !== undefined && directive !== file.directive;
  };
  return nodes.map((n): GroupedNode => {
    if (n.type === "code") {
      const { node, inFileGroup } = n.data;
      const marked = node.directive && (isInline(node) || (crossesBoundary && !inFileGroup));
      return {
        ...n,
        data: { ...n.data, pathSuffixes: files.suffixes, ...(marked && { directive: node.directive }) },
      };
    }
    if (n.type !== "group" && n.type !== "summary") return n;
    const file = n.data.path === undefined ? undefined : files.entries.get(n.data.path);
    if (!file) return n;
    const { role, directive } = file;
    return {
      ...n,
      data: { ...n.data, label: files.suffixes.get(file.path), ...(role && { role }), ...(directive && { directive }) },
    } as GroupedNode;
  });
}
