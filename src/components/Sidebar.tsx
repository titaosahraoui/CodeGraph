import { useEffect, useMemo, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { shortestUniqueSuffixes, formatScopedPath } from "../details/pathSuffix";
import { qualifiedLabel } from "../details/displayLabel";
import { jobProgress, type ActiveJob } from "../jobs/analysisJob";
import { fallbackMessage, resolutionProgress, type ServerResolution } from "../jobs/serverResolution";
import { enrich } from "../jobs/hover";
import { serverRow } from "../servers/serverRows";
import type { CycleRow } from "../sidebar/cycleRows";
import {
  DEFAULT_ENTRY_FILTER,
  filterSymbolHits,
  groupEntryPoints,
  hiddenTestCount,
  type EntryFilter,
} from "../sidebar/entryGroups";
import { isTraceableRoot, type CodeNode, type EntryKind, type InstallProgress, type Language, type ProjectSummary, type ServerInfo } from "../types/graph";
import type { Theme } from "../theme/theme";
import type { TreeEntry } from "../types/structure";
import { Explorer, type RevealRequest } from "./Explorer";
import { MiniSymbolRow } from "./MiniSymbolRow";

export type SidebarTab = "explorer" | "entries" | "cycles" | "servers";

/** Each tab: its codicon, and its title as the side bar's heading shows it. */
const TABS: { id: SidebarTab; icon: string; title: string }[] = [
  { id: "explorer", icon: "files", title: "Explorer" },
  { id: "entries", icon: "search", title: "Entry points & search" },
  { id: "cycles", icon: "sync", title: "Cycles" },
  { id: "servers", icon: "server-process", title: "Language servers" },
];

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
  /** Trace root ID of the open Workflow, if any (drives the Cycles tab). */
  traceRootId: string | null;
  cycles: CycleRow[];
  focusedCycleIds: string[] | null;
  onOpenFolder: () => void;
  /** Opens File view with the symbol selected and scrolled into view (spec §8.2). */
  onSelect: (node: CodeNode) => void;
  /** Starts a Workflow trace from a traceable symbol (spec §8.2). */
  onTrace: (node: CodeNode) => void;
  onSelectCycle: (cycle: string[]) => void;
  /** Every findable symbol matching the query (spec §8.1). */
  searchNodes: (query: string) => Promise<CodeNode[]>;
  /** Incremented only on new project or re-analysis (not live LSP metadata updates). */
  searchRevision?: number;
  /** Incremented by Ctrl+K to open search and focus the query input. */
  focusSearchTrigger?: number;
  /** Starting tab (defaults to `"explorer"`). */
  initialTab?: SidebarTab;
  /** Every language server and whether it is installed. */
  servers: ServerInfo[];
  /** The install running, if any. */
  installing: InstallProgress | null;
  /** Installs are off while an analysis runs (it would restart the servers). */
  canInstall: boolean;
  onInstallServer: (language: Language) => void;
  /** The project's files and folders for the Explorer tab. */
  tree: TreeEntry[];
  /** The file or folder whose view is open, or selected on the canvas. */
  highlightPath: string | null;
  reveal: RevealRequest | null;
  onOpenFolderView: (path: string) => void;
  onOpenFile: (path: string) => void;
  onOpenInEditor: (path: string) => void;
  theme: Theme;
  onToggleTheme: () => void;
  /** Re-parses the changed files; off while a job runs. */
  onReanalyze: (() => void) | null;
}

/** `C:\code\my-app` → `my-app`. */
function folderName(rootPath: string): string {
  return rootPath.split(/[\\/]/).filter(Boolean).pop() ?? rootPath;
}

function sameCycle(a: string[] | null, b: string[]): boolean {
  return a !== null && a.length === b.length && a.every((id, i) => id === b[i]);
}

