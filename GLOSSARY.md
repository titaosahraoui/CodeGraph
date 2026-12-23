# Glossary

## Views

**Overview**
The first graph a user sees: the overview entry file(s) and what they directly depend on, with folders standing in for the files inside them. Built from import edges (type-only edges hidden by default).
_Avoid_: main graph, full graph

**Folder view**
The files of one folder, how they depend on each other, and what they depend on (or are used by) one hop outside the folder. Built from import edges.

**File view**
The symbols, nested effect blocks, declarations, and re-exports of one file organized into optional compartments, alongside the calls, instantiations, renders, dispatches, wiring, optional type references, and one-hop neighbours crossing into or out of the file.

**Static declarations rail**
The collapsible side pane of a file view holding compact rows for declarations and mixed-file re-exports with no visible edges in the current view, keeping the flow corridor unobstructed.
_Avoid_: sidebar, declaration panel, types panel

**Workflow**
The ordered chain of calls, instantiations, renders, dispatches, and wiring downstream of one chosen traceable symbol (the root), with step numbers and control-flow context (excluding type references). The deepest level; reached by "trace from here".
_Avoid_: flow, call tree

**Expand**
Revealing what sits behind one node in place: a folder opens into its files, a file shows its own direct dependencies. Only that node grows; the rest of the graph is untouched.

## Relationships

**Import edge**
"File A depends on file B": A imports something from B (value or type-only, including side-effect imports with no named bindings; type-only edges stay hidden by default). Imports of libraries (anything that is not a file of the project) are not import edges.

**Library**
Anything imported that is not a file of the project (a package, a runtime built-in). Libraries never appear as nodes or edges in the overview, folder view, or file view; project-side declarations and blocks that invoke library primitives (such as hooks, effects, contexts, or schemas) remain project facts, not libraries.
_Avoid_: external (reserved for call targets outside the project)

**Lazy import**
An import edge whose runtime loading is deferred until the code runs rather than when the file loads (distinct from static or mixed static-and-lazy imports). Drawn dashed when value-only (dotted when type-only; dash-dot when mixed).

**Render edge**
"Component A renders component B": B appears as an element in A's markup. Weighs the same as a call edge in the file view.

**Used by**
The incoming side of a file view: the files whose symbols call, instantiate, render, dispatch, wire, or (when type references are shown) reference something defined in the focused file.

**Call edge**
"Symbol A directly invokes symbol B" at a specific site in A's body.

**Instantiate edge**
"Symbol A constructs class or type B" at a specific site in A's body.
_Avoid_: new edge, constructor call

**Dispatch edge**
"Symbol A invokes a trait or interface method B" whose concrete implementation is resolved dynamically.
_Avoid_: virtual call, trait edge

**Wire edge**
"Symbol A passes or registers project symbol B to run, wrap, or supply context later without directly invoking it" (such as event handlers, nested effects, contexts, middleware, routers, HOCs, or lazy components).
_Avoid_: reference edge, callback edge, uses edge

**Wiring value**
A constant that connects code instead of holding data: a server or router instance (`express()`, `Router()`) or a wrapped symbol (`withAuth(Card)`). A file view puts it with the code, not among schemas, contexts and config, whether or not a wire edge touches it.
_Avoid_: config, constant

**Type reference**
"Declaration A depends on project type, interface, or enum B at compile time" (in signatures, contracts, or heritage clauses, excluding body casts and libraries).
_Avoid_: type edge, type usage

**Hop**
One edge away from the node in focus.

## Architecture

**Role**
What part a file or folder plays in the project's architecture (controller, service, registry, router, middleware, page, component, types, schema, config, barrel, …), recognised from file and folder names or whole-file shape (e.g., pure re-export barrels, type-only files) — never from individual symbols. A role decides only colour and column; it never creates or hides an edge.
_Avoid_: layer, type, archetype

**Node kind**
The syntax declaration form of a code symbol (`function`, `method`, `class`, `interface`, `typeAlias`, `enum`, `value`, `struct`, `trait`, `module`, `external`). Language-neutral where constructs are shared.
_Avoid_: role, archetype

**Archetype**
The optional semantic role an individual symbol plays inside the code (`component`, `hook`, `effect`, `handler`, `route`, `middleware`, `context`, `schema`, `test`), orthogonal to its node kind and file role.
_Avoid_: role, node kind

**Facet**
An independent modifier attached to a symbol — visibility (`exported`, `default`), execution (`async`), runtime boundary (`client` / `server` directive), or declaration erasure (`ambient`) — orthogonal to node kind and archetype.
_Avoid_: tag, flag, kind

**Container**
A symbol that other symbols are declared inside and belong to: a class, interface, struct, trait, component, hook, or object literal. A workflow can be grouped by container.
_Avoid_: parent, wrapper, class (for a component or an object)

**Mixed**
The role of a folder whose name matches no role and whose files don't share one.

**Unreached file**
A project file that no entry point (including framework-routed pages, layouts, and route handlers) reaches through import edges: dead code, a script, or something only tests use. Ambient declaration files are reported as ambient rather than flagged as warnings.

**Explorer**
The sidebar's tree of the project's folders and files; choosing an item opens its view on the canvas.

## Presentation

**Node card**
The visual representation of a file, folder, or code symbol across views, answering *what it is*, *what it does*, and *where it lives*.
_Avoid_: box, tile, flow node

**Display label**
The human-facing name shown for a symbol or file, distinct from its stable internal identifier.
_Avoid_: node id, raw name

**Summary line**
An optional single-line description of what a node does, derived strictly from deterministic static code signals rather than generated prose.
_Avoid_: AI summary, caption

**Demo**
The workflow of the bundled sample project shown on the website, for visitors to explore before installing. It replays results recorded from the real analysis and never analyzes a visitor's own code.
_Avoid_: live graph, playground, web version
