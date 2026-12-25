# Visual encoding, split-rail File view layout, and progressive disclosure

Building on the Variant B prototype (`Split Flow + Declaration Rail`), Maintrail places the collapsible **Static declarations rail** as an outer-right flex pane outside React Flow so the **`Used by` → Flow → Callees** corridor stays unobstructed, replaces language-only coloring on TypeScript canvases with 7 WCAG-AA semantic color families paired with non-color cues, assigns collision-free visual encodings to all 6 `EdgeKind` values and modifiers, and locks progressive-disclosure defaults with soft auto-collapse thresholds.

Rust and Python use the same seven families instead of one color per language. The [Rust and Python specification](../specs/rust-python-graph-representation.md#66-colors) assigns their kinds and archetypes.

## Considered Options

- **Render the Static declarations rail as a React Flow compound node inside the canvas:** rejected because it participates in pan/zoom and ELK layout, widens the horizontal edge corridor, and shifts graph coordinates whenever toggled or emptied.
- **Move promoted declarations into a generic `"Promoted"` compartment header:** rejected because it adds a 7th ad hoc heading and hides whether a promoted card belongs to **Types & Contracts** or **Schemas, Contexts & Config**.
- **Keep 12 per-archetype hues from the prototype or language-only coloring on TS canvases:** rejected because 12 hues exceed Moody's Graphic Economy (~6–7 categories), while single-language coloring hides architectural roles across unfamiliar TSX/server files.
- **Adopt the prototype's dashed `dispatch` and dotted `wire` strokes:** rejected because existing `src/layout/viewModel.ts` already assigns dashed (`6 4`) to `conditional` and dotted (`1 4`) to `dispatch`; swapping them collides `dispatch` with `conditional` and regresses Rust/Python views.
- **Keep `BACK_EDGE_COLOR` (`#d9822b`) and prototype Light Modern `typeRef` (`#94a3b8`):** rejected because both fail WCAG 3:1 contrast on Light Modern (`#ffffff` / `#f8f8f8`: `2.75–2.93:1` and `2.41–2.56:1`), and `#d9822b` collides visually with amber/gold `dispatch`.
- **Fade edge opacity for partially heuristic merged edges (`some`):** rejected because fading confirmed calls inside a merged edge misrepresents certainty; full opacity with a hollow-dotted `?` ring marks partial uncertainty honestly while full-heuristic edges keep reduced opacity.

## Consequences

### File view layout & responsive rail geometry

- **Outer-right rail:** `272px` collapsible flex pane placed outside React Flow (to the left of `DetailsPanel`), holding unpromoted compact rows from **Types & Contracts**, **Schemas, Contexts & Config**, and mixed-file **Re-exports** (clarifying [ADR 0004](./0004-file-view-decomposition-and-effect-nodes.md)). Omitted completely when 0 unpromoted rows remain (including when toggling `"Types"` ON promotes every declaration).
- **Responsive breakpoint:** driven by the **File view** pane's own width (`ResizeObserver` / container query, not `window.innerWidth`). Docked side-by-side at `paneWidth >= 1100px`; below `1100px` (e.g., `1280px` or `1440px` laptops with **Explorer** `320px` + `DetailsPanel` `360px` open), it collapses automatically to a slim right-edge toggle chip (`Decl · N`) that opens an overlay drawer capped at `min(272px, 85%)`, dismissible via `Esc`, toggle click, or outside canvas click.
- **Promoted declarations:** edge-connected declarations move onto the centre flow box as full 3-band cards inside their true compartment name (**Types & Contracts** or **Schemas, Contexts & Config**), appearing at the bottom of the centre box only when ≥1 item is promoted, with a subtle ring cue and tooltip explaining the promoting edge. Promoted cards are never capped or hidden so edges cannot dangle.
- **Pure barrels (`Role: barrel`):** drop the empty `Used by` / `Callees` columns and side rail; render **Re-exports** full-width with a compact inline muted semantics note.

### Semantic node coloring & non-color redundancy

Seven Moody-aligned semantic families replace language-only coloring on TS canvases (`external` stays muted neutral gray; language moves off the primary left stripe), meeting WCAG AA (`≥ 4.5:1` for colored text/badges, `≥ 3:1` for strokes/borders) on Dark Modern (`#1f1f1f` / `#181818`) and Light Modern (`#ffffff` / `#f8f8f8`):

| Family | Symbols covered | Dark Modern | Light Modern |
| --- | --- | --- | --- |
| **UI** | `component`, `hook`, `effect` | `#a78bfa` | `#6d28d9` |
| **Entry / HTTP** | `route`, `middleware` | `#f59e0b` | `#b45309` |
| **Logic / Callable** | `function`, `method`, `handler`, `class` | `#58a6ff` | `#0369a1` |
| **Data / Runtime** | `context`, `schema` | `#34d399` | `#047857` |
| **Contract / Type** | `interface`, `typeAlias`, `enum`, type re-export | `#94a3b8` | `#475569` |
| **Test** | `test` | `#f472b6` | `#be185d` |
| **Module / Structural** | `module`, `value`, barrel re-export | `#c8a951` | `#8a6406` |

- **Shape, border, and glyph redundancy:** `module init` is a pill (`999px` radius); container nodes (`class`, `interface`, object-literal `value` with methods, nested `component`/`hook`) use `10px` rounded frames with tinted header bands; leaf callables and promoted values use `6px` cards with a `3px` left family stripe; `entryKind` adds a `2px` accent border ring and `▶`; `isAmbient` uses dashed outer/left borders (and dashed `2.5px` left bar on compact rows); `archetypeConfidence: "heuristic"` shows a hollow dotted ring beside the band-2 tag without fading the card; compact static rows use a flat row with a `2.5px` left family bar and monochrome inline SVG / codicon glyphs (no emoji).
- **Existing `ROLE_COLORS` debt:** resolved by [ADR 0008](./0008-structural-view-alignment.md) (theme-paired `{ dark, light }` values reusing the 7 semantic color families plus the 4 new file roles `types`, `schema`, `config`, `barrel`).

### Edge visual hierarchy, overlays & legend

| `EdgeKind` | Stroke & dash | Width | Start marker | End marker | Dark / Light |
| --- | --- | --- | --- | --- | --- |
| `call` | Solid | `1.8px` | None | Filled triangle | `#7fb3ff` / `#1d4ed8` |
| `render` | Solid | `1.8px` | None | Filled triangle | `#b794f6` / `#6d28d9` |
| `instantiate` | Solid | `1.8px` | Small hollow diamond | Filled triangle | `#34d399` / `#047857` |
| `dispatch` | Dotted (`1.5 4`, round cap) | `1.8px` | None | Open chevron | `#facc15` / `#a16207` |
| `wire` | Short-dash (`4 3`) | `1.7px` | Hollow circle | Open chevron | `#2dd4bf` / `#0f766e` |
| `typeRef` | Hairline dashed (`3 4`), opacity `0.78` | `1.25px` | None | Hollow triangle | `#8b94a7` / `#596579` |

- **`conditional` modifier:** applies `6 4` dashed to `call`/`render`/`instantiate`, and `6 3 1.5 3` dash-dot to `dispatch` (`wire` and `typeRef` carry no `contexts` per [ADR 0005](./0005-edge-kinds-wire-and-type-dependencies.md)).
- **`isBackEdge`:** orange-coral (`#fb923c` dark / `#c2410c` light) overhead return arc with `↺` pill; preserves the underlying `EdgeKind`'s dash pattern and start/end markers.
- **`heuristic` uncertainty:** `opacity: 0.6` when `heuristicCount === totalCount`; full opacity plus a hollow-dotted `?` ring badge at the midpoint when `0 < heuristicCount < totalCount`.
- **Labels & hover tooltips:** **File view** shows `×N` (when `N ≥ 2`) plus subtle `⟳`/`⏱` glyphs when set, never step numbers; **Workflow** keeps step numbers plus `⟳`/`⏱`/`↺` (`wire` carries no `⟳`/`⏱`, and collapsed group summaries show `×N` / `↺ ×N` without step numbers per [ADR 0009](./0009-workflow-trace-consistency.md)). Hover tooltips show `source → target · edgeKind`, deduplicated `detail` entries, `conditional`/`loop`/`awaited`/`backEdge` flags, and `heuristicCount/totalCount heuristic` when `> 0`.
- **Legend & structural pairing:** **File view** and **Workflow** include a collapsed-by-default `"Legend"` toggle beside React Flow `Controls` opening a compact popover covering all 6 `EdgeKind` swatches, edge modifiers, node markers (`▶`, `heuristic`, `ambient`), and the 7 semantic families. Type-only **Import edges** in structural views reuse the `typeRef` swatch (`#8b94a7` / `#596579`, hairline, hollow triangle), visually distinct from value **Lazy import** dashed edges.

### Progressive-disclosure defaults, thresholds & persistence

- **Defaults:** `Hooks & state` strip **expanded**; **Internal** compartment **expanded**; `"Types"` toggle **off** (shared across **Overview**, **Folder view**, and **File view** per [ADR 0005](./0005-edge-kinds-wire-and-type-dependencies.md)/[ADR 0008](./0008-structural-view-alignment.md), shown disabled with tooltip in **Workflow** per [ADR 0009](./0009-workflow-trace-consistency.md)); **Static declarations rail** **open** when non-empty (and `paneWidth >= 1100px`).
- **Soft auto-collapse thresholds** (one-click expandable; never hiding **Entry & Public API** or any edge-connected/promoted node): **Internal** auto-collapses when `> 8` unpromoted nodes (`Internal (N) · Show`); `Hooks & state` auto-collapses to summary counts when `> 6` rows; **Static declarations rail** caps each compartment at `12` visible compact rows behind `"Show N more"`.
- **Persistence:** `"Types"` and rail open/collapsed states are **session-sticky** across file navigation (resetting to defaults on fresh launch); per-file **Internal** and `Hooks & state` thresholds apply on first open of each file in a session, remembering manual overrides for that file during the session.
