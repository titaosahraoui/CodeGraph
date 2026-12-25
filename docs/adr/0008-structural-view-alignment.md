# Structural view alignment: 7-family role colors, toggleable types, true exports, and split entry roots

Maintrail aligns **Overview**, **Folder view**, **Explorer**, and `MapDetailsPanel` with the taxonomy, edge model, and visual encoding from [ADR 0002](./0002-three-layer-node-taxonomy.md)–[ADR 0007](./0007-visual-encoding-layout-and-disclosure.md): theme-paired `ROLE_COLORS` reuse the exact 7 WCAG-AA semantic color families (adding `types`, `schema`, `config`, and `barrel`), structural `MapEdge`s switch to `(source, target, isTypeOnly)` merging with `mode: "static" | "lazy" | "mixed"`, `FileDetails.exports` replaces broken `string[]` with sorted `ExportEntry` mini symbol rows, and `Structure` splits `reachability_roots` from `overview_roots` so framework routes are never falsely flagged unreached without flooding **Overview**.

Extended for Rust and Python by [ADR 0014](0014-rust-python-entries-and-structural-views.md).

## Considered Options

- **Give all 21 roles distinct shade-tuned hues inside the 7 families:** rejected because it breaks Moody's Graphic Economy budget across the app and drifts from **File view** / **Legend** color meanings; role labels and tooltips distinguish specific roles instead.
- **Keep `Role::Test` in this change:** rejected because test files are already excluded from `entries` and `reached()`, and assigning `Role::Test` would introduce unrequested **Explorer** dot churn on existing test files; the **Test** family stays reserved.
- **Keep `overview()` and `reached()` sharing one `entries` set when adding `EntryKind::Route`:** rejected because large Next.js repos would dump dozens of route/page files directly onto top-level **Overview**.
- **Hide `types.ts` and `barrel` files inside their own Folder view when `"Types"` is off:** rejected because opening `src/types/` or `src/components/` should always list the folder's direct members; only `isTypeOnly` edges and type-only-only *outside* neighbour folders hide when `"Types"` is off.
- **Expand `export *` transitively inside `MapDetailsPanel`:** rejected because it duplicates target files' exports, bloats detail panels, and risks cycle expansion; single wildcard rows (`* ← ./source`) keep barrel exports concise.
- **Fabricate incoming edge counts on barrels or keep single `importCount`:** rejected because barrels follow ADR 0005 direct consumer → definer routing and combining value + type-only counts hides real numbers when `"Types"` is off; explicit `literalImporterCount` (barrels) and split value/type-only counts stay factual.

## Consequences

### File roles, theme-paired `ROLE_COLORS`, and columns

- **`ROLE_COLORS` (`{ dark, light }`):** replaces single theme-agnostic hexes (10 roles failed WCAG 3:1 on Light Modern and `mixed` failed on Dark Modern) with the exact 7 ADR 0007 family pairs plus neutral `other`/`mixed` (`#8b92a1` dark / `#5b6070` light, clearing WCAG 4.5:1 on both themes):
  - **UI** (`#a78bfa` / `#6d28d9`): `page`, `layout`, `component`, `hook`
  - **Entry / HTTP** (`#f59e0b` / `#b45309`): `entry`, `middleware`, `router`, `api`
  - **Logic / Callable** (`#58a6ff` / `#0369a1`): `controller`, `registry`, `service`, `util`
  - **Data / Runtime** (`#34d399` / `#047857`): `store`, `repository`, `model`, `schema`
  - **Contract / Type** (`#94a3b8` / `#475569`): `types`
  - **Module / Structural** (`#c8a951` / `#8a6406`): `config`, `barrel`
  - **Neutral** (`#8b92a1` / `#5b6070`): `other`, `mixed`
- **`classify_file` precedence** (also fixing exact-stem matching for `page`/`layout`/`route`): (1) `overview_root` entry role (`Entry`), (2) whole-file shape before folder inheritance (`barrel` for pure re-export files with optional directives/comments; `types` for `.d.ts` or declaration-only type files with zero runtime statements), (3) file name/suffix (`*.types.ts`/`types.ts`/`*.d.ts`, `*.schema.ts`/`schema.ts`, `*.config.*`/`config.ts`/`env.ts`, plus existing suffixes), (4) nearest enclosing folder (`types/`, `schemas?/`, `config(s)?/`, plus existing folders). `is_test_file()` stays excluded from `entries` and `reached()`.
- **`Role::column`:** `schema` → `7`, `config` → `8`, `types` → `9`, `barrel` → `None`.

### Structural cards, `GroupNode`, and reachability

