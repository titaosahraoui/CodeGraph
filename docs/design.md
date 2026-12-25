# Maintrail — Design

Maintrail is a desktop app (Tauri v2) that opens a local codebase (Rust, Python, TypeScript/JavaScript), statically analyzes it, and renders interactive **workflow graphs**: who calls whom, in what **execution order**, under what **control-flow context**, starting from detected **entry points**.

Status: design agreed 2026-12-02 (grilling session, decisions Q1–Q32 below). TypeScript graph-representation revisions (2026-12): see [typescript-graph-representation.md](./specs/typescript-graph-representation.md) and [ADR 0001](./adr/0001-import-edges-for-structural-views.md)–[ADR 0009](./adr/0009-workflow-trace-consistency.md).

---

## 1. Architecture

```text
maintrail/
├── Cargo.toml                      # workspace: crates/*, src-tauri
├── crates/
│   ├── maintrail-core/             # NO tauri / tokio dependency
│   │   ├── src/model.rs            # IR structs (serde, camelCase)
│   │   ├── src/analyzers/          # LanguageAnalyzer trait + rust.rs, python.rs, typescript.rs
│   │   ├── src/walk.rs             # ignore::WalkBuilder + rayon parse
│   │   ├── src/resolve/            # CallResolver trait + heuristic resolver
│   │   └── src/graph.rs            # petgraph assembly, SCCs, back-edges, subgraph
│   └── maintrail-lsp/              # thin LSP client (lsp-types + tokio::process), impl CallResolver
├── src-tauri/                      # IPC only: commands, events, managed state
└── src/                            # React + TypeScript UI
    ├── types/graph.ts              # mirrors the IR
    ├── layout/elkLayout.ts         # ELK layered, direction RIGHT, compound groups
    ├── layout/fileView.ts          # file view: compartments, promotion, Static declarations rail
    ├── layout/fileViewLayout.ts    # file view: stacked compartments, side columns, edge routes
    ├── layout/disclosure.ts        # what is folded in file views, for the session
    ├── details/                    # details panel: callers/callees, signature
    ├── sidebar/entryGroups.ts      # entry points filtered + grouped language → kind
    ├── components/{Sidebar,FlowNode,GraphCanvas,StaticDeclarationsRail,DetailsPanel}.tsx
    └── App.tsx
```

**Division of labour (Q14, revised by [ADR 0006](./adr/0006-extraction-tiering-and-lsp-scope.md)):** tree-sitter + core cross-file lookup (Pass 1) own 100% of structural identity — nodes, stable IDs, display labels, facets, compartments, call/wire/typeRef sites, evaluation order, control-flow contexts, and baseline metadata. For TypeScript, the LSP (Pass 2) is a bounded, read-only **resolution and type-enrichment oracle**: `textDocument/definition`, `textDocument/implementation` (dispatch, ≤5 impls), `textDocument/typeDefinition` (receiver/wrapper identity), and cached on-demand `textDocument/hover` (`quickinfo` return types). `documentSymbol`, `semanticTokens`, `references`, and `callHierarchy` are excluded. A definition outside the repo root — or under `<root>/node_modules/**` — ⇒ external (`SiteAnswer::External`). Rust and Python still use definition-only resolution. The [Rust and Python specification](./specs/rust-python-graph-representation.md) defines what replaces it.

**Resolver seam (Q19):** `maintrail-core` defines `CallResolver`; the heuristic resolver lives in core; `maintrail-lsp` implements the LSP resolver. Core tests use a fake resolver; real-server tests are `#[ignore]`.

---

## 2. Intermediate Representation

Serialized with `#[serde(rename_all = "camelCase")]`; enums lowercase.

