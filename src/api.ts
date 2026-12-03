// Typed wrappers over the Tauri IPC commands (src-tauri/src/lib.rs).

import { invoke } from "@tauri-apps/api/core";
import type { CodeNode, GraphData, ProjectSummary } from "./types/graph";

export function analyzeProject(rootPath: string, trusted = false): Promise<ProjectSummary> {
  return invoke("analyze_project", { rootPath, trusted });
}

export function listEntryPoints(): Promise<CodeNode[]> {
  return invoke("list_entry_points");
}

export function getWorkflow(rootId: string, maxDepth?: number): Promise<GraphData> {
  return invoke("get_workflow", { rootId, maxDepth: maxDepth ?? null });
}

/** Every node and edge of the open project. */
export function getFullGraph(): Promise<GraphData> {
  return invoke("get_full_graph");
}

/** Functions and methods matching `query`, exact label matches first. */
export function searchNodes(query: string, limit?: number): Promise<CodeNode[]> {
  return invoke("search_nodes", { query, limit: limit ?? null });
}

/** Lines `lineRange` (1-based, inclusive) of a project file. */
export function readSnippet(filePath: string, lineRange: [number, number]): Promise<string> {
  return invoke("read_snippet", { filePath, lineRange });
}

/** Runs `code -g file:line`; rejects with a readable message if `code` is not on PATH. */
export function openInEditor(filePath: string, line: number): Promise<void> {
  return invoke("open_in_editor", { filePath, line });
}
