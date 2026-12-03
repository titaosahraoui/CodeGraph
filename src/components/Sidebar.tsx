import { useEffect, useMemo, useState } from "react";
import { jobProgress, type ActiveJob } from "../jobs/analysisJob";
import { resolutionProgress, type ServerResolution } from "../jobs/serverResolution";
import {
  DEFAULT_ENTRY_FILTER,
  filterFunctionHits,
  groupEntryPoints,
  hiddenTestCount,
  type EntryFilter,
} from "../sidebar/entryGroups";
import type { CodeNode, EntryKind, Language, ProjectSummary } from "../types/graph";

const SEARCH_DEBOUNCE_MS = 150;

const LANGUAGE_NAMES: Record<Language, string> = { rust: "Rust", python: "Python", typescript: "TypeScript" };
const KIND_NAMES: Record<EntryKind, string> = {
  main: "Main",
  route: "Routes",
  command: "Commands",
  test: "Tests",
  reactRoot: "React roots",
  module: "Modules",
};

interface Props {
  project: ProjectSummary | null;
  /** The analysis running, if any. */
  job: ActiveJob | null;
  onCancelJob: () => void;
  /** The language-server stage after the analysis, while it runs. */
  resolution: ServerResolution | null;
  /** Project roots opened before, most recent first. */
  recentProjects: string[];
  onOpenRecent: (rootPath: string) => void;
  selectedId: string | null;
  cycles: string[][];
  focusedCycleIds: string[] | null;
  onOpenFolder: () => void;
  onSelect: (node: CodeNode) => void;
  onSelectCycle: (cycle: string[]) => void;
  /** Every function and method matching the query, to use as a root. */
  searchNodes: (query: string) => Promise<CodeNode[]>;
}

function splitNodeId(id: string): [string, string] {
  const sep = id.indexOf("::");
  return sep === -1 ? [id, id] : [id.slice(0, sep), id.slice(sep + 2)];
}

function sameCycle(a: string[] | null, b: string[]): boolean {
  return a !== null && a.length === b.length && a.every((id, i) => id === b[i]);
}

function formatCycleLabel(cycle: string[]): string {
  const names = cycle.map((id) => splitNodeId(id)[1]);
  return names.length === 1 ? `${names[0]} (self)` : names.join(" ↔ ");
}

function formatCycleMeta(cycle: string[]): string {
  const files = new Set(cycle.map((id) => splitNodeId(id)[0]));
  if (files.size === 1) {
    const [file] = files;
    return `${file} · ${cycle.length} ${cycle.length === 1 ? "node" : "nodes"}`;
  }
  return `${cycle.length} nodes · ${files.size} files`;
}

