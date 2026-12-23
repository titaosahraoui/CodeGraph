// The Demo's workflows, laid out while the site is built so visitors don't download the layout engine.

import type { Edge } from "@xyflow/react";
import { layoutLeftToRight } from "../../../src/layout/elkLayout";
import { toFlowElements, type WorkflowNode } from "../../../src/layout/viewModel";
import type { GraphData } from "../../../src/types/graph";
import recording from "./recording.json";

export interface DemoWorkflow {
  graph: GraphData;
  nodes: WorkflowNode[];
  edges: Edge[];
}

export interface DemoData {
  /** The workflow from each function and method, by its id. */
  workflows: Record<string, DemoWorkflow>;
  /** The source of each symbol, by its id. */
  snippets: Record<string, string>;
}

export async function demoData(): Promise<DemoData> {
  const { workflows, snippets } = recording as unknown as {
    workflows: Record<string, GraphData>;
    snippets: Record<string, string>;
  };
  const laidOut = await Promise.all(
    Object.entries(workflows).map(async ([rootId, graph]) => {
      const { nodes, edges } = toFlowElements(graph, rootId);
      return [rootId, { graph, nodes: await layoutLeftToRight(nodes, edges), edges }] as const;
    }),
  );
  return { workflows: Object.fromEntries(laidOut), snippets };
}
