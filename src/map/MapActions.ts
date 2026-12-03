import { createContext, useContext } from "react";

/** What the file and folder nodes on the canvas can ask the app to do. */
export interface MapActions {
  /** The ▸ chevron: expand or collapse one node of the overview. */
  toggleExpand: (nodeId: string) => void;
}

export const MapActionsContext = createContext<MapActions>({ toggleExpand: () => {} });

export const useMapActions = (): MapActions => useContext(MapActionsContext);
