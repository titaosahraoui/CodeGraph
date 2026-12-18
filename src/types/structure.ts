// Mirrors the engine's structural views (crates/codegraph-core/src/structure).

import type {
  Archetype,
  ArchetypeConfidence,
  CallEdge,
  CodeNode,
  ImportMode,
  NodeKind,
} from "./graph";

export type { ImportMode };

export type Role =
  | "entry"
  | "middleware"
  | "router"
  | "controller"
  | "registry"
  | "service"
  | "repository"
  | "model"
  | "util"
  | "page"
  | "layout"
  | "component"
  | "hook"
  | "store"
  | "api"
  | "schema"
  | "config"
  | "types"
  | "barrel"
  | "other"
  | "mixed";

export type MapNodeKind = "file" | "folder" | "more";

/** A file or folder in the overview or a folder view; ids are `file:<path>`, `dir:<path>`, `more:<path>`. */
export interface MapNode {
  id: string;
  kind: MapNodeKind;
  label: string;
  path: string;
  role: Role;
  /** Left-to-right layer of the role; absent for other and mixed. */
  column?: number;
  /** Folders: source files inside. Stubs: files hidden. */
  fileCount: number;
  /** Shows a ▸ chevron. */
  expandable: boolean;
  /** An expanded folder (drawn as a group) or file. */
  expanded: boolean;
  /** The expanded folder this node sits in. */
  parentId?: string;
  /** Beyond the folder in focus (folder view). */
  outside: boolean;
}

export interface ImportEdge {
  source: string;
  target: string;
  names: string[];
  mode: ImportMode;
  isTypeOnly: boolean;
}

export interface MapEdge {
  id: string;
  source: string;
  target: string;
  /** The imported names: shown on hover. */
  names: string[];
  /** Loading mode: static, lazy, or mixed when both occur. */
  mode: ImportMode;
  /** True when this edge represents type-only imports. */
  isTypeOnly: boolean;
}

export interface MapView {
  nodes: MapNode[];
  edges: MapEdge[];
}

export interface FileView {
  filePath: string;
  role?: Role;
  /** Defined in the file. */
  nodes: CodeNode[];
  /** Functions of other files this file calls or renders. */
  outgoing: CodeNode[];
  /** Functions of other files that use this file. */
  incoming: CodeNode[];
  edges: CallEdge[];
}

export interface ExportEntry {
  nodeId?: string;
  label: string;
  kind: NodeKind;
  archetype?: Archetype;
  archetypeConfidence?: ArchetypeConfidence;
  isDefault: boolean;
  isTypeOnly: boolean;
  isAmbient: boolean;
  fromPath?: string;
  originalName?: string;
  line?: number;
}

export interface FileDetails {
  path: string;
  role: Role;
  exports: ExportEntry[];
  valueImportCount: number;
  typeImportCount: number;
  valueImporterCount: number;
  typeImporterCount: number;
  literalImporterCount?: number;
  reached: boolean;
}

export interface FolderDetails {
  path: string;
  fileCount: number;
  roles: [Role, number][];
  unreachedCount: number;
}

export interface TreeEntry {
  path: string;
  isDir: boolean;
  isSource: boolean;
  role?: Role;
  reached: boolean;
}
