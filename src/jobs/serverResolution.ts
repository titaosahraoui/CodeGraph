// Follows a job's language-server stage: after its snapshot opened the
// project with heuristic edges, servers index the project and resolve
// calls, and edges upgrade as their answers arrive (src-tauri/src/commands.rs,
// `Job::resolve_with_servers`).

import type { CodeNode, LanguageStatus } from "../types/graph";
import type { JobEvent } from "./analysisJob";

export interface ServerResolution {
  jobId: number;
  /** `null` until the first report. */
  phase: "indexing" | "resolving" | null;
  done: number;
  total: number;
  /** How many edge/metadata batches arrived: each one means the open view should refresh. */
  revision: number;
  /** Highest backend monotonic `revision` observed for this job (drops stale deltas). */
  serverRevision: number;
  metadata: ReadonlyMap<string, CodeNode>;
  signatures: Record<string, string>;
  importRevision: number;
  edgeRevision: number;
  /** The project's edge counts after the latest batch, if any. */
  edgeCount: number | null;
  heuristicEdgeCount: number | null;
  /** Languages whose calls stayed matched by name, and why. */
  fallbacks: LanguageStatus[];
  finished: boolean;
}

export type ResolutionState = ServerResolution | null;

export function fallbackMessage({ fallback, answered, total }: LanguageStatus): string {
  if (!fallback) return "";
  if (fallback.reason === "untrusted") {
    return "This project is untrusted. Static analysis is available. " + fallback.message;
  }
  if (fallback.reason === "crashed" || fallback.reason === "timedOut") {
    return `${fallback.message} (${answered}/${total} calls answered). Verified answers are retained. Remaining calls use name matching.`;
  }
  return `${fallback.message}. Calls use name matching.`;
}

export type ResolutionAction =
  | { type: "event"; event: JobEvent }
  | { type: "reset" }
  | { type: "hover"; jobId: number; revision: number; signatures: Record<string, string> };

export function resolutionReducer(state: ResolutionState, action: ResolutionAction): ResolutionState {
  if (action.type === "reset") return null;
  if (action.type === "hover") {
    if (!state || action.jobId !== state.jobId || action.revision !== state.serverRevision) return state;
    return { ...state, signatures: { ...state.signatures, ...action.signatures } };
  }
  const event = action.event;
  // Only one job runs at a time and only a successful one sends a snapshot.
  if (event.type === "snapshot") {
    if (state && event.revision <= state.serverRevision) return state;
    return {
      metadata: new Map(),
      signatures: {},
      importRevision: 0,
      edgeRevision: 0,
      jobId: event.jobId,
      phase: null,
      done: 0,
      total: 0,
      revision: 0,
      serverRevision: event.revision,
      edgeCount: null,
      heuristicEdgeCount: null,
      fallbacks: [],
      finished: false,
    };
  }
  if (state === null || event.jobId !== state.jobId) return state;
  switch (event.type) {
    case "progress":
      if (event.phase === "done") return { ...state, finished: true };
      if (event.phase !== "indexing" && event.phase !== "resolving") return state;
      return { ...state, phase: event.phase, done: event.done, total: event.total };
    case "edgesResolved":
      if (event.revision <= state.serverRevision) return state;
      return {
        ...state,
        revision: state.revision + 1,
        serverRevision: event.revision,
        edgeCount: event.edgeCount,
        edgeRevision: event.revision,
        heuristicEdgeCount: event.heuristicEdgeCount,
      };
    case "metadataUpgraded": {
      if (event.revision <= state.serverRevision) return state;
      const metadata = new Map(state.metadata);
      for (const node of event.nodes) metadata.set(node.id, node);
      return {
        ...state,
        metadata,
        // Map edges aggregate imports across files. Recompute those maps in the engine.
        importRevision: event.importEdges.length ? event.revision : state.importRevision,
        revision: state.revision + 1,
        serverRevision: event.revision,
      };
    }
    case "resolverStatus":
      if (event.revision <= state.serverRevision) return state;
      return {
        ...state,
        serverRevision: event.revision,
        fallbacks: event.languages.filter((l) => l.fallback !== undefined),
      };
    default:
      return state;
  }
}

/** Indexing is the first stretch of the bar, resolving the rest. */
const INDEXING_SHARE = 0.3;

/** The progress bar while servers work: how far along (0–1) and what they do. */
export function resolutionProgress(r: ServerResolution | null): { fraction: number; label: string } {
  if (r === null || r.phase === null) return { fraction: 0, label: "Starting language servers…" };
  const within = r.total === 0 ? 1 : r.done / r.total;
  if (r.phase === "indexing") {
    return { fraction: INDEXING_SHARE * within, label: `Language server indexing… ${Math.round(within * 100)}%` };
  }
  return {
    fraction: INDEXING_SHARE + (1 - INDEXING_SHARE) * within,
    label: `Resolving calls ${r.done} / ${r.total}`,
  };
}
