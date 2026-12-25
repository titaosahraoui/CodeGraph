// Typed wrappers over the Tauri IPC commands (src-tauri/src/lib.rs).

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { ExportContents } from "./export/exportGraph";
import type { JobEvent } from "./jobs/analysisJob";
import type {
  CodeNode,
  GraphData,
  HoverSignaturesResponse,
  InstallProgress,
  Language,
  ServerInfo,
} from "./types/graph";
import type { FileDetails, FileView, FolderDetails, MapView, TreeEntry } from "./types/structure";

/** Starts analyzing a folder; progress and the outcome arrive as job events. Resolves to the job id. */
export function analyzeProject(rootPath: string): Promise<number> {
  return invoke("analyze_project", { rootPath });
}

/** Trusts the open project or not (remembered), then re-analyzes it with restarted servers. Resolves to the job id. */
export function setProjectTrust(trusted: boolean): Promise<number> {
  return invoke("set_project_trust", { trusted });
}

/** Each language server and whether it is installed. */
export function listLanguageServers(): Promise<ServerInfo[]> {
  return invoke("list_language_servers");
}

/** Installs a language's server into the app's folder; steps arrive through `onInstallProgress`. */
export function installLanguageServer(language: Language): Promise<void> {
  return invoke("install_language_server", { language });
}

/** Calls `handler` with every install step; returns the unsubscribe function. */
export function onInstallProgress(handler: (step: InstallProgress) => void): () => void {
  const unlisten = listen<InstallProgress>("servers://install-progress", ({ payload }) => handler(payload));
  return () => void unlisten.then((u) => u());
}

/** Starts re-analyzing the open project (only changed files are re-parsed). Resolves to the job id. */
export function reanalyze(): Promise<number> {
  return invoke("reanalyze");
}

export function cancelAnalysis(jobId: number): Promise<void> {
  return invoke("cancel_analysis", { jobId });
}

/** Asks where to save `fileName` and writes `contents` there; resolves to the path, or null if cancelled. */
export function saveExport(fileName: string, contents: ExportContents): Promise<string | null> {
  return invoke("save_export", { fileName, contents });
}

/** Project roots opened before, most recent first. */
export function listRecentProjects(): Promise<string[]> {
  return invoke("list_recent_projects");
}

const JOB_EVENTS = {
  "analysis://progress": "progress",
  "analysis://snapshot": "snapshot",
  "analysis://edges-resolved": "edgesResolved",
  "analysis://metadata-upgraded": "metadataUpgraded",
  "analysis://resolver-status": "resolverStatus",
  "analysis://error": "error",
  "analysis://cancelled": "cancelled",
} as const;

/** Calls `handler` with every job event; returns the unsubscribe function. */
export function onJobEvents(handler: (event: JobEvent) => void): () => void {
  const unlisteners = Object.entries(JOB_EVENTS).map(([name, type]) =>
    listen<object>(name, ({ payload }) => handler({ ...payload, type } as JobEvent)),
  );
  return () => unlisteners.forEach((u) => void u.then((unlisten) => unlisten()));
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

export function getSymbolDetails(nodeId: string): Promise<GraphData> {
  return invoke("get_symbol_details", { nodeId });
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

/** The overview: entry files and what they directly import; `expanded` holds the node ids the user opened. */
export function getOverview(expanded: string[]): Promise<MapView> {
  return invoke("get_overview", { expanded });
}

/** One folder's files, the imports among them and its boundary. */
export function getFolderView(path: string): Promise<MapView> {
  return invoke("get_folder_view", { path });
}

/** One file's definitions, internal calls and one-hop neighbours. */
export function getFileView(path: string): Promise<FileView> {
  return invoke("get_file_view", { path });
}

/** Cached on-demand `textDocument/hover` return-type signatures (`{}` in fallback modes). */
export function getHoverSignatures(nodeIds: string[]): Promise<HoverSignaturesResponse> {
  return invoke("get_hover_signatures", { nodeIds });
}

/** Every listed file and folder of the open project, with roles. */
export function getProjectTree(): Promise<TreeEntry[]> {
  return invoke("get_project_tree");
}

export function getFileDetails(path: string): Promise<FileDetails> {
  return invoke("get_file_details", { path });
}

export function getFolderDetails(path: string): Promise<FolderDetails> {
  return invoke("get_folder_details", { path });
}
