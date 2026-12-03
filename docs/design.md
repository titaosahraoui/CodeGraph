# CodeGraph — Design

CodeGraph is a desktop app (Tauri v2) that opens a local codebase (Rust, Python, TypeScript/JavaScript), statically analyzes it, and renders interactive **workflow graphs**: who calls whom, in what **execution order**, under what **control-flow context**, starting from detected **entry points**.

Status: design agreed 2026-12-02 (grilling session, decisions Q1–Q32 below).

---

## 1. Architecture

```text
code-graph/
├── Cargo.toml                      # workspace: crates/*, src-tauri
├── crates/
│   ├── codegraph-core/             # NO tauri / tokio dependency
│   │   ├── src/model.rs            # IR structs (serde, camelCase)
│   │   ├── src/analyzers/          # LanguageAnalyzer trait + rust.rs, python.rs, typescript.rs
│   │   ├── src/walk.rs             # ignore::WalkBuilder + rayon parse
│   │   ├── src/resolve/            # CallResolver trait + heuristic resolver
│   │   └── src/graph.rs            # petgraph assembly, SCCs, back-edges, subgraph
│   └── codegraph-lsp/              # thin LSP client (lsp-types + tokio::process), impl CallResolver
├── src-tauri/                      # IPC only: commands, events, managed state
└── src/                            # React + TypeScript UI
    ├── types/graph.ts              # mirrors the IR
    ├── layout/elkLayout.ts         # ELK layered, direction RIGHT, compound groups
    ├── details/                    # details panel: callers/callees, signature
    ├── sidebar/entryGroups.ts      # entry points filtered + grouped language → kind
    ├── components/{Sidebar,FlowNode,GraphCanvas,DetailsPanel}.tsx
    └── App.tsx
```

**Division of labour (Q14):** tree-sitter owns structure — nodes, call sites, evaluation order, control-flow contexts. The LSP is used purely as a *definition resolver*: one pipelined `textDocument/definition` per call site (at the callee identifier). A definition outside the repo root ⇒ external.

**Resolver seam (Q19):** `codegraph-core` defines `CallResolver`; the heuristic resolver lives in core; `codegraph-lsp` implements the LSP resolver. Core tests use a fake resolver; real-server tests are `#[ignore]`.

---

## 2. Intermediate Representation

Serialized with `#[serde(rename_all = "camelCase")]`; enums lowercase.

```ts
type NodeKind = "function" | "method" | "class" | "struct" | "trait" | "interface" | "module" | "external";
type EdgeKind = "call" | "instantiate" | "render" | "dispatch";
type FlowContext = "conditional" | "loop" | "callback";
type Resolution = "lsp" | "heuristic";
type EntryKind = "main" | "route" | "command" | "test" | "reactRoot" | "module";

interface CodeNode {
  id: string;               // relpath::Qualified.Path (always "/" separators)
  label: string;
  kind: NodeKind;
  language: "rust" | "python" | "typescript";
  filePath: string;         // repo-relative
  parentId?: string;        // enclosing class/struct/impl/module node
  lineRange: [number, number];  // 1-based inclusive
  isEntryPoint: boolean;
  entryKind?: EntryKind;
}

interface CallEdge {
  id: string;               // "<source>-><target>#<order>"
  source: string;
  target: string;
  order: number;            // 1-based, evaluation order within the caller
  edgeKind: EdgeKind;
  contexts: FlowContext[];  // outermost-first; [] = sequential
  isAwaited: boolean;
  resolution: Resolution;
  isBackEdge: boolean;
}

interface Truncation { nodeId: string; hiddenCount: number; }   // "+N more" stubs from depth limit
interface GraphData { nodes: CodeNode[]; edges: CallEdge[]; cycles: string[][]; truncated?: Truncation[]; }
```

### Import edges, roles and structural views (spec 6, ADR 0001)