export function Sidebar({
  project,
  job,
  onCancelJob,
  resolution,
  recentProjects,
  onOpenRecent,
  selectedId,
  cycles,
  focusedCycleIds,
  onOpenFolder,
  onSelect,
  onSelectCycle,
  searchNodes,
}: Props) {
  const [filter, setFilter] = useState<EntryFilter>(DEFAULT_ENTRY_FILTER);
  // null while a search is pending.
  const [functionHits, setFunctionHits] = useState<CodeNode[] | null>(null);
  const entryPoints = useMemo(() => project?.entryPoints ?? [], [project]);

  const groups = useMemo(() => groupEntryPoints(entryPoints, filter), [entryPoints, filter]);
  const languages = useMemo(() => [...new Set(entryPoints.map((e) => e.language))], [entryPoints]);
  const hiddenTests = hiddenTestCount(entryPoints, filter);
  const visibleHits = functionHits && filterFunctionHits(functionHits, filter);

  function updateFilter(change: Partial<EntryFilter>) {
    setFilter((prev) => ({ ...prev, ...change }));
  }

  // A new project may not have the chosen language.
  useEffect(() => {
    setFilter((prev) => ({ ...prev, language: "all" }));
  }, [project]);

  // Global function search, debounced; a newer query or project drops stale results.
  const query = filter.query.trim();
  useEffect(() => {
    setFunctionHits(null);
    if (!project || query === "") return;
    let stale = false;
    const timer = setTimeout(() => {
      searchNodes(query)
        .then((hits) => {
          if (!stale) setFunctionHits(hits);
        })
        .catch(() => {
          if (!stale) setFunctionHits([]);
        });
    }, SEARCH_DEBOUNCE_MS);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [project, query, searchNodes]);

  function nodeButton(node: CodeNode, marker: string) {
    return (
      <li key={node.id}>
        <button
          className={node.id === selectedId ? "entry selected" : "entry"}
          onClick={() => onSelect(node)}
          title={`${node.filePath}:${node.lineRange[0]}`}
        >
          <span className="entry-kind">{marker}</span>
          <span className="entry-label">{node.label}</span>
          <span className="entry-file">
            {node.filePath}:{node.lineRange[0]}
          </span>
        </button>
      </li>
    );
  }

  return (
    <aside className="sidebar">
      <button className="open-button" onClick={onOpenFolder}>
        Open folder…
      </button>

      {job && <JobProgress job={job} onCancel={onCancelJob} />}
      {!job && resolution && !resolution.finished && <ResolutionProgress resolution={resolution} onCancel={onCancelJob} />}

      <RecentProjects
        // Open while no project is, collapsed once one is.
        key={project ? "with-project" : "no-project"}
        roots={recentProjects.filter((r) => r !== project?.rootPath)}
        open={!project}
        onOpen={onOpenRecent}
      />

      {project && (
        <>
          <div className="project-root" title={project.rootPath}>
            {project.rootPath}
          </div>
          <div className="project-stats">
            {project.fileCount} files
            {project.skipped.length > 0 && ` · ${project.skipped.length} skipped`}
          </div>

          <input
            className="search-box"
            type="search"
            placeholder="Search entry points and functions…"
            value={filter.query}
            onChange={(e) => updateFilter({ query: e.target.value })}
          />
          <div className="filters">
            <select
              aria-label="Language"
              value={filter.language}
              onChange={(e) => updateFilter({ language: e.target.value as EntryFilter["language"] })}
            >
              <option value="all">All languages</option>
              {languages.map((l) => (
                <option key={l} value={l}>
                  {LANGUAGE_NAMES[l]}
                </option>
              ))}
            </select>
            <label className="toggle">
              <input
                type="checkbox"
                checked={filter.showTests}
                onChange={(e) => updateFilter({ showTests: e.target.checked })}
              />
              <span>Show tests{hiddenTests > 0 && ` (${hiddenTests})`}</span>
            </label>
          </div>

          <h2>Entry points</h2>
          {groups.length === 0 && (
            <p className="muted">
              {project.entryPoints.length === 0 ? "No entry points found." : "No entry points match."}
            </p>
          )}
          {groups.map((group) => (
            <section key={group.language} className="entry-language">
              <h3>{LANGUAGE_NAMES[group.language]}</h3>
              {group.kinds.map(({ kind, entries }) => (
                <div key={kind} className="entry-kind-group">
                  <h4>
                    {KIND_NAMES[kind]} <span className="count">{entries.length}</span>
                  </h4>
                  <ul className="entry-list">{entries.map((node) => nodeButton(node, "▶"))}</ul>
                </div>
              ))}
            </section>
          ))}

          {query !== "" && (
            <>
              <h2>Functions</h2>
              {visibleHits === null ? (
                <p className="muted">Searching…</p>
              ) : visibleHits.length === 0 ? (
                <p className="muted">No other functions match.</p>
              ) : (
                <ul className="entry-list">{visibleHits.map((node) => nodeButton(node, "ƒ"))}</ul>
              )}
            </>
          )}

          <h2>Cycles</h2>
          {!selectedId ? (
            <p className="muted">Select an entry point to inspect cycles.</p>
          ) : cycles.length === 0 ? (
            <p className="muted">No cycles in this workflow.</p>
          ) : (
            <ul className="cycle-list">
              {cycles.map((cycle) => (
                <li key={cycle.join("\0")}>
                  <button
                    className={sameCycle(focusedCycleIds, cycle) ? "cycle selected" : "cycle"}
                    onClick={() => onSelectCycle(cycle)}
                    title={cycle.join("\n")}
                  >
                    <span className="cycle-badge">↺</span>
                    <span className="cycle-label">{formatCycleLabel(cycle)}</span>
                    <span className="cycle-meta">{formatCycleMeta(cycle)}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </>
      )}
    </aside>
  );
}

function JobProgress({ job, onCancel }: { job: ActiveJob; onCancel: () => void }) {
  const { fraction, label } = jobProgress(job);
  const title = job.kind === "reanalyze" ? "Re-analyzing" : "Analyzing";
  return (
    <div className="job-progress" role="status">
      <div className="job-progress-head">
        <span>{title}</span>
        <button type="button" className="link-button" onClick={onCancel} disabled={job.jobId === null}>
          Cancel
        </button>
      </div>
      <progress max={1} value={fraction} aria-label={`${title}: ${label}`} />
      <div className="job-progress-label">{label}</div>
    </div>
  );
}

/** Language servers indexing, then resolving calls: the graph is usable meanwhile. */
function ResolutionProgress({ resolution, onCancel }: { resolution: ServerResolution; onCancel: () => void }) {
  const { fraction, label } = resolutionProgress(resolution);
  return (
    <div className="job-progress" role="status">
      <div className="job-progress-head">
        <span title="Edges upgrade from name matching to language-server answers as they arrive">Resolving with language servers</span>
        <button type="button" className="link-button" onClick={onCancel}>
          Stop
        </button>
      </div>
      <progress max={1} value={fraction} aria-label={label} />
      <div className="job-progress-label">{label}</div>
    </div>
  );
}

function RecentProjects({ roots, open, onOpen }: { roots: string[]; open: boolean; onOpen: (root: string) => void }) {
  if (roots.length === 0) return null;
  return (
    <details className="recent-projects" open={open}>
      <summary>Recent projects</summary>
      <ul className="entry-list">
        {roots.map((root) => (
          <li key={root}>
            <button className="entry" onClick={() => onOpen(root)} title={root}>
              <span className="entry-label recent-root">{root}</span>
            </button>
          </li>
        ))}
      </ul>
    </details>
  );
}
