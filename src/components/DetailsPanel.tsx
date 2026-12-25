import { useEffect, useMemo, useState } from "react";
import { qualifiedLabel } from "../details/displayLabel";
import type { NeighbourCall, NodeDetails } from "../details/nodeDetails";
import { formatScopedPath, shortestUniqueSuffixes } from "../details/pathSuffix";
import { signatureOf } from "../details/signature";
import { inferredReturn } from "../jobs/hover";
import { isTraceableRoot } from "../types/graph";
import { MiniSymbolRow } from "./MiniSymbolRow";

interface Props {
  inferred?: string;
  details: NodeDetails;
  onSelect: (nodeId: string) => void;
  onClose: () => void;
  readSnippet: (filePath: string, lineRange: [number, number]) => Promise<string>;
  /** Left out where there is no editor to open. */
  openInEditor?: (filePath: string, line: number) => Promise<void>;
  /** Open this symbol's workflow ("Trace from here"). */
  onTrace?: (nodeId: string) => void;
  /** Open the file view of the symbol's file; left out where it is open already. */
  onOpenFile?: (filePath: string) => void;
  /** Show step numbers (Workflow only, ADR 0009) instead of how often and what for. */
  showOrder?: boolean;
  /** The project's short paths; without them, those that tell the files in the panel apart. */
  pathSuffixes?: ReadonlyMap<string, string>;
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
  onOpenFile,
  showOrder = false,
  pathSuffixes,
  inferred,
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

  const label = qualifiedLabel(node);
  const suffix = inferredReturn(node, inferred);
  const suffixMap = useMemo(
    () =>
      pathSuffixes ??
      shortestUniqueSuffixes([
        node.filePath,
        ...incoming.map((c) => c.node.filePath),
        ...outgoing.map((c) => c.node.filePath),
      ]),
    [pathSuffixes, node.filePath, incoming, outgoing],
  );

  const canTrace = onTrace !== undefined && isTraceableRoot(node);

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
        {suffix && ` ${suffix}`}
      </code>
      {node.rust?.cfg.map((cfg) => <span className="node-chip" key={cfg}>{cfg}</span>)}
      {node.ownerStatus === "library" && <p>Library type</p>}
      {node.ownerStatus === "unresolved" && (
        <div>
          Owner unresolved
          {node.ownerCandidates?.map((candidate) => (
            <div key={candidate.id}>{candidate.filePath}:{candidate.line}</div>
          ))}
        </div>
      )}
      {details.rows?.map((row) => (
        <MiniSymbolRow
          key={row.id}
          label={row.label}
          kind={row.kind}
          chips={row.rust?.cfg}
          detail={`Line ${row.lineRange[0]}`}
          title={qualifiedLabel(row)}
          onClick={() => onSelect(row.id)}
        />
      ))}
      {node.rust?.fields.map((field, i) => <div key={i}><code>{field}</code></div>)}
      {node.summary && <p>{node.summary}</p>}
      <div className="details-location">
        <span title={node.rust ? label : node.id}>
          {node.filePath}:{startLine}
        </span>
        {openInEditor && (
          <button type="button" className="toolbar-button" onClick={openEditor}>
            Open in VS Code
          </button>
        )}
      </div>
      {editorError && <div className="details-error">{editorError}</div>}
      {(canTrace || onOpenFile) && (
        <div className="map-details-actions">
          {canTrace && (
            <button type="button" className="toolbar-button" onClick={() => onTrace(node.id)}>
              Trace from here
            </button>
          )}
          {onOpenFile && (
            <button type="button" className="toolbar-button" onClick={() => onOpenFile(node.filePath)}>
              Open file view
            </button>
          )}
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

/** How often a neighbour is linked, and what for: `×2`, `onBlur, onClick`. */
function siteCues(count: number, details: string[]): string[] {
  const named = details.slice(0, 2).join(", ");
  const more = details.length > 2 ? ` +${details.length - 2}` : "";
  return [count > 1 && `×${count}`, named + more].filter((cue): cue is string => Boolean(cue));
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
          {calls.map(({ node, edgeKind, orders, details }) => (
            <li key={`${node.id}#${edgeKind}`}>
              <MiniSymbolRow
                label={qualifiedLabel(node)}
                kind={node.kind}
                archetype={node.archetype}
                archetypeConfidence={node.archetypeConfidence}
                isEntry={Boolean(node.entryKind)}
                isAmbient={node.isAmbient}
                leading={showOrder ? orders.join(", ") : undefined}
                edgeKind={edgeKind}
                chips={showOrder ? undefined : siteCues(orders.length, details)}
                detail={formatScopedPath(node.filePath, suffixMap, node.lineRange[0])}
                title={[`${node.filePath}:${node.lineRange[0]}`, node.rust ? qualifiedLabel(node) : node.id, details.join(", ")].filter(Boolean).join("\n")}
                onClick={() => onSelect(node.id)}
              />
            </li>
          ))}
        </ul>
      )}
    </>
  );
}
