import { useEffect, useMemo, useState } from "react";
import { qualifiedLabel } from "../details/displayLabel";
import type { NeighbourCall, NodeDetails } from "../details/nodeDetails";
import { formatScopedPath, shortestUniqueSuffixes } from "../details/pathSuffix";
import { signatureOf } from "../details/signature";
import { inferredReturn } from "../jobs/hover";
import { isTraceableRoot, type CodeNode } from "../types/graph";
import { MiniSymbolRow } from "./MiniSymbolRow";

interface Props {
  inferred?: string;
  details: NodeDetails;
  onSelect: (nodeId: string, node?: CodeNode) => void;
  onClose: () => void;
  readSnippet: (filePath: string, lineRange: [number, number]) => Promise<string>;
  /** Left out where there is no editor to open. */
  openInEditor?: (filePath: string, line: number) => Promise<void>;
  /** Open this symbol's workflow ("Trace from here"). */
  onTrace?: (nodeId: string) => void;
  /** Open the file view of the symbol's file; left out where it is open already. */
  onOpenFile?: (filePath: string) => void;
  /** True when the selected symbol is absent from the current view (spec §8.3). */
  notShownInView?: boolean;
  /** Other symbols in the same file sharing this symbol's name (spec §8.3, non-Workflow only). */
  sameName?: { name: string; others: CodeNode[] };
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
  notShownInView = false,
  sameName,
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

  const callers = incoming.filter(c => c.edgeKind !== "typeRef");
  const callees = outgoing.filter(c => c.edgeKind !== "typeRef");
  const referencedBy = incoming.filter(c => c.edgeKind === "typeRef");
  const references = outgoing.filter(c => c.edgeKind === "typeRef");
  const otherCallers = callers.filter(c => c.outsideTrace);
  const otherCallees = callees.filter(c => c.outsideTrace);
  const rowProps = { suffixMap, onSelect };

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
          onClick={() => onSelect(row.id, row)}
        />
      ))}
      {node.rust?.fields.map((field, i) => <div key={i}><code>{field}</code></div>)}
      {node.summary && <p>{node.summary}</p>}
      {notShownInView && (
        <div className="details-notice" role="status">
          <span>Not shown in this view</span>
          {onOpenFile && (
            <button type="button" className="toolbar-button" onClick={() => onOpenFile(node.filePath)}>
              Open file view
            </button>
          )}
        </div>
      )}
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
      {(canTrace || (onOpenFile && !notShownInView)) && (
        <div className="map-details-actions">
          {canTrace && (
            <button type="button" className="toolbar-button" onClick={() => onTrace(node.id)}>
              Trace from here
            </button>
          )}
          {onOpenFile && !notShownInView && (
            <button type="button" className="toolbar-button" onClick={() => onOpenFile(node.filePath)}>
              Open file view
            </button>
          )}
        </div>
      )}

      {!canTrace && details.methods && details.methods.length > 0 && (
        <>
          <h2>
            Methods <span className="details-count">{details.methods.length}</span>
          </h2>
          <ul className="entry-list">
            {details.methods.map((method) => (
              <li key={method.id} className="sidebar-symbol-item">
                <MiniSymbolRow
                  label={qualifiedLabel(method)}
                  kind={method.kind}
                  archetype={method.archetype}
                  archetypeConfidence={method.archetypeConfidence}
                  isAmbient={method.isAmbient}
                  detail={formatScopedPath(method.filePath, suffixMap, method.lineRange[0])}
                  title={`${method.filePath}:${method.lineRange[0]}\n${qualifiedLabel(method)}`}
                  onClick={() => onSelect(method.id, method)}
                />
                {onTrace && isTraceableRoot(method) && (
                  <button
                    type="button"
                    className="row-trace-button"
                    onClick={() => onTrace(method.id)}
                  >
                    Trace
                  </button>
                )}
              </li>
            ))}
          </ul>
        </>
      )}

      {sameName && sameName.others.length > 0 && (
        <>
          <h2>
            Also named {sameName.name} <span className="details-count">{sameName.others.length}</span>
          </h2>
          <ul className="entry-list">
            {sameName.others.map((other) => (
              <li key={other.id}>
                <MiniSymbolRow
                  label={qualifiedLabel(other)}
                  kind={other.kind}
                  archetype={other.archetype}
                  archetypeConfidence={other.archetypeConfidence}
                  chips={other.rust?.cfg}
                  detail={formatScopedPath(other.filePath, suffixMap, other.lineRange[0])}
                  title={`${other.filePath}:${other.lineRange[0]}\n${qualifiedLabel(other)}`}
                  onClick={() => onSelect(other.id, other)}
                />
              </li>
            ))}
          </ul>
        </>
      )}

      <h2>Source</h2>
      {snippet.status === "loading" && <div className="details-muted">Reading…</div>}
      {snippet.status === "error" && <div className="details-error">{snippet.message}</div>}
      {snippet.status === "ready" && <SourceView text={snippet.text} firstLine={startLine} />}

      <CallHeading title="Called by" calls={callers} countTests />
      {!callers.length && (
        <div className="details-muted">
          {hasUntrackedUses(node)
            ? "Uses of constants and unit variants are not tracked"
            : "No callers found"}
        </div>
      )}
      <CallRows {...rowProps} calls={callers.filter(c => !c.outsideTrace)} numbered={showOrder} />
      <CallHeading title="Calls" calls={callees} />
      {!callees.length && <div className="details-muted">No calls found</div>}
      <CallRows {...rowProps} calls={callees.filter(c => !c.outsideTrace)} numbered={showOrder} />

      {(otherCallers.length > 0 || otherCallees.length > 0) && (
        <>
          <h2>Not in this trace</h2>
          {otherCallers.length > 0 && <h3>Called by</h3>}
          <CallRows {...rowProps} calls={otherCallers} />
          {otherCallees.length > 0 && <h3>Calls</h3>}
          <CallRows {...rowProps} calls={otherCallees} />
        </>
      )}
      {referencedBy.length > 0 && <CallHeading title="Type references to this symbol" calls={referencedBy} />}
      <CallRows {...rowProps} calls={referencedBy} />
      {references.length > 0 && <CallHeading title="Types referenced" calls={references} />}
      <CallRows {...rowProps} calls={references} />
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

