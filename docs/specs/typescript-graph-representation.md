# TypeScript Graph-Representation Specification (Handoff)

> Status: **Decision-complete handoff spec** (2026-12), consolidating [ADR 0001](../adr/0001-import-edges-for-structural-views.md)–[ADR 0009](../adr/0009-workflow-trace-consistency.md), [GLOSSARY.md](../../GLOSSARY.md), and [design.md](../design.md). No production code changes belong to this effort; implementation tickets execute directly from this index and its linked ADRs.

## 1. Authoritative sources

| Concern | Primary source |
| --- | --- |
| Domain vocabulary & avoid-lists | [GLOSSARY.md](../../GLOSSARY.md) |
| Import vs call split & barrel-following | [ADR 0001](../adr/0001-import-edges-for-structural-views.md) (revised by ADR 0005) |
| 3-layer node taxonomy (`kind`, `archetype`, facets) | [ADR 0002](../adr/0002-three-layer-node-taxonomy.md) |
| 3-band **node card**, naming, **summary line**, mini rows | [ADR 0003](../adr/0003-canonical-node-card-and-naming.md) |
| **File view** compartments, `effect` nodes, **Library** | [ADR 0004](../adr/0004-file-view-decomposition-and-effect-nodes.md) |
| 6-kind `EdgeKind`, `wire`, `typeRef`, parallel merging | [ADR 0005](../adr/0005-edge-kinds-wire-and-type-dependencies.md) |
| Pass 1 / Pass 2 extraction split, LSP oracle (Q14) | [ADR 0006](../adr/0006-extraction-tiering-and-lsp-scope.md) |
| Split-rail layout, 7 WCAG-AA families, edge & disclosure tokens | [ADR 0007](../adr/0007-visual-encoding-layout-and-disclosure.md) |
| Structural views, 21 roles, `ImportEdge` matrix, exports, roots | [ADR 0008](../adr/0008-structural-view-alignment.md) |
| **Workflow**, `Group: Container`, `isTraceableRoot`, `Cycles` | [ADR 0009](../adr/0009-workflow-trace-consistency.md) |
| System architecture, non-TS rules, baseline IPC | [design.md](../design.md) |
| Research & prototype inputs (non-merged branches) | [`code-graph-notation`](https://github.com/titaosahraoui/Maintrail/blob/research/code-graph-notation/docs/research/code-graph-notation.md), [`ts-react-static-signals`](https://github.com/titaosahraoui/Maintrail/blob/research/ts-react-static-signals/docs/research/ts-react-static-signals.md), [`codegraph-ts-gaps`](https://github.com/titaosahraoui/Maintrail/blob/research/codegraph-ts-gaps/docs/research/codegraph-ts-gaps.md), [`file-view-prototype.html`](https://github.com/titaosahraoui/Maintrail/blob/prototype/file-view-mockups/src/components/file-view-prototype.html) |

Where an earlier ticket draft or `design.md` sentence differs from a later ADR, the linked ADR governs (specifically: ADR 0004 supersedes `design.md` Q5 and synthetic `USE *` nodes; ADR 0005 revises ADR 0001's type-only import drop; ADR 0006 revises `design.md` Q14; ADR 0008 defines final `ExportEntry[]`; ADR 0009 governs `DetailsPanel` `Called by`/`Calls` shortest-unique-trailing-path display and `isTraceableRoot`).

---

## 2. Intermediate Representation (IR)

All structs serialize `camelCase` (`#[serde(rename_all = "camelCase")]`); optional TS-only fields default to `None`/`false` so Rust and Python remain untouched ([ADR 0002](../adr/0002-three-layer-node-taxonomy.md), [ADR 0003](../adr/0003-canonical-node-card-and-naming.md), [ADR 0005](../adr/0005-edge-kinds-wire-and-type-dependencies.md), [ADR 0008](../adr/0008-structural-view-alignment.md), [ADR 0009](../adr/0009-workflow-trace-consistency.md)).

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
type ImportMode = "static" | "lazy" | "mixed";
type FallbackReason = "missing" | "crashed" | "timedOut" | "failed" | "untrusted";

type Role =
  | "entry" | "middleware" | "router" | "controller" | "registry"
  | "service" | "repository" | "model" | "util" | "page" | "layout"
  | "component" | "hook" | "store" | "api" | "schema" | "config"
  | "types" | "barrel" | "other" | "mixed"; // 21 total; Role::Test deferred
```

Key record extensions (mirrors `crates/maintrail-core/src/model.rs`, `src/types/graph.ts`, `src/types/structure.ts`):

- **`CodeNode`:** keeps `id`, `label`, `kind`, `language`, `filePath`, `parentId?`, `lineRange`, `isEntryPoint`, `entryKind?`; adds `displayLabel?`, `archetype?`, `archetypeConfidence?`, `isExported?`, `isDefaultExport?`, `isAsync?`, `directive?`, `isAmbient?`, `summary?`, `signature?`, `ownerLabel?`, `overloadCount?`, and `hasOutgoingTraversableEdge?` (for `kind === "value"` traceability consistency).
- **`CallEdge`:** keeps `id`, `source`, `target`, `order`, `edgeKind`, `contexts`, `isAwaited`, `resolution`, `isBackEdge`; adds `detail?: string` (short cue such as `onClick`, `use`, `route`, `mount`, `extends`, `implements`, `memo`, `withAuth`, `Props`).
  - `wire` and `typeRef` always have `contexts: []` and `isAwaited: false`.
  - Parallel symbol edges merge by **`(source, target, edgeKind)`**: `conditional` = `every`; `loop`, `awaited`, `backEdge`, `heuristic` = `some`; merged payload tracks `heuristicCount`, `totalCount`, and deduplicated sorted `details` ([ADR 0005](../adr/0005-edge-kinds-wire-and-type-dependencies.md)).
- **`ImportEdge` / `MapEdge`:** `{ id, source, target, names, mode: ImportMode, isTypeOnly: boolean }` (replacing `lazy: boolean`), merged by **`(source, target, isTypeOnly)`**. Side-effect imports (`import "./setup"`, empty `names`) are value / `static` ([ADR 0005](../adr/0005-edge-kinds-wire-and-type-dependencies.md), [ADR 0008](../adr/0008-structural-view-alignment.md)).
- **`ExportEntry`:** `{ nodeId?, label, kind, archetype?, archetypeConfidence?, isDefault, isTypeOnly, isAmbient, fromPath?, originalName?, line? }` ([ADR 0008](../adr/0008-structural-view-alignment.md)).
- **`FileDetails`:** replaces `exports: string[]` with sorted `exports: ExportEntry[]`, splits counts into `valueImportCount`, `typeImportCount`, `valueImporterCount`, `typeImporterCount`, and adds optional `literalImporterCount` for `Role: barrel` ([ADR 0008](../adr/0008-structural-view-alignment.md)).
- **`FolderDetails`:** adds `unreachedCount` excluding ambient `.d.ts` and test files ([ADR 0008](../adr/0008-structural-view-alignment.md)).
- **Versioning:** every analysis snapshot, delta event, and `get_hover_signatures` response carries monotonic `revision: number` ([ADR 0006](../adr/0006-extraction-tiering-and-lsp-scope.md)).

Taxonomy invariants ([ADR 0002](../adr/0002-three-layer-node-taxonomy.md)):
- `archetype` precedence: `test` → `route` → `middleware` → `context` → `schema` → `effect` → `component` → `hook` → `handler` → `None`.
- Wrappers unwrap for classification (`memo`/`forwardRef` → `function`/`component`, assigned `useCallback` → `function`/`handler` when event-named/event-wired, `lazy(() => import(…))` → `value`/`component`). `const app = express()` / `Router()` stay `value` / `None`.
- No `pure` facet; `isExported` and `isDefaultExport` are independent booleans; `isAmbient` marks `declare …` / `.d.ts` only (not `export type { Foo }`).

---

## 3. Extraction tiers & LSP oracle

Full rationale and edge cases in [ADR 0006](../adr/0006-extraction-tiering-and-lsp-scope.md).

- **Pass 1 (tree-sitter + core cross-file lookup):** complete, offline/untrusted baseline owning 100% of `CodeNode`s, stable `id`s, `displayLabel`, 5 facets, initial `archetype` + `archetypeConfidence` (`syntax` | `heuristic`), `summary`, annotated `signature`, `ownerLabel`, `overloadCount`, `Hooks & state`, custom hook `Returns`, all 6 compartments, `FileDetails.exports`, file `Role`, explicit + core-inferred `ImportEdge`s, and all 6 site families (`resolution: "heuristic"`).
- **Pass 2 (`typescript-language-server` + bundled `typescript@6`, revising Q14):**
  - **Allowed LSP 3.17 requests:** `textDocument/definition`, `textDocument/implementation` (`dispatch`, ≤5 impls), `textDocument/typeDefinition` (receiver/wrapper verification), and cached on-demand `textDocument/hover` (`→ ReturnType` only).
  - **Excluded:** `documentSymbol`, `semanticTokens`, `references`, `callHierarchy`.
  - **Site scope:** all `call`, `instantiate`, `render`, `dispatch`, and `wire` sites query LSP; `typeRef` and untagged `ImportEdge` bindings (when `verbatimModuleSyntax` is off) query LSP only when ambiguous/unresolved after Pass 1. `ensure_open` opens every TS/JS file with any queued Pass 2 site.
  - **Anti-flicker & monotonicity:** Pass 2 never creates, deletes, or re-IDs `CodeNode`s and never mutates `kind`, `displayLabel`, `facets`, or compartment membership. Confidence moves strictly forward (`heuristic` < `syntax` < `lsp`); `heuristic` archetype changes only on positive contradiction. Mid-run `crashed`/`timedOut` keeps all already-verified `lsp` answers.
  - **Trust & fallbacks:** untrusted + bundled TS 6 runs safely (`tsserver.path`, `plugins: []`, `disableAutomaticTypingAcquisition: true`); untrusted without bundled TS 6 uses `FallbackReason::Untrusted`; TS 7-only projects without bundled TS 6 report a TS 6 requirement message under `failed`. No view disappears in any fallback mode.
  - **Required correctness fixes:** `<root>/node_modules/**` → `Place::Outside` (`SiteAnswer::External`); local-variable/parameter/setter guard → `SiteAnswer::External` instead of `Ok(None)`.

---

## 4. Naming, node cards & summary line

Full rules in [ADR 0003](../adr/0003-canonical-node-card-and-naming.md), location refinement in [ADR 0009](../adr/0009-workflow-trace-consistency.md), and `USE *` / effect rules in [ADR 0004](../adr/0004-file-view-decomposition-and-effect-nodes.md).

- **3-band node card:** Band 1 = monochrome SVG/codicon glyph + **display label** + ≤2–3 bounded modifier chips; Band 2 = identity tag (`archetype`, else `node kind`, or file/folder `Role`) + scoped location; Band 3 = optional single muted **summary line**.
- **Display label vs `id`:** `<module>` → `module init`; Next.js App Router → `VERB /derived/path` (dropping `(routeGroup)`, ignoring `default`); Pages API → `ANY /derived/path` (never fabricating `GET`); Express route (with path) → `VERB /path` or raw dynamic expression (pathless `app.use(mw)` creates **no** synthetic `USE *` node — `USE *` is display formatting only); anonymous `export default` → `default (<stem>)` (or `default (<parent>/<stem>)` for `index`/`page`/`layout`/`route`); named default keeps identifier + `default` chip; nested members/handlers/effects/tests unqualified inside parent frame and qualified standalone (`Comp.handleClick`, `User.greet`, `Suite › test name`); overloads merge with `N overloads` when `N ≥ 2`; duplicate labels disambiguate with `:line` (`@L<line>` stays internal to `id`).
- **Effects & hooks:** `useEffect`/`useLayoutEffect` → inner function name or `effect (on deps)` / `effect (on mount)` / `effect (every render)`; `useMemo`/anonymous `useCallback` get no standalone node (assigned `useCallback` unwraps per ADR 0002; `useMemo` appears as a `Hooks & state` row only).
- **Scoped location:** shortest unique trailing path suffix across analyzed source files. **File view** headers show suffix (`(this file)` on centre) with `:line` on intra-file cards; **Workflow** puts `<trailing-path>:<line>` on Band 2 in `None`/`Container` modes and `:<line>` in `File` mode; **Search** shows full repo-relative `path:line`; **`DetailsPanel` `Called by`/`Calls`** shows shortest unique trailing path suffix + `:line` (full repo-relative path in tooltip).
- **Summary line priority:** (1) TSDoc/JSDoc opening prose (before blank line/`@tag`, `@deprecated` separate), (2) archetype-specific cue (`route`, `effect`, `component`, `context`/`schema`, `test`, compact signature, type/value preview), (3) omit when redundant. Never overwrite TSDoc prose with `hover`.
- **Shared mini symbol row:** reused by **Search**, `MapDetailsPanel` `exports`, and `DetailsPanel` `Called by`/`Calls`.
- **Chips & cues:** `▶` strictly for `entryKind` (`entry` files in structural views); `async` on async callables; file-level `"use client"`/`"use server"` on file headers/cards (repeated on symbol cards only for inline actions or multi-boundary ungrouped **Workflow** traces); `ambient` dashed border; `heuristic` hollow dotted ring without fading the card.

---

## 5. View contracts

### File view ([ADR 0004](../adr/0004-file-view-decomposition-and-effect-nodes.md), [ADR 0005](../adr/0005-edge-kinds-wire-and-type-dependencies.md), [ADR 0007](../adr/0007-visual-encoding-layout-and-disclosure.md))

- **Six optional compartments (empty omitted):** (1) **Entry & Public API**, (2) **Internal**, (3) **Module init**, (4) **Types & Contracts**, (5) **Schemas, Contexts & Config**, (6) **Re-exports**.
- **Outer-right split rail:** collapsible `272px` **Static declarations rail** flex pane *outside* React Flow (left of `DetailsPanel`), holding unpromoted compact rows from **Types & Contracts**, **Schemas, Contexts & Config**, and mixed-file **Re-exports**; omitted when 0 unpromoted rows remain. Breakpoint driven by **File view** pane width (`ResizeObserver` / container query): docked at `>= 1100px`, overlay drawer chip (`Decl · N`, `min(272px, 85%)`, `Esc`/toggle/outside click) below `1100px`.
- **Edge-driven promotion:** declarations participating in any visible edge move onto the centre flow box as full 3-band cards under their real compartment heading (never capped or hidden), with a subtle ring + tooltip naming the promoting edge.
- **Component / hook / server / barrel specifics:**
  - Components/hooks with nested child `CodeNode`s (`effect`, named handlers, assigned `useCallback`, hook-returned fns) render as containers; leaf components/hooks stay flat.
  - Non-effect built-in hooks and custom `use*` calls share one collapsible `Hooks & state` strip; `useMemo` and `effect` bodies drop redundant `FlowContext::Callback`; custom hooks add a compact `Returns` line; inline JSX callbacks stay attributed to the enclosing component (`Events` in `DetailsPanel`); intrinsic DOM tags omitted; no `JSX` compartment.
  - Object-literal controllers/services nest `method` children under their `value` node; pathless `app.use(mw)` stays in **Module init** emitting `module init → mw` (`wire`); `app.use("/users", router)` emits `USE /users → router` (`wire`) and `router` emits `wire` (`route`/`use`) to its registered routes/middleware; `withAuth(Card)` / `memo(Card)` / `lazy()` emit `wire`.
  - **Pure barrels (`Role: barrel`):** no `<module>` node, no `Used by`/`Callees` columns or rail; render **Re-exports** full-width with muted semantics note. Local `export { localFn }` stays in **Entry & Public API**; import-then-export goes in **Re-exports**.
- **Neighbours:** `Used by` (left) and one-hop callees (right) show crossing-edge symbols only (including one-hop `typeRef` neighbours when `"Types"` is on).
- **Disclosure defaults & persistence:** `Hooks & state` expanded (auto-collapse `> 6` rows), **Internal** expanded (auto-collapse `> 8` unpromoted nodes), rail open when non-empty (cap `12` rows/compartment behind `"Show N more"`), `"Types"` off. `"Types"` and rail states are session-sticky; per-file auto-collapse remembers manual overrides for the session.

### Structural views & Explorer ([ADR 0001](../adr/0001-import-edges-for-structural-views.md), [ADR 0005](../adr/0005-edge-kinds-wire-and-type-dependencies.md), [ADR 0008](../adr/0008-structural-view-alignment.md))

- **21 roles & `classify_file` precedence:** (1) `overview_root` `Entry`, (2) whole-file shape (`barrel` pure re-export; `types` `.d.ts` or declaration-only types), (3) filename/stem/suffix (fixing exact `page`/`layout`/`route` stems), (4) nearest enclosing folder. `Role::column`: `schema: 7`, `config: 8`, `types: 9`, `barrel: None`.
- **Structural cards:** fixed `224×72` 3-band `FileNode`/`FolderNode` cards; `"not reached"` suffix on unreached non-ambient/non-test in-folder cards without fading opacity (opacity strictly marks `outside` neighbours); expanded `GroupNode` headers add a theme-paired `role-dot`.
- **Split roots & ambient files:** `reachability_roots` = `Main`, `Module`, `ReactRoot`, `EntryKind::Route`, and Next.js App/Pages `page`/`layout`; `overview_roots` prefers `Main`/`Module`/`ReactRoot`, falling back to collapsed route/page folders. Unimported `.d.ts` stays factually `reached: false`, tagged `ambient` in **Explorer** (not dimmed warning).
- **`"Types"` toggle & barrels:** one shared session-sticky toggle (default OFF) across **Overview**, **Folder view**, and **File view** with hidden-count hint. **Overview** hides `isTypeOnly` edges and type-only-only nodes, and excludes the `Role: types` files among them from `+N more` (files of other roles count); **Folder view** always keeps in-folder `types` and `barrel` (`"re-export barrel"` cue), hiding only `isTypeOnly` edges and type-only-only *outside* neighbour folders. Barrel-following stays intact for default structural edges; literal barrel hits count in `reached()`.
- **Structural `"Legend"` popover:** collapsed beside `Controls`, showing `mode × isTypeOnly` swatches, node frames/states, and 7 families mapped to roles + neutral `other`/`mixed` (no behavioural `EdgeKind`s).

### Workflow & Cycles ([ADR 0005](../adr/0005-edge-kinds-wire-and-type-dependencies.md), [ADR 0009](../adr/0009-workflow-trace-consistency.md))

- **`Group: None | File | Container` (default `None`):** `Container` replaces `Class` (enclosing `class`, `interface`, `struct`, `trait`, object-literal `value`, or `component`/`hook` with ≥1 child in trace). Orphan `parentId` ancestors excluded outside `Container` (and in non-`Container` JSON export). Inside `Container`, `Comp → effect` renders the container as a sibling card inside `group:container:<id>`.
- **Collapsed summary edges:** merge crossing edges per `(source, target)` with neutral high-contrast stroke + `×N` + per-`EdgeKind` hover breakdown (orange-coral `↺ ×N` when every crossing is a back-edge).
- **Shared `isTraceableRoot` / traversal / `+N more` predicate:**
  - **Excluded:** `kind` ∈ `{typeAlias, interface, enum, struct, trait, external}`, `archetype` ∈ `{context, schema}` (never follows `typeRef`).
  - **Included:** `kind` ∈ `{function, method, module}`, `archetype` ∈ `{component, hook, effect, handler, route, middleware, test}` (incl. `lazy` and `effect`), `kind === "value"` with ≥1 outgoing Workflow-traversable edge. Plain `kind === "class"` without an included `archetype` is excluded (acts as a `Container` frame).
  - Enforced identically across `wire` BFS traversal, `truncations()` (`+N more`), `DetailsPanel` `"Trace from here"`, and Sidebar `search_nodes` (`displayLabel` + `ownerLabel.label`).
- **Step numbers, depth & cycles:** `wire` retains caller source-order `order` integers with `contexts: []` / `isAwaited: false` (no `⟳`/`⏱`); uniform 1-hop counting with **`DEFAULT_DEPTH = 7`**. Tarjan SCC `Cycles` exclude both `wire` and `typeRef`; DFS `isBackEdge` keeps `wire` (not `typeRef`). Cycle focus dims non-cycle nodes, edges with either endpoint outside the cycle, and groups without a cycle member. `Cycles` tab shows ADR 0003 qualified labels + muted `"Execution cycles only; wire callbacks and types excluded"`.
- **Cross-view chrome:** `"Types"` toggle shown **disabled** with tooltip in **Workflow** (session value preserved); `Depth`/`Unlimited`/`Group` disabled outside **Workflow** (session `Group` remembered); jumping **Workflow ↔ File view** preserves `panelNodeId` when the symbol lives in the target file; breadcrumbs format `trace: <displayLabel>` (no bogus `()`); exports sanitize `<displayLabel>`.

---

## 6. Visual encoding tokens

Full tables and contrast verification in [ADR 0007](../adr/0007-visual-encoding-layout-and-disclosure.md) and [ADR 0008](../adr/0008-structural-view-alignment.md).

- **7 WCAG-AA semantic color families (`{ dark / light }`):**
  - **UI** (`#a78bfa` / `#6d28d9`): `component`, `hook`, `effect` · roles: `page`, `layout`, `component`, `hook`
  - **Entry / HTTP** (`#f59e0b` / `#b45309`): `route`, `middleware` · roles: `entry`, `middleware`, `router`, `api`
  - **Logic / Callable** (`#58a6ff` / `#0369a1`): `function`, `method`, `handler`, `class` · roles: `controller`, `registry`, `service`, `util`
  - **Data / Runtime** (`#34d399` / `#047857`): `context`, `schema` · roles: `store`, `repository`, `model`, `schema`
  - **Contract / Type** (`#94a3b8` / `#475569`): `interface`, `typeAlias`, `enum`, type re-export · role: `types`
  - **Test** (`#f472b6` / `#be185d`): `test` (`Role::Test` deferred)
  - **Module / Structural** (`#c8a951` / `#8a6406`): `module`, `value`, barrel re-export · roles: `config`, `barrel`
  - **Neutral** (`#8b92a1` / `#5b6070`): structural `other`, `mixed` (and muted neutral gray for `external`)
- **Behavioural edge encodings:** `call` (`#7fb3ff`/`#1d4ed8`, solid, filled triangle), `render` (`#b794f6`/`#6d28d9`, solid, filled triangle), `instantiate` (`#34d399`/`#047857`, solid, hollow-diamond start + filled triangle), `dispatch` (`#facc15`/`#a16207`, dotted `1.5 4`, open chevron), `wire` (`#2dd4bf`/`#0f766e`, short-dash `4 3`, hollow-circle start + open chevron), `typeRef` (`#8b94a7`/`#596579`, `1.25px` dashed `3 4`, `0.78`, hollow triangle). `conditional`: `6 4` dashed (`6 3 1.5 3` on `dispatch`). `isBackEdge`: orange-coral (`#fb923c`/`#c2410c`) return arc + `↺` preserving `EdgeKind` geometry. `heuristic`: `opacity: 0.6` when full, full opacity + hollow-dotted `?` ring when partial.
- **Structural `ImportEdge` matrix:** value neutral (`#cbd5e1`/`#334155`, `1.8px`, filled triangle — `static` solid, `lazy` dashed `6 4`, `mixed` dash-dot `8 3 2 3`); type-only reuses `typeRef` swatch (`#8b94a7`/`#596579`, `1.25px`, `0.78`, hollow triangle — `static` dashed `3 4`, `lazy` dotted `1.5 3.5`, `mixed` dash-dot `5 3 1.5 3`).
- **Legend:** collapsed-by-default `"Legend"` toggle beside React Flow `Controls` in **File view**, **Workflow**, **Overview**, and **Folder view** (context-scoped contents).

---

## 7. IPC deltas (Tauri commands & events)

Baseline contract in [design.md §5](../design.md#5-ipc-q8-q18). TypeScript-spec additions/changes:

| Command / event | Delta |
| --- | --- |
| event `analysis://snapshot` | Add monotonic `revision` |
| event `analysis://edges-resolved` | Add monotonic `revision` |
| **event `analysis://metadata-upgraded`** (new) | `{ jobId, revision, nodes, importEdges }` — once per completed language pass (or before `resolver-status` on partial fallback) |
| event `analysis://resolver-status` | Add `revision`; `fallback.reason` adds `"untrusted"` |
| **`get_hover_signatures(nodeIds)`** (new) | Returns `{ revision, signatures }`; cached on-demand `→ ReturnType` (`{}` in fallback modes; invalidated on `reanalyze`/trust change) |
| `search_nodes(query, limit?)` | Uses `isTraceableRoot`, matches `displayLabel` and `ownerLabel.label` |
| `get_workflow(rootId, maxDepth?)` | Grouping-independent; follows `wire` to `isTraceableRoot` targets (no `typeRef`/`context`/`schema`); uniform 1-hop; `hasOutgoingTraversableEdge` |
| `get_overview(expanded)` / `get_folder_view(path)` | `MapEdge` uses `mode` + `isTypeOnly`, merged by `(source, target, isTypeOnly)`; `reachability_roots` vs `overview_roots` |
| `get_file_view(path)` | Returns 6-compartment symbols (incl. `effect`, declarations), `isBarrel` (nothing but re-exports, whatever the `Role`), `reExports: ExportEntry[]`, `wiringValues` (ids of **wiring values**), `hasOutgoingTraversableEdge`, all 6 edge kinds + `detail` |
| `get_file_details(path)` / `get_folder_details(path)` | `ExportEntry[]`, split value/type import & importer counts, `literalImporterCount`, `FolderDetails.unreachedCount` |

---

## 8. Implementation seam map (for future tickets)

Pointer guide only (not pre-sliced tickets):

1. **Core IR & graph model:** `crates/maintrail-core/src/model.rs`, `src/types/graph.ts`, `src/types/structure.ts`, `crates/maintrail-core/src/graph/{cycles,workflow}.rs` (`NodeKind`, `Archetype`, `EdgeKind`, `ImportMode`, `isTraceableRoot`, SCC/`isBackEdge` rules, `hasOutgoingTraversableEdge`).
2. **TS/JS Pass 1 analyzer & core resolution:** `crates/maintrail-core/src/analyzers/typescript`, `crates/maintrail-core/src/resolve/{heuristic,tsconfig,typescript}.rs` (facets, wrappers, `effect` nodes, `displayLabel`/TSDoc/signatures, `wire`/`typeRef` sites, implicit `isTypeOnly`, barrels, Express/Next.js naming).
3. **Pass 2 LSP oracle & IPC:** `crates/maintrail-lsp/src/{client,resolve,location}.rs`, `src-tauri/src/{commands,lib}.rs` (`node_modules` & local guards, `ensure_open`, `typeDefinition`, `get_hover_signatures`, `analysis://metadata-upgraded`, `revision`, `FallbackReason::Untrusted`).
4. **Structural analysis:** `crates/maintrail-core/src/structure/{imports,roles,tree,mod}.rs` (21 roles, whole-file shape precedence, `column`, `reachability_roots` vs `overview_roots`, `ImportEdge` merge, `reached()`, `ExportEntry[]`, split counts, `unreachedCount`).
5. **Frontend layout, views & chrome:** `src/layout/{viewModel,grouping,elkLayout}.ts`, `src/map/{mapElements,roleColors,MapActions}.ts`, `src/nav/history.ts`, `src/sidebar/entryGroups.ts`, `src/details/{nodeDetails,signature}.ts`, `src/components/{FlowNode,MapNodes,GroupNode,SummaryNode,BackEdge,ImportEdge,GraphCanvas,DetailsPanel,MapDetailsPanel,Sidebar,Explorer}.tsx` (plus new rail & Legend components).

---

## 9. Deferred & out of scope

- **Other languages (Rust, Python):** covered by the [Rust and Python specification](rust-python-graph-representation.md). Its section 8 also replaces this document's rules for search results, clicks, selection and Back.
- **AI / LLM summaries:** prohibited; deterministic static signals only.
- **Extra frameworks:** Angular, Vue, Svelte, NestJS decorators, GraphQL/Prisma codegen.
- **`Role::Test`:** deferred; the **Test** semantic color family stays reserved.
- **Native TypeScript 7 LSP migration** (`tsgo lsp -stdio` / `tsc --lsp --stdio`): deferred behind the resolver seam; keep `typescript-language-server` + bundled `typescript@6`.
- **Other `design.md` deferrals:** file watching, inheritance edges beyond `typeRef`, macro expansion, persistent analysis cache, multi-project tabs, signing/auto-update.
- **Implementation edge case to check during build:** confirm how `instantiate` edges targeting a plain `kind === "class"` node (with no constructor) interact with `workflow()` BFS traversal, since plain `class` without an included `archetype` is outside `isTraceableRoot`.
