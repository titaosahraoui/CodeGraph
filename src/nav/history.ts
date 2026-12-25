// The user's trail through the map: a pure history of views (overview with
// its expanded set, folder, file, workflow) that drives breadcrumbs and
// Back/Forward.

import { qualifiedLabel } from "../details/displayLabel";

/** What `qualifiedLabel` needs to name the root of a trace. */
type TraceRoot = { id: string; filePath?: string; lineRange?: [number, number] } & Parameters<typeof qualifiedLabel>[0];

export type View =
  | { kind: "overview"; expanded: string[] }
  | { kind: "folder"; path: string }
  | { kind: "file"; path: string }
  | { kind: "workflow"; rootId: string; rootLabel: string; rootFile?: string }
  | { kind: "full" };

export interface History {
  entries: View[];
  index: number;
}

export const OVERVIEW: View = { kind: "overview", expanded: [] };

/** The workflow from `root`. */
export function traceOf(root: TraceRoot): View {
  const line = root.rust?.duplicateLabel && root.lineRange ? `:${root.lineRange[0]}` : "";
  return {
    kind: "workflow",
    rootId: root.id,
    rootLabel: qualifiedLabel(root) + line,
    ...(root.language === "rust" && { rootFile: root.filePath }),
  };
}

export function initialHistory(view: View = OVERVIEW): History {
  return { entries: [view], index: 0 };
}

export function currentView(history: History): View {
  return history.entries[history.index];
}

export function sameView(a: View, b: View): boolean {
  if (a.kind !== b.kind) return false;
  switch (a.kind) {
    case "overview":
      return sameSet(a.expanded, (b as typeof a).expanded);
    case "folder":
    case "file":
      return a.path === (b as typeof a).path;
    case "workflow":
      return a.rootId === (b as typeof a).rootId;
    case "full":
      return true;
  }
}

function sameSet(a: string[], b: string[]): boolean {
  return a.length === b.length && [...a].sort().every((id, i) => id === [...b].sort()[i]);
}

/** Goes to `view`, dropping any forward history; the same view again changes nothing. */
export function push(history: History, view: View): History {
  if (sameView(currentView(history), view)) return history;
  const entries = [...history.entries.slice(0, history.index + 1), view];
  return { entries, index: entries.length - 1 };
}

/** Changes the current view in place (expanding a node is not a step to go back over). */
export function replace(history: History, view: View): History {
  const entries = [...history.entries];
  entries[history.index] = view;
  return { entries, index: history.index };
}

export const canBack = (history: History): boolean => history.index > 0;
export const canForward = (history: History): boolean => history.index < history.entries.length - 1;

export function back(history: History): History {
  return canBack(history) ? { ...history, index: history.index - 1 } : history;
}

export function forward(history: History): History {
  return canForward(history) ? { ...history, index: history.index + 1 } : history;
}

/** Toggles `nodeId` in the current overview's expanded set. */
export function toggleExpanded(history: History, nodeId: string): History {
  const view = currentView(history);
  if (view.kind !== "overview") return history;
  const expanded = view.expanded.includes(nodeId)
    ? view.expanded.filter((id) => id !== nodeId)
    : [...view.expanded, nodeId];
  return replace(history, { kind: "overview", expanded });
}

export interface Crumb {
  label: string;
  view: View;
}

/** `Overview › controllers/ › admin.controller.ts › trace: list`: every step is a view to jump to. */
export function breadcrumbs(view: View): Crumb[] {
  const crumbs: Crumb[] = [{ label: "Overview", view: OVERVIEW }];
  const folders = (path: string) => {
    const parts = path.split("/").filter(Boolean);
    parts.forEach((part, i) => {
      crumbs.push({ label: `${part}/`, view: { kind: "folder", path: parts.slice(0, i + 1).join("/") } });
    });
  };
  switch (view.kind) {
    case "overview":
      break;
    case "folder":
      folders(view.path);
      break;
    case "file":
      folders(parentOf(view.path));
      crumbs.push({ label: baseName(view.path), view });
      break;
    case "workflow": {
      const file = view.rootFile ?? view.rootId.split("::")[0];
      folders(parentOf(file));
      crumbs.push({ label: baseName(file), view: { kind: "file", path: file } });
      crumbs.push({ label: `trace: ${view.rootLabel}`, view });
      break;
    }
    case "full":
      crumbs.push({ label: "Full graph", view });
      break;
  }
  return crumbs;
}

function parentOf(path: string): string {
  const i = path.lastIndexOf("/");
  return i === -1 ? "" : path.slice(0, i);
}

function baseName(path: string): string {
  return path.slice(path.lastIndexOf("/") + 1);
}

export type NavAction =
  | { type: "push"; view: View }
  | { type: "replace"; view: View }
  | { type: "back" }
  | { type: "forward" }
  | { type: "toggle"; nodeId: string }
  | { type: "reset" };

export function navReducer(history: History, action: NavAction): History {
  switch (action.type) {
    case "push":
      return push(history, action.view);
    case "replace":
      return replace(history, action.view);
    case "back":
      return back(history);
    case "forward":
      return forward(history);
    case "toggle":
      return toggleExpanded(history, action.nodeId);
    case "reset":
      return initialHistory();
  }
}

/** A string that changes exactly when the current view does. */
export function viewKey(view: View): string {
  switch (view.kind) {
    case "overview":
      return `overview:${[...view.expanded].sort().join("|")}`;
    case "folder":
      return `folder:${view.path}`;
    case "file":
      return `file:${view.path}`;
    case "workflow":
      return `workflow:${view.rootId}`;
    case "full":
      return "full";
  }
}