export function Sidebar({
  project,
  job,
  onCancelJob,
  resolution,
  recentProjects,
  onOpenRecent,
  selectedId,
  traceRootId,
  cycles,
  focusedCycleIds,
  onOpenFolder,
  onSelect,
  onTrace,
  onSelectCycle,
  searchNodes,
  searchRevision = 0,
  focusSearchTrigger = 0,
  initialTab = "explorer",
  servers,
  installing,
  canInstall,
  onInstallServer,
  tree,
  highlightPath,
  reveal,
  onOpenFolderView,
  onOpenFile,
  onOpenInEditor,
  theme,
  onToggleTheme,
  onReanalyze,
}: Props) {
  const [collapseTrigger, setCollapseTrigger] = useState(0);
  const [tab, setTab] = useState<SidebarTab>(initialTab);
  const [filter, setFilter] = useState<EntryFilter>(DEFAULT_ENTRY_FILTER);
  // null while a new query is pending; kept during re-analysis so activeId survives in place.
  const [symbolHits, setSymbolHits] = useState<CodeNode[] | null>(null);
  const lastQueryRef = useRef<string>("");
  const [activeId, setActiveId] = useState<string | null>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);
  const searchListRef = useRef<HTMLDivElement>(null);
  const entryPoints = useMemo(() => project?.entryPoints ?? [], [project]);
  const projectRoot = project?.rootPath ?? null;

  const suffixes = useMemo(
    () => shortestUniqueSuffixes([...entryPoints, ...(symbolHits ?? [])].map((node) => node.filePath)),
    [entryPoints, symbolHits],
  );
  const groups = useMemo(() => groupEntryPoints(entryPoints, filter), [entryPoints, filter]);
  const languages = useMemo(() => [...new Set(entryPoints.map((e) => e.language))], [entryPoints]);
  const hiddenTests = hiddenTestCount(entryPoints, filter);
  const visibleHits = useMemo(
    () => (symbolHits ? filterSymbolHits(symbolHits, filter) : null),
    [symbolHits, filter],
  );
  const orderedRows = useMemo(
    () => [
      ...groups.flatMap((g) => g.kinds.flatMap((k) => k.entries)),
      ...(visibleHits ?? []),
    ],
    [groups, visibleHits],
  );

  function updateFilter(change: Partial<EntryFilter>) {
    setFilter((prev) => ({ ...prev, ...change }));
  }

  // A new project may not have the chosen language.
  useEffect(() => {
    setFilter((prev) => ({ ...prev, language: "all" }));
  }, [projectRoot]);

  // Ctrl+K switches to search and focuses the input without disturbing canvas selection.
  useEffect(() => {
    if (focusSearchTrigger === 0) return;
    setTab("entries");
    requestAnimationFrame(() => {
      searchInputRef.current?.focus();
    });
  }, [focusSearchTrigger]);

  // Keep the highlighted row during updates/re-analysis if its symbol still exists (spec §8.2).
  useEffect(() => {
    if (orderedRows.length === 0) {
      setActiveId(null);
      return;
    }
    setActiveId((prev) => (prev && orderedRows.some((r) => r.id === prev) ? prev : orderedRows[0].id));
  }, [orderedRows]);

  // Keep the keyboard-highlighted row visible in the scroll container.
  useEffect(() => {
    if (!activeId) return;
    const escaped = typeof CSS !== "undefined" && CSS.escape ? CSS.escape(activeId) : activeId;
    const el = searchListRef.current?.querySelector<HTMLElement>(`[data-search-id="${escaped}"]`);
    el?.scrollIntoView({ block: "nearest" });
  }, [activeId]);

  // Global symbol search, debounced; live LSP metadata updates never re-query or re-order hits.
  const query = filter.query.trim();
  useEffect(() => {
    const queryChanged = lastQueryRef.current !== query;
    lastQueryRef.current = query;
    if (!projectRoot || query === "") {
      setSymbolHits(null);
      return;
    }
    if (queryChanged) setSymbolHits(null);
    let stale = false;
    const timer = setTimeout(() => {
      searchNodes(query)
        .then((hits) => {
          if (!stale) setSymbolHits(hits);
        })
        .catch(() => {
          if (!stale) setSymbolHits([]);
        });
    }, SEARCH_DEBOUNCE_MS);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [projectRoot, query, searchNodes, searchRevision]);

  function handleSearchKeyDown(e: ReactKeyboardEvent<HTMLInputElement>) {
    if (orderedRows.length === 0) return;
    const index = orderedRows.findIndex((r) => r.id === activeId);
    if (e.key === "ArrowDown") {
      e.preventDefault();
      const next = index < 0 ? 0 : (index + 1) % orderedRows.length;
      setActiveId(orderedRows[next].id);
      return;
    }
    if (e.key === "ArrowUp") {
      e.preventDefault();
      const prev = index < 0 ? orderedRows.length - 1 : (index - 1 + orderedRows.length) % orderedRows.length;
      setActiveId(orderedRows[prev].id);
      return;
    }
    if (e.key === "Enter") {
      const target = index >= 0 ? orderedRows[index] : orderedRows[0];
      if (!target) return;
      e.preventDefault();
      if (e.ctrlKey) {
        if (isTraceableRoot(target)) onTrace(target);
      } else {
        onSelect(target);
      }
    }
  }

  function rowDomId(id: string): string {
    return `search-row-${encodeURIComponent(id)}`;
  }

  function nodeButton(original: CodeNode) {
    const node = enrich(original, resolution?.metadata);
    const chips = [
      ...(node.rust?.cfg ?? []),
      node.isDefaultExport && "default",
      node.isAsync && "async",
    ].filter((c): c is string => Boolean(c));
    const isActive = node.id === activeId;
    const traceable = isTraceableRoot(node);
    return (
      <li
        key={node.id}
        id={rowDomId(node.id)}
        data-search-id={node.id}
        role="option"
        aria-selected={node.id === selectedId}
        className={["sidebar-symbol-item", isActive && "keyboard-active"].filter(Boolean).join(" ")}
      >
        <MiniSymbolRow
          label={qualifiedLabel(node)}
          kind={node.kind}
          archetype={node.archetype}
          archetypeConfidence={node.archetypeConfidence}
          isEntry={Boolean(node.entryKind)}
          isAmbient={node.isAmbient}
          chips={chips}
          detail={node.rust ? formatScopedPath(node.filePath, suffixes, node.lineRange[0]) : `${node.filePath}:${node.lineRange[0]}`}
          selected={node.id === selectedId}
          title={`${node.filePath}:${node.lineRange[0]}\n${qualifiedLabel(node)}`}
          onClick={() => onSelect(node)}
        />
        {traceable && (
          <button
            type="button"
            className="row-trace-button"
            title={`Trace ${qualifiedLabel(node)}`}
            aria-label={`Trace ${qualifiedLabel(node)}`}
            onClick={() => onTrace(node)}
          >
            Trace
          </button>
        )}
      </li>
    );
  }

  const missingServers = servers.filter((s) => !s.path).length;
  const tabTitle = TABS.find((t) => t.id === tab)?.title ?? "";

  return (
    <aside className="sidebar">
      <nav className="activity-bar" aria-label="Sidebar tabs">
        {TABS.map(({ id, icon, title }) => (
          <button
            key={id}
            type="button"
            className={tab === id ? "activity-tab active" : "activity-tab"}
            title={title}
            aria-label={title}
            aria-pressed={tab === id}
            onClick={() => setTab(id)}
          >
            <span className={`codicon codicon-${icon}`} />
            {id === "servers" && missingServers > 0 && <span className="activity-badge">{missingServers}</span>}
          </button>
        ))}
        <button
          type="button"
          className="activity-tab activity-bottom"
          onClick={onToggleTheme}
          title={`Switch to ${theme === "dark" ? "light" : "dark"} theme`}
          aria-label={`Switch to ${theme === "dark" ? "light" : "dark"} theme`}
        >
          <span className="codicon codicon-color-mode" />
        </button>
      </nav>
      <div className="side-bar">
        <header className="side-bar-title">
          <h2>{tabTitle}</h2>
          <div className="side-bar-actions">
            <IconButton icon="folder-opened" title="Open folder…" onClick={onOpenFolder} />
            {tab === "explorer" && project && (
              <>
                <IconButton icon="refresh" title="Re-analyze changed files" onClick={onReanalyze} />
                <IconButton
                  icon="collapse-all"
                  title="Collapse folders in Explorer"
                  onClick={() => setCollapseTrigger((n) => n + 1)}
                />
              </>
            )}
          </div>
        </header>

      {job && <JobProgress job={job} onCancel={onCancelJob} />}
      {!job && resolution && !resolution.finished && <ResolutionProgress resolution={resolution} onCancel={onCancelJob} />}

      <div className="sidebar-body">
      {!project && (
        <div className="welcome">
          <p>You have not yet opened a folder.</p>
          <button type="button" className="primary-button" onClick={onOpenFolder}>
            Open Folder
          </button>
        </div>
      )}

      <RecentProjects
        // Open while no project is, collapsed once one is.
        key={project ? "with-project" : "no-project"}
        roots={recentProjects.filter((r) => r !== project?.rootPath)}
        open={!project}
        onOpen={onOpenRecent}
      />

      {tab === "servers" && (
        <LanguageServers resolution={resolution} servers={servers} installing={installing} canInstall={canInstall} onInstall={onInstallServer} />
      )}

      {project && (
        <>
          {tab === "explorer" && (
            <section className="explorer-section">
              <h3 className="section-header" title={project.rootPath}>
                <span className="codicon codicon-chevron-down" />
                {folderName(project.rootPath)}
              </h3>
              <Explorer
                entries={tree}
                theme={theme}
                highlightPath={highlightPath}
                reveal={reveal}
                collapseTrigger={collapseTrigger}
                onOpenFolder={onOpenFolderView}
                onOpenFile={onOpenFile}
                onOpenInEditor={onOpenInEditor}
              />
            </section>
          )}

          {tab === "entries" && (
            <div ref={searchListRef}>
          <input
            ref={searchInputRef}
            className="search-box"
            type="search"
            role="combobox"
            aria-expanded={orderedRows.length > 0}
            aria-activedescendant={activeId ? rowDomId(activeId) : undefined}
            aria-controls="sidebar-search-results"
            placeholder="Search entry points and symbols… (Ctrl+K)"
            value={filter.query}
            onChange={(e) => updateFilter({ query: e.target.value })}
            onKeyDown={handleSearchKeyDown}
          />
          <div id="sidebar-search-results" role="listbox" aria-label="Search results">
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
                  <ul className="entry-list">{entries.map((node) => nodeButton(node))}</ul>
                </div>
              ))}
            </section>
          ))}

          {query !== "" && (
            <>
              <h2>Symbols</h2>
              {visibleHits === null ? (
                <p className="muted">Searching…</p>
              ) : visibleHits.length === 0 ? (
                <p className="muted">No other symbols match.</p>
              ) : (
                <ul className="entry-list">{visibleHits.map((node) => nodeButton(node))}</ul>
              )}
            </>
          )}
          </div>
            </div>
          )}

          {tab === "cycles" && (
            <>
          <h2>Cycles</h2>
          <p className="muted">Execution cycles only; wire callbacks and types excluded</p>
          {!traceRootId ? (
            <p className="muted">Trace a symbol to inspect cycles.</p>
          ) : cycles.length === 0 ? (
            <p className="muted">No cycles in this workflow.</p>
          ) : (
            <ul className="cycle-list">
              {cycles.map(({ ids, label, meta, title }) => (
                <li key={title}>
                  <button
                    className={sameCycle(focusedCycleIds, ids) ? "cycle selected" : "cycle"}
                    onClick={() => onSelectCycle(ids)}
                    title={title}
                  >
                    <span className="cycle-badge">↺</span>
                    <span className="cycle-label">{label}</span>
                    <span className="cycle-meta">{meta}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
            </>
          )}
        </>
      )}
      </div>
      </div>
    </aside>
  );
}

/** A codicon button in the side bar's title, as VS Code's view actions. */
function IconButton({ icon, title, onClick }: { icon: string; title: string; onClick: (() => void) | null }) {
  return (
    <button
      type="button"
      className="icon-button"
      title={title}
      aria-label={title}
      disabled={!onClick}
      onClick={onClick ?? undefined}
    >
      <span className={`codicon codicon-${icon}`} />
    </button>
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

/** Each language server: installed (where), installing, or a one-click install. */
function LanguageServers({
  resolution,
  servers,
  installing,
  canInstall,
  onInstall,
}: {
  resolution: ServerResolution | null;
  servers: ServerInfo[];
  installing: InstallProgress | null;
  canInstall: boolean;
  onInstall: (language: Language) => void;
}) {
  if (servers.length === 0) return null;
  const missing = servers.filter((s) => !s.path).length;
  return (
    <details className="language-servers" open>
      <summary>
        Language servers{missing > 0 && <span className="server-missing-count"> · {missing} missing</span>}
      </summary>
      <ul className="server-list">
        {servers.map((server) => {
          const row = serverRow(server, installing);
          const fallback = resolution?.fallbacks.find(s => s.language === server.language);
          return (
            <li key={server.language} className="server-row">
              <div className="server-head">
                <span className="server-name">{server.name}</span>
                <span className={`server-status server-status-${row.status === "Installed" ? "ok" : "missing"}`}>
                  {row.status}
                </span>
              </div>
              {fallback && <div className="server-detail">{fallbackMessage(fallback)}</div>}
              {row.detail && (
                <div className="server-detail" title={row.detail}>
                  {row.detail}
                </div>
              )}
              {row.status === "Installing" && installing?.fraction !== undefined && (
                <progress max={1} value={installing.fraction} aria-label={row.detail} />
              )}
              {row.action !== "none" && (
                <button
                  type="button"
                  className="toolbar-button"
                  disabled={row.action === "busy" || !canInstall}
                  onClick={() => onInstall(server.language)}
                >
                  Install
                </button>
              )}
            </li>
          );
        })}
      </ul>
    </details>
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
