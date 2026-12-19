import { describe, expect, it } from "vitest";
import type { ProjectSummary } from "../types/graph";
import { IDLE, jobProgress, jobReducer, type JobAction, type JobState, type Phase } from "./analysisJob";

const project: ProjectSummary = {
  rootPath: "/p",
  fileCount: 1,
  skipped: [],
  entryPoints: [],
  nodeCount: 2,
  edgeCount: 1,
  heuristicEdgeCount: 1,
  trusted: false,
};

function apply(actions: JobAction[], from: JobState = IDLE): JobState {
  return actions.reduce(jobReducer, from);
}

const progress = (jobId: number, phase: Phase, done: number, total: number): JobAction => ({
  type: "event",
  event: { type: "progress", jobId, phase, done, total },
});
const snapshot = (jobId: number, revision = 1): JobAction => ({
  type: "event",
  event: { type: "snapshot", jobId, revision, project },
});

describe("jobReducer", () => {
  it("keeps events that arrive before the job id and replays those of the job", () => {
    const state = apply([
      { type: "start", kind: "open" },
      progress(4, "walking", 3, 3),
      progress(3, "parsing", 1, 9), // an older job still winding down
      progress(4, "parsing", 2, 3),
      { type: "started", jobId: 4 },
    ]);
    expect(state).toMatchObject({ kind: "open", jobId: 4, phase: "parsing", done: 2, total: 3, result: null });
  });

  it("ignores events of other jobs once the id is known", () => {
    const state = apply([{ type: "start", kind: "reanalyze" }, { type: "started", jobId: 4 }, progress(4, "indexing", 0, 1), progress(5, "done", 1, 1), snapshot(3)]);
    expect(state).toMatchObject({ phase: "indexing", result: null });
  });

  it("never moves backwards within a phase when parallel reports arrive out of order", () => {
    const state = apply([{ type: "start", kind: "open" }, { type: "started", jobId: 1 }, progress(1, "parsing", 6, 9), progress(1, "parsing", 5, 9)]);
    expect(state).toMatchObject({ phase: "parsing", done: 6 });
  });

  it("ignores edge batches and metadata upgrades, which are handled by serverResolution", () => {
    const before = apply([{ type: "start", kind: "open" }, { type: "started", jobId: 1 }, progress(1, "resolving", 0, 1)]);
    const afterEdges = jobReducer(before, {
      type: "event",
      event: { type: "edgesResolved", jobId: 1, revision: 2, upgraded: [], added: [], removed: [], edgeCount: 1, heuristicEdgeCount: 0 },
    });
    const afterMeta = jobReducer(afterEdges, {
      type: "event",
      event: { type: "metadataUpgraded", jobId: 1, revision: 3, nodes: [], importEdges: [] },
    });
    expect(afterEdges).toEqual(before);
    expect(afterMeta).toEqual(before);
  });

  it("records how the job ended", () => {
    const started: JobAction[] = [{ type: "start", kind: "open" }, { type: "started", jobId: 1 }];
    expect(apply([...started, snapshot(1)])?.result).toEqual({ type: "snapshot", project });
    expect(apply([...started, { type: "event", event: { type: "error", jobId: 1, message: "cannot read folder /x" } }])?.result).toEqual({
      type: "error",
      message: "cannot read folder /x",
    });
    expect(apply([...started, { type: "event", event: { type: "cancelled", jobId: 1 } }])?.result).toEqual({ type: "cancelled" });
  });

  it("a terminal event that beat the job id still ends the job", () => {
    const state = apply([{ type: "start", kind: "open" }, snapshot(2), { type: "started", jobId: 2 }]);
    expect(state?.result).toEqual({ type: "snapshot", project });
  });

  it("a job that could not start ends with its error", () => {
    const state = apply([{ type: "start", kind: "reanalyze" }, { type: "startFailed", message: "no project is open" }]);
    expect(state?.result).toEqual({ type: "error", message: "no project is open" });
  });

  it("is idle after the ending is dismissed, and ignores stray events", () => {
    const state = apply([{ type: "start", kind: "open" }, { type: "started", jobId: 1 }, snapshot(1), { type: "dismiss" }, progress(1, "done", 1, 1)]);
    expect(state).toBe(IDLE);
  });
});

describe("jobProgress", () => {
  const at = (phase: Phase, done: number, total: number) =>
    jobProgress(apply([{ type: "start", kind: "open" }, { type: "started", jobId: 1 }, progress(1, phase, done, total)]));

  // Parsing is most of the work: walking 0–5 %, parsing 5–85 %, indexing 85–90 %, resolving 90–100 %.
  it("advances through the phases as a fraction of the whole job", () => {
    expect(at("walking", 10, 10).fraction).toBe(0);
    expect(at("parsing", 5, 10).fraction).toBeCloseTo(0.45);
    expect(at("parsing", 10, 10).fraction).toBeCloseTo(0.85);
    expect(at("parsing", 0, 0).fraction).toBeCloseTo(0.85, 5);
    expect(at("indexing", 0, 1).fraction).toBeCloseTo(0.85);
    expect(at("resolving", 1, 1).fraction).toBeCloseTo(1);
    expect(at("done", 3, 3).fraction).toBe(1);
  });

  it("labels the phase with its counts", () => {
    expect(at("walking", 12, 12).label).toBe("Finding files… 12");
    expect(at("parsing", 5, 10).label).toBe("Parsing 5 / 10 files");
    expect(at("indexing", 0, 1).label).toBe("Indexing symbols…");
    expect(at("resolving", 0, 1).label).toBe("Resolving calls…");
    expect(jobProgress(apply([{ type: "start", kind: "open" }])).label).toBe("Starting…");
  });
});
