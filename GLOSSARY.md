# Glossary

## Views

**Overview**
The first graph a user sees: the main entries of each part of the project and what they directly depend on, with folders standing in for the files inside them. Loose scripts, examples and benchmarks stay behind a closed folder, and imports from Rust and Python tests are not drawn. Built from import edges (type-only edges hidden by default).
_Avoid_: main graph, full graph

**Folder view**
The files of one folder, how they depend on each other, and what they depend on (or are used by) one hop outside the folder. Built from import edges.

**File view**
The symbols, nested effect blocks, declarations, and re-exports of one file organized into optional compartments, alongside the calls, instantiations, renders, dispatches, wiring, optional type references, and one-hop neighbours crossing into or out of the file.

**Static declarations rail**
The collapsible side pane of a file view holding compact rows for declarations and mixed-file re-exports with no visible edges in the current view, keeping the flow corridor unobstructed.
_Avoid_: sidebar, declaration panel, types panel

**Module init**
The code a file runs when it loads, outside any function or class, shown as one symbol. In Python, code under the main guard is a separate symbol, the **main block**, and a file that only imports, defines, registers and sets plain constants has no module init.
_Avoid_: module body, script, `<module>`

**Compartment**
One of the titled sections that sort a file view's symbols by what they are: Entry & Public API, Internal, Module init, Types & Contracts, Schemas, Contexts & Config, and Re-exports.
_Avoid_: section, group, category

**Promoted declaration**
A declaration shown as a card in its compartment because an edge drawn in the current view touches it. Without such an edge it is a row in the static declarations rail. Selecting it never promotes it.
_Avoid_: pinned, expanded

**Workflow**
The ordered chain of calls, instantiations, renders, dispatches, and wiring downstream of one chosen traceable symbol (the root), with step numbers and control-flow context (excluding type references). In Rust and Python, a trace shows but does not go past types, macros and methods without a body. The deepest level; reached by "trace from here".
_Avoid_: flow, call tree

**Expand**
Revealing what sits behind one node in place: a folder opens into its files, a file shows its own direct dependencies. Only that node grows; the rest of the graph is untouched.

## Relationships

**Import edge**
"File A depends on file B": A imports something from B (value or type-only, including side-effect imports with no named bindings; type-only edges stay hidden by default). Naming something in B by its full path counts as importing it. Imports of libraries (anything that is not a file of the project) are not import edges.

**Library**
Anything imported that is not a file of the project (a package, a runtime built-in). Libraries never appear as nodes or edges in the overview, folder view, or file view; project-side declarations and blocks that invoke library primitives (such as hooks, effects, contexts, or schemas) remain project facts, not libraries.
_Avoid_: external (reserved for call targets outside the project)

**Lazy import**
An import edge whose runtime loading is deferred until the code runs rather than when the file loads, such as a Python import inside a function or a module named in a call to a known loader (distinct from static or mixed static-and-lazy imports). Drawn dashed when value-only (dotted when type-only; dash-dot when mixed).

**Render edge**
"Component A renders component B": B appears as an element in A's markup. Weighs the same as a call edge in the file view.

**Used by**
The incoming side of a file view: the files whose symbols call, instantiate, render, dispatch, wire, or (when type references are shown) reference something defined in the focused file.

**Call edge**
"Symbol A directly invokes symbol B" at a specific site in A's body.

**Instantiate edge**
"Symbol A constructs class or type B" at a specific site in A's body. A function that returns a new value, such as Rust's `Foo::new`, is called; the construction happens inside it.
_Avoid_: new edge, constructor call

**Dispatch edge**
"Symbol A invokes a trait, interface or abstract method B" whose concrete implementation is resolved dynamically. It leads to the declared method and to each **candidate implementation**.
_Avoid_: virtual call, trait edge

**Candidate implementation**
A concrete method that a dispatch edge might run. It stays possible, whoever listed it, until a single target is confirmed.
_Avoid_: target, resolved implementation

**Wire edge**
"Symbol A passes, stores or registers project symbol B to run, wrap, or supply context later without directly invoking it" (such as event handlers, nested effects, contexts, middleware, routers, HOCs, lazy components, decorators, injected dependencies, or scheduled tasks). If A waits for B at that point, it is a call edge instead.
_Avoid_: reference edge, callback edge, uses edge

**Wiring value**
A constant that connects code instead of holding data: a server or router instance (`express()`, `Router()`), a wrapped symbol (`withAuth(Card)`), or a Rust or Python lookup table of functions. A file view puts it with the code, not among schemas, contexts and config, whether or not a wire edge touches it.
_Avoid_: config, constant

**Type reference**
"Declaration A depends on project type, interface, or enum B at compile time" (in signatures, contracts, or heritage clauses, excluding body casts and libraries).
_Avoid_: type edge, type usage

