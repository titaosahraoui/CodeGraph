// How the Cycles tab lists the cycles of a workflow.

import { qualifiedLabel } from "../details/displayLabel";
import { formatScopedPath } from "../details/pathSuffix";
import type { CodeNode } from "../types/graph";

export interface CycleRow {
  ids: string[];
  /** `Comp.a ↔ Comp.b`, or `fetchUser (self)`. */
  label: string;
  /** Its size, and its file when the members share one. */
  meta: string;
  title: string;
}

/** One row per cycle; `suffixes` are the project's short paths. */
export function cycleRows(
  cycles: readonly string[][],
  nodes: readonly CodeNode[],
  suffixes: ReadonlyMap<string, string>,
): CycleRow[] {
  const byId = new Map(nodes.map((n) => [n.id, n]));
  return cycles.map((ids) => {
    const members = ids.flatMap((id) => byId.get(id) ?? []);
    const names = members.map(qualifiedLabel);
    const files = [...new Set(members.map((n) => n.filePath))];
    const size = `${ids.length} ${ids.length === 1 ? "node" : "nodes"}`;
    return {
      ids,
      label: names.length === 1 ? `${names[0]} (self)` : names.join(" ↔ "),
      meta: files.length === 1 ? `${formatScopedPath(files[0], suffixes)} · ${size}` : `${size} · ${files.length} files`,
      title: ids.join("\n"),
    };
  });
}
