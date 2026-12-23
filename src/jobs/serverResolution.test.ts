import { describe, expect, it } from "vitest";
import type { LanguageStatus, ProjectSummary } from "../types/graph";
import type { JobEvent, Phase } from "./analysisJob";
import { fallbackMessage, resolutionProgress, resolutionReducer, type ResolutionAction, type ResolutionState } from "./serverResolution";

const project: ProjectSummary = {
  rootPath: "/p",
  fileCount: 1,
  skipped: [],
  entryPoints: [],
  nodeCount: 2,
  edgeCount: 4,
  heuristicEdgeCount: 4,
  trusted: false,
};

const ev = (event: JobEvent): ResolutionAction => ({ type: "event", event });
const progress = (jobId: number, phase: Phase, done: number, total: number) => ev({ type: "progress", jobId, phase, done, total });
const snapshot = (jobId: number, revision = 1) => ev({ type: "snapshot", jobId, revision, project });
const edges = (jobId: number, heuristicEdgeCount: number, revision = 2) =>
  ev({ type: "edgesResolved", jobId, revision, upgraded: [], added: [], removed: [], edgeCount: 4, heuristicEdgeCount });
const metadata = (jobId: number, revision: number) =>
  ev({ type: "metadataUpgraded", jobId, revision, nodes: [], importEdges: [] });
const missing: LanguageStatus = {
  language: "rust",
  server: "rust-analyzer",
  answered: 0,
  total: 9,
  fallback: { reason: "missing", message: "rust-analyzer is not installed" },
};
const resolved: LanguageStatus = { language: "python", server: "pyright", answered: 3, total: 3 };

function apply(actions: ResolutionAction[], from: ResolutionState = null): ResolutionState {
  return actions.reduce(resolutionReducer, from);
}

describe("resolutionReducer", () => {
  it.each(["missing", "failed", "timedOut", "crashed", "untrusted"] as const)(
    "keeps the open graph and explains %s fallback", (reason) => {
      const partial = reason === "timedOut" || reason === "crashed";
      const status: LanguageStatus = { ...missing, language: "typescript", answered: partial ? 2 : 0,
        fallback: { reason, message: "Server unavailable" } };
      const state = apply([snapshot(1), edges(1, partial ? 2 : 4),
        ev({ type: "resolverStatus", jobId: 1, revision: 3, languages: [status] })]);
      expect(state?.heuristicEdgeCount).toBe(partial ? 2 : 4);
      const message = fallbackMessage(state!.fallbacks[0]);
      expect(message).toContain("Server unavailable");
      if (partial) expect(message).toContain("2/9 calls answered");
      if (reason === "untrusted") expect(message).toContain("untrusted");
    },
  );
  it("ignores late hover answers across revisions and jobs", () => {
    const state = apply([snapshot(2), edges(2, 1)]);
    const hover = { type: "hover" as const, jobId: 2, revision: 2, signatures: { f: "→ number" } };
    expect(apply([{ ...hover, revision: 1 }, { ...hover, jobId: 1 }], state)).toBe(state);
    expect(apply([hover], state)?.signatures).toEqual(hover.signatures);
  });
  it("keeps a partial metadata pass through fallback and rejects older snapshots", () => {
    const node = { id: "a::f", label: "f", kind: "function", language: "typescript", filePath: "a",
      lineRange: [1, 2], isEntryPoint: false, archetypeConfidence: "lsp" } as const;
    const importEdge = { source: "a", target: "b", names: ["T"], mode: "static" as const, isTypeOnly: true };
    const state = apply([snapshot(2), ev({ type: "metadataUpgraded", jobId: 2, revision: 2,
      nodes: [{ ...node, lineRange: [1, 2] }], importEdges: [importEdge] }),
      ev({ type: "resolverStatus", jobId: 2, revision: 3, languages: [missing] })]);
    expect(state?.metadata.get(node.id)).toEqual(node);
    expect(state?.importRevision).toBe(2);
    expect(apply([snapshot(1), metadata(2, 2)], state)).toBe(state);
  });
  it("starts following a job at its snapshot, not before", () => {
    expect(apply([progress(2, "resolving", 0, 1)])).toBeNull();
    expect(apply([progress(2, "parsing", 1, 1), snapshot(2)])).toMatchObject({ jobId: 2, phase: null, finished: false });
  });

  it("follows the indexing then resolving phases of its own job only", () => {
    const state = apply([snapshot(2), progress(2, "indexing", 40, 100), progress(3, "resolving", 9, 9), progress(2, "resolving", 5, 20)]);
    expect(state).toMatchObject({ phase: "resolving", done: 5, total: 20, finished: false });
  });

  it("counts edge batches, so the canvas knows to refresh, and keeps the latest edge counts", () => {
    const state = apply([snapshot(2, 1), edges(2, 3, 2), edges(2, 1, 3), edges(5, 0, 4)]);
    expect(state).toMatchObject({ revision: 2, serverRevision: 3, edgeCount: 4, heuristicEdgeCount: 1 });
  });

  it("refreshes on metadataUpgraded and ignores stale revisions", () => {
    const state = apply([
      snapshot(2, 1),
      edges(2, 3, 2),
      edges(2, 0, 2), // stale duplicate revision
      metadata(2, 3),
      metadata(2, 1), // stale older revision
      ev({ type: "resolverStatus", jobId: 2, revision: 2, languages: [missing] }), // stale status
    ]);
    expect(state).toMatchObject({
      revision: 2,
      serverRevision: 3,
      edgeCount: 4,
      heuristicEdgeCount: 3,
      fallbacks: [],
    });
    const afterStatus = apply([ev({ type: "resolverStatus", jobId: 2, revision: 4, languages: [missing] })], state);
    expect(afterStatus).toMatchObject({ serverRevision: 4, fallbacks: [missing] });
  });

  it("keeps the languages that fell back, and finishes at done", () => {
    const state = apply([
      snapshot(2),
      ev({ type: "resolverStatus", jobId: 2, revision: 2, languages: [missing, resolved] }),
      progress(2, "done", 1, 1),
    ]);
    expect(state).toMatchObject({ fallbacks: [missing], finished: true });
  });

  it("forgets the stage when another job starts", () => {
    expect(apply([snapshot(2), { type: "reset" }])).toBeNull();
  });
});

describe("resolutionProgress", () => {
  it("shows the server indexing, then the calls resolved with counts", () => {
    const indexing = apply([snapshot(1), progress(1, "indexing", 50, 100)]);
    expect(resolutionProgress(indexing)).toEqual({ fraction: 0.15, label: "Language server indexing… 50%" });
    const resolving = apply([snapshot(1), progress(1, "resolving", 30, 120)]);
    expect(resolutionProgress(resolving)).toEqual({ fraction: 0.3 + 0.7 * 0.25, label: "Resolving calls 30 / 120" });
    expect(resolutionProgress(apply([snapshot(1)]))).toEqual({ fraction: 0, label: "Starting language servers…" });
  });
});
