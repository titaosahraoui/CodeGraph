# Visual Notation and Comprehension Prior Art for Code Graphs

**Ticket:** [titaosahraoui/CodeGraph#51](https://github.com/titaosahraoui/CodeGraph/issues/51) (under map [#50](https://github.com/titaosahraoui/CodeGraph/issues/50))
**Date:** 2026-12-18
**Status:** Research complete — inputs for downstream grilling tickets `#54`–`#58` (no specification decisions made here).

## Question & Scope

What do primary sources in visual notation theory, program comprehension research, and existing code-graph / architecture tools establish about making static code graphs comprehensible and consistent for readers unfamiliar with a codebase?

This note synthesizes primary sources (peer-reviewed papers, official specifications, and tool repositories/docs inspected directly) to inform CodeGraph's TypeScript representation work without deciding its schema, card anatomy, edge rules, or extraction tiering. Existing CodeGraph baseline terms referenced below come from `GLOSSARY.md` (**Overview**, **Folder view**, **File view**, **Workflow**, **Library**, **Lazy import**, **Render edge**, **Role**) and `docs/adr/0001-import-edges-for-structural-views.md`.

---

## 1. Visual Notation Theory & Program Comprehension

### 1.1 Daniel Moody — *The "Physics" of Notations* (IEEE TSE, 2009)

Moody synthesizes cognitive psychology, semiotics, and cartographic visual-variable theory (building on Jacques Bertin's visual variables) into nine design principles for **cognitive effectiveness** — the speed, ease, and accuracy with which a visual notation can be interpreted by human readers ([Moody 2009](https://doi.org/10.1109/TSE.2009.67)).

| Principle | Core Requirement | Key Anomalies / Limits | Direct Code-Graph Relevance |
| --- | --- | --- | --- |
| **1. Semiotic Clarity** | 1-to-1 mapping between semantic concepts and graphical symbols. | *Redundancy* (two symbols for one concept), *overload* (one symbol for multiple concepts), *excess* (meaningless symbols), *deficit* (unrepresented concepts). | Do not draw calls, JSX renders, lazy imports, and type imports identically (overload), nor give the same concept different looks across views (redundancy). |
| **2. Perceptual Discriminability** | Different symbols must be quickly and accurately distinguishable. | Relies on visual variables with **primacy of shape** over color or text alone. | Identical rectangles differentiated only by a small label or subtle tint force slow serial reading instead of preattentive scanning. |
| **3. Semantic Transparency** | A symbol's appearance should intuitively suggest its meaning. | Arbitrary geometric codes require memorizing a legend. | Icons/silhouettes (e.g., UI component glyph, route/endpoint glyph, dashed edge for deferred/optional runtime link) lower lookup cost. |
| **4. Complexity Management** | Explicit mechanisms to handle scale and prevent visual overload. | Unbounded flat diagrams collapse into unreadable clutter. | Hierarchy, nesting, grouping, folding/expanding, and filtering (matching Shneiderman's mantra and CodeGraph's multi-level views). |
| **5. Cognitive Integration** | Mechanisms to integrate information across separate diagrams/views. | Readers lose orientation jumping between disconnected views. | Breadcrumbs, shared visual encoding across Overview → Folder → File → Workflow, and boundary stubs pointing to adjacent files. |
| **6. Visual Expressiveness** | Use the full visual variable bandwidth (position, shape, color, brightness, size, texture, orientation). | Relying on 1D text labels or a single visual channel wastes human perceptual bandwidth. | Reserve distinct channels for orthogonal facets (e.g., *shape/icon* for archetype, *color* for role, *line style* for edge kind, *column/lane* for flow). |
| **7. Dual Coding** | Pair concise text with graphics so verbal and visual channels reinforce each other. | Text must *complement*, not replace, visual differentiation. | Card labels (*what it is / what it does / where it lives*) reinforce shape/color cues rather than carrying all meaning alone. |
| **8. Graphic Economy** | Keep the total vocabulary of distinct graphical symbols cognitively small. | Grounded in human limits on absolute judgment (commonly ~6 categories per visual variable / Miller's 7 ± 2 span). | Cap core node silhouettes/colors at a small memorable set; push finer distinctions into secondary badges, compartments, or details-on-demand. |
| **9. Cognitive Fit** | Match the notation to the audience, task, and medium. | Novices vs. experts react differently (*expertise reversal effect*); screen ≠ whiteboard. | A newcomer orienting to a repo needs responsibility & role cues; an expert tracing a bug needs call order and exact source locations. |

Moody also distinguishes **primary notation** (formal symbols with defined semantics) from **secondary notation** (informal visual cues such as layout, spacing, and alignment), building on Petre (1995) below.

### 1.2 Ben Shneiderman — Visual Information-Seeking Mantra (IEEE VL, 1996)

In *"The Eyes Have It: A Task by Data Type Taxonomy for Information Visualizations"*, Shneiderman proposes a seven-data-type (including **trees** and **networks**) by seven-task taxonomy (**overview, zoom, filter, details-on-demand, relate, history, extract**) anchored by the mantra ([Shneiderman 1996](https://doi.org/10.1109/VL.1996.545307)):

> *"Overview first, zoom and filter, then details-on-demand."*

For code graphs, this directly motivates:
- Starting from a bounded structural **overview** rather than dumping every symbol in the repository.
- Providing **zoom** (changing abstraction level: folder → file → symbol → workflow) and **filter** (toggling secondary noise such as type-only edges, private helpers, or host/DOM elements) before showing full detail.
- Keeping signatures, full paths, prop lists, and source excerpts in **details-on-demand** inspection panels/tooltips rather than permanently inflating every card.

### 1.3 Simon Brown — C4 Model (Hierarchical Levels & Notation Rules)

The C4 model defines four nested static zoom levels — **Software System**, **Container**, **Component**, and **Code** — and explicitly recommends generating Level 4 (code-level) diagrams automatically on demand rather than maintaining them by hand ([C4 model](https://c4model.com/)). Although C4 is intentionally notation-independent (it does not prescribe proprietary shapes or colors), its official notation page sets strict self-containment and labeling requirements ([C4 notation](https://c4model.com/diagrams/notation)):

- **Diagram framing:** Every diagram needs a title naming type and scope, plus a **key/legend** explaining shapes, colors, border styles, line types, arrowheads, and abbreviations.
- **Element card fields:** Every element explicitly specifies:
  1. **Name**
  2. **Explicit type** (e.g., `[Software System]`, `[Container]`, `[Component]`)
  3. **Technology** (for containers and components, e.g., React, PostgreSQL, Spring Boot)
  4. **Short responsibility description** providing an "at a glance" summary.
- **Arrows:** Every line represents a **unidirectional** relationship and carries a specific label matching direction and intent — explicitly *"ideally avoiding single words like, 'Uses'"*. Inter-process relationships label the protocol/technology.
- **Color discipline:** Color choices are free, but must stay **consistent within and across diagrams** and account for color-vision deficiency and monochrome printing (never encode critical meaning by hue alone).

### 1.4 Empirical Program Comprehension, Graph Aesthetics & Call-Graph Studies

Five foundational empirical papers directly constrain how static code graphs succeed or fail:

- **Secondary notation requires readability cues — Petre (1995):** In *"Why Looking Isn't Always Seeing"*, Petre shows that graphical syntax alone does not guarantee comprehension. Experts heavily rely on **secondary notation** — layout, alignment, whitespace, spatial grouping, and color — which carries structural meaning outside the formal grammar, while novices frequently miss or misread it unless conventions are consistent and explicit ([Petre 1995](https://doi.org/10.1145/203241.203251)).
- **Edge crossings dominate readability — Purchase (1997):** In *"Which Aesthetic Has the Greatest Effect on Human Understanding?"*, controlled evaluation of graph layout aesthetics found that **minimizing edge crossings** had the strongest positive impact on human understanding compared to competing aesthetics ([Purchase 1997](https://doi.org/10.1007/3-540-63938-1_67)).
- **Top-down, bottom-up, and beacons — Storey (2006):** Surveying program comprehension theories and tools, Storey highlights that programmers switch between top-down hypothesis testing (using domain knowledge and *beacons* such as recognizable names/patterns) and bottom-up *chunking* from code constructs into higher-level mental models; effective tools support both directions and link structural views directly to source code ([Storey 2006](https://doi.org/10.1007/s11219-006-9216-4)).
- **The 44 questions programmers actually ask — Sillito, Murphy, & De Volder (2008):** From grounded-theory studies of newcomers and industrial developers, the authors organize 44 recurring questions into four escalating phases: (1) finding initial focus points, (2) building on those points, (3) building connected models (data flow, control flow, static calls), and (4) integrating across models ([Sillito et al. 2008](https://doi.org/10.1109/TSE.2008.26)). This aligns directly with progressive zooming rather than a single flat call graph.
- **Disorientation in call graphs — LaToza & Myers (2011), REACHER:** Observing developers struggling with reachability and interprocedural control-flow questions, LaToza and Myers built **REACHER**, replacing standard in-place call-tree expansion with a **stack-frame-based spatial layout** that separates call contexts, explicitly surfaces control-flow cues (whether a call happens inside a loop or conditional branch vs. unconditionally), and applies fast feasible-path analysis to reduce false paths ([LaToza & Myers 2011](https://doi.org/10.1109/VLHCC.2011.6070388)).
- **Static extractors disagree — Murphy, Notkin, Griswold, & Lan (1998):** Comparing multiple static call graph extractors on the same C codebases revealed surprisingly wide variance in extracted nodes and edges ([Murphy et al. 1998](https://doi.org/10.1145/279310.279314)). Any static visualizer must avoid presenting heuristic or incomplete static edges as infallible runtime truth.

---

## 2. Existing Developer Tools & Static Visualizers

### 2.1 Comparative Overview

Repository maintenance status verified via GitHub REST API and official announcements as of **2026-12-18**.

| Tool | Status (Dec 2026) | Primary Unit / View | Node Encoding & Labeling | Key Lesson for Static TS Graphs |
| --- | --- | --- | --- | --- |
| **React DevTools & React Compiler** | Active ([facebook/react](https://github.com/facebook/react), [react.dev](https://react.dev/)) | Runtime Component/Owner Tree; Compiler Rules | Typed elements (`Function`, `ForwardRef`, `Memo`, `Context`, `Suspense`, `HostComponent`); hooks panel separate from tree | Separates **Render Tree** vs **Module Dependency Tree**; hides host DOM nodes by default; treats custom hooks as nested inside owning components. |
| **Sourcetrail** | **Archived** (`2021-12-13`, read-only) ([repo](https://github.com/CoatiSoftware/Sourcetrail)) | Symbol-centered graph + Custom Trail + Code View | Distinct symbol colors/shapes; Class/Struct members grouped by `public`/`protected`/`private`; Bundle & Group containers; explicit *non-indexed* / *incomplete* states | Hides unlinked members behind a count badge; File/Namespace grouping removes per-node path repetition; interactive `?` legend. |
| **SciTools Understand** | Active commercial ([scitools.com](https://scitools.com/))* | 120+ views incl. Call, Called By, Butterfly, Dependency | Editable floating Legend; optional metric-driven color gradients (e.g., complexity, LOC); file/architecture clustering | **Butterfly** layout (focus centered, callers left, callees right) directly matches File view's *Used by → Focus → Calls* mental model. |
| **Dependency-Cruiser** | Active ([repo](https://github.com/sverweij/dependency-cruiser)) | File/module dependency graphs (`dot`, `ddot`, `archi`) | `box3d` collapsed folders, `folder` for `doNotFollow`, extension fills; distinct edge shapes for `type-only`, `export`, `dynamic`, `circular`, `core` | First-class TypeScript `tsPreCompilationDeps` (`false` / `true` / `"specify"`) and hollow-triangle thin edges (`onormal`) for type-only deps. |
| **Madge** | Active ([repo](https://github.com/pahen/madge)) | File dependency graph + circular report | Minimal 3-state color coding (blue = has deps, green = leaf, red = circular); raw path labels; npm/core excluded by default | Clean low-clutter state palette, plus `detectiveOptions.ts.skipTypeImports`, but thin labeling offers no role/responsibility context. |
| **ArchUnit** | Active ([archunit.org](https://www.archunit.org/userguide/html/000_Index.html)) | Executable Java architecture assertions (no interactive UI) | Architectural roles (`layeredArchitecture`, Onion, `slices`, PlantUML component diagrams) | Demonstrates naming boundaries by architectural **role** rather than AST syntax kind, with cycle checks at slice granularity. |
| **CodeSee** | **Acquired; standalone wound down** (acquired `2024-05-14`) ([GitKraken PR](https://www.gitkraken.com/press-releases/gitkraken-acquires-codesee))** | Automated onboarding & PR code maps | Auto-generated visual maps integrated into PR workflows | Folded into GitKraken's unified IDE/Desktop/CLI DevEx platform — reinforces embedding code maps inside daily developer workflows. |
| **Swimm** | Active ([docs.swimm.io](https://docs.swimm.io/)) | Continuous docs-as-code + Mermaid diagrams + AI Q&A | Narrative docs with **Smart Tokens** (code-coupled symbols) embedded inside prose and Mermaid diagrams | Keeping diagram/doc labels tied to real code identifiers prevents staleness after refactors. |
| **CodeTour** | Active, **not archived** ([repo](https://github.com/microsoft/codetour)) | Linear step-numbered editor walkthrough (`.tour` JSON) | Ordered steps bound to directory or file/line + author prose description | Validates numbered step sequencing + short per-step descriptions for onboarding flows (comparable to Workflow view). |

*\*Note: `scitools.com` and `support.scitools.com` returned HTTP 403 to direct automated fetches in this session; Understand details rely on grounded search summaries from `scitools.com`.*
*\*\*Note: The `Codesee-io` GitHub org remains public with unarchived repos such as `codesee-action` (last pushed `2026-05-06`), while CodeSee itself was acquired by GitKraken on May 14, 2024 to roll into GitKraken's DevEx platform.*

### 2.2 Detailed Findings by Tool

#### React DevTools, *UI as a Tree*, and React Compiler
- **Two distinct trees:** Official React docs explicitly contrast the **Render Tree** (components only; conditional rendering shapes it; non-component modules are absent) with the **Module Dependency Tree** (modules/files as nodes and imports as edges, including utility/data modules) ([react.dev — Understanding Your UI as a Tree](https://react.dev/learn/understanding-your-ui-as-a-tree)). This is a direct precedent for keeping structural import views separate from render/call views.
- **Component classification & filtering:** React DevTools (`packages/react-devtools-shared/src/frontend/types.js`) enumerates `ElementType` values distinguishing `Class`, `Context`, `Function`, `ForwardRef`, `HostComponent`, `Memo`, `Profiler`, `Root`, `Suspense`, `SuspenseList`, `ViewTransition`, and `OtherOrUnknown` ([React DevTools `types.js`](https://github.com/facebook/react/blob/main/packages/react-devtools-shared/src/frontend/types.js)). Its `ComponentFilter` union supports filtering by element type (**hiding `HostComponent` DOM nodes like `<div>` by default**), displayName/path RegExp, HOC boolean filter, environment name (e.g., Server vs. Client), and Activity slice.
- **Hooks & Effects mental model:** In DevTools ([react.dev — React Developer Tools](https://react.dev/learn/react-developer-tools)), hooks are inspected *inside* the owning component rather than as sibling graph nodes (with custom hooks surfaced by grouping nested hook calls). Under the **Rules of React** ([react.dev — Rules of React](https://react.dev/reference/rules)) and **React Compiler** ([react.dev — React Compiler Introduction](https://react.dev/learn/react-compiler/introduction)), components and hooks are modeled as pure projections of state/props, while `useEffect` serves as the synchronization escape hatch to external systems, and manual `useMemo`/`useCallback` wrappers become build-time noise that the compiler seeks to eliminate.

#### Sourcetrail (Archived Reference Design)
- **Archived status:** Coati Software archived `CoatiSoftware/Sourcetrail` on December 13, 2021 (read-only), though its documentation remains one of the clearest reference designs for static symbol graphs ([Sourcetrail `DOCUMENTATION.md`](https://github.com/CoatiSoftware/Sourcetrail/blob/master/DOCUMENTATION.md)).
- **Node taxonomy & access separation:** Defines `File` (with distinct visual states for **non-indexed** and **incomplete** files that hit indexer errors), `Macro`, `Namespace / Package / Module`, `Class & Struct`, `Type`, `Typedef`, `Variable & Field`, `Function & Method`, `Enum & Enum Constant`, plus two meta-nodes: **Bundle** (collapses multiple homogeneous nodes with a count badge; click to expand) and **Group** (container box for shared file or namespace). Class/struct nodes separate nested members by **public / protected / private**, displaying **only members that participate in edges by default** with an expand arrow and hidden-member count.
- **Edge taxonomy & bundling:** Distinguishes `File Include`, `Type Use`, `Variable Use`, `Function Call`, `Inheritance`, `Method Override`, and template specializations, plus **Bundled Edges** whose thickness scales with the count of underlying edges (hover shows count; click activates all underlying edges).
- **Navigation & legend:** Toggleable **File Grouping** vs. **Namespace Grouping** keeps location context on the enclosing frame rather than repeated on every child node. A dedicated **Graph Legend** (`?` button or typing `legend`) documents every node and edge visual. **Custom Trail** adds a depth slider for multi-hop call/inheritance/include traces.

#### SciTools Understand
- Provides specialized graph families (Call, Called By, **Butterfly**, Dependency, Architecture, Control Flow) generated directly from its parsed code database ([scitools.com](https://scitools.com/)).
- The **Butterfly graph** centers a selected entity with incoming callers on one side and outgoing callees on the other — solving the bidirectional orientation question in one view.
- Its floating **Legend** doubles as both notation key and styling panel, supporting metric-driven color ramps (e.g., Cyclomatic Complexity, lines of code) so risk or complexity "pops" without changing node geometry.

#### Dependency-Cruiser
- Separates granular module graphs (`dot`, `ddot`) from high-level architecture overviews (`archi`, whose default `collapsePattern` summarizes modules into top-level folders beneath `packages`, `src`, `lib`, and `node_modules`) ([options-reference.md](https://github.com/sverweij/dependency-cruiser/blob/main/doc/options-reference.md)).
- Its built-in theme (`src/report/dot/default-theme.mjs`) encodes rich **structural + TypeScript-specific** semantics ([default-theme.mjs](https://github.com/sverweij/dependency-cruiser/blob/main/src/report/dot/default-theme.mjs)):
  - **Nodes:** `consolidated: true` (collapsed folder) → `shape: "box3d"`; `matchesDoNotFollow` → `shape: "folder"`; `orphan: true` → `#ccffcc` fill; `coreModule: true` → grey border/text; `node_modules` → translucent red tint (`#c40b0a1a`); rule violations override border/font (`error` red, `warn` orange, `info` blue). *Trade-off:* unflagged source files default to **file-extension fills** (`.ts` `#ddfeff`, `.tsx` `#bbfeff`, `.jsx` `#ffff77`, `.json` `#ffee44`, JS `#ffffcc`) rather than architectural roles.
  - **Edges:** `dynamic: true` → `dashed`; `circular: true` → `normalnoneodot` arrowhead; **`type-only` / `type-import` / `pre-compilation-only` / `triple-slash-type-reference`** → hollow triangle `onormal` + thinner `penwidth: "1.0"` (vs. default `"2.0"`); **barrel `export`** → inverted arrowhead `inv`; `core` → `dashed` + `"1.0"`; `npm` → `"1.0"`.
- **`tsPreCompilationDeps`:** Defaults to `false` (dropping compile-time-erased TypeScript dependencies); `true` includes them; `"specify"` marks which edges exist only before compilation (`preCompilationOnly`) so rules (e.g., `no-circular`) can exempt type-only cycles ([options-reference.md](https://github.com/sverweij/dependency-cruiser/blob/main/doc/options-reference.md)).

#### Madge
- Excludes `npm` and Node core modules by default, resolves TypeScript path aliases via `tsConfig`, and supports `detectiveOptions.ts.skipTypeImports` and `skipAsyncImports` to suppress erased type imports or dynamic imports when computing cycles ([pahen/madge README](https://github.com/pahen/madge/blob/master/README.md)).
- Uses a minimal **3-color dependency-state scheme**: blue (has dependencies), green (no dependencies / leaf), red (circular dependency). Clean for cycle hunting, but nodes show bare file paths with no architectural role, export surface, or responsibility cue.

#### ArchUnit
- Not a graph visualizer, but influential prior art for **naming and checking architectural vocabulary**: `layeredArchitecture()`, Onion architecture, cycle-free `slices()`, and PlantUML component diagrams enforced directly as unit tests ([ArchUnit User Guide](https://www.archunit.org/userguide/html/000_Index.html)). Shows that readers think in *Controller / Service / Persistence / Slice* boundaries, not class/function AST kinds.

#### CodeSee, Swimm, and CodeTour
- **CodeSee:** Acquired by GitKraken on May 14, 2024 to integrate its code-understanding capabilities into GitKraken's DevEx platform ([GitKraken press release](https://www.gitkraken.com/press-releases/gitkraken-acquires-codesee)); standalone `codesee.io` maps are no longer operated independently. Serves as a practical reminder to keep code maps embedded in active investigation workflows (IDE / PR / trace-from-here) rather than disconnected diagrams.
- **Swimm:** Currently positioned as an AI-assisted codebase understanding and continuous docs-as-code platform ([docs.swimm.io](https://docs.swimm.io/)). Official Swimm documentation highlights **Auto-sync** (CI/IDE checks keeping docs aligned with code), **Smart Tokens** (code-coupled symbol references), and **Mermaid diagrams** embedding Smart Tokens so diagram labels stay tied to renamed symbols rather than drifting into prose.
- **CodeTour:** Active (non-archived) VS Code extension storing `.tour` JSON walkthroughs in git ([microsoft/codetour README](https://github.com/microsoft/codetour/blob/main/README.md)). Each step binds a sequence number, target directory or file/line, and concise description — a strong precedent for CodeGraph's ordered **Workflow** view, though CodeTour steps are manually authored rather than statically derived.

---

## 3. How Prior Art Handles Five Core Representation Questions

| Question | Recurring Pattern Across Primary Sources |
| --- | --- |
| **Categorizing nodes** | Strong tools separate *structural kind* (File, Function, Class, Type) from *architectural role* (Controller, Service, Slice, UI Component) — never jamming both into one flat enum without hierarchy. Graphic economy limits top-level silhouettes to a handful of recognizable archetypes (Moody 2009; ArchUnit; React DevTools). |
| **Labeling cards (*what it is / what it does / where it lives*)** | C4 requires `Name` + `[Type / Technology]` + short responsibility description ([C4 notation](https://c4model.com/diagrams/notation)). Sourcetrail and C4 move *where it lives* to the enclosing group/container box so single-file views don't repeat paths on every card. Full signatures and line spans sit in details-on-demand (Shneiderman 1996; React DevTools). |
| **React components, hooks, effects, JSX** | Official React docs keep the **Render Tree** separate from the **Module Dependency Tree**; DevTools hides host elements (`<div>`, `<span>`) by default and nests **hooks** inside the owning component rather than exploding them into top-level graph nodes; **Effects** mark synchronization with external systems, distinct from pure rendering and event handlers. |
| **Public exports vs. internal helpers** | Sourcetrail separates `public` / `protected` / `private` compartments inside class cards and collapses non-connected members behind a count badge. Dependency-Cruiser marks barrel re-export edges with a distinct arrowhead (`inv`). |
| **Type-only files & imports without clutter** | Dependency-Cruiser and Madge both make type-only dependencies **explicitly toggleable** (`tsPreCompilationDeps`, `skipTypeImports`). When shown, Dependency-Cruiser visually **demotes** them with thinner strokes (`1.0` vs. `2.0`) and hollow-triangle arrowheads (`onormal`) so runtime flow stays dominant while type contracts remain inspectable. |

---

## 4. Common Failure Modes / Anti-Patterns in Static Call Graphs

| Anti-Pattern | Comprehension / Notation Violation | Visible Symptom to Readers |
| --- | --- | --- |
| **1. Bare function/file names** | Dual Coding (Moody 2009); C4 element completeness | Card says `handle()` or `utils.ts` — reader must click into source to learn whether it is an exported handler, hook, pure helper, or type container. |
| **2. Mixing AST syntax kinds with semantic roles** | Semiotic Clarity (overload/redundancy) & Graphic Economy (Moody 2009) | Nodes randomly labeled `ArrowFunction`, `Const`, `Component`, `Service`, and `Export` in the same badge slot, making sibling cards incomparable. |
| **3. Silently dropping library hooks / framework calls (or flooding them)** | Cognitive Fit (Moody 2009); React's Effect/Hook mental model | Dropping `useEffect`, `fetch`, or `router.use` hides *why* a component triggers network calls; rendering every `useState`/`clsx`/`map` call creates hairball noise. |
| **4. Repeating raw paths on every node inside a single-file view** | Complexity Management (Moody 2009); Shneiderman context separation | Visual noise drowns short symbol names when 90% of nodes live in the same file; location matters mainly on **cross-file** boundary stubs. |
| **5. Uniform card shapes and single-channel encoding** | Perceptual Discriminability (primacy of shape) & Visual Expressiveness (Moody 2009) | Every file, component, hook, helper, and type definition looks like an identical rounded rectangle differentiated only by tiny text. |
| **6. Overloaded or vague edge styles (`"uses"`)** | Semiotic Clarity (overload); C4 arrow rule | Runtime calls, JSX renders, dynamic lazy imports, barrel re-exports, and compile-time type imports share the same solid arrow, misleading readers about runtime order and side effects. |
| **7. Unbounded hairball graphs with dense crossings** | Complexity Management (Moody 2009); Purchase (1997) edge crossings; LaToza & Myers (2011) | Whole-repo call graphs trigger instant disorientation; readers abandon the canvas and fall back to text search. |
| **8. Presenting static guesses as exact runtime truth** | Murphy et al. (1998) extractor variance; Sourcetrail incomplete-state precedent | Unresolved dynamic dispatch, callbacks, or parse failures silently vanish without uncertainty markers, breeding false confidence ("nothing calls this, safe to delete"). |
| **9. Coloring by file extension instead of meaning** | Cognitive Fit & C4 consistent semantic color | Coloring `.ts` cyan and `.tsx` blue (`dependency-cruiser` default) answers "what syntax is in this file?" when the reader is asking "what architectural role does it play?" |
| **10. Missing legend or undocumented secondary notation** | C4 legend mandate; Petre (1995) secondary notation gap | Columns, dashed strokes, fades, or badges encode crucial meaning that newcomers never notice or misinterpret. |

---

## 5. Implications & Design Axes for TypeScript in CodeGraph

These are **open design axes and trade-offs** surfaced by the prior art — not decisions — organized by downstream grilling ticket:

- **For `#54` — Node semantic taxonomy & IR facets:**
  - *Single flat kind vs. orthogonal facets:* Keeping *syntax kind* (function/class/const/interface), *semantic archetype* (component/hook/handler/service/type/barrel), *file Role*, and *visibility/export status* as separate IR facets avoids Semiotic Clarity overload while keeping a clean language-agnostic seam for Rust/Python later.
  - *Graphic Economy budget:* Prior art argues for ~6–7 immediately distinguishable top-level visual archetypes/silhouettes; finer TS/React distinctions (e.g., `memo`, `forwardRef`, Server vs. Client) may fit better as secondary badges or filter facets.
  - *Explicit uncertainty facet:* Sourcetrail's *non-indexed / incomplete* states and Murphy et al. (1998) motivate deciding whether heuristic/unresolved targets get an explicit visual state instead of vanishing.
- **For `#55` — Canonical node card anatomy & naming rules:**
  - *C4 triad vs. density:* How tightly to follow C4's `Name` + `[Archetype / Tech]` + concise deterministic *what it does* line inside cards vs. offloading details (signatures, parameters, full paths) to a details-on-demand panel.
  - *Where location lives:* Enclosing-group headers (Sourcetrail) keep intra-file cards clean; *external/cross-file* stubs still need a compact relative path or owning-file pill so readers know where a hop goes.
  - *Legend & secondary notation:* Deciding whether a compact persistent legend + explicit column/lane headers are mandatory so Petre's secondary-notation cues stay legible to newcomers.
- **For `#56` — React, server, and types file decomposition in File view:**
  - *Internal compartments & progressive disclosure:* Sourcetrail's `public / protected / private` compartments and hidden-unconnected-member counts offer a blueprint for separating **Exported API**, **Internal Helpers**, **Hooks / Effects / State**, and **Types / Props** inside a single file card or File view.
  - *Built-in React hooks & effects:* Tension between `GLOSSARY.md`'s current **Library** rule (*libraries never appear*) and React comprehension: surfacing `useEffect` / external-sync boundaries (or summarizing hooks as compact chips inside the component card rather than separate graph nodes) addresses mystery behavior without exploding node counts.
  - *Host JSX elements:* React DevTools hides `<div>`/`<span>` by default — supporting the case for hiding intrinsic DOM tags while keeping component **Render edges**.
  - *Server/route files & Workflow alignment:* LaToza & Myers (2011) and CodeTour favor explicit ordering, loop/branch context, and step descriptions in **Workflow**, while **File view** aligns closely with Understand's **Butterfly** pattern (*Used by → Focus → Calls/Renders*).
- **For `#57` — TypeScript edge kinds & type-dependency rules:**
  - *Revisiting `ADR 0001`'s type-only drop rule:* `dependency-cruiser` (`onormal`, thin stroke, `tsPreCompilationDeps: "specify"`) and `madge` (`skipTypeImports`) show that type-only dependencies are noisy as *default structural wiring* yet valuable when **demoted visually and toggleable** (especially for `types.ts` files and prop contracts).
  - *Distinct edge vocabulary:* Separating **Import**, **Lazy import** (dashed), **Re-export / Barrel** (distinct head or pass-through folding), **Call**, **Render** (JSX), and **Type reference** — while avoiding generic `"uses"` labels (C4) and keeping total line-style variety within Graphic Economy.
  - *Edge bundling:* Sourcetrail's count-weighted bundled edges help cut Purchase's (1997) edge-crossing cost at overview/folder granularity without losing drill-down fidelity.
- **For `#58` — Static extraction tiering (`tree-sitter` vs. `tsserver`):**
  - *Accuracy vs. cost & honest labeling:* Per Murphy et al. (1998), differing extraction fidelity (fast syntactic AST vs. full type-checked symbol/alias/re-export resolution) alters the resulting graph. A key design axis is which signals are strictly reliable from `tree-sitter` alone (JSX tags, `export` keywords, hook naming, `import type` syntax) vs. requiring `tsserver` (re-export resolution, type-only imports without the `type` keyword, `tsconfig` aliases, cross-file call targets), and whether degraded/fallback edges display an explicit confidence badge.

*Note on existing repo decisions:* React's own split between the **Render Tree** and **Module Dependency Tree** and `dependency-cruiser`'s split between `archi` and `dot` strongly corroborate CodeGraph's existing `ADR 0001` split (structural import views vs. behavioral call views). The two existing constraints most directly challenged by prior art are (a) hiding **all** library calls unconditionally (specifically React hooks/effects & external I/O boundaries) and (b) dropping **all** type-only imports with no toggleable, visually demoted inspection mode.

---

## Sources

1. Moody, D. L. (2009). *The "Physics" of Notations: Toward a Scientific Basis for Constructing Visual Notations in Software Engineering*. IEEE Transactions on Software Engineering, 35(6), 756–779. [https://doi.org/10.1109/TSE.2009.67](https://doi.org/10.1109/TSE.2009.67)
2. Shneiderman, B. (1996). *The Eyes Have It: A Task by Data Type Taxonomy for Information Visualizations*. Proceedings 1996 IEEE Symposium on Visual Languages, 336–343. [https://doi.org/10.1109/VL.1996.545307](https://doi.org/10.1109/VL.1996.545307)
3. Brown, S. *The C4 Model for Visualising Software Architecture* and *Notation Guide*. [https://c4model.com/](https://c4model.com/) and [https://c4model.com/diagrams/notation](https://c4model.com/diagrams/notation)
4. Petre, M. (1995). *Why Looking Isn't Always Seeing: Readership Skills and Graphical Programming*. Communications of the ACM, 38(6), 33–44. [https://doi.org/10.1145/203241.203251](https://doi.org/10.1145/203241.203251)
5. Purchase, H. C. (1997). *Which Aesthetic Has the Greatest Effect on Human Understanding?* Graph Drawing (GD '97), LNCS, 248–261. [https://doi.org/10.1007/3-540-63938-1_67](https://doi.org/10.1007/3-540-63938-1_67)
6. Storey, M.-A. (2006). *Theories, Tools and Research Methods in Program Comprehension: Past, Present and Future*. Software Quality Journal, 14(3), 187–208. [https://doi.org/10.1007/s11219-006-9216-4](https://doi.org/10.1007/s11219-006-9216-4)
7. Sillito, J., Murphy, G. C., & De Volder, K. (2008). *Asking and Answering Questions during a Programming Change Task*. IEEE Transactions on Software Engineering, 34(4), 434–451. [https://doi.org/10.1109/TSE.2008.26](https://doi.org/10.1109/TSE.2008.26)
8. LaToza, T. D., & Myers, B. A. (2011). *Visualizing Call Graphs*. 2011 IEEE Symposium on Visual Languages and Human-Centric Computing (VL/HCC), 117–124. [https://doi.org/10.1109/VLHCC.2011.6070388](https://doi.org/10.1109/VLHCC.2011.6070388)
9. Murphy, G. C., Notkin, D., Griswold, W. G., & Lan, E. S.-C. (1998). *An Empirical Study of Static Call Graph Extractors*. ACM Transactions on Software Engineering and Methodology (TOSEM), 7(2), 158–191. [https://doi.org/10.1145/279310.279314](https://doi.org/10.1145/279310.279314)
10. React Official Documentation — *Understanding Your UI as a Tree*, *React Developer Tools*, *React Compiler Introduction*, and *Rules of React*. [https://react.dev/learn/understanding-your-ui-as-a-tree](https://react.dev/learn/understanding-your-ui-as-a-tree), [https://react.dev/learn/react-developer-tools](https://react.dev/learn/react-developer-tools), [https://react.dev/learn/react-compiler/introduction](https://react.dev/learn/react-compiler/introduction), [https://react.dev/reference/rules](https://react.dev/reference/rules)
11. React DevTools Source (`facebook/react`) — `packages/react-devtools-shared/src/frontend/types.js`. [https://github.com/facebook/react/blob/main/packages/react-devtools-shared/src/frontend/types.js](https://github.com/facebook/react/blob/main/packages/react-devtools-shared/src/frontend/types.js)
12. Sourcetrail (archived `2021-12-13`) — repository & `DOCUMENTATION.md`. [https://github.com/CoatiSoftware/Sourcetrail](https://github.com/CoatiSoftware/Sourcetrail), [https://github.com/CoatiSoftware/Sourcetrail/blob/master/DOCUMENTATION.md](https://github.com/CoatiSoftware/Sourcetrail/blob/master/DOCUMENTATION.md)
13. SciTools Understand — product documentation landing page. [https://scitools.com/](https://scitools.com/)
14. Dependency-Cruiser — repository, `src/report/dot/default-theme.mjs`, and `doc/options-reference.md`. [https://github.com/sverweij/dependency-cruiser](https://github.com/sverweij/dependency-cruiser), [https://github.com/sverweij/dependency-cruiser/blob/main/src/report/dot/default-theme.mjs](https://github.com/sverweij/dependency-cruiser/blob/main/src/report/dot/default-theme.mjs), [https://github.com/sverweij/dependency-cruiser/blob/main/doc/options-reference.md](https://github.com/sverweij/dependency-cruiser/blob/main/doc/options-reference.md)
15. Madge — repository & `README.md`. [https://github.com/pahen/madge](https://github.com/pahen/madge), [https://github.com/pahen/madge/blob/master/README.md](https://github.com/pahen/madge/blob/master/README.md)
16. ArchUnit — Official User Guide. [https://www.archunit.org/userguide/html/000_Index.html](https://www.archunit.org/userguide/html/000_Index.html)
17. GitKraken (May 14, 2024) — *GitKraken Acquires CodeSee; Launches New DevEx Platform*. [https://www.gitkraken.com/press-releases/gitkraken-acquires-codesee](https://www.gitkraken.com/press-releases/gitkraken-acquires-codesee) (also note public org repo [https://github.com/Codesee-io/codesee-action](https://github.com/Codesee-io/codesee-action))
18. Swimm — Official Documentation. [https://docs.swimm.io/](https://docs.swimm.io/)
19. CodeTour — repository & `README.md`. [https://github.com/microsoft/codetour](https://github.com/microsoft/codetour), [https://github.com/microsoft/codetour/blob/main/README.md](https://github.com/microsoft/codetour/blob/main/README.md)