Beside call edges the analysis has file-to-file **import edges** `{ source, target, names, lazy }`, computed in core from the TS/JS module imports (`FileAnalysis.module_imports`: static imports, re-exports, `require`, literal `import("…")` as lazy). An import is kept only when its specifier resolves to a project file: bare specifiers that match no tsconfig/jsconfig `baseUrl`/`paths` alias are libraries and dropped; type-only imports are dropped; an import landing on a barrel is followed to the file defining the name (the same re-export logic the call resolver uses). Specifier resolution reads the nearest tsconfig/jsconfig above the importing file (following `extends` inside the project) and is shared with the heuristic call resolver. Rust and Python have no import edges yet: their structural views aggregate call edges by file.

A **role** (`entry`, `middleware`, `router`, `controller`, `registry`, `service`, `repository`, `model`, `util`, `page`, `layout`, `component`, `hook`, `store`, `api`, `other`, `mixed`) is guessed from file-name suffixes then enclosing folder names; a folder takes its own name's role, else the role all its files share, else `mixed`. Roles decide colour and left-to-right column only, never which edges exist. Entry files are the non-test files holding a main / module / React-root entry that nothing imports, plus un-imported `app`/`server`/`main`/`index` files (falling back to un-imported files).

Views (all in `codegraph-core::structure`): **overview** (entry files and their direct imports, folders standing in for files; `expanded` ids grow only themselves: a folder opens into the files reached plus a "+N more" stub, a file shows its own imports), **folder view** (direct files and sub-folders, imports among them, one hop outside grouped by folder), **file view** (defined nodes, calls among them, one-hop callees on the right and users on the left, render edges included), **project tree** (listed files with role and reached flag), file and folder details. The workflow is reached by "Trace from here".

### IR rules
- **Order (Q4):** evaluation (post-order) order — in `a(b(), c())` the order is b=1, c=2, a=3. One edge **per call site**; the frontend may merge parallel edges into a "1, 4, 7" label.
- **Contexts (Q3):** `conditional` covers if/else, match/switch arms, ternary, `&&`/`||`/`?.` short-circuit, try/except/catch. (Rust `?` deferred: it would dash nearly every Rust edge — revisit after UI feedback.) `loop` covers for/while/loop and closures passed to iterator methods (`map`, `forEach`, `for_each`, `filter`, …). `callback` covers calls in any other closure (may never run). Await is the orthogonal `isAwaited` flag.
- **Closures (Q5):** anonymous closures/lambdas get no node; their calls belong to the enclosing named function. Named nested functions and arrow functions assigned to a `const` are real nodes.
- **IDs (Q6):** `relpath::Qualified.Path`. Trait impls: `src/a.rs::Foo<Display>.fmt`. Remaining collisions get `@L<line>`. TS overload signatures merge into the implementation.
- **Edge kinds (Q7, Q21, Q23):** `instantiate` for `Foo()` / `new Foo` / `Foo::new`-style construction (target = constructor, else the class/struct node). `render` for JSX elements resolving to in-repo components. `dispatch` for trait/interface method calls: edge goes to the declaration; if ≤5 implementations (`textDocument/implementation`), add a `dispatch` edge to each.
- **Externals (Q2):** dropped by default; optionally kept as `external` nodes grouped by module behind a UI toggle (off). Macros ignored in v1.
- **Module nodes (Q22):** every file with top-level calls gets a synthetic `relpath::<module>` node of kind `module`.
- **Cycles (Q9):** `cycles` = Tarjan SCCs (size > 1 or self-loop). Back-edges (DFS from entry points) are marked `isBackEdge` so ELK layout stays left-to-right; a workflow re-marks them by a DFS from its own root, so one started inside a cycle still reaches the whole cycle and what it leads to.

---

## 3. Entry-point detection (Q22)

| Language | Detected entry points |
|---|---|
| Rust | `fn main`, `#[tokio::main]`, `#[actix_web::main]`, route attributes (`#[get]`, `#[post]`, `#[put]`, `#[delete]`, `#[patch]`, `#[route]`), `#[tauri::command]` |
| Python | `if __name__ == "__main__":` (marks the `<module>` node), FastAPI/Flask route decorators (`@app.get`, `@router.post`, `@app.route`, …) |
| TypeScript | `<module>` of `index.*` / `main.*`, Express `app.get/post/...(path, handler)` handlers, Next.js `app/**/route.ts` exported HTTP-verb functions and `pages/api/*` default export, React root: component passed to `createRoot(..).render(<X/>)` / `ReactDOM.render` |
| Tests | `#[test]`, `#[tokio::test]`, `test_*` / `Test*` classes, `describe`/`it`/`test` — `entryKind: "test"`, hidden behind "Show tests" |