```ts
type NodeKind =
  | "function" | "method" | "class" | "struct" | "trait" | "interface"
  | "typeAlias" | "enum" | "value" | "module" | "external";
type Archetype =
  | "component" | "hook" | "effect" | "handler" | "route"
  | "middleware" | "context" | "schema" | "test";
type ArchetypeConfidence = "syntax" | "heuristic" | "lsp";
type Directive = "client" | "server";
type EdgeKind = "call" | "instantiate" | "render" | "dispatch" | "wire" | "typeRef";
type FlowContext = "conditional" | "loop" | "callback";
type Resolution = "lsp" | "syntax" | "heuristic";
type EntryKind = "main" | "route" | "command" | "test" | "reactRoot" | "module";

interface CodeNode {
  id: string;               // relpath::Qualified.Path (always "/" separators)
  label: string;
  displayLabel?: string;    // human-facing label (ADR 0003); defaults to label
  kind: NodeKind;
  archetype?: Archetype;    // optional semantic role (ADR 0002)
  archetypeConfidence?: ArchetypeConfidence; // set when archetype is set
  language: "rust" | "python" | "typescript";
  filePath: string;         // repo-relative
  parentId?: string;        // enclosing class/struct/impl/module/object-value/component/hook node
  lineRange: [number, number];  // 1-based inclusive
  isEntryPoint: boolean;
  entryKind?: EntryKind;
  // Orthogonal facets (ADR 0002; default false / omitted for Rust & Python)
  isExported?: boolean;
  isDefaultExport?: boolean;
  isAsync?: boolean;
  directive?: Directive;
  isAmbient?: boolean;
  // Bounded display metadata (ADR 0003, ADR 0009; default omitted)
  summary?: string;
  signature?: string;
  ownerLabel?: string;
  overloadCount?: number;
  hasOutgoingTraversableEdge?: boolean; // for kind === "value" traceability checks
}

interface CallEdge {
  id: string;               // "<source>-><target>#<order>"
  source: string;
  target: string;
  order: number;            // 1-based, evaluation order within the caller
  edgeKind: EdgeKind;
  detail?: string;          // short cue e.g. "onClick", "use", "route", "extends", "Props" (ADR 0005)
  contexts: FlowContext[];  // outermost-first; [] = sequential (always [] for wire/typeRef)
  isAwaited: boolean;       // always false for wire/typeRef
  resolution: Resolution;
  isBackEdge: boolean;
}

interface Truncation { nodeId: string; hiddenCount: number; }   // "+N more" stubs from depth limit
interface GraphData { nodes: CodeNode[]; edges: CallEdge[]; cycles: string[][]; truncated?: Truncation[]; }
```

### Import edges, roles and structural views (spec 6, ADR 0001, ADR 0005, ADR 0008)

Beside symbol edges the analysis has file-to-file **import edges** `{ source, target, names, mode: "static" | "lazy" | "mixed", isTypeOnly }` (replacing `lazy: boolean`, merged by `(source, target, isTypeOnly)`), computed in core from TS/JS module imports (`FileAnalysis.module_imports`: static imports, re-exports, `require`, side-effect imports as value/`static`, and literal `import("…")` as `lazy`). An import is kept only when its specifier resolves to a project file: bare specifiers that match no tsconfig/jsconfig `baseUrl`/`paths` alias are libraries and dropped. Per **ADR 0005** (revising ADR 0001), **type-only imports are retained** with `isTypeOnly: true` and hidden by default behind a shared session-sticky `"Types"` toggle (also counting toward `reached()`), while an import landing on a barrel still follows to the defining file for default structural edges (literal barrel hits feed `reached()` directly). Specifier resolution reads the nearest tsconfig/jsconfig above the importing file (following `extends` inside the project) and is shared with the heuristic resolver. Rust and Python have no import edges yet: their structural views aggregate call edges by file until the [Rust and Python specification](./specs/rust-python-graph-representation.md) is implemented.

A **role** (`entry`, `middleware`, `router`, `controller`, `registry`, `service`, `repository`, `model`, `util`, `page`, `layout`, `component`, `hook`, `store`, `api`, `schema`, `config`, `types`, `barrel`, `other`, `mixed` — 21 total; `Role::Test` deferred per **ADR 0008**) is classified with precedence: (1) `overview_root` `Entry`, (2) whole-file shape (`barrel` for pure re-export files; `types` for `.d.ts` or declaration-only type files), (3) file-name stems/suffixes, (4) nearest enclosing folder name; a folder takes its own name's role, else the role all its files share, else `mixed`. Roles decide colour and left-to-right column only (`schema: 7`, `config: 8`, `types: 9`, `barrel: None`), never which edges exist. Per **ADR 0008**, entry roots split into `reachability_roots` (`Main`, `Module`, `ReactRoot`, `EntryKind::Route`, and Next.js App/Pages `page`/`layout`) and `overview_roots` (preferring `Main`/`Module`/`ReactRoot`, falling back to collapsed route/page folders when no single root exists).