function hasUntrackedUses(node: CodeNode): boolean {
  if (node.rust?.row === "variant") return node.rust.fields.length === 0;
  return (
    node.kind === "value" &&
    !node.archetype &&
    !node.python?.isProperty &&
    (node.language === "rust" || !node.hasOutgoingTraversableEdge)
  );
}

/** How often a neighbour is linked, and what for: `×2`, `onBlur, onClick`. */
function siteCues(count: number, details: string[]): string[] {
  const named = details.slice(0, 2).join(", ");
  const more = details.length > 2 ? ` +${details.length - 2}` : "";
  return [count > 1 && `×${count}`, named + more].filter((cue): cue is string => Boolean(cue));
}

function CallHeading({ title, calls, countTests }: {
  title: string;
  calls: NeighbourCall[];
  countTests?: boolean;
}) {
  const guesses = calls.filter(c => c.guessed).length;
  const candidates = calls.filter(c => c.candidate).length;
  const tests = countTests ? new Set(calls
    .filter(c => c.node.entryKind === "test" || c.node.archetype === "test")
    .map(c => c.node.id)).size : 0;
  const breakdown = [
    guesses && `${guesses} ${guesses === 1 ? "guess" : "guesses"}`,
    candidates && `${candidates} possible`,
    tests && `${tests} test caller${tests === 1 ? "" : "s"}`,
  ].filter(Boolean).join(" · ");

  return (
    <>
      <h2>
        {title} <span className="details-count">{calls.length}</span>
      </h2>
      {breakdown && <div className="details-muted">{breakdown}</div>}
    </>
  );
}

function CallRows({ calls, suffixMap, numbered, onSelect }: {
  calls: NeighbourCall[];
  suffixMap: ReadonlyMap<string, string>;
  numbered?: boolean;
  onSelect: (nodeId: string, node?: CodeNode) => void;
}) {
  if (!calls.length) return null;
  return (
    <ul className="entry-list">
      {calls.map(({ node, edgeKind, orders, details, guessed, candidate }) => (
        <li key={`${node.id}#${edgeKind}`}>
          <MiniSymbolRow
            label={qualifiedLabel(node)}
            kind={node.kind}
            archetype={node.archetype}
            archetypeConfidence={node.archetypeConfidence}
            isEntry={Boolean(node.entryKind)}
            isAmbient={node.isAmbient}
            leading={numbered ? orders.join(", ") : undefined}
            edgeKind={edgeKind}
            chips={[
              ...(numbered ? [] : siteCues(orders.length, details)),
              ...(guessed ? ["?"] : []),
              ...(candidate ? ["possible"] : []),
            ]}
            detail={formatScopedPath(node.filePath, suffixMap, node.lineRange[0])}
            title={[`${node.filePath}:${node.lineRange[0]}`, node.rust ? qualifiedLabel(node) : node.id, details.join(", ")].filter(Boolean).join("\n")}
            onClick={() => onSelect(node.id, node)}
          />
        </li>
      ))}
    </ul>
  );
}