TypeScript notes: an Express registration becomes its own route node, `relpath::GET /users`, whose code is its handlers in order (a referenced handler is a call, an inline one's body is the route's own code), so a handler imported from another file still starts the route's workflow. The React root is marked after resolution: the render site of `<X/>` inside the root `render(..)` makes its resolved target the `reactRoot` entry, wherever it is defined. A Tauri front end's `invoke("cmd", ..)` is a call to the Rust `#[tauri::command] fn cmd`, so UI flows continue into the backend.

---

## 4. Language servers (Q1, Q15–Q20)

- **Servers:** rust-analyzer, pyright (`pyright-langserver --stdio`), typescript-language-server.
- **Acquisition (Q15):** detect on PATH / app-data dir; if missing, one-click install into app-data (rust-analyzer from GitHub release; pyright and typescript-language-server via `npm`, requires Node on PATH).
- **Fallback (Q16):** missing/crashed/timed-out server ⇒ heuristic resolver for that language (`resolution: "heuristic"`), banner in UI. Analysis never fails because of an LSP.
- **Heuristic resolver order:** same-file symbol → imported symbol (`use` / `import` / `from x import y`) → `self`/`this` method of the enclosing class → unique global name match → unresolved (dropped).
- **Safety (Q17):** default `cargo.buildScripts.enable=false`, `procMacro.enable=false`, no tsserver plugins. Per-project **"Trust this project"** toggle re-enables them.
- **Instances (Q20):** one server per language per opened folder; rust-analyzer `linkedProjects` = all top-level `Cargo.toml`s; tsserver discovers tsconfigs; pyright rooted at the folder, no venv config. Servers stay warm while the project is open.
- **Readiness:** wait for the server's indexing `$/progress` to end (rust-analyzer: `experimental/serverStatus` quiescent) before trusting definitions. Requests are pipelined (32 in flight) with a per-request timeout; a server that answers none of its requests, or times out 8 times in a row, counts as timed out.
- **Answers:** a definition in a project file maps to the innermost node containing its line (`SymbolIndex::definition_at`). One outside the project root is external: the call has no edge, and a heuristic edge for it is removed. One inside the root but on no node (an `impl` line, a `const`), or no answer at all, leaves the site's heuristic resolution as it was. A trait/interface method declaration target makes the call a `dispatch` edge; `textDocument/implementation` adds a `dispatch` edge per implementation when there are ≤5.
- **Trust storage:** `trusted-projects.json` in app data (project roots). Untrusted rust-analyzer also has `checkOnSave` off, since checking runs build scripts.
- **TypeScript server:** files open with their own `languageId` (`typescriptreact`, `javascript`, `javascriptreact`); every file is opened before the first request and readiness awaited again, since tsserver loads a project only when a file of it opens. It runs the `typescript` installed beside it (`typescript@6`: TypeScript 7 is the native port, without `tsserver.js`), as `tsserver.path` when untrusted, as `tsserver.fallbackPath` (the project's own first) when trusted. With none found beside it, an untrusted project falls back to heuristics (`failed`) rather than run its own TypeScript and tsconfig plugins. A definition inside the caller (or a function around it), away from its first line, is a local (a hook's setter, a parameter): no edge. `new C()` answered with the class goes to its constructor.
- **Install locations:** `<app data>/servers/rust-analyzer/rust-analyzer(.exe)`; npm servers under `<app data>/servers/node` (`npm install --prefix … --ignore-scripts`). A `rust-analyzer` whose `--version` fails (a rustup proxy without its component) does not count as installed.

---

## 5. IPC (Q8, Q18)

