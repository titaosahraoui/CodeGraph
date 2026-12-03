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
}
