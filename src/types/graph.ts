// Mirrors the engine's data model (crates/codegraph-core/src/model.rs, docs/design.md §2).

export type NodeKind = "function" | "method" | "class" | "struct" | "trait" | "interface" | "module" | "external";
export type EdgeKind = "call" | "instantiate" | "render" | "dispatch";
export type FlowContext = "conditional" | "loop" | "callback";
export type Resolution = "lsp" | "heuristic";
export type EntryKind = "main" | "route" | "command" | "test" | "reactRoot" | "module";
export type Language = "rust" | "python" | "typescript";

export interface CodeNode {
  /** `relpath::Qualified.Path`, always `/` separators. */
  id: string;
  label: string;
  kind: NodeKind;
  language: Language;
  /** Repo-relative. */
  filePath: string;
  parentId?: string;
  /** 1-based, inclusive. */
  lineRange: [number, number];
  isEntryPoint: boolean;
  entryKind?: EntryKind;
}

export interface CallEdge {
  /** `<source>-><target>#<order>` */
  id: string;
  source: string;
  target: string;
  /** 1-based evaluation order within the caller. */
  order: number;
  edgeKind: EdgeKind;
  /** Outermost-first; empty means sequential. */
  contexts: FlowContext[];
  isAwaited: boolean;
  resolution: Resolution;
  isBackEdge: boolean;
}

export interface Truncation {
  nodeId: string;
  hiddenCount: number;
}

export interface GraphData {
  nodes: CodeNode[];
  edges: CallEdge[];
  cycles: string[][];
  truncated?: Truncation[];
}

/** A file the engine could not analyze. */
export interface SkippedFile {
  filePath: string;
  reason: string;
}

/** The project an analysis job opened (`analysis://snapshot`). */
export interface ProjectSummary {
  rootPath: string;
  fileCount: number;
  skipped: SkippedFile[];
  entryPoints: CodeNode[];
  nodeCount: number;
  edgeCount: number;
  /** Edges matched by name rather than confirmed by a language server. */
  heuristicEdgeCount: number;
  /** Whether its language servers may run its code (build scripts, proc macros). */
  trusted: boolean;
}

/** Why a language's calls stayed matched by name. */
export type FallbackReason = "missing" | "crashed" | "timedOut" | "failed";

/** How a language's server did (`analysis://resolver-status`). */
export interface LanguageStatus {
  language: Language;
  server: string;
  /** Call sites it answered, of `total`. */
  answered: number;
  total: number;
  fallback?: { reason: FallbackReason; message: string };
}

/** A language server and whether it is installed (`list_language_servers`). */
export interface ServerInfo {
  language: Language;
  name: string;
  /** The executable, when installed. */
  path?: string;
  /** Why the app cannot install it, when it cannot (e.g. Node.js missing). */
  installBlocker?: string;
}

/** A step of a server install (`servers://install-progress`). */
export interface InstallProgress {
  language: Language;
  message: string;
  /** 0–1, when known. */
  fraction?: number;
}