| Command / event | Purpose |
|---|---|
| `analyze_project(rootPath) -> JobId` | Starts analysis in `spawn_blocking` (walk + rayon parse), then LSP resolution; returns at once. One job at a time: starting one cancels the running one. On success the project replaces the open one, with the heuristic graph, and the job runs on into its language-server stage (progress `indexing` → `resolving` → `done`, `edges-resolved` batches, then `resolver-status`); cancelling it then keeps the project and stops the servers' work |
| `set_project_trust(trusted) -> JobId` | Remembers whether the open project may run its code in its servers, then re-analyzes it with restarted servers |
| `list_language_servers() -> ServerInfo[]` | Each server: `{ language, name, path?, installBlocker? }` (blocker: Node.js missing) |
| `install_language_server(language)` | Installs into app data; event `servers://install-progress` `{ language, message, fraction? }`. Stops the open project's servers so the next analysis finds it |
| event `analysis://progress` | `{ jobId, phase: walking\|parsing\|indexing\|resolving\|done, done, total }` |
| event `analysis://snapshot` | `{ jobId, project }`: entry points + stats (`fileCount`, `nodeCount`, `edgeCount`, `heuristicEdgeCount`, `trusted`), heuristic edges available |
| event `analysis://edges-resolved` | `{ jobId, upgraded, added, removed, edgeCount, heuristicEdgeCount }`: batches (~300 ms) of changed edges as LSP answers arrive, after the snapshot |
| event `analysis://resolver-status` | `{ jobId, languages: [{ language, server, answered, total, fallback?: { reason: missing\|crashed\|timedOut\|failed, message } }] }`, once the servers are done (not when cancelled) |
| event `analysis://error` | `{ jobId, message }`: unreadable folder or failed analysis; the open project stays |
| event `analysis://cancelled` | `{ jobId }`. A job ends with exactly one of snapshot, error, cancelled |
| `cancel_analysis(jobId)` | Cancel the job (checked per walked entry, per parsed file and between phases) |
| `list_entry_points() -> CodeNode[]` | From managed state |
| `search_nodes(query, limit?) -> CodeNode[]` | "Use any function as root": functions/methods, exact label matches first, then prefix, then substring (default limit 50) |
| `get_workflow(rootId, maxDepth?) -> GraphData` | Downstream subgraph from cached petgraph |
| `get_full_graph() -> GraphData` | Full graph (UI collapses by file above ~1,500 nodes) |
| `get_overview(expanded) -> MapView` | Entry files + one hop; `expanded` = node ids (`dir:…`, `file:…`) opened by the user. Nodes `{ id, kind: file\|folder\|more, label, path, role, fileCount, expandable, expanded, parentId?, outside }`, edges `{ id, source, target, names, lazy }` |
| `get_folder_view(path) -> MapView` | One folder: files, imports among them, one hop outside grouped by folder |
| `get_file_view(path) -> FileView` | `{ filePath, role?, nodes, outgoing, incoming, edges }`: definitions, neighbours in other files, call/render edges |
| `get_project_tree() -> TreeEntry[]` | Explorer: `{ path, isDir, isSource, role?, reached }` for every listed file and folder |
| `get_file_details(path)` / `get_folder_details(path)` | Role, exports, import/importer counts; file count and roles inside |
| `read_snippet(filePath, lineRange) -> string` | Details panel |
| `open_in_editor(filePath, line)` | `code -g file:line` |
| `save_export(fileName, contents) -> string \| null` | Save dialog (opened in Rust, so the page cannot choose a path itself), then writes `{ text }` or `{ base64 }`; null when cancelled |
| `reanalyze() -> JobId` | Re-parse files whose mtime changed (Q27), as a job with the same events |
| `list_recent_projects() -> string[]` | Project roots opened before, most recent first (`recent-projects.json` in app data, 10 kept) |

The graph lives in Tauri managed state; only subgraphs cross IPC.

---

## 6. Frontend UX (Q24–Q26, Q28–Q31)