Views (all in `maintrail-core::structure`): **overview** (overview entry files and their direct imports, folders standing in for files; `expanded` ids grow only themselves: a folder opens into the files reached plus a "+N more" stub, a file shows its own imports; `"Types"` off hides type-only edges and everything only they bring in; "+N more" leaves out `types` files hidden that way and counts the other files), **folder view** (direct files and sub-folders including in-folder `types`/`barrel` files, imports among them, one hop outside grouped by folder), **file view** (six uniform optional compartments — **Entry & Public API**, **Internal**, **Module init**, **Types & Contracts**, **Schemas, Contexts & Config**, **Re-exports** — with an outer-right **Static declarations rail**, edge-driven promotion onto the flow canvas, pure barrels rendering **Re-exports** only, and one-hop crossing-edge neighbours including `typeRef` when `"Types"` is on; see ADR 0004/0007), **project tree** (listed files with role and reached flag; ambient `.d.ts` stays `reached: false` factually and renders as `ambient` in **Explorer**), file and folder details (`ExportEntry[]`, split value/type counts, `literalImporterCount`, `unreachedCount`). The **workflow** is reached by "Trace from here".

### IR rules
- **Order (Q4, refined by ADR 0005/0009):** evaluation (post-order) order — in `a(b(), c())` the order is b=1, c=2, a=3. One edge **per site**; parallel symbol edges merge by **`(source, target, edgeKind)`** (not `(source, target)`). `conditional` merges via `every`; `loop`, `awaited`, `backEdge`, and `heuristic` merge via `some` (tracking `heuristicCount` / `totalCount` and deduplicated sorted `details`). Step numbers (`1, 4, 7`) appear only in **Workflow** (`wire` keeps source-order `order` integers); **File view** shows `×N` when `N ≥ 2`.
- **Contexts (Q3, refined by ADR 0004/0005):** `conditional` covers if/else, match/switch arms, ternary, `&&`/`||`/`?.` short-circuit, try/except/catch. (Rust `?` deferred: it would dash nearly every Rust edge — revisit after UI feedback.) `loop` covers for/while/loop and closures passed to iterator methods (`map`, `forEach`, `for_each`, `filter`, …). `callback` covers calls in any other closure (may never run), **except** `useMemo` bodies and downstream calls inside nested `effect` nodes drop redundant `callback`. `wire` and `typeRef` always keep `contexts: []` and `isAwaited: false`. Await is the orthogonal `isAwaited` flag.
- **Closures (Q5, revised by [ADR 0004](./adr/0004-file-view-decomposition-and-effect-nodes.md)):** in TypeScript/React, **`useEffect`/`useLayoutEffect` callbacks become real nested `CodeNode`s** (`archetype: "effect"`, `parentId`: enclosing component or hook) so side effects separate from synchronous render-time calls. Anonymous `useMemo`, anonymous `useCallback`, inline JSX event callbacks (`onClick={() => …}`), and other anonymous closures/lambdas get no node (their calls stay attributed to the enclosing named function/component). Named nested functions, arrow functions assigned to a `const`, and assigned `useCallback`/`memo`/`forwardRef`/`lazy` wrappers are real nodes (unwrapped per ADR 0002).
- **IDs (Q6, refined by ADR 0003):** `relpath::Qualified.Path`. Trait impls: `src/a.rs::Foo<Display>.fmt`. Remaining collisions get `@L<line>` in internal `id` only; human-facing `displayLabel` stays clean (`<module>` → `module init`, visual duplicates disambiguated with `:line`). TS overload signatures merge into the implementation (showing `N overloads` when `N ≥ 2`).
- **Edge kinds (Q7, Q21, Q23, revised by [ADR 0005](./adr/0005-edge-kinds-wire-and-type-dependencies.md) and [ADR 0012](./adr/0012-rust-python-relationships.md)):** closed 6-kind vocabulary with optional `detail` metadata — `instantiate` for `Foo()` / `new Foo` / Rust `Foo { .. }`, `Foo(..)` and payload enum variants (target = constructor, class/struct, or enum with variant `detail`; Rust `Foo::new()` is a `call` to `new`); `render` for JSX elements resolving to in-repo components; `dispatch` for trait/interface method calls (edge to declaration, plus ≤5 `textDocument/implementation` edges); `wire` for deferred/registration wiring (JSX event/handler props, deferred callback args, `Comp → effect`, `useContext(Ctx)`, Express pathless `app.use(mw)` / router mounts / route handlers, HOCs, `lazy()`); `typeRef` for compile-time declaration/signature/heritage refs (excluding `as` casts, local body annotations, and libraries; hidden behind `"Types"` toggle).
- **Externals (Q2):** dropped by default; optionally kept as `external` nodes grouped by module behind a UI toggle (off). In Rust, project macros are linked with `call`, and calls inside listed library macros are extracted syntactically (no macro expansion).
- **Module nodes (Q22, refined by ADR 0003/0004):** every non-barrel file with top-level calls/wiring gets a synthetic `relpath::<module>` node of kind `module` (displayed as `module init`). Pure barrels (`Role: barrel`) create **no** fabricated `<module>` node.
- **Cycles (Q9, refined by ADR 0005/0009):** `cycles` = Tarjan SCCs (size > 1 or self-loop), **excluding both `wire` and `typeRef`** so callbacks and recursive types do not masquerade as execution recursion. Back-edges (DFS from entry points, or from the root in **Workflow**) keep `wire` (not `typeRef`) and mark `isBackEdge` so ELK layout stays left-to-right without losing underlying `EdgeKind` identity.

