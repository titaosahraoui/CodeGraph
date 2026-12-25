// How an export or re-export reads as a compact row.

import type { ExportEntry } from "../types/structure";

export interface ExportRow {
  label: string;
  detail?: string;
  chips: string[];
}

/** `source` replaces the path a re-export comes from; pass `null` for a library re-export (no arrow). */
export function exportRow(entry: ExportEntry, source: string | null = entry.fromPath ?? null): ExportRow {
  const renamed = entry.fromPath && entry.originalName && entry.originalName !== entry.label;
  const label =
    entry.originalName === "*"
      ? `* as ${entry.label}`
      : renamed
        ? `${entry.label} (from ${entry.originalName})`
        : entry.label;
  const line = entry.line !== undefined ? `:${entry.line}` : undefined;
  const chips = [entry.isDefault && "default", entry.isTypeOnly && "type", entry.isAmbient && "ambient"];
  return {
    label,
    detail: entry.fromPath ? (source !== null ? `← ${source}` : undefined) : line,
    chips: chips.filter((c): c is string => Boolean(c)),
  };
}

/** The specifier the file `from` would import the project file `to` by: `./Button`, `../lib/date`. */
export function relativeSpecifier(from: string, to: string): string {
  const base = from.split("/").slice(0, -1);
  const target = to.replace(/(\.d)?\.[cm]?[jt]sx?$/, "").split("/");
  let shared = 0;
  while (shared < base.length && shared < target.length - 1 && base[shared] === target[shared]) shared++;
  const up = base.slice(shared).map(() => "..");
  return [...(up.length > 0 ? up : ["."]), ...target.slice(shared)].join("/");
}
