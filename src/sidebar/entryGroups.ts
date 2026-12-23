// Pure sidebar model: entry points filtered and grouped language → kind.

import { displayLabel, qualifiedLabel } from "../details/displayLabel";
import type { CodeNode, EntryKind, Language } from "../types/graph";

export interface EntryFilter {
  /** Case-insensitive match on the name shown, with or without its owner, or the file path; blank matches all. */
  query: string;
  showTests: boolean;
  language: Language | "all";
}

export interface KindGroup {
  kind: EntryKind;
  entries: CodeNode[];
}

export interface LanguageGroup {
  language: Language;
  kinds: KindGroup[];
}

// Same order as the engine's enums (crates/maintrail-core/src/model.rs).
const LANGUAGE_ORDER: Language[] = ["rust", "python", "typescript"];
const KIND_ORDER: EntryKind[] = ["main", "route", "command", "test", "reactRoot", "module"];

export const DEFAULT_ENTRY_FILTER: EntryFilter = { query: "", showTests: false, language: "all" };

export function groupEntryPoints(entries: CodeNode[], filter: EntryFilter): LanguageGroup[] {
  const visible = entries.filter((e) => isVisible(e, filter));
  const groups: LanguageGroup[] = [];
  for (const language of LANGUAGE_ORDER) {
    const kinds: KindGroup[] = [];
    for (const kind of KIND_ORDER) {
      const members = visible
        .filter((e) => e.language === language && e.entryKind === kind)
        .sort(byFileThenLine);
      if (members.length > 0) kinds.push({ kind, entries: members });
    }
    if (kinds.length > 0) groups.push({ language, kinds });
  }
  return groups;
}

/** How many more entry points "Show tests" would reveal under the other filters. */
export function hiddenTestCount(entries: CodeNode[], filter: EntryFilter): number {
  if (filter.showTests) return 0;
  return entries.filter((e) => e.entryKind === "test" && isVisible(e, { ...filter, showTests: true })).length;
}

/**
 * Global function-search hits to list under the entry points: the language
 * filter applies, and entry points are dropped because the same query
 * already lists them (or hides them, as tests) in the groups.
 */
export function filterSymbolHits(hits: CodeNode[], filter: EntryFilter): CodeNode[] {
  return hits.filter((n) => !n.isEntryPoint && matchesLanguage(n, filter));
}

function isVisible(entry: CodeNode, filter: EntryFilter): boolean {
  return (
    (filter.showTests || entry.entryKind !== "test") &&
    matchesLanguage(entry, filter) &&
    matchesQuery(entry, filter.query.trim().toLowerCase())
  );
}

function matchesLanguage(node: CodeNode, filter: EntryFilter): boolean {
  return filter.language === "all" || node.language === filter.language;
}

/** Finds at least what the engine's search finds: `filterSymbolHits` counts on it to list the entry points. */
function matchesQuery(entry: CodeNode, query: string): boolean {
  const name = displayLabel(entry);
  const dotted = entry.ownerLabel ? `${entry.ownerLabel.label}.${name}` : name;
  return [dotted, qualifiedLabel(entry), entry.filePath].some((text) => text.toLowerCase().includes(query));
}

function byFileThenLine(a: CodeNode, b: CodeNode): number {
  return (
    compare(a.filePath, b.filePath) || a.lineRange[0] - b.lineRange[0] || compare(a.id, b.id)
  );
}

function compare(a: string, b: string): number {
  return a < b ? -1 : a > b ? 1 : 0;
}
