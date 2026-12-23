import { useEffect, useMemo, useState } from "react";
import { displayLabel } from "../details/displayLabel";
import type { NeighbourCall, NodeDetails } from "../details/nodeDetails";
import { formatScopedPath, shortestUniqueSuffixes } from "../details/pathSuffix";
import { signatureOf } from "../details/signature";
import { MiniSymbolRow } from "./MiniSymbolRow";

interface Props {
  details: NodeDetails;
  onSelect: (nodeId: string) => void;
  onClose: () => void;
  readSnippet: (filePath: string, lineRange: [number, number]) => Promise<string>;
  /** Left out where there is no editor to open. */
  openInEditor?: (filePath: string, line: number) => Promise<void>;
  /** Open this function's workflow ("Trace from here"). */
  onTrace?: (nodeId: string) => void;
  /** Show call step order numbers (Workflow view only per ADR 0005). */
  showOrder?: boolean;
}

type Snippet = { status: "loading" } | { status: "ready"; text: string } | { status: "error"; message: string };

/** Something the panel learned about one node; stale once another node is shown. */
interface ForNode<T> {
  nodeId: string;
  value: T;
}

/** Signature, location, source and callers/callees of the node clicked on the canvas. */
export function DetailsPanel({
  details,
  onSelect,
  onClose,
  readSnippet,
  openInEditor,
  onTrace,
  showOrder = false,
}: Props) {
  const { node, incoming, outgoing } = details;
  const [loaded, setLoaded] = useState<ForNode<Snippet> | null>(null);
  const [editorFailure, setEditorFailure] = useState<ForNode<string> | null>(null);
  const [startLine, endLine] = node.lineRange;
  // Answers about a previously shown node never show here.
  const snippet: Snippet = loaded?.nodeId === node.id ? loaded.value : { status: "loading" };
  const editorError = editorFailure?.nodeId === node.id ? editorFailure.value : null;

  // Read on demand, per node; a late answer for a previous node is dropped.
  useEffect(() => {
    let cancelled = false;
    const nodeId = node.id;
    readSnippet(node.filePath, [startLine, endLine]).then(
      (text) => !cancelled && setLoaded({ nodeId, value: { status: "ready", text } }),
      (e) => !cancelled && setLoaded({ nodeId, value: { status: "error", message: String(e) } }),
    );
    return () => {
      cancelled = true;
    };
  }, [node.id, node.filePath, startLine, endLine, readSnippet]);

  function openEditor() {
    const nodeId = node.id;
    setEditorFailure(null);
    openInEditor?.(node.filePath, startLine).catch((e) => setEditorFailure({ nodeId, value: String(e) }));
  }

  const label = displayLabel(node);
  const suffixMap = useMemo(
    () =>
      shortestUniqueSuffixes([
        node.filePath,
        ...incoming.map((c) => c.node.filePath),
        ...outgoing.map((c) => c.node.filePath),
      ]),
    [node.filePath, incoming, outgoing],
  );

  return (
    <aside className="details-panel" aria-label="Node details">
      <header className="details-header">
        <div className="details-title">
          <span className="details-kind">{node.archetype ?? node.kind}</span>
          <span className="details-label">{label}</span>
        </div>
        <button type="button" className="details-close" onClick={onClose} aria-label="Close details">
          ×
        </button>
      </header>

      <code className="details-signature">
        {snippet.status === "ready" ? signatureOf(snippet.text) : label}
      </code>
      <div className="details-location">
        <span title={node.id}>
          {node.filePath}:{startLine}
        </span>
        {openInEditor && (
          <button type="button" className="toolbar-button" onClick={openEditor}>
            Open in VS Code
          </button>
        )}
      </div>
      {editorError && <div className="details-error">{editorError}</div>}
      {onTrace && (node.kind === "function" || node.kind === "method") && (
        <div className="map-details-actions">
          <button type="button" className="toolbar-button" onClick={() => onTrace(node.id)}>
            Trace from here
          </button>
        </div>
      )}

      <h2>Source</h2>
      {snippet.status === "loading" && <div className="details-muted">Reading…</div>}
      {snippet.status === "error" && <div className="details-error">{snippet.message}</div>}
      {snippet.status === "ready" && <SourceView text={snippet.text} firstLine={startLine} />}

      <CallList
        title="Called by"
        calls={incoming}
        suffixMap={suffixMap}
        showOrder={showOrder}
        empty="No callers in this view."
        onSelect={onSelect}
      />
      <CallList
        title="Calls"
        calls={outgoing}
        suffixMap={suffixMap}
        showOrder={showOrder}
        empty="No calls in this view."
        onSelect={onSelect}
      />
    </aside>
  );
}

function SourceView({ text, firstLine }: { text: string; firstLine: number }) {
  return (
    <pre className="details-source">
      {text.split("\n").map((line, i) => (
        <div key={i} className="source-line">
          <span className="source-line-number">{firstLine + i}</span>
          {line || " "}
        </div>
      ))}
    </pre>
  );
}

function CallList({
  title,
  calls,
  suffixMap,
  showOrder,
  empty,
  onSelect,
}: {
  title: string;
  calls: NeighbourCall[];
  suffixMap: ReadonlyMap<string, string>;
  showOrder: boolean;
  empty: string;
  onSelect: (nodeId: string) => void;
}) {
  return (
    <>
      <h2>
        {title} <span className="details-count">{calls.length}</span>
      </h2>
      {calls.length === 0 ? (
        <div className="details-muted">{empty}</div>
      ) : (
        <ul className="entry-list">
          {calls.map(({ node, orders }) => (
            <li key={node.id}>
              <MiniSymbolRow
                label={displayLabel(node)}
                kind={node.kind}
                archetype={node.archetype}
                archetypeConfidence={node.archetypeConfidence}
                isEntry={Boolean(node.entryKind)}
                isAmbient={node.isAmbient}
                leading={showOrder ? orders.join(", ") : undefined}
                detail={formatScopedPath(node.filePath, suffixMap, node.lineRange[0])}
                title={`${node.filePath}:${node.lineRange[0]}\n${node.id}`}
                onClick={() => onSelect(node.id)}
              />
            </li>
          ))}
        </ul>
      )}
    </>
  );
}
