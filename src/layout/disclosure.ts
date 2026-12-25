// What the user has folded and unfolded in file views, for this session only (ADR 0007).

/** Compartments whose unpromoted rows sit in the Static declarations rail. */
export type RailCompartment = "types" | "schemas" | "reExports";

/** Above this many unpromoted nodes, Internal opens collapsed. */
const INTERNAL_LIMIT = 8;
/** Above this many rows, a Hooks & state strip opens collapsed. */
const HOOKS_LIMIT = 6;
/** Pane width from which the rail docks beside the canvas. */
const RAIL_BREAKPOINT = 1100;

export interface FileDisclosure {
  /** Whether Internal shows its unpromoted nodes; connected ones always show. */
  internalOpen: boolean;
  /** Hooks & state strips by component or hook id. */
  hooksOpen: Readonly<Record<string, boolean>>;
  /** Rail compartments showing every row instead of the first few. */
  showAll: readonly RailCompartment[];
}

export interface Disclosure {
  /** The "Types" toggle: whether type references and type-only imports are drawn. */
  showTypes: boolean;
  /** Whether the rail is docked when the pane is wide enough. */
  railOpen: boolean;
  /** By path, for files opened this session. */
  files: Readonly<Record<string, FileDisclosure>>;
}

export type DisclosureAction =
  | { type: "toggleTypes" }
  | { type: "toggleRail" }
  | { type: "openRail" }
  /** A file view is shown: the thresholds decide whatever is still undecided about it. */
  | { type: "openFile"; path: string; internalCount: number; hookRows: Readonly<Record<string, number>> }
  | { type: "toggleInternal"; path: string }
  | { type: "openInternal"; path: string }
  | { type: "toggleHooks"; path: string; nodeId: string }
  | { type: "showAllRows"; path: string; compartment: RailCompartment }
  | { type: "newProject" };

export const INITIAL_DISCLOSURE: Disclosure = { showTypes: false, railOpen: true, files: {} };

const UNDECIDED: FileDisclosure = { internalOpen: true, hooksOpen: {}, showAll: [] };

export function fileDisclosure(state: Disclosure, path: string): FileDisclosure {
  return state.files[path] ?? UNDECIDED;
}

export function disclosureReducer(state: Disclosure, action: DisclosureAction): Disclosure {
  const change = (path: string, over: Partial<FileDisclosure>): Disclosure => ({
    ...state,
    files: { ...state.files, [path]: { ...fileDisclosure(state, path), ...over } },
  });
  switch (action.type) {
    case "toggleTypes":
      return { ...state, showTypes: !state.showTypes };
    case "toggleRail":
      return { ...state, railOpen: !state.railOpen };
    case "openRail":
      return state.railOpen ? state : { ...state, railOpen: true };
    case "openFile": {
      const { path, internalCount, hookRows } = action;
      const known = state.files[path];
      const byThreshold = Object.fromEntries(
        Object.entries(hookRows).map(([id, rows]) => [id, rows <= HOOKS_LIMIT]),
      );
      return change(path, {
        internalOpen: known?.internalOpen ?? internalCount <= INTERNAL_LIMIT,
        hooksOpen: { ...byThreshold, ...known?.hooksOpen },
      });
    }
    case "toggleInternal":
      return change(action.path, { internalOpen: !fileDisclosure(state, action.path).internalOpen });
    case "openInternal":
      return fileDisclosure(state, action.path).internalOpen ? state : change(action.path, { internalOpen: true });
    case "toggleHooks": {
      const { hooksOpen } = fileDisclosure(state, action.path);
      return change(action.path, {
        hooksOpen: { ...hooksOpen, [action.nodeId]: !(hooksOpen[action.nodeId] ?? true) },
      });
    }
    case "showAllRows": {
      const { showAll } = fileDisclosure(state, action.path);
      return showAll.includes(action.compartment)
        ? state
        : change(action.path, { showAll: [...showAll, action.compartment] });
    }
    case "newProject":
      return { ...state, files: {} };
  }
}

/**
 * Where the rail goes. `docked`: beside the canvas. `folded`: the user folded it to its chip, which docks
 * it again. `overlay`: the pane is too narrow, so its chip opens a drawer over the canvas.
 */
export type RailMode = "docked" | "folded" | "overlay";

export function railMode(paneWidth: number, railOpen: boolean): RailMode {
  if (paneWidth < RAIL_BREAKPOINT) return "overlay";
  return railOpen ? "docked" : "folded";
}
