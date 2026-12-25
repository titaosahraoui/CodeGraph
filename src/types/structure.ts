// Mirrors the engine's structural views (crates/maintrail-core/src/structure).

import type {
  Archetype,
  ArchetypeConfidence,
  CallEdge,
  CodeNode,
  Directive,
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
  /** Stubs: files hidden while "Types" is off, without the types files only type-only imports lead to. */
  fileCountTypesOff?: number;
  /** Shows a ▸ chevron. */
  expandable: boolean;
  /** An expanded folder (drawn as a group) or file. */
  expanded: boolean;
  /** The expanded folder this node sits in. */
  parentId?: string;
  /** Beyond the folder in focus (folder view). */
  outside: boolean;
  /** Only type-only imports bring it into the view: hidden while "Types" is off. */
  typeOnly: boolean;
  /** A member of the folder in focus no entry reaches; never an ambient or test file. */
  unreached: boolean;
  /** Files: the `"use client"` / `"use server"` the file opens with. */
  directive?: Directive;
  /** One line on what is inside. */
  summary?: string;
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
  /** Symbols of other files this file uses. */
  outgoing: CodeNode[];
  /** Symbols of other files that use this file. */
  incoming: CodeNode[];
  edges: CallEdge[];
  /** The file is nothing but re-exports, whatever its role: a root `index.ts` is an entry. */
  isBarrel: boolean;
  /** What the file re-exports from other modules, import-then-export included. */
  reExports: ReExportEntry[];
  /** Ids of the wiring values: `value` nodes holding a server, a router or a wrapped symbol, not data. */
  wiringValues: string[];
}

/** An export that comes from another module. */
export type ReExportEntry = ExportEntry & { fromPath: string };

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
  /** Re-exports: defining symbol ID when the chain reaches a project declaration. */
  targetNodeId?: string;
  /** Re-exports: defining file path, or last project file reached if unresolved. */
  targetPath?: string;
  /** Re-exports: files walked from the re-exporting file to `targetPath`. */
  chain?: string[];
  /** Re-exports: true when the chain entered a project file but stopped before a declaration. */
  chainUnresolved?: boolean;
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
  /** The `"use client"` / `"use server"` a source file opens with. */
  directive?: Directive;
}
