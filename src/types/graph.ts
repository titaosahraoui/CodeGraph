// Mirrors the engine's data model (crates/maintrail-core/src/model.rs, docs/design.md §2).

export type NodeKind =
  | "function"
  | "method"
  | "class"
  | "struct"
  | "trait"
  | "interface"
  | "typeAlias"
  | "macro"
  | "enum"
  | "value"
  | "module"
  | "external";
export type Archetype =
  | "component"
  | "hook"
  | "effect"
  | "handler"
  | "route"
  | "middleware"
  | "context"
  | "schema"
  | "test";
/** Ordered monotonically: heuristic < syntax < lsp (ADR 0006). */
export type ArchetypeConfidence = "heuristic" | "syntax" | "lsp";
export type Directive = "client" | "server";
export type EdgeKind = "call" | "instantiate" | "render" | "dispatch" | "wire" | "typeRef";
export type ImportMode = "static" | "lazy" | "mixed";
export type FlowContext = "conditional" | "loop" | "callback";
export type Resolution = "lsp" | "syntax" | "heuristic";
export type EntryKind = "main" | "route" | "command" | "test" | "reactRoot" | "module";
export type Language = "rust" | "python" | "typescript";

export interface OwnerLabel {
  label: string;
  kind?: NodeKind;
}

export interface HookEntry {
  name: string;
  label: string;
  line: number;
  deps?: string;
}

export interface EventFact {
  prop: string;
  handler: string;
  line: number;
  inline: boolean;
}

export interface RustFacts {
  visibility: string | null;
  receiver: string | null;
  isUnsafe: boolean;
  isConst: boolean;
  abi: string | null;
  duplicateLabel?: boolean;
  cfg: string[];
  derives: string[];
  traitName: string | null;
  implType: string | null;
  row: "variant" | "associatedConstant" | null;
  fields: string[];
}

export interface CodeNode {
  rust?: RustFacts;
  ownerStatus?: "resolved" | "unresolved" | "library";
  ownerCandidates?: { id: string; filePath: string; line: number }[];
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
  displayLabel?: string;
  archetype?: Archetype;
  archetypeConfidence?: ArchetypeConfidence;
  isExported?: boolean;
  isDefaultExport?: boolean;
  isAsync?: boolean;
  directive?: Directive;
  isAmbient?: boolean;
  summary?: string;
  deprecated?: string;
  signature?: string;
  ownerLabel?: OwnerLabel;
  python?: {
    specialization?: "dataclass" | "enum" | "abc" | "protocol" | "typedDict" | "pydantic";
    binding?: "instance" | "class" | "static";
    accessor?: "get" | "set" | "delete";
    nonPublic: boolean;
    isGenerator: boolean;
    isAbstract: boolean;
    isFinal: boolean;
    isOverload: boolean;
    isProperty: boolean;
    decorators?: string[];
    rows?: { name: string; line: number; id?: string }[];
  };
  overloadCount?: number;
  hooks?: HookEntry[];
  returns?: string;
  events?: EventFact[];
  /** For `kind === "value"` nodes: whether at least one outgoing edge is Workflow-traversable. */
  hasOutgoingTraversableEdge?: boolean;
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
  isCandidate?: boolean;
  isBackEdge: boolean;
  detail?: string;
}

const EXCLUDED_ROOT_KINDS = new Set<NodeKind>([
  "typeAlias",
  "interface",
  "enum",
  "struct",
  "trait",
  "macro",
  "external",
]);
const INCLUDED_ROOT_KINDS = new Set<NodeKind>(["function", "method", "module"]);
const EXCLUDED_ROOT_ARCHETYPES = new Set<Archetype>(["context", "schema"]);
const INCLUDED_ROOT_ARCHETYPES = new Set<Archetype>([
  "component",
  "hook",
  "effect",
  "handler",
  "route",
  "middleware",
  "test",
]);

/** Shared Workflow root / `wire` target / search eligibility predicate (ADR 0009). */
export function isTraceableRoot(node: CodeNode): boolean {
  if (node.rust?.row || node.python?.isProperty) return false;
  if (EXCLUDED_ROOT_KINDS.has(node.kind)) return false;
  if (node.archetype && EXCLUDED_ROOT_ARCHETYPES.has(node.archetype)) return false;
  if (INCLUDED_ROOT_KINDS.has(node.kind)) return true;
  if (node.archetype && INCLUDED_ROOT_ARCHETYPES.has(node.archetype)) return true;
  return node.kind === "value" && node.hasOutgoingTraversableEdge === true;
}

/** Response payload for `get_hover_signatures` (ADR 0006). */
export interface HoverSignaturesResponse {
  revision: number;
  signatures: Record<string, string>;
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
export type FallbackReason = "missing" | "crashed" | "timedOut" | "failed" | "untrusted";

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