---

## 3. Entry-point detection (Q22)

| Language | Detected entry points |
|---|---|
| Rust | `fn main`, `#[tokio::main]`, `#[actix_web::main]`, route attributes (`#[get]`, `#[post]`, `#[put]`, `#[delete]`, `#[patch]`, `#[route]`), `#[tauri::command]` |
| Python | `if __name__ == "__main__":` (marks the `<module>` node), FastAPI/Flask route decorators (`@app.get`, `@router.post`, `@app.route`, …) |
| TypeScript | `<module>` of `index.*` / `main.*`, Express `app.get/post/...(path, handler)` handlers, Next.js `app/**/route.ts` exported HTTP-verb functions and `pages/api/*` default export, React root: component passed to `createRoot(..).render(<X/>)` / `ReactDOM.render` |
| Tests | `#[test]`, `#[tokio::test]`, `test_*` / `Test*` classes, `describe`/`it`/`test` — `entryKind: "test"`, hidden behind "Show tests" |

TypeScript notes (revised by ADR 0003/0004/0005/0008): Express registrations **carrying a path** become synthetic route nodes (`relpath::GET /users`, `USE /users`, preserving raw expressions for dynamic paths), whose referenced handlers emit **`wire`** edges (an inline handler's body stays the route's own code). Pathless `app.use(mw)` creates **no** synthetic `USE *` route node — it stays inside **Module init** and emits `module init → mw` (`wire`); `USE *` applies solely as display formatting where a pathless middleware label is rendered. `app.use("/users", usersRouter)` emits `USE /users → usersRouter` (`wire`), and `usersRouter` emits `wire` edges (`route`/`use`) to registrations on that variable in its defining file. Next.js App Router `app/**/route.ts` exported HTTP-verb functions display as `VERB /derived/path` (dropping `(routeGroup)` folders, ignoring `default`); Pages API `pages/api/*` default exports display as `ANY /derived/path` (never fabricating `GET`); `page`/`layout` files count as `reachability_roots`. The React root is marked after resolution: the render site of `<X/>` inside the root `render(..)` makes its resolved target the `reactRoot` entry, wherever it is defined. A Tauri front end's `invoke("cmd", ..)` is a call to the Rust `#[tauri::command] fn cmd`, so UI flows continue into the backend.

---

## 4. Language servers (Q1, Q15–Q20)

