// Mirrors the engine's structural views (crates/codegraph-core/src/structure).

import type { CallEdge, CodeNode } from "./graph";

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

export interface MapEdge {
  id: string;
  source: string;
  target: string;
  /** The imported names: shown on hover. */
  names: string[];
  /** Imported when the code runs: drawn dashed. */
  lazy: boolean;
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

export interface FileDetails {
  path: string;
  role: Role;
  exports: string[];
  importCount: number;
  importerCount: number;
  reached: boolean;
}

export interface FolderDetails {
  path: string;
  fileCount: number;
  roles: [Role, number][];
}

export interface TreeEntry {
  path: string;
  isDir: boolean;
  isSource: boolean;
  role?: Role;
  reached: boolean;
}
