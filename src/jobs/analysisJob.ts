// Tracks the one analysis job the UI runs at a time, from the `analysis://*`
// events (src-tauri/src/commands.rs, `JobEvent`).

import type { CallEdge, CodeNode, LanguageStatus, ProjectSummary } from "../types/graph";
import type { ImportEdge } from "../types/structure";

export type Phase = "walking" | "parsing" | "indexing" | "resolving" | "done";

/** What a job does: open a project, or re-analyze the open one. */
export type JobKind = "open" | "reanalyze";

export type JobEvent =
  | { type: "progress"; jobId: number; phase: Phase; done: number; total: number }
  | { type: "snapshot"; jobId: number; revision: number; project: ProjectSummary }
  /** After the snapshot: edges a language server confirmed, found or disproved, with the new counts. */
  | {
      type: "edgesResolved";
      jobId: number;
      revision: number;
      upgraded: CallEdge[];
      added: CallEdge[];
      removed: string[];
      edgeCount: number;
      heuristicEdgeCount: number;
    }
  /** After a language pass: atomic archetype/confidence and implicit `isTypeOnly` import-edge upgrades. */
  | {
      type: "metadataUpgraded";
      jobId: number;
      revision: number;
      nodes: CodeNode[];
      importEdges: ImportEdge[];
    }
  /** After the snapshot: how each language's server did. */
  | { type: "resolverStatus"; jobId: number; revision: number; languages: LanguageStatus[] }
  | { type: "error"; jobId: number; message: string }
  | { type: "cancelled"; jobId: number };

export type JobResult =
  | { type: "snapshot"; project: ProjectSummary }
  | { type: "error"; message: string }
  | { type: "cancelled" };

export interface ActiveJob {
  kind: JobKind;
  /** `null` until `analyze_project` / `reanalyze` returns it. */
  jobId: number | null;
  phase: Phase | null;
  done: number;
  total: number;
  /** Events that arrived before the job id, any job's. */
  buffered: JobEvent[];
  /** How the job ended; `null` while it runs. */
  result: JobResult | null;
}

export type JobState = ActiveJob | null;

export const IDLE: JobState = null;

export type JobAction =
  | { type: "start"; kind: JobKind }
  | { type: "started"; jobId: number }
  | { type: "startFailed"; message: string }
  | { type: "event"; event: JobEvent }
  | { type: "dismiss" };

export function jobReducer(state: JobState, action: JobAction): JobState {
  switch (action.type) {
    case "start":
      return { kind: action.kind, jobId: null, phase: null, done: 0, total: 0, buffered: [], result: null };
    case "dismiss":
      return IDLE;
  }
  if (state === null || state.result !== null) return state;
  switch (action.type) {
    case "started": {
      const own = state.buffered.filter((e) => e.jobId === action.jobId);
      return own.reduce(applyEvent, { ...state, jobId: action.jobId, buffered: [] });
    }
    case "startFailed":
      return { ...state, result: { type: "error", message: action.message } };
    case "event":
      if (state.jobId === null) return { ...state, buffered: [...state.buffered, action.event] };
      return action.event.jobId === state.jobId ? applyEvent(state, action.event) : state;
  }
}

function applyEvent(job: ActiveJob, event: JobEvent): ActiveJob {
  if (job.result !== null) return job;
  switch (event.type) {
    case "progress":
      // Parsing reports come from parallel workers, so they can arrive out of order.
      if (event.phase === job.phase && event.done < job.done) return job;
      return { ...job, phase: event.phase, done: event.done, total: event.total };
    case "edgesResolved":
    case "metadataUpgraded":
    case "resolverStatus":
      // The language-server stage after the snapshot: see serverResolution.ts.
      return job;
    case "snapshot":
      return { ...job, result: { type: "snapshot", project: event.project } };
    case "error":
      return { ...job, result: { type: "error", message: event.message } };
    case "cancelled":
      return { ...job, result: { type: "cancelled" } };
  }
}

/** Where each phase starts and ends in the whole job: parsing is most of the work. */
const PHASE_SPAN: Record<Phase, [number, number]> = {
  walking: [0, 0.05],
  parsing: [0.05, 0.85],
  indexing: [0.85, 0.9],
  resolving: [0.9, 1],
  done: [1, 1],
};

/** The progress bar: how far along the job is (0–1) and what it is doing. */
export function jobProgress(job: ActiveJob | null): { fraction: number; label: string } {
  if (job === null || job.phase === null) return { fraction: 0, label: "Starting…" };
  const [start, end] = PHASE_SPAN[job.phase];
  // Walking's total grows with what it finds, so it has no fraction of its own.
  const within = job.phase === "walking" ? 0 : job.total === 0 ? 1 : job.done / job.total;
  return { fraction: start + (end - start) * within, label: phaseLabel(job) };
}

function phaseLabel({ phase, done, total }: ActiveJob): string {
  switch (phase) {
    case "walking":
      return `Finding files… ${done}`;
    case "parsing":
      return `Parsing ${done} / ${total} files`;
    case "indexing":
      return "Indexing symbols…";
    case "resolving":
      return "Resolving calls…";
    default:
      return "Done";
  }
}