**Confidence**
How well a relationship or archetype is supported: a **guess** (matched by name or convention), proven by the source itself, or confirmed by a language server.
_Avoid_: accuracy, certainty, score

**Hop**
One edge away from the node in focus.

## Architecture

**Role**
What part a file or folder plays in the project's architecture (controller, service, registry, router, middleware, page, component, types, schema, config, barrel, …), recognised from file and folder names or whole-file shape (e.g., pure re-export barrels, type-only files) — never from individual symbols. A role decides only colour and column; it never creates or hides an edge.
_Avoid_: layer, type, archetype

**Node kind**
The declaration form of a code symbol (`function`, `method`, `class`, `interface`, `typeAlias`, `enum`, `value`, `struct`, `trait`, `module`, `macro`, `external`). Languages share a kind when they share a construct.
_Avoid_: role, archetype

**Archetype**
The optional semantic role an individual symbol plays inside the code (`component`, `hook`, `effect`, `handler`, `route`, `middleware`, `context`, `schema`, `test`, `task`, `fixture`, `lifecycle`), independent of its node kind and file role. A task runs independently scheduled work, a fixture provides test dependencies, and a lifecycle symbol handles a recognized phase such as startup or teardown.
_Avoid_: role, node kind

**Facet**
An independent modifier attached to a symbol — visibility (`exported`, `default`), execution (`async`), runtime boundary (`client` / `server` directive), or declaration erasure (`ambient`) — orthogonal to node kind and archetype.
_Avoid_: tag, flag, kind

**Container**
A symbol that other symbols belong to, such as a class, enum, struct, trait, module, enclosing function, component or object literal. A Workflow can be grouped by container, each symbol going to its nearest one; a file is not a container.
_Avoid_: parent, wrapper, class (for a component or an object)

**Logical owner**
The container a declaration belongs to, even when the declaration lives in another file. A Rust method can belong to a type declared elsewhere.

**Symbol identity**
What distinguishes one declaration or executable block from another throughout an analysis. A symbol keeps its identity when its label, classification, known owner or presentation changes.

**Mixed**
The role of a folder whose name matches no role and whose files don't share one.

**Entry**
A file where execution or outside use of the project starts: a binary, an app, a script, a framework-routed page or route handler, or a library that no other part of the project imports. Tests are never entries. An entry need not have its own card in the overview.
_Avoid_: root (reserved for the start of a workflow), main file

**Barrel**
A file with nothing but re-exports and, in Rust, module declarations, such as many `index.ts`, `lib.rs` and `__init__.py` files.
_Avoid_: index file, facade

**Crate or package card**
A folder card that stands for exactly one Rust crate or one top-level Python package.
_Avoid_: project card, module card

**Unreached file**
A project file that no entry reaches through import edges or, in Rust, module declarations: dead code, or something only tests use. Ambient declaration files are reported as ambient rather than flagged as warnings. Tests and empty `__init__.py` files are never flagged.

**Restricted Mode**
How a project opens until the user trusts it: code and executables from the project are not run on purpose. It limits what language servers may do but is not a sandbox.
_Avoid_: safe mode, sandbox

**Explorer**
The sidebar's tree of the project's folders and files; choosing an item opens its view on the canvas.

## Presentation

**Node card**
The visual representation of a file, folder, or code symbol across views, answering *what it is*, *what it does*, and *where it lives*.
_Avoid_: box, tile, flow node

**Display label**
The human-facing name shown for a symbol or file, distinct from its stable internal identifier.
_Avoid_: node id, raw name

**Qualified label**
A display label with its logical owners in front, written the way its language writes them (`UserService.create`, `Foo::new`, `<Foo as Display>::fmt`). Used wherever a symbol appears away from its container. It never includes the file, which is shown separately.
_Avoid_: full name, qualified ID, path

**Frame**
A container drawn around the members shown inside it, instead of as a single node card. In a file view it holds only members written in that file, even when the container itself is defined elsewhere.
_Avoid_: box, wrapper

**Lane**
A labelled division of a Rust or Python type's frame that says where its methods come from: one per impl header in Rust (`impl Display for Foo`), or instance methods, class and static methods, and properties in Python.
_Avoid_: section, group, impl block

**Selection**
The one symbol, file or folder the user has picked: highlighted on the canvas and described in the details panel. It can stay picked while nothing in the current view shows it, and it is separate from the root of a workflow.
_Avoid_: focus, active node, current node

**Summary line**
An optional single-line description of what a node does, derived strictly from deterministic static code signals rather than generated prose.
_Avoid_: AI summary, caption

**Demo**
The workflow of the bundled sample project shown on the website, for visitors to explore before installing. It replays results recorded from the real analysis and never analyzes a visitor's own code.
_Avoid_: live graph, playground, web version
