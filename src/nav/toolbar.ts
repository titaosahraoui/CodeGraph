// Which toolbar controls apply to a view (ADR 0009).

import type { View } from "./history";

/** Hops a workflow follows from its root until told otherwise. */
export const DEFAULT_DEPTH = 7;

export interface Toolbar {
  /** Depth, Unlimited and Group. */
  workflowControls: boolean;
  /** The "Types" toggle, which keeps its value while it is off limits. */
  types: boolean;
  typesTitle: string;
}

export function toolbarFor(kind: View["kind"]): Toolbar {
  switch (kind) {
    case "workflow":
      return {
        workflowControls: true,
        types: false,
        typesTitle: "Workflow traces runtime & wiring paths only (type references excluded)",
      };
    case "full":
      return { workflowControls: false, types: false, typesTitle: "The full graph always shows type references" };
    default:
      return { workflowControls: false, types: true, typesTitle: "Show or hide type references and type-only imports" };
  }
}