- **Servers:** rust-analyzer, pyright (`pyright-langserver --stdio`), typescript-language-server.
- **Acquisition (Q15):** detect on PATH / app-data dir; if missing, one-click install into app-data (rust-analyzer from GitHub release; pyright and typescript-language-server via `npm`, requires Node on PATH).
- **Fallback (Q16):** missing/crashed/timed-out server ⇒ heuristic resolver for that language (`resolution: "heuristic"`), banner in UI. Analysis never fails because of an LSP.
- **Heuristic resolver order:** same-file symbol → imported symbol (`use` / `import` / `from x import y`) → `self`/`this` method of the enclosing class → unique global name match → unresolved (dropped).
- **Safety (Q17):** default `cargo.buildScripts.enable=false`, `procMacro.enable=false`, no tsserver plugins. Per-project **"Trust this project"** toggle re-enables them.
- **Instances (Q20):** one server per language per opened folder; rust-analyzer `linkedProjects` = all top-level `Cargo.toml`s; tsserver discovers tsconfigs; pyright rooted at the folder, no venv config. Servers stay warm while the project is open.
- **Readiness:** wait for the server's indexing `$/progress` to end (rust-analyzer: `experimental/serverStatus` quiescent) before trusting definitions. Requests are pipelined (32 in flight) with a per-request timeout; a server that answers none of its requests, or times out 8 times in a row, counts as timed out.
- **Answers:** a definition in a project file maps to the innermost node containing its line (`SymbolIndex::definition_at`). One outside the project root — or under `<root>/node_modules/**` (ADR 0006) — is external (`SiteAnswer::External`): the call has no edge, and a heuristic edge for it is removed. One inside the root but on no node (an `impl` line, a `const`), or no answer at all, leaves the site's heuristic resolution as it was. A trait/interface method declaration target makes the call a `dispatch` edge; `textDocument/implementation` adds a `dispatch` edge per implementation when there are ≤5. For TypeScript (Pass 2, ADR 0006), `call`/`instantiate`/`render`/`dispatch`/`wire` sites all query LSP (`definition`, plus `typeDefinition` when receiver/wrapper identity needs verification), while `typeRef` and untagged `ImportEdge` bindings query LSP only when ambiguous/unresolved after Pass 1 core lookup. Pass 2 never creates, deletes, or re-IDs `CodeNode`s, never mutates `kind`/`displayLabel`/`facets`/compartment membership, and updates confidence strictly monotonically (`heuristic` < `syntax` < `lsp`, keeping already-verified `lsp` answers on mid-run crash/timeout).
- **Trust storage:** `trusted-projects.json` in app data (project roots). Untrusted rust-analyzer also has `checkOnSave` off, since checking runs build scripts.
- **TypeScript server:** files open with their own `languageId` (`typescriptreact`, `javascript`, `javascriptreact`); every TS/JS file with any queued Pass 2 site opens before the first request and readiness is awaited again (`ensure_open`, ADR 0006), since tsserver loads a project only when a file of it opens. It runs the `typescript` installed beside it (`typescript@6`: TypeScript 7 is the native port, without `tsserver.js`), as `tsserver.path` when untrusted (`plugins: []`, `disableAutomaticTypingAcquisition: true`), as `tsserver.fallbackPath` (the project's own first) when trusted. With no bundled TS 6 found, an untrusted project falls back to Pass 1 heuristics with `FallbackReason::Untrusted` (never running the project's `node_modules` TypeScript or tsconfig plugins); TS 7-only projects without bundled TS 6 report a clear TS 6 requirement message under `failed`. A definition inside the caller (or a function around it), away from its first line, is a local (a hook's setter, a parameter): returns `SiteAnswer::External` (ADR 0006, no edge). `new C()` answered with the class goes to its constructor. `textDocument/hover` runs only lazily and cached per `nodeId` via `get_hover_signatures(nodeIds)` for unannotated callable/`value` symbols lacking TSDoc `summary`.
- **Install locations:** `<app data>/servers/rust-analyzer/rust-analyzer(.exe)`; npm servers under `<app data>/servers/node` (`npm install --prefix … --ignore-scripts`). A `rust-analyzer` whose `--version` fails (a rustup proxy without its component) does not count as installed.

---

## 5. IPC (Q8, Q18)

| Command / event | Purpose |
|---|---|
| `analyze_project(rootPath) -> JobId` | Starts analysis in `spawn_blocking` (walk + rayon parse), then LSP resolution; returns at once. One job at a time: starting one cancels the running one. On success the project replaces the open one, with the heuristic graph, and the job runs on into its language-server stage (progress `indexing` → `resolving` → `done`, `edges-resolved` batches, `metadata-upgraded`, then `resolver-status`); cancelling it then keeps the project and stops the servers' work |
| `set_project_trust(trusted) -> JobId` | Remembers whether the open project may run its code in its servers, then re-analyzes it with restarted servers |
| `list_language_servers() -> ServerInfo[]` | Each server: `{ language, name, path?, installBlocker? }` (blocker: Node.js missing) |
| `install_language_server(language)` | Installs into app data; event `servers://install-progress` `{ language, message, fraction? }`. Stops the open project's servers so the next analysis finds it |
| event `analysis://progress` | `{ jobId, phase: walking\|parsing\|indexing\|resolving\|done, done, total }` |
| event `analysis://snapshot` | `{ jobId, revision, project }`: entry points + stats (`fileCount`, `nodeCount`, `edgeCount`, `heuristicEdgeCount`, `trusted`), heuristic edges available |
| event `analysis://edges-resolved` | `{ jobId, revision, upgraded, added, removed, edgeCount, heuristicEdgeCount }`: batches (~300 ms) of changed edges as LSP answers arrive, after the snapshot |
| event `analysis://metadata-upgraded` | `{ jobId, revision, nodes, importEdges }`: fires once per completed language pass (or before `resolver-status` on partial fallback) to apply monotonic `archetype`/`archetypeConfidence` and implicit `isTypeOnly` `ImportEdge` updates atomically (ADR 0006) |
| event `analysis://resolver-status` | `{ jobId, revision, languages: [{ language, server, answered, total, fallback?: { reason: missing\|crashed\|timedOut\|failed\|untrusted, message } }] }`, once the servers are done (not when cancelled) |
| event `analysis://error` | `{ jobId, message }`: unreadable folder or failed analysis; the open project stays |
| event `analysis://cancelled` | `{ jobId }`. A job ends with exactly one of snapshot, error, cancelled |
| `cancel_analysis(jobId)` | Cancel the job (checked per walked entry, per parsed file and between phases) |
| `list_entry_points() -> CodeNode[]` | From managed state |
| `search_nodes(query, limit?) -> CodeNode[]` | "Use any function as root": symbols matching the shared `isTraceableRoot` predicate (ADR 0009), matching `displayLabel` and qualified `ownerLabel.label`, exact matches first, then prefix, then substring (default limit 50) |
| `get_workflow(rootId, maxDepth?) -> GraphData` | Grouping-independent downstream subgraph from cached petgraph following `call`/`instantiate`/`render`/`dispatch`/`wire` (never `typeRef` or non-callable `context`/`schema` targets; uniform 1-hop counting; `hasOutgoingTraversableEdge` set on `value` nodes; ADR 0009) |
| `get_full_graph() -> GraphData` | Full graph (UI collapses by file above ~1,500 nodes) |
| `get_overview(expanded) -> MapView` | Overview entry files + one hop; `expanded` = node ids (`dir:…`, `file:…`) opened by the user. Nodes `{ id, kind: file\|folder\|more, label, path, role, fileCount, fileCountTypesOff?, expandable, expanded, parentId?, outside, typeOnly, unreached, directive?, summary? }`, edges `{ id, source, target, names, mode: static\|lazy\|mixed, isTypeOnly }` merged by `(source, target, isTypeOnly)` (ADR 0005/0008). Type-only edges are always sent; `typeOnly` marks the nodes only they bring in, which the UI hides with them while `"Types"` is off; a "+N more" stub then shows `fileCountTypesOff` |
| `get_folder_view(path) -> MapView` | One folder: direct files (incl. `types` and `barrel`), imports among them, one hop outside grouped by folder. Members never carry `typeOnly`; `unreached` flags the ones no entry reaches (not ambient `.d.ts` or tests; a sub-folder when none of its files is reached) |
| `get_file_view(path) -> FileView` | `{ filePath, role?, nodes, outgoing, incoming, edges, isBarrel, reExports, wiringValues }`: definitions (incl. nested `effect`, declarations, `hasOutgoingTraversableEdge`), re-exports as `ExportEntry[]`, whether the file is nothing but those (`isBarrel`, true for a root `index.ts` whose role is `entry`), ids of its **wiring values**, neighbours in other files (plus one-hop `typeRef` neighbours when `"Types"` is on), and all 6 edge kinds |
| `get_hover_signatures(nodeIds) -> { revision, signatures }` | Cached on-demand `textDocument/hover` enrichment for unannotated callable/`value` symbols lacking TSDoc `summary` (strictly `→ ReturnType`; `{}` silently in fallback modes; invalidated on `reanalyze` / trust change; ADR 0006) |
| `get_project_tree() -> TreeEntry[]` | Explorer, short paths and file-level directive chips: `{ path, isDir, isSource, role?, reached, directive? }` for every listed file and folder (ambient `.d.ts` stays `reached: false` factually and renders tagged `ambient`) |
| `get_file_details(path)` / `get_folder_details(path)` | Role, `exports: ExportEntry[]`, split `valueImportCount`/`typeImportCount`/`valueImporterCount`/`typeImporterCount`, optional `literalImporterCount` (barrels); folder `fileCount`, roles, and `unreachedCount` (excl. ambient `.d.ts` and tests) (ADR 0008) |
| `read_snippet(filePath, lineRange) -> string` | Details panel |
| `open_in_editor(filePath, line)` | `code -g file:line` |
| `save_export(fileName, contents) -> string \| null` | Save dialog (opened in Rust, so the page cannot choose a path itself), then writes `{ text }` or `{ base64 }`; null when cancelled |
| `reanalyze() -> JobId` | Re-parse files whose mtime changed (Q27), as a job with the same events |
| `list_recent_projects() -> string[]` | Project roots opened before, most recent first (`recent-projects.json` in app data, 10 kept) |

The graph lives in Tauri managed state; only subgraphs cross IPC.

---

## 6. Frontend UX (Q24–Q26, Q28–Q31)

- **Progressive map (spec 6, revised by ADR 0003/0004/0007/0008/0009):** opening a project shows the **overview**, not a workflow. Nodes sit in role columns (ELK partitions; an edge against the order is still drawn) using fixed `224×72` 3-band **node cards**, theme-paired 7-family `ROLE_COLORS` (+ neutral `other`/`mixed`), and `GroupNode` `role-dot` headers; a ▸ chevron expands only that node (double-click collapses). Import edges have no label (hover lists names + empty-`names` hints): value edges are neutral high-contrast (`static` solid, `lazy` dashed `6 4`, `mixed` dash-dot `8 3 2 3`), while type-only edges reuse the hairline `typeRef` swatch (hollow triangle: `static` dashed `3 4`, `lazy` dotted `1.5 3.5`, `mixed` dash-dot `5 3 1.5 3`) behind one shared session-sticky **`"Types"`** toggle (default OFF; disabled with tooltip in **Workflow**). Structural views include a collapsed `"Legend"` popover. Double-click a file or folder to open its view; **File view** puts the focused file in a centre box (`Used by` left, one-hop callees right), with an outer-right collapsible `272px` **Static declarations rail** outside React Flow (`1100px` pane-width breakpoint), edge-driven promotion into true compartment headers, pure barrels full-width (**Re-exports** only), and soft auto-collapse thresholds (**Internal** `> 8`, `Hooks & state` `> 6`, rail `> 12`/compartment). Breadcrumbs (`Overview › controllers/ › admin.controller.ts › trace: <displayLabel>`) and Back/Forward (toolbar, mouse buttons, Alt+←/→) walk view history; jumping **Workflow ↔ File view** preserves `panelNodeId` when the symbol lives in the target file. `MapDetailsPanel` shows sorted `ExportEntry[]` mini rows and split value/type counts.
- **Sidebar:** an activity bar with four tabs: **Explorer** (default: project file tree, theme-paired role dots on source files, unreached non-ambient files dimmed with a hint, unimported ambient `.d.ts` tagged `ambient`, click opens folder/file view, double-click opens VS Code, canvas selection reveals the item), entry points & search (shared `isTraceableRoot` predicate + ADR 0003 mini rows), cycles (ADR 0003 qualified **display labels** + muted `"Execution cycles only; wire callbacks and types excluded"` note), language servers. Entry points grouped language → kind (main, route, command, test, …), search box, global traceable-symbol search ("use as root"), filters (language, show tests, show externals). "Language servers" panel: each server installed (path) or not, with one-click Install, install progress, and why it cannot be installed (Node.js missing), plus `untrusted` fallback status.
- **Canvas:** React Flow + ELK `layered`, `elk.direction: RIGHT`, fixed `224×72` 3-band **node cards** (ADR 0003). Collision-free 6-kind edge encodings (ADR 0007): `call` solid blue + filled triangle; `render` solid violet + filled triangle; `instantiate` solid green + hollow diamond start + filled triangle; `dispatch` dotted (`1.5 4`) yellow + open chevron; `wire` short-dash (`4 3`) teal + hollow circle start + open chevron; `typeRef` hairline dashed (`3 4`, `0.78`) + hollow triangle. `conditional` applies `6 4` dashed (`6 3 1.5 3` dash-dot on `dispatch`). `isBackEdge` uses orange-coral (`#fb923c`/`#c2410c`) overhead return arc + `↺` preserving underlying `EdgeKind` geometry. Full-heuristic edges fade (`opacity: 0.6`); partial-heuristic edges stay full opacity with a hollow-dotted `?` ring badge. **Workflow** shows step numbers + `⟳`/`⏱`/`↺` (`wire` has no `⟳`/`⏱`); **File view** shows `×N` (`N ≥ 2`) + `⟳`/`⏱` without step numbers. Both views include a collapsed `"Legend"` popover beside React Flow `Controls`.
- **Depth:** slider, default **`7`** (was `5`; or unlimited), disabled outside **Workflow**; truncation shown as "+N more" stub node (excluding `typeRef` and skipped non-callable `wire` targets).
- **Grouping:** toolbar `None | File | Container` (renamed from `class`, default `None`, disabled outside **Workflow** while remembering selection in session; ADR 0009). `Container` matches nearest enclosing `class`, `interface`, `struct`, `trait`, object-literal `value`, or `component`/`hook` with ≥1 child in the trace; orphan `parentId` ancestors are excluded outside `Container`, and `Comp → effect` renders as a sibling card inside `group:container:<id>`. Collapsed group = one summary node with crossing edges merged per **`(source, target)`** across all Workflow-visible edge kinds (`×N` badge, per-kind hover breakdown, orange-coral `↺ ×N` when every crossing is a back-edge); double-click toggles, except on a `File` group's header, where it opens the **File view** (its chevron collapses it).
- **Details panel:** opens on node click. Full facets/facts (`ambient`, `heuristic`, `deprecated`), fixed signature (+ cached on-demand `hover` `→ ReturnType`), overload list, `file:line`, source snippet (`read_snippet`, project files only), `Called by`/`Calls` as ADR 0003 mini symbol rows (shortest unique trailing path suffix + `:line`, step numbers in **Workflow** only, `×N`/concise `detail` in **File view**; clickable: selects and centres the node, expanding its collapsed group), `"Open file view"`, `"Trace from here"` (gated by `isTraceableRoot`), and "Open in VS Code" (`code -g file:line`, clear error when `code` is not on PATH).
- **Theme:** dark-first (`Dark Modern`) + light toggle (`Light Modern`), remembered in `localStorage` (first run follows the system). On TypeScript canvases, **7 WCAG-AA semantic color families** replace language-only coloring (paired with shape, border, and glyph redundancy; ADR 0007); Rust/Python retain language coloring until the [Rust and Python specification](./specs/rust-python-graph-representation.md) is implemented.
- **Project:** one at a time; opening another shuts down LSPs; recent-projects list in app-data.
- **Export (Q29, refined by ADR 0009):** visible graph as SVG/PNG (`html-to-image`, framed on all its nodes, longest side capped at 8000 px) and `GraphData` JSON (excluding orphan `parentId` ancestors outside `Container` mode), named `<project>-<sanitized-displayLabel>.<ext>`.

---

## 7. Scope & non-functional

- **Files (Q12):** `.rs`, `.py`, `.ts`, `.tsx`, `.js`, `.jsx`, `.mjs`.
- **Scale (Q11):** up to ~5k source files. Always skip `node_modules`, `target`, `.venv`, `venv`, `dist`, `build`, `__pycache__`, `.git` even if not git-ignored.
- **Testing (Q13):** test-first fixture tests in `maintrail-core` (snippet → `insta` JSON snapshot); light Vitest on layout adapter and grouping.
- **Packaging (Q30):** `pnpm tauri dev`; `pnpm tauri build` unsigned MSI/NSIS for personal use. No signing/updater in v1.
- **Specified, not built yet:** Rust and Python import edges, taxonomy, labels, views and server upgrades, plus one selection across views in every language ([specification](./specs/rust-python-graph-representation.md)).
- **Deferred:** AI/LLM summaries, extra frameworks (Angular, Vue, Svelte, NestJS decorators, GraphQL/Prisma codegen), `Role::Test`, native TypeScript 7 LSP migration (`tsgo lsp -stdio` / `tsc --lsp --stdio`), file watching, inheritance edges beyond `typeRef`, macro expansion analysis, persistent analysis cache, multi-project tabs, signing/auto-update.

## 8. Delivery slices (Q12, Q32)

1. **Core + Rust analyzer** — workspace, IR, walker, Rust analyzer, heuristic resolver, petgraph (SCCs, back-edges, subgraph), fixture tests.
2. **Tauri shell + UI** — IPC commands/events, sidebar, ELK canvas, grouping, details panel, export.
3. **LSP resolver** — `maintrail-lsp`, server detection/install, rust-analyzer first, progressive edge upgrades, trust toggle.
4. **TypeScript analyzer** — TS/TSX/JS, JSX render edges, Express/Next/React entry points, tsserver.
5. **Python analyzer** — Python entry points, pyright.
