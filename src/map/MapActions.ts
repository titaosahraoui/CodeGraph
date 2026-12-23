import { createContext, useContext } from "react";

/** What the nodes on the canvas can ask the app to do. */
export interface MapActions {
  /** The ▸ or ▾ chevron: expand or collapse one node of the overview, or collapse one group of a workflow. */
  toggleExpand: (nodeId: string) => void;
  /** File view: fold or unfold a component's or hook's Hooks & state strip. */
  toggleHooks: (nodeId: string) => void;
  /** File view: hide or show the Internal nodes no visible edge touches. */
  toggleInternal: () => void;
}

export const MapActionsContext = createContext<MapActions>({
  toggleExpand: () => {},
  toggleHooks: () => {},
  toggleInternal: () => {},
});

export const useMapActions = (): MapActions => useContext(MapActionsContext);
