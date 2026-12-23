import {
  Background,
  Controls,
  Panel,
  ReactFlow,
  ReactFlowProvider,
  useReactFlow,
  useViewportStore,
  type OnNodesChange,
} from "@xyflow/react";
import { useCallback, useEffect, useMemo, useState, useSyncExternalStore } from "react";
import { BackEdge, SemanticEdge } from "../../../src/components/BackEdge";
import { DetailsPanel } from "../../../src/components/DetailsPanel";
import { EdgeMarkerDefs } from "../../../src/components/EdgeMarkerDefs";
import { FlowNode } from "../../../src/components/FlowNode";
import { LegendPopover } from "../../../src/components/LegendPopover";
import { qualifiedLabel } from "../../../src/details/displayLabel";
import { nodeDetails } from "../../../src/details/nodeDetails";
import type { DemoData } from "./workflows";
import type { WorkflowNode } from "../../../src/layout/viewModel";

const START = "src/main.rs::main";

const nodeTypes = { code: FlowNode };
const edgeTypes = { default: SemanticEdge, back: BackEdge };

function useMedia(query: string): boolean {
  return useSyncExternalStore(
    (onChange) => {
      const media = window.matchMedia(query);
      media.addEventListener("change", onChange);
      return () => media.removeEventListener("change", onChange);
    },
    () => window.matchMedia(query).matches,
  );
}

/** Fits the graph again for another workflow, or when its width changes, as when the panel opens. */
function FitView({ rootId }: { rootId: string }) {
  const { fitView } = useReactFlow();
  const width = useViewportStore((s) => s.width);
  const still = useMedia("(prefers-reduced-motion: reduce)");
  useEffect(() => {
    const frame = requestAnimationFrame(() => void fitView({ duration: still ? 0 : 250, maxZoom: 1 }));
    return () => cancelAnimationFrame(frame);
  }, [rootId, width, still, fitView]);
  return null;
}

/** The app's Workflow view over recorded results. */
export default function Demo({ workflows, snippets }: DemoData) {
  const theme = useMedia("(prefers-color-scheme: light)") ? "light" : "dark";
  // Workflows opened so far; the last one is shown.
  const [trail, setTrail] = useState([START]);
  const [selectedId, setSelectedId] = useState<string | null>(null);

  const rootId = trail[trail.length - 1];
  const { graph, nodes, edges } = workflows[rootId];
  const root = graph.nodes.find((n) => n.id === rootId);
  const details = selectedId ? nodeDetails(graph, selectedId) : undefined;

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  const shownNodes = useMemo(() => nodes.map((n) => ({ ...n, selected: n.id === selectedId })), [nodes, selectedId]);

  // Clicking a node and pressing Enter on it both arrive here.
  const onNodesChange = useCallback<OnNodesChange<WorkflowNode>>((changes) => {
    for (const change of changes) if (change.type === "select" && change.selected) setSelectedId(change.id);
  }, []);

  const readSnippet = useCallback(
    (filePath: string, [start, end]: [number, number]) => {
      const node = graph.nodes.find(
        (n) => n.filePath === filePath && n.lineRange[0] === start && n.lineRange[1] === end,
      );
      return Promise.resolve(node ? snippets[node.id] : "");
    },
    [graph, snippets],
  );

  function trace(nodeId: string) {
    if (nodeId === rootId) return;
    setTrail([...trail, nodeId]);
    setSelectedId(null);
  }

  function back() {
    setTrail(trail.slice(0, -1));
    setSelectedId(null);
  }

  return (
    <div className="demo">
      <div className="demo-main">
        <div className="demo-bar">
          <button type="button" className="toolbar-button" onClick={back} disabled={trail.length === 1}>
            <span className="codicon codicon-arrow-left" aria-hidden="true" /> Back
          </button>
          <span className="demo-crumb" aria-live="polite">
            rust_project <span aria-hidden="true">›</span> {root?.filePath} <span aria-hidden="true">›</span>{" "}
            <strong>trace: {root && qualifiedLabel(root)}</strong>
          </span>
        </div>
        <div className="demo-canvas">
          <ReactFlowProvider>
            <ReactFlow
              nodes={shownNodes}
              edges={edges}
              nodeTypes={nodeTypes}
              edgeTypes={edgeTypes}
              forceColorMode={theme}
              onNodesChange={onNodesChange}
              onPaneClick={() => setSelectedId(null)}
              nodesConnectable={false}
              nodesDraggable={false}
              edgesFocusable={false}
              deleteKeyCode={null}
              minZoom={0.3}
              maxZoom={2}
              // The wheel belongs to the page: zoom with the buttons, a pinch or Ctrl and the wheel.
              zoomOnScroll={false}
              zoomOnDoubleClick={false}
              preventScrolling={false}
            >
              <EdgeMarkerDefs />
              <FitView rootId={rootId} />
              <Background />
              <Controls showInteractive={false} fitViewOptions={{ maxZoom: 1 }} />
              <Panel position="bottom-left" className="legend-panel">
                <LegendPopover variant="behavioural" />
              </Panel>
            </ReactFlow>
          </ReactFlowProvider>
        </div>
      </div>
      {details && (
        <DetailsPanel
          details={details}
          onSelect={setSelectedId}
          onClose={() => setSelectedId(null)}
          readSnippet={readSnippet}
          onTrace={details.node.id === rootId ? undefined : trace}
          showOrder
        />
      )}
    </div>
  );
}