- **3-band node card (`FileNode` & `FolderNode`, fixed compact `224×72`):** Band 1 holds a monochrome SVG/codicon glyph, display label, and bounded chips (`▶` strictly on `entry` files, `"use client"`/`"use server"` file directive chip, `ambient` dashed outer/left border for `.d.ts`); Band 2 holds the `Role` tag (plus `"not reached"` suffix on unreached non-ambient, non-test in-folder cards without fading opacity — opacity stays strictly for `outside` neighbours); Band 3 holds an optional single muted static summary line (e.g., `4 exports · 2 deps`, `re-exports 5 modules`, `3 types`, or folder top-roles breakdown). Preserves dashed-side folder frame and `▸` expand chevron.
- **Expanded `GroupNode` header:** adds a compact theme-paired `role-dot` beside `<folder>/ · N files`.
- **Split entry roots:** `reachability_roots` includes `Main`, `Module`, `ReactRoot`, `EntryKind::Route`, and Next.js App/Pages `page`/`layout` (fixing false `"not reached"` flags while keeping `Role::Page`/`Role::Layout`/`Role::Router` on non-overview-root files). `overview_roots` prefers `Main`/`Module`/`ReactRoot`, falling back to collapsed route/page folders when no single root entry exists.
- **Ambient `.d.ts` files:** `FileDetails.reached` stays factually `false` when unimported, while **Explorer** replaces the dimmed `"not reached"` warning hint with a muted `ambient` tag.

### `ImportEdge` matrix, `"Types"` toggle, barrels, and `"Legend"`

- **`MapEdge` schema & merging:** replace `lazy: boolean` with `mode: "static" | "lazy" | "mixed"` and add `isTypeOnly: boolean`; merge parallel structural edges by `(source, target, isTypeOnly)` (up to 2 edges between a file pair when `"Types"` is on).
- **Visual matrix:** value edges use high-contrast neutral (`#cbd5e1` dark / `#334155` light, `> 10:1`) at `1.8px` with filled triangle (`static`: solid; `lazy`: dashed `6 4`; `mixed`: dash-dot `8 3 2 3`); type-only edges reuse [ADR 0007](./0007-visual-encoding-layout-and-disclosure.md)'s `typeRef` swatch (`#8b94a7` dark / `#596579` light, `1.25px`, `0.78` opacity, hollow triangle) with `static`: dashed `3 4`, `lazy`: dotted `1.5 3.5`, `mixed`: dash-dot `5 3 1.5 3`. Empty `names` tooltips distinguish `(side effect)` (`static`), `(dynamic module)` (`lazy`), and `(side effect + dynamic)` (`mixed`).
- **Shared `"Types"` toggle & barrel visibility:** one session-sticky `"Types"` toggle (default OFF, resetting on fresh launch) spans **Overview**, **Folder view**, and **File view** (shown disabled with an explanation tooltip in **Workflow**, preserving the session value, per [ADR 0009](./0009-workflow-trace-consistency.md)), displaying a hidden-count hint when `> 0` type-only edges are hidden. In **Overview**, OFF hides `isTypeOnly` edges and every node reached solely via type-only edges (any other role would be a card without an edge); `+N more` excludes the hidden `Role: types` files and counts the rest. In **Folder view**, in-folder `types` and `barrel` files always stay visible; only `isTypeOnly` edges and type-only-only *outside* neighbour folders hide. **Overview** keeps ADR 0005 direct `consumer → definer` barrel-following with literal barrel hits counted in `reached()`; **Folder view** shows `Role: barrel` files with a `"re-export barrel"` cue.
- **Structural `"Legend"` popover:** collapsed-by-default `"Legend"` toggle beside React Flow `Controls` adapted strictly to structural notation (the `mode × isTypeOnly` swatches noting `"Types"` toggle, node frames/states, and the 7 semantic color families mapped to file `Role`s + neutral `Other`/`Mixed`), omitting behavioural `EdgeKind`s.

### `FileDetails`, `FolderDetails`, and `MapDetailsPanel`

- **`FileDetails.exports: ExportEntry[]`** (replacing broken `string[]`): true public exports only (no unexported locals, test blocks, or unexported synthetic Express routes), sorted deterministically (local exports before re-exports, then alphabetical/line order) using [ADR 0003](./0003-canonical-node-card-and-naming.md)'s mini symbol row shape: `{ nodeId?, label, kind, archetype?, archetypeConfidence?, isDefault, isTypeOnly, isAmbient, fromPath?, originalName?, line? }`. Aliased re-exports render `Bar (from Foo) ← ./foo` (`fromPath` repo-relative when resolved, else raw specifier); `export *` / `export * as ns` stay single rows. Clicking a local export opens **File view** focused on that node; clicking a re-export opens its target file.
- **Factual counts:** `FileDetails` splits `importCount`/`importerCount` into `valueImportCount`, `typeImportCount`, `valueImporterCount`, and `typeImporterCount` (displaying type-only counts inline when `> 0`), plus optional `literalImporterCount` for `Role: barrel` files (`re-exported to N direct importers`). `FolderDetails` adds `unreachedCount` (excluding ambient `.d.ts` and test files).