- **Progressive map (spec 6):** opening a project shows the **overview**, not a workflow. Nodes sit in role columns (ELK partitions; an edge against the order is still drawn); folders and files carry a role colour, a ▸ chevron expands only that node (an expanded folder becomes a group; double-click collapses), import edges have no label (hover lists the names; dashed = lazy). Double-click a file or folder opens its view; the file view puts the focused file in a centre group, files that use it on the left and files it calls on the right (double-click one to move there). Breadcrumbs (`Overview › controllers/ › admin.controller.ts › trace: list()`) and Back/Forward (toolbar, mouse buttons, Alt+←/→) walk a pure history of views. File/folder nodes open a details panel (path, role, exports, counts; Open file view, Open in VS Code, Reveal in Explorer); function details gain "Trace from here".
- **Sidebar:** an activity bar with four tabs: **Explorer** (default: the project's file tree, role dots on source files, unreached files dimmed with a hint, click opens the folder/file view, double-click opens VS Code, canvas selection reveals the item), entry points & search, cycles, language servers. Entry points grouped language → kind (main, route, command, test, …), search box, global function search ("use as root"), filters (language, show tests, show externals), cycles panel. "Language servers" panel: each server installed (path) or not, with one-click Install, install progress, and why it cannot be installed (Node.js missing).
- **Canvas:** React Flow + ELK `layered`, `elk.direction: RIGHT`. Edge label = step number; dashed = conditional; dotted = dispatch; violet = render (JSX component tree); badges ⟳ loop, ⏱ await, ↺ back-edge; heuristic edges visually de-emphasized.
- **Depth:** slider, default 5 (or unlimited); truncation shown as "+N more" stub node.
- **Grouping:** toolbar `none | file | class`; groups are ELK compound nodes; collapsed group = one summary node with aggregated edges, one per neighbour and direction (count badge on the summary node, no order labels; an all-back-edge aggregate is drawn as a ↺ return arc); double-click toggles. Class groups are the struct/trait/class/interface owning each method; free functions stay ungrouped.
- **Details panel:** opens on node click. Signature (read from the snippet), file:line, source snippet (`read_snippet`, project files only), incoming/outgoing lists from the graph on the canvas (clickable: selects and centres the node, expanding its collapsed group), "Open in VS Code" (`code -g file:line`, clear error when `code` is not on PATH).
- **Theme:** dark-first + light toggle, remembered in `localStorage` (first run follows the system). Colour by language; shape by kind (entry points: accent border + ▶; module: pill; class/struct/trait: rounded header).
- **Project:** one at a time; opening another shuts down LSPs; recent-projects list in app-data.
- **Export (Q29):** visible graph as SVG/PNG (`html-to-image`, framed on all its nodes, longest side capped at 8000 px) and `GraphData` JSON, named `<project>-<root>.<ext>`.

---

## 7. Scope & non-functional

- **Files (Q12):** `.rs`, `.py`, `.ts`, `.tsx`, `.js`, `.jsx`, `.mjs`.
- **Scale (Q11):** up to ~5k source files. Always skip `node_modules`, `target`, `.venv`, `venv`, `dist`, `build`, `__pycache__`, `.git` even if not git-ignored.
- **Testing (Q13):** test-first fixture tests in `codegraph-core` (snippet → `insta` JSON snapshot); light Vitest on layout adapter and grouping.
- **Packaging (Q30):** `pnpm tauri dev`; `pnpm tauri build` unsigned MSI/NSIS for personal use. No signing/updater in v1.
- **Deferred:** file watching, inheritance/import edges, macro expansion analysis, persistent analysis cache, multi-project tabs, signing/auto-update.

## 8. Delivery slices (Q12, Q32)

1. **Core + Rust analyzer** — workspace, IR, walker, Rust analyzer, heuristic resolver, petgraph (SCCs, back-edges, subgraph), fixture tests.
2. **Tauri shell + UI** — IPC commands/events, sidebar, ELK canvas, grouping, details panel, export.
3. **LSP resolver** — `codegraph-lsp`, server detection/install, rust-analyzer first, progressive edge upgrades, trust toggle.
4. **TypeScript analyzer** — TS/TSX/JS, JSX render edges, Express/Next/React entry points, tsserver.
5. **Python analyzer** — Python entry points, pyright.
