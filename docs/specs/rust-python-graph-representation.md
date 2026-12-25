# Rust and Python Graph-Representation Specification (Handoff)

> Status: **decision-complete handoff spec** (2026-12). It applies the [TypeScript specification](typescript-graph-representation.md) to Rust and Python and adds one shared rule set for search, selection and Back that covers all three languages. Nothing here is built yet.

Contents: [1. Sources](#1-sources) · [2. Data model](#2-data-model) · [3. Extraction and language servers](#3-extraction-and-language-servers) · [4. Names and search](#4-names-and-search) · [5. Relationships](#5-relationships) · [6. File view](#6-file-view) · [7. Overview, Folder view and Explorer](#7-overview-folder-view-and-explorer) · [8. Selection and navigation](#8-selection-and-navigation) · [9. Workflow and Cycles](#9-workflow-and-cycles) · [10. Fixtures](#10-fixtures) · [11. Interaction sequences](#11-interaction-sequences) · [12. Degraded modes](#12-degraded-modes) · [13. TypeScript regression](#13-typescript-regression) · [14. Implementation seams](#14-implementation-seams) · [15. Limits and scope](#15-limits-and-scope)

## 1. Sources

Terms are defined in [GLOSSARY.md](../../GLOSSARY.md). Reasons and rejected options are in the ADRs. Each decision ticket holds the full discussion.

| Concern | ADR | Decision ticket |
| --- | --- | --- |
| Identity, kinds, ownership | [0010](../adr/0010-rust-python-symbol-identity.md) | [#101](https://github.com/titaosahraoui/Maintrail/issues/101) |
| Labels and search | [0011](../adr/0011-native-qualified-labels.md) | [#103](https://github.com/titaosahraoui/Maintrail/issues/103) |
| Edges and imports | [0012](../adr/0012-rust-python-relationships.md) | [#104](https://github.com/titaosahraoui/Maintrail/issues/104) |
| Language servers and trust | [0013](../adr/0013-rust-python-server-upgrades.md) | [#105](https://github.com/titaosahraoui/Maintrail/issues/105) |
| File view | [0004](../adr/0004-file-view-decomposition-and-effect-nodes.md), [0007](../adr/0007-visual-encoding-layout-and-disclosure.md) | [#106](https://github.com/titaosahraoui/Maintrail/issues/106), [#107](https://github.com/titaosahraoui/Maintrail/issues/107) ([prototype](https://github.com/titaosahraoui/Maintrail/blob/eb634ffe50fb2af67643a09b78d1f5865ee64bfc/src/components/rust-python-file-view-prototype.html), variant B) |
| Overview, Folder view, Explorer | [0014](../adr/0014-rust-python-entries-and-structural-views.md) | [#108](https://github.com/titaosahraoui/Maintrail/issues/108) |
| Selection, search clicks, Back | [0015](../adr/0015-one-selection-across-views.md) | [#109](https://github.com/titaosahraoui/Maintrail/issues/109) |
| Workflow | [0016](../adr/0016-rust-python-workflow-traces.md) | [#110](https://github.com/titaosahraoui/Maintrail/issues/110) |
| Final reconciliation | | [#111](https://github.com/titaosahraoui/Maintrail/issues/111) |

Research: [Rust signals](https://github.com/titaosahraoui/Maintrail/blob/c7f44b2cf18ddeddd9245de832b028bd284d1b49/docs/research/rust-graph-signals.md), [Python signals](https://github.com/titaosahraoui/Maintrail/blob/c1cd5805f494b4a5e699ea2af71be408de5cafa1/docs/research/python-graph-signals.md).

**When sources differ, this document wins, then the later ADR, then the ticket.** Anything not mentioned here follows the TypeScript specification.

## 2. Data model

Behavior in this section is required. Field names marked *new* are proposals: an implementer may rename them.

### 2.1 Enums

| Type | Change |
| --- | --- |
| `NodeKind` | add `macro` |
| `Archetype` | add `task`, `fixture`, `lifecycle` |
| `Resolution` | add `syntax`, used by Rust and Python edges only |
| `EdgeKind`, `ImportMode`, `Role`, `EntryKind` | no new values |

### 2.2 What gets an identity

| Declaration | Kind | Notes |
| --- | --- | --- |
| Rust `fn`, Python `def` | `function` | Named nested functions are children of the enclosing function |
| Rust associated function or method, trait method signature or default body, Python method | `method` | A receiver-less Rust function in an `impl` is still a `method` |
| `struct`, `enum`, `trait`, `macro_rules!` | `struct`, `enum`, `trait`, `macro` | |
| Python class of any sort | `class` | Dataclass, `Enum`, ABC, `Protocol`, `TypedDict` and schema are recorded as specializations |
| Explicit type alias | `typeAlias` | |
| Named constant or static, wiring value, Python property | `value` | A property owns one `method` per accessor |
| Inline Rust `mod` | `module` | A file-backed module is its file, not a symbol |
| Python top-level code and main guard body | `module` | Two separate symbols: `module init` and `main block` |
| Assigned closure or lambda, registered callback, separately scheduled async block | `function` | Ordinary inline closures, lambdas and comprehensions belong to the enclosing function |

- **Rows with an identity:** Rust enum variants and members of a Python `Enum` can be found and selected, but are rows on their owner, never cards. Associated constants (`Foo::MAX`) work the same way.
- **Rows without an identity:** struct fields and Python class attributes.
- **No identity:** `impl` blocks, lanes, parameters, ordinary locals, imports, attributes, decorators, libraries.
- One parameterized test and one handler with several routes are each one symbol.
- Derives and other generated code are metadata on the source declaration. Never invent generated members.

### 2.3 Symbol IDs

- An ID is the only key for selection, history and tracing. It is never displayed or parsed for labels.
- An ID stays the same through label, owner, archetype and view changes within one analysis. After a re-analysis, a symbol is the same one only if its ID still exists.
- Generic trait arguments are part of the ID, so `From<Row>::from` and `From<Csv>::from` differ without a line suffix.
- Each accessor of a property, and `module init` and `main block` of one file, have different IDs.

### 2.4 Facts to record

| On | Facts |
| --- | --- |
| Every symbol | Physical file and lines; logical owner (`parentId`), which may be in another file; *new* owner status: `resolved`, `unresolved` or `library` |
| Rust symbols | Visibility (`pub`, `pub(crate)`, `pub(super)`, `pub(in …)`, none), async, unsafe, const, ABI, `cfg` condition, receiver form, trait with its generic arguments |
| Python symbols | Explicit export (`__all__`), non-public by convention, async, generator, abstract, final, overloads, instance/class/static binding, accessor role, decorators as written |
| Route handlers | *New* list of registrations: method, path as written, file and line |
| Types | *New* rows for fields, variants, members and associated constants |
| Each symbol | *New* counts for unresolved calls and undrawn implementations |
| Each edge | *New* `isCandidate` flag, and a call identifier shared by a dispatch and its candidates |
| Each unresolved call | *New* record: caller, line, written text, step number, possible targets, reason (`ambiguous` or `conditional`) |
| Each file | Unresolved imports with their line; whether an import is decided at runtime |

Unsupported facts stay unset. An unknown decorator is recorded by name and nothing is inferred from it.

### 2.5 Archetypes

Every archetype needs evidence, with confidence `syntax` when an import or full path proves it and `heuristic` when only the name suggests it. A decorator that merely looks like a route is at most a guess.

**Recognized frameworks (closed list).** Code using anything else follows the general rules: its functions and project decorators are still wired, but it gets no route or task role.

| | Rust | Python |
| --- | --- | --- |
| Web | Axum, Actix Web, Rocket | FastAPI and Starlette, Flask, Django |
| Commands (`EntryKind::Command`) | Tauri | Click, Typer |
| Scheduling (`task`) | `std::thread`, Tokio | `asyncio`, `threading`, `concurrent.futures`, Celery |
| Tests | `#[test]`, `#[tokio::test]` | pytest, `unittest` |
| Schemas (`schema`) | none | Pydantic |

- `task` marks scheduled closures, scheduled async blocks and Celery tasks. Scheduling a named function creates a `wire` edge and does not change that function's own role.
- `fixture` marks pytest fixtures. `lifecycle` marks recognized startup, shutdown, setup and teardown functions.
- Serde structs, SQLAlchemy models and Django models stay ordinary types.

## 3. Extraction and language servers

### 3.1 Static analysis owns the graph

It produces every symbol, ID, kind, label, import, step number and unresolved call. The graph is complete and usable without a server.

| Edge confidence | Meaning | Marker |
| --- | --- | --- |
| `heuristic` | A guess, such as the only project method with that name | `?` |
| `syntax` | Proven by scope, import, full path, `self` or `cls` | none |
| `lsp` | Confirmed by a server | none |

- **Receiver types.** Follow one explicit step: `self` or `cls`, an annotated parameter, field or variable, or direct construction (`repo = Repo()`, `Repo { .. }`). Never infer through a return value. Assigning another type to the variable cancels the inference.
- **Dispatch candidates.** Rust: explicit `impl Trait for X` blocks. Python: classes that inherit from the abstract class or `Protocol` in the source. Matching a `Protocol` only by shape is not enough.
- **Conditional code.** Several `cfg` alternatives, or `try/except ImportError` alternatives, keep all their symbols and imports. A call to them is unresolved until a server picks one.

### 3.2 What a server may change

Only edge targets, unresolved calls, dispatch candidates, guessed archetypes, inferred return types, and an owner that static analysis could not resolve. It never adds or removes a symbol. Resolving an owner may improve the label once.

| Server answer | Result |
| --- | --- |
| Another project symbol | Replace the target. `call`, `instantiate` and `dispatch` may change to fit it; `wire` and `typeRef` keep their kind |
| A project symbol for an unresolved call | Create the edge, with the call's original step number |
| Only definitions outside the project | Remove the edge |
| No answer, an error, an import that fails to resolve, or a location that maps to no symbol | Keep the previous state |
| A `.pyi` stub in the project | Use the matching source symbol, or keep the previous state |
| Non-empty implementation list from rust-analyzer | Replace the Rust candidates. An empty or failed list changes nothing. Python always keeps its static list |

- A definite answer wins over a `syntax` edge. An archetype with `syntax` confidence stays locked.
- A server can confirm or disprove a guessed archetype but never add one. A disproved route loses its archetype, entry status and registration edge together. The symbol, ID and any open trace stay.
- **Overview, Folder view, Explorer, reachability and circular imports never change during the server pass.** For this reason, guessed or proven route entries never count for reachability in Rust and Python.
- With `cfg` alternatives, use the one rust-analyzer picks, show its `cfg` chip and list the others in details. This can differ between machines.

### 3.3 Requests

- **Allowed:** `definition`; `implementation` (Rust only); `typeDefinition` for a guessed archetype or receiver; on-demand `hover`. **Excluded:** `references`, `callHierarchy`, `documentSymbol`, `semanticTokens`.
- **Order:** the open file or workflow, then guesses and unresolved calls, then `syntax` edges, each by file and line. Opening another view moves its calls to the front. Order never affects the final graph.
- **Limits:** 15 seconds per request, 32 at once, 5 minutes for the server to get ready, stop after 64 timeouts in a row. No overall limit. Hover shares the 32 slots and goes first.
- **Hover:** adds the inferred return type of a Python function without a return annotation and of a Rust closure assigned to a name, when File view or details open. Mark it as inferred. Never replace written text or resize a card.
- **Stale answers:** discard answers from an older job or revision, and answers whose calling or target file changed on disk since the analysis.

### 3.4 Restricted Mode

- **rust-analyzer** runs only when the project's Cargo and toolchain files contain nothing but settings known to be harmless. A custom `rustc`, a wrapper, a toolchain `path` or anything unrecognized means static analysis only, with a message naming the file and offering to trust the project. Build scripts and proc macros stay off.
- **Pyright** never runs an executable from inside the project. It may use a system Python found outside it and read a project `.venv`'s packages as files. If this cannot be guaranteed, Pyright does not start. A trusted project may use its `.venv` interpreter.
- No text may suggest that Restricted Mode is a sandbox.

## 4. Names and search

### 4.1 Labels

| Declaration | Inside its frame | Everywhere else |
| --- | --- | --- |
| Rust inherent method | `fmt` | `Foo::fmt` |
| Trait implementation | `fmt`, lane `impl Display for Foo` | `<Foo as Display>::fmt` |
| Generic trait implementation | `from`, lane `impl From<Row> for Foo` | `<Foo as From<Row>>::from` |
| Trait signature or default body | `save` | `Repository::save` |
| Python method, nested class member | `create` | `UserService.create`, `Outer.Inner.helper` |
| Nested function | `inner` | Python `top.inner`, Rust `top::inner` |
| Python property and accessors | `email` | `User.email`; accessors `User.email (get)`, `(set)`, `(delete)` |
| Enum variant, macro | `Fast` | `Mode::Fast`, `double!` |
| Python top-level code | `module init`, `main block` | the same, always with the filename |
| Unnamed blocks | `callback (on_event)` | `main › task (tokio::spawn)` |

- Include owners inside the file (`inner::Foo::new`). The file is shown separately. A cross-file `impl` uses its logical owner in the label and its own file as location.
- Show type arguments only when concrete: `Stack::push`, `Stack<u8>::push`. A blanket impl keeps its parameter: `<T as Render>::render`.
- A route handler keeps its source name. Its card adds the first registration in the source, such as `GET /users +1`; details list them all. Show paths as written, without adding router prefixes. TypeScript keeps route labels.
- Shorten long labels only visually, trimming the owner first. Tooltip, details, copied text and accessibility name keep the full label.
- **Shared labels:** show every symbol. Tell files apart by shortest unique path, one file by line, and conditional code by a `cfg(…)` chip plus line. A breadcrumb adds the line only when the label is duplicated in that file.
- **Unresolved owner:** use the name as written, attach the method to no candidate, and list possible owners in details.

### 4.2 Search

- Search covers every symbol that section 8.1 marks as findable, by source name, display label, qualified label, module path (`crate::auth::login`, `app.services.user_service.UserService.create`), public re-export name and route. Private import aliases do not match. `<module>` and `__main__` match but are never displayed.
- **Ranking**, ignoring case and separator style: (1) exact display, source or qualified name; (2) exact trailing part of a qualified name or module path; (3) exact public alias or route; (4) prefix; (5) anywhere. Break ties by file, line, then ID. A trait implementation also matches `Foo::fmt` and `Display::fmt` at rank 2.
- A row says which other name matched, such as `exported as Store`. A re-exported symbol appears once.
- Apply filters before the result limit, and say when results are cut: `Showing 50 of 132`.
- Results are one flat list: qualified label, kind, file and line.

## 5. Relationships

Direction is always user → used. An edge must come from something written in the source.

### 5.1 Runtime edges

| Source | Edge |
| --- | --- |
| `Foo { .. }`, `Foo(..)`, a variant with a payload | `instantiate` to the type; a variant edge targets the enum and names the variant in its detail |
| Unit variant, pattern, reading a constant | none |
| `Foo::new()`, `User.from_row()` | `call` to that function |
| Python `User(..)`, `cls(..)` | `instantiate` to the project `__init__` it defines or inherits, otherwise to the class |
| Method on a trait object, generic bound, abstract method or `Protocol` member | `dispatch` to the declared method and to each candidate, sharing one call and one step number |
| Method on a known concrete type | one `call` |
| Function or method passed as an argument | `wire`, detail = receiving call |
| Function stored in a struct field, attribute, collection or `return` | `wire`, detail = field, key, attribute or `return`. A plain local alias (`f = save`) gets none |
| Class passed as an argument | `wire` only for a recognized API |
| `tokio::spawn(work())`, `asyncio.create_task(work())` | `wire` only |
| `work().await`, `asyncio.gather(a(), b())`, `asyncio.run(main())`, `block_on(main())` | `call` |
| Project decorator | `wire` from the decorated function to the decorator |
| `Depends(get_db)`, pytest fixture parameter | `wire` from the function to the dependency or fixture |
| Route registration, router mount, `urlpatterns` | `wire` from the registering object to the registered one; an unnamed router uses the enclosing function |
| Project macro invocation | `call` to the macro |
| Calls written inside well-known library macros (`println!`, `assert!`, `write!`, `vec!`, `tokio::join!`) | as if written outside |
| Property read or assignment | `call` to the getter or setter, only when the receiver type is known |
| `super().save()`, inherited method | `call` to the method where it is defined |
| Operators, `Drop`, `?`, `.into()`, `__enter__`, iteration, library decorators, Rust attributes | none |

- **Five-candidate limit.** Above five, draw only the declared method and state "8 implementations, not drawn", with the full list in details.
- **A candidate is always `possible`**, even when rust-analyzer supplied it, until one target is confirmed.
- **Constants that run code.** A Rust constant whose initializer calls project code is the source of those edges, including calls inside its closure (`LazyLock::new(|| make_pool())`). In Python, `POOL = make_pool()` is a call from `module init`.
- **One relationship per expression**, apart from a dispatch and its candidates. Registration beats decoration, and scheduling beats calling. Several registrations between one router and one handler are one edge listing every route.
- **Merging.** One edge per source, target and kind. `×N` counts places in the source, so one call with four candidates is `×1`.
- **Step order.** Decorators from the outermost inward, then dependencies or fixtures in parameter order, then the body in evaluation order. `@retry(3)` appears only as `f → retry`. Default arguments and calls in Python class bodies belong to `module init`. A call keeps its number whatever happens to its edge, so numbers can have gaps.
- **Unresolved calls.** Several plausible project targets give no edge. They are listed under "Unresolved" in the caller's details and affect no trace, reachability result or call count. Library calls are not listed.

### 5.2 Type references

Fields, parameters, returns, generic bounds, aliases and inheritance, looking through wrappers such as `Arc<dyn Repo>` and `list[User]`, and including quoted Python annotations. Mark `implements` and `extends` in the detail. Exclude local variables, casts, `isinstance`, `except` clauses, library types, a symbol's reference to itself and a member's reference to its owner. They stay behind the "Types" toggle.

### 5.3 File imports

- Python `import` and `from`, Rust `use`, and inline Rust paths (`crate::db::save()`) replace call-derived file edges. Other workspace crates are project files. A method call without an import creates no file edge.
- A re-exported name leads to the defining file, and the re-exporting file counts as reached. A glob leads to the file it names.
- Imports under `if TYPE_CHECKING:` are type-only. Rust has no type-only imports.
- Python imports inside a function, and a literal module name passed to a known loader (`importlib.import_module`, Django `include`, `uvicorn.run`), are lazy. A `use` inside a Rust function is static.
- Merge per file pair, keeping type-only separate. Static plus lazy is mixed. A file never imports itself.
- TypeScript → Rust Tauri command edges stay.

## 6. File view

### 6.1 Placement

Same six compartments and rail as TypeScript, in the same order. Empty compartments are left out.

| Declaration | Placement |
| --- | --- |
| Function, wiring value (router, app, lookup table) | With the code, always on the canvas |
| Struct, enum or class with methods | A frame on the canvas, always |
| Struct, enum, alias or class with no methods | Types & Contracts, in the rail until connected |
| Trait or `Protocol`, even with default bodies | Types & Contracts, promoted as a frame when it or a method is connected |
| Pydantic model, even with validators | Schemas, Contexts & Config, in the rail until connected |
| Constant or static | Schemas, Contexts & Config, in the rail until connected |
| Project macro | With the code: Entry & Public API if `#[macro_export]` or publicly re-exported, otherwise Internal |
| `module init` / `main block` | Module init / Entry & Public API |

- **Public or internal.** Methods follow their type. Rust: any `pub` form is public. Python: `__all__` decides when present, otherwise a leading underscore means Internal. Routes, `main`, tasks and other entry points go to Entry & Public API.
- **When `module init` exists.** Any top-level assignment that calls project code, or any top-level statement such as `logging.basicConfig()`, a loop or a condition. Imports, definitions, docstrings, registrations, wiring values and assignments that call only library code (`logger = logging.getLogger(__name__)`) never create it. Code before and after the main guard is one card.
- **Inline Rust modules** are open frames placed by their own visibility. Their unconnected data goes to the rail as `inner::Config`. A module with nothing on the canvas gets no frame.
- **Nested functions, registered callbacks and scheduled tasks** sit in a frame around the function containing them.
- **Methods away from their type.** A File view shows only what the file contains. `impl Foo` in `b.rs` gives a `Foo` frame marked `defined in a.rs`, whose header selects the real `Foo`. In `a.rs`, details list the methods in other files. An unresolved owner's frame is marked `owner unresolved`, and one for a type from a library (`impl Render for Vec<u8>`) is marked `library type`. Neither header selects anything.

### 6.2 Lanes and cards

| Language | Lanes inside a type's frame |
| --- | --- |
| Rust | One per distinct impl header, in source order of its first line. Blocks with the same header share a lane |
| Python | Instance methods, then Class & static methods, then Properties |

- Methods keep source order within a lane. Leave out empty lanes and lanes whose methods are all behind `Show N more`.
- Leave out the lane header when the only lane is `impl Foo` or Instance methods. A single trait lane keeps its header. A trait's own frame has no lanes.
- Members use compact cards: name, then signature. Routes add a registration line.
- Fields, variants and associated constants sit in a strip on the type's card, closed by default (`4 variants`). An edge to `Mode::Fast` lands on `Mode`. Rail rows show only the count.
- A property is one card. An edge to any accessor lands on it and its tooltip names the accessor.

### 6.3 Promotion and folding

- **Any drawn edge promotes**, including guesses and candidates. When the last one disappears, the declaration returns to the rail at once.
- **Inline `#[cfg(test)]` module:** one closed `tests · 23` frame at the bottom of Internal. Closed, it draws no edges and promotes nothing. In dedicated test files, tests are ordinary Entry & Public API cards.
- **Test callers from other files:** one closed `Tests · 40` box at the bottom of "Used by", with no edges until it opens.
- **Large frames:** connected members always show. More than 8 unconnected ones fold behind one `Show N more` per frame. Top-level Entry & Public API cards never fold.
- **Neighbours** are individual cards with qualified labels, grouped by file, without frames or rail.

### 6.4 Re-exports

- A file with only re-exports, module declarations and docs shows the full-width list, even when its role is `entry`. Mixed files put re-exports in the rail.
- Rust: `pub use` is a re-export. `lib.rs` and `mod.rs` also list `mod` lines as **Modules** rows.
- Python: project imports in `__init__.py` are re-exports. In other files, only names in `__all__` or written `import X as X` are.
- **These rows are links with an arrow, not symbols.** One click opens the target (section 8.4).

### 6.5 Changes while reading

- Symbols move at once between rail, canvas and compartments. What the user opened or closed stays that way. Automatic folding is decided when the file first opens. An update never folds away the selected symbol.
- Leave no placeholder on the canvas. Details add a note such as "Moved from Entry & Public API to Internal by Pyright".
- An empty canvas keeps the note pointing to the rail. An empty `__init__.py` says the file defines no symbols.

### 6.6 Colors

| Item | [Family](../adr/0007-visual-encoding-layout-and-disclosure.md) |
| --- | --- |
| Function, method, property, macro; struct, enum or class with methods | Logic |
| Trait, `Protocol`, alias; struct, enum or class without methods | Contract |
| `route`, `middleware`, `task`, `lifecycle` | Entry / HTTP |
| `schema` | Data / Runtime |
| `test`, `fixture` | Test |
| `module init`, `main block`, inline module, constant, wiring value | Module / Structural |

An archetype's family wins over its kind's. Edge colors and the Legend follow ADR 0007, and the Legend adds the `possible` marker.

## 7. Overview, Folder view and Explorer

### 7.1 Entries

Each crate, Python project and JavaScript package finds its entries separately. Read manifests as text, never running Cargo or Python. The manifest wins, and conventions apply when it is missing or broken.

| | Manifest | Conventions |
| --- | --- | --- |
| Rust | `[[bin]]`, `[lib]` with paths and names, workspace members | `src/main.rs`, `src/lib.rs`, `src/bin/*` |
| Python | `[project.scripts]` | Main guard, `__main__.py`, `manage.py`, a file creating a `FastAPI()` or `Flask()` app |

- **Own card:** binaries, apps, declared scripts, and libraries no other project file imports. Imports from tests, examples, benches and loose scripts do not count against a library.
- **Closed folder card:** loose scripts, `examples/`, `benches/`. A project with only scripts shows them, up to 8 per folder. `build.rs` appears only in Folder view and Explorer. Tests are never entries.
- **A library that only declares modules** shows them as cards with the imports between them, no edge from the library, and `declares 7 modules`. An empty top-level `__init__.py` does the same with its direct files and folders.
- **More than 12 entry cards:** one closed card per crate or package. Decide this on opening and after a re-analysis, keeping anything the user opened.

### 7.2 Cards and roles

- A folder card never stands for several crates or several top-level Python packages. An import crossing into another one leads to its folder, with a `crate` or `package` chip. Details show the import name when it differs.
- **Role, in order:** Overview entry → `entry`; only re-exports, module declarations and docs → `barrel`; only type declarations and no function bodies → `types` (in Python: aliases, `Protocol`s, `TypedDict`s, enums, plain dataclasses), or `schema` for a file of Pydantic models; then the whole filename; then the existing name rules. An empty `__init__.py` is `other`, with `empty package file`.

| Filename (Rust and Python) | Role |
| --- | --- |
| `models`, `entities` | model |
| `services` / `repositories` | service / repository |
| `routes`, `router`, `urls` | router |
| `handlers`, Django's `views.py`, a Python `views/` folder | controller |
| `utils`, `helpers` | util |
| `settings`, `config` | config |
| `schemas` | schema |

### 7.3 Reachability

- Starting points are all entries, including those behind closed folders. Follow import edges, Rust `mod`, `#[path]` and `include!` lines, and each `__init__.py` an import runs. The last two groups are never drawn.
- A file with a main guard is always reached. `INSTALLED_APPS` and Django's conventional files are reached without an edge, only when the repo has a Django settings file.
- Imports from test files or `#[cfg(test)]` modules never make a file reached. A file declared under `#[cfg(test)]` is a test file.
- Label: "Not reached". Details: "No crate includes this file" or "No entry imports this file". Never flag tests, `conftest.py` or an empty `__init__.py`.
- An import that cannot be followed is listed under "Unresolved imports" with its line, and never guessed from calls. If a reached file computes a module name at runtime, unreached files of that project say "No import found, but some imports here are decided at runtime". Files that failed to parse or were skipped say so.

### 7.4 Folder view, Explorer and counts

- **Test imports** are never drawn in Overview. In Folder view, outside test folders join one closed `Tests · 12 files` card.
- **`db.rs` beside `db/`:** keep both. Details link each to the other.
- **Opening a crate or package card** goes straight to its only source folder. The breadcrumb still shows every level.
- **Explorer** is one tree of real files and folders with muted `crate`, `package` and `test` tags. It first opens the folders leading to entry cards, or only down to crates and packages above 12 entries. `__init__.py` and `mod.rs` open their File view.
- **Counts are files, not import lines:** `Imports 4 (+1 type) · imported by 6 (+12 tests)`, `declares 7 modules`, `imported directly by 3 files`, `14 files · 2 not reached`, `crate · 22 files`. Libraries and unresolved imports are never counted.

## 8. Selection and navigation

**This section applies to TypeScript too.** TypeScript symbols, labels, edges and layout do not change.

### 8.1 What each symbol allows

| Symbol | Find | Select | Trace |
| --- | --- | --- | --- |
| Function, method, accessor, test, task, `module init`, `main block` | Yes | Yes | Yes |
| Trait or abstract method without a body | Yes | Yes | Yes, through its implementations |
| Struct, enum, trait, class, alias, schema, macro | Yes | Yes | No |
| Property | Yes | Yes | No, trace an accessor |
| Constant | Yes | Yes | Only with outgoing runtime edges |
| Variant, `Enum` member, associated constant | Yes | Yes, as a row | No |
| Inline module | Yes | Yes | No |
| Field, impl block, lane header, library, re-export row | No | No | No |

Without a trace there is no Trace button. A type's details list its methods, each with its own button.

### 8.2 Search and entry points

- A click opens the symbol's File view, scrolled to it, selected, with details open, even from a Workflow. Rows that can be traced have a **Trace** button. Entry-point rows behave the same way.
- `Ctrl+K` opens search. Arrow keys move through results without changing the canvas, `Enter` opens File view, `Ctrl+Enter` traces. Focus stays in the search box.
- During updates, labels change in place while order and highlighted row stay. Re-analysis runs the search again and keeps the highlighted row if its symbol exists. Opening a result keeps the query and list.

### 8.3 One selection

- The selection is one symbol, file or folder. Highlight and details always match. Closing details clears it. `Esc` closes one thing at a time: drawer, cycle focus, selection. Clicking empty canvas keeps it.
- **Selecting a hidden symbol** opens only what hides it (rail, `Show N more`, Internal, frame, tests group, strip) and scrolls to it. It never promotes a row or turns "Types" on.
- **It survives** folding, filters, "Types", depth and server updates. A folded group holding it takes the highlight. If it is not in the view, details stay open with "Not shown in this view" and **Open file view**.
- **Look:** outline and tint, its edges bright and others faded, its lane header highlighted. Other symbols in the file with the same name get a dashed outline and a tag such as `1 of 3`, and details list them under "Also named fmt". These marks do not appear in Workflow.
- **Details** are a docked side panel, or a bottom sheet when the pane is narrow.

### 8.4 Clicks

| Click | Result |
| --- | --- |
| Single, on a card or ordinary rail row | Select without moving the view |
| Single, on a re-export row | Open the defining file with the declaration selected. The tooltip shows the full chain |
| Single, on `pub use store::*` or a `mod db` row | Open that file |
| Single, on a re-export of a library | Nothing: plain text without an arrow |
| Caller or callee in details, shown in this view | Select it, open what hides it, scroll to it |
| Caller or callee in details, not in this view | Open its File view |
| Double, on a symbol from another file | Open that file with the symbol selected |
| Double, on a symbol in its own File view | Nothing extra |
| Double, on a file or folder | Open its view |

A re-export chain that cannot be followed to the end opens the last file found and says so. No click on a card starts a trace.

### 8.5 Moving between views

| Move | Selected afterwards |
| --- | --- |
| File view → Workflow, using **Trace** | The root of the trace |
| Workflow → File view of the symbol's file | The same symbol |
| Any view → a different file | Nothing, unless a symbol was clicked |
| File view or Workflow → Folder view or Overview | The card of the symbol's file, or the closed folder holding it; nothing if neither exists |
| Folder view → File view, by double-clicking a file | Nothing |

The **trace root** is separate from the selection. Breadcrumb and Depth follow the root. Only **Trace** changes it.

### 8.6 Details

- Callers and callees cover the whole project in every view. In a Workflow, calls in the trace come first with step numbers, the rest under "Not in this trace".
- Counts include every relationship except type references, which are counted separately. Break out guesses, candidates and test callers.
- **Say what is known.** Zero callers reads "No callers found", never "unused", except:

| Symbol | Text |
| --- | --- |
| Constant without recorded uses, unit variant | "Uses of constants and unit variants are not tracked" |
| Implementation above the candidate limit | "May be called through `Repository::save` (8 implementations)", linking to the trait method |

- A variant's details show its source line, payload, a link to its enum and the uses that name it.

### 8.7 Back, Forward and removal

- Only changing views adds a step. Each step remembers its last selection, scroll position, zoom and opened folds.
- If the view changed meanwhile, show the current graph with the saved zoom and put the selected symbol at the same place on screen. With no selection, use the saved scroll position, or fit the view if that would show empty canvas.
- **Deleted symbol:** clear the selection with a note such as "`Report::fmt` is no longer in the project". Never switch to another symbol of the same name. A renamed symbol counts as deleted.
- **Deleted file or trace root:** remove its steps. If the open view loses its subject, open the closest existing folder with a note.

## 9. Workflow and Cycles

- **Follow** functions, methods, accessors, candidates, default trait bodies, scheduled blocks, and constants with outgoing runtime edges.
- **Show but stop at** structs, enums, classes without a project `__init__`, schemas, macros and methods without a body. They never have `+N more`. A Pydantic model with its own `__init__` follows the constructor rule, so the trace continues into it.
- **Dispatch** is one step and one hop. Candidate edges are marked `possible`. Details show one row with the candidates nested under it.
- **Starting from a trait or abstract method:** draw a `possible` edge without a step number to every implementation, ignoring the limit of five. A default body also shows its numbered steps. These edges exist only in that trace and never affect cycles, counts or File view. "8 implementations, not drawn" is a link that starts this trace.
- **Unresolved calls:** the caller's card shows `2 unresolved`, which opens the list in details.
- **Marks:** `wire` edges for scheduled work show loop and condition marks, never await. Other `wire` edges show none.
- **Nothing downstream:** show the single card with "No project calls found", and mention unresolved calls if there are any.
- **Depth:** default 7, one hop per edge, no size limit (see section 15.1).
- **Group by File** follows where code is written. **Group by Container** follows the logical owner across files: the nearest type, trait, enum, inline module or enclosing function. Default None. There are no lanes: the trait is a chip on the card.
- **Unknown owner:** one box per file, marked `owner unresolved`. When the owner is found, cards move into the real box. A folded box stays folded unless it holds the selected card.
- **Folded groups:** `×N` counts places in the source. A dispatch into one folded box is `×1`, with "1 dispatch · 2 possible targets" on hover.
- **Cycles** use `call`, `instantiate` and `dispatch` only. A cycle that closes only through a candidate or a guess is labelled `possible`, on its return arc (`↺ possible`) and in the Cycles tab. Implementations that are not drawn create no cycle.
- **Live updates:** each batch applies at once. The selected card keeps its place on screen, or the root if the selected card is not visible. A focused cycle that disappears clears with a note.
- **Root that can no longer be traced:** keep the trace open with the root's card, a note giving the reason and no Trace button.

## 10. Fixtures

Each pair is source text plus expected results. Implementation turns them into files under `crates/maintrail-core/tests/fixtures/`. Unless stated otherwise, results are **offline** (no server), edges are `syntax`, and type references are listed separately. `#n` is the step number.

### F1. Lookalike names, lanes and properties

```rust
// report.rs
use std::fmt::{self, Display};

pub struct Row { pub title: String }
pub struct Csv { pub line: String }
pub struct Report { pub title: String }

impl Report {
    pub fn new(title: String) -> Self { Self { title } }
    fn fmt(&self) -> String { normalize(&self.title) }
}
impl Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{}", Report::fmt(self)) }
}
impl From<Row> for Report { fn from(row: Row) -> Self { Report::new(row.title) } }
impl From<Csv> for Report { fn from(csv: Csv) -> Self { Report::new(csv.line) } }

fn normalize(s: &str) -> String { s.trim().to_string() }
```

| Expect | Result |
| --- | --- |
| Symbols | `Row`, `Csv`, `Report`, `Report::new`, `Report::fmt`, `<Report as Display>::fmt`, `<Report as From<Row>>::from`, `<Report as From<Csv>>::from`, `normalize`: nine distinct IDs, none with a line suffix |
| Edges | `Report::new → Report` instantiate; `Report::fmt → normalize` call; `<Report as Display>::fmt → Report::fmt` call; both `from → Report::new` call |
| Type references | `<Report as From<Row>>::from → Row`, `<Report as From<Csv>>::from → Csv`. None from a method to `Report` |
| File view | `Report` frame in Entry & Public API with lanes `impl Report`, `impl Display for Report`, `impl From<Row> for Report`, `impl From<Csv> for Report`; `normalize` in Internal; `Row` and `Csv` in the rail with "Types" off, promoted with it on |
| Search `Report::fmt` | `Report::fmt` first, then `<Report as Display>::fmt` |

```python
# users.py
from dataclasses import dataclass

@dataclass
class Row:
    email: str

class User:
    def __init__(self, email: str):
        self._email = email

    @property
    def email(self) -> str:
        return normalize(self._email)

    @email.setter
    def email(self, value: str) -> None:
        self._email = normalize(value)

    @classmethod
    def from_row(cls, row: Row) -> "User":
        return cls(row.email)

    def rename(self, value: str) -> None:
        self.email = value

def normalize(value: str) -> str:
    return value.strip().lower()
```

| Expect | Result |
| --- | --- |
| Symbols | `Row`, `User`, `User.__init__`, `User.email`, `User.email (get)`, `User.email (set)`, `User.from_row`, `User.rename`, `normalize`. No `module init` |
| Edges | Getter and setter → `normalize` call; `User.from_row → User.__init__` instantiate; `User.rename → User.email (set)` call |
| Type references | `User.from_row → Row`. None to `User` |
| File view | `User` frame with lanes Instance methods (`__init__`, `rename`), Class & static methods (`from_row`), Properties (one `email` card); `normalize` in Entry & Public API; `Row` in the rail |
| Search `email` | `User.email` and both accessors |

### F2. Dispatch, candidates and a possible cycle

```rust
pub trait Repository {
    fn save(&self, id: u32);
    fn save_all(&self, ids: &[u32]) { for id in ids { self.save(*id); } }
}
pub struct Database {}
impl Repository for Database { fn save(&self, id: u32) { write_row(id); } }
pub struct CachedRepo { inner: Box<dyn Repository> }
impl Repository for CachedRepo { fn save(&self, id: u32) { self.inner.save(id); } }

fn write_row(_id: u32) {}
pub fn store(repo: &dyn Repository) { repo.save(1); }
pub fn store_local() { let db = Database {}; db.save(2); }
```

```python
from abc import ABC, abstractmethod

class Repository(ABC):
    @abstractmethod
    def save(self, id: int) -> None: ...

    def save_all(self, ids: list[int]) -> None:
        for id in ids:
            self.save(id)

class Database(Repository):
    def save(self, id: int) -> None:
        write_row(id)

class CachedRepo(Repository):
    def __init__(self, inner: Repository) -> None:
        self.inner: Repository = inner

    def save(self, id: int) -> None:
        self.inner.save(id)

def write_row(id: int) -> None: ...

def store(repo: Repository) -> None:
    repo.save(1)

def store_local() -> None:
    db = Database()
    db.save(2)
```

Labels below use Rust. Python gives the same graph with `Repository.save`, `Database.save` and `CachedRepo.save`.

| Expect | Result |
| --- | --- |
| `store` | `dispatch` `#1` to `Repository::save`, plus `possible` `#1` to `<Database as Repository>::save` and `<CachedRepo as Repository>::save`. One call |
| `Repository::save_all` | The same three targets, with a loop mark |
| `<CachedRepo as Repository>::save` | The same three targets, including itself |
| `store_local` | `instantiate` to `Database` `#1`, one `call` to `<Database as Repository>::save` `#2` |
| `<Database as Repository>::save` | `call` to `write_row` |
| Type references | `Database → Repository` and `CachedRepo → Repository` (`implements` in Rust, `extends` in Python; in Rust the second also covers the `inner` field); `store → Repository`; in Python also `CachedRepo.__init__ → Repository` |
| Cycles | `<CachedRepo as Repository>::save (self, possible)` |
| Trace from `Repository::save` | Two `possible` edges without step numbers. The Cycles list does not change |
| Six more implementations added | `store` keeps only `Repository::save` with "8 implementations, not drawn". The possible cycle goes away. Details of each implementation say "May be called through `Repository::save` (8 implementations)" |
| rust-analyzer resolves `store`'s call to `Database` | One `call` with `lsp` confidence, still `#1` |

### F3. Callbacks, stored functions, decorators and scheduling

```rust
pub struct Button { pub on_click: fn() }
pub fn save() {}
fn parse_row(row: &str) -> usize { row.len() }
async fn notify(_id: u32) {}

pub fn button() -> Button { Button { on_click: save } }
pub fn pick() -> fn() { save }
pub fn parse_all(rows: Vec<&str>) -> Vec<usize> { rows.into_iter().map(parse_row).collect() }

pub async fn run(ids: Vec<u32>) {
    notify(0).await;
    for id in ids { tokio::spawn(notify(id)); }
    tokio::spawn(async move { notify(9).await; });
}
```

| Source | Edges |
| --- | --- |
| `button` | `wire` to `save` (`on_click`), `instantiate` to `Button` |
| `pick` | `wire` to `save` (`return`) |
| `parse_all` | `wire` to `parse_row` (`map`) |
| `run` | `call` to `notify` with the await mark; `wire` to `notify` with a loop mark and no await mark; `wire` to `run › task (tokio::spawn)` |
| `run › task (tokio::spawn)` | `call` to `notify` with the await mark. Archetype `task`, drawn in a frame around `run` |

```python
import asyncio
from functools import wraps

def log_calls(func):
    @wraps(func)
    def wrapper(*args, **kwargs):
        return func(*args, **kwargs)
    return wrapper

def audit() -> None: ...

@log_calls
def save() -> None:
    audit()

class Button:
    def __init__(self) -> None:
        self.on_click = save

HANDLERS = {"save": save}

async def notify(id: int) -> None: ...

async def run(ids: list[int]) -> None:
    alias = save
    await notify(0)
    for id in ids:
        asyncio.create_task(notify(id))
```

| Source | Edges |
| --- | --- |
| `save` | `wire` to `log_calls` `#1`, `call` to `audit` `#2` |
| `log_calls` | `wire` to `log_calls.wrapper` (`return`) |
| `Button.__init__` | `wire` to `save` (`on_click`) |
| `HANDLERS` | `wire` to `save` (`"save"`). A wiring value: on the canvas and traceable |
| `run` | `call` to `notify` (await), `wire` to `notify` (loop, no await). Nothing for `alias` |

No `module init` in the Python file.

### F4. Routes

```rust
// app.rs; users.rs defines both handlers
use axum::{routing::get, Router};
use crate::users::{create_user, list_users};

pub fn app() -> Router { Router::new().route("/users", get(list_users).post(create_user)) }
```

| Expect | Result |
| --- | --- |
| Edges | `app → list_users` `wire` (`GET /users`), `app → create_user` `wire` (`POST /users`), and no separate `get` or `post` wire |
| Handlers | Archetype `route`, confidence `syntax`, labels `list_users` and `create_user` |
| `#[get("/users")]` imported from `actix_web` | Route with that registration and no edge |
| `#[get]` from an unlisted crate | No route |

```python
# api.py; service.py defines the class UserService, schemas.py the Pydantic models
from fastapi import APIRouter, Depends, FastAPI
from .schemas import UserIn, UserOut
from .service import UserService

app = FastAPI()
router = APIRouter()
MAX_USERS = 5

def get_service() -> UserService:
    return UserService()

@router.get("/users")
@router.post("/users")
async def create_user(body: UserIn, service: UserService = Depends(get_service)) -> UserOut:
    user = await service.create(body)
    return UserOut(id=user.id)

@router.get("/health")
def _health() -> str:
    return "ok"

app.include_router(router, prefix="/api")
```

| Expect | Result |
| --- | --- |
| Edges | `app → router` `wire`; `router → create_user` one `wire` listing `GET /users` and `POST /users`; `router → _health` `wire`; `get_service → UserService` `instantiate` |
| Trace from `create_user` | `get_service` `#1` (`wire`), `UserService.create` `#2` (`call`, await), `UserOut` `#3` (`instantiate`), where that branch stops. `UserIn`, `router` and `app` are not shown |
| Card and breadcrumb | `create_user` with `GET /users +1`; `trace: create_user`. The `/api` prefix is not added |
| File view | `app`, `router`, `get_service`, `create_user` and `_health` in Entry & Public API, `MAX_USERS` in the rail, no `module init` |
| Pyright shows `router` is an unrelated project class | Both handlers lose route, entry status and registration edge. `_health` moves to Internal. IDs, selection and open traces stay. Only possible when the route was a guess, so test it with a name-only `router` from an unresolved import |
| FastAPI not installed | Same graph, with a note |

### F5. Constants, startup code, enums and macros

```rust
use std::sync::LazyLock;

macro_rules! double { ($x:expr) => { $x * 2 }; }

pub struct Pool { pub size: usize }
pub const MAX: usize = 5;
pub static POOL: LazyLock<Pool> = LazyLock::new(|| make_pool(MAX));
fn make_pool(size: usize) -> Pool { Pool { size } }

pub enum Mode { Idle, Fast(u32), Slow { delay: u32 } }
pub fn pick(fast: bool) -> Mode { if fast { Mode::Fast(1) } else { Mode::Idle } }
pub fn twice(n: u32) -> u32 { double!(n) }
```

| Expect | Result |
| --- | --- |
| Edges | `POOL → make_pool` call; `make_pool → Pool` instantiate; `pick → Mode` instantiate, conditional, detail `Fast`; `twice → double!` call |
| No edge | `MAX`, `Mode::Idle` |
| File view | `POOL` promoted in Schemas, Contexts & Config; `MAX` in the rail; `Pool` and `Mode` promoted in Types & Contracts, `Mode` with `3 variants`; `double!` in Internal |
| Trace | Available on `POOL`, not on `MAX`, `Mode` or `double!` |
| Details of `MAX` and `Mode::Idle` | "Uses of constants and unit variants are not tracked" |
| Details of `Mode::Fast` | Lists `pick` |

```python
# worker.py; pool.py defines make_pool
import logging
from .pool import make_pool

logger = logging.getLogger(__name__)
MAX = 5
logging.basicConfig()
POOL = make_pool(MAX)

def main() -> None:
    logger.info("ready")

if __name__ == "__main__":
    main()

print("loaded")
```

| Expect | Result |
| --- | --- |
| Symbols | `logger`, `MAX`, `POOL`, `main`, `module init`, `main block` |
| Edges | `module init → make_pool` call; `main block → main` call. None from `POOL` |
| File view | One `module init` card in Module init for the code on both sides of the guard; `main block` and `main` in Entry & Public API; the three constants in the rail |
| Without the `basicConfig`, `POOL` and `print` lines | No `module init` |
| Search `<module>` / `__main__` | `module init` / `main block`, each with its filename |

### F6. Tests

```rust
pub fn add(a: u32, b: u32) -> u32 { a + b }

#[cfg(test)]
mod tests {
    use super::*;

    struct Case { a: u32, b: u32 }

    #[test]
    fn adds() {
        let case = Case { a: 1, b: 2 };
        assert_eq!(add(case.a, case.b), 3);
    }
}
```

```python
# store.py
class Database: ...
def save(db: Database) -> bool:
    return True

# tests/conftest.py
import pytest
from store import Database

@pytest.fixture
def db() -> Database:
    return Database()

# tests/test_store.py
import pytest
from store import save

def test_save(db):
    assert save(db)

@pytest.mark.parametrize("n", [1, 2])
def test_many(n): ...
```

| Expect | Rust | Python |
| --- | --- | --- |
| Test edges | `tests::adds → tests::Case` instantiate, `tests::adds → add` call | `test_save → db` wire `#1`, `test_save → save` call `#2`, `db → Database` instantiate |
| Archetypes | `test` | `test`, `fixture`; `test_many` is one symbol |
| File view of the tested file | Closed `tests · 1` frame, no edges, `tests::Case` not promoted | Closed `Tests · 1` box in "Used by" |
| Caller count of the tested function | Test callers counted separately | The same |
| Structure | `use super::*` creates no edge | No test import in Overview; `store.py` is not reached through tests |

### F7. Modules, packages and re-exports

```rust
// src/lib.rs
pub mod db;
pub use db::Database;
// src/db/mod.rs
mod store;
pub use store::Database;
// src/db/store.rs
pub struct Database {}
// src/orphan.rs
pub fn unused() {}
```

```python
# shop/__init__.py
from .db import Database
# shop/db/__init__.py
from .store import Database
# shop/db/store.py
from typing import TYPE_CHECKING
if TYPE_CHECKING:
    from ..models import User

class Database:
    def save(self, user: "User") -> None:
        from ..audit import record
        record(user)
# shop/models.py
class User: ...
# shop/audit.py
def record(user) -> None: ...
# shop/orphan.py
def unused() -> None: ...
```

| Expect | Rust | Python |
| --- | --- | --- |
| Entry | `src/lib.rs` | `shop/__init__.py` |
| Import edges | `lib.rs → db/store.rs`, `db/mod.rs → db/store.rs` | `shop/__init__.py → store.py`, `db/__init__.py → store.py`, `store.py → models.py` type-only, `store.py → audit.py` lazy |
| Overview | `lib.rs → db/` | `shop/__init__.py → db/`; further edges appear when `db/` opens |
| Role of the inner package file | `barrel` | `barrel` |
| Click the `Database` export of the entry | Opens `db/store.rs` with `Database` selected | Opens `db/store.py` with `Database` selected |
| Search `Database` | One result | One result |
| Not reached | `orphan.rs`: "No crate includes this file" | `orphan.py`: "No entry imports this file" |
| Python symbol edges | | `Database.save → record` call; `Database.save → User` type reference |

### F8. Conditional and ambiguous calls

```rust
#[cfg(windows)]
fn sep() -> char { '\\' }
#[cfg(not(windows))]
fn sep() -> char { '/' }

pub fn join() -> char { sep() }
```

```python
try:
    from .fast import encode
except ImportError:
    from .slow import encode

def dump(thing) -> bytes:
    size = thing.measure()   # `measure` is defined by exactly one project class, Box
    return encode(size)
```

| Expect | Offline | With the scripted server |
| --- | --- | --- |
| `join` | Two `sep` symbols with `cfg` chips and lines. No edge, `1 unresolved` listing both | On Windows, one `call` to the first `sep`, which keeps step `#1` |
| `encode` call in `dump` | Import edges to `fast.py` and `slow.py`. No call edge, `1 unresolved` | `call` to the definition the server returns |
| `thing.measure()` | `heuristic` `call` to `Box.measure` with a `?` | Removed when the server returns only library definitions, `lsp` when it confirms. `encode` keeps `#2` either way |

### F9. Methods and owners across files

```rust
// a.rs
pub struct Foo {}
// b.rs
use crate::a::Foo;
impl Foo { pub fn run(&self) {} }
// c.rs: `Other` exists in both win.rs and unix.rs
#[cfg(windows)]
use crate::win::Other;
#[cfg(not(windows))]
use crate::unix::Other;
impl Other { pub fn start(&self) {} }
// render.rs
pub trait Render { fn render(&self); }
impl Render for Vec<u8> { fn render(&self) {} }
```

```python
# base.py
class Base:
    def save(self) -> None: ...
# child.py
from .base import Base

class Child(Base):
    def save(self) -> None:
        super().save()

def go(child: Child) -> None:
    child.save()
```

| Expect | Result |
| --- | --- |
| `b.rs` | `Foo` frame marked `defined in a.rs`; its header selects `Foo` in `a.rs`; label `Foo::run`, location `b.rs` |
| Details of `Foo` in `a.rs` | Lists `Foo::run` in `b.rs` |
| `c.rs`, offline | `Other` frame marked `owner unresolved`; details list both owners |
| `c.rs`, server resolves the owner | Real owner, same ID and selection |
| `render.rs` | `Vec<u8>` frame marked `library type`; label `<Vec<u8> as Render>::render` |
| Workflow grouped by File, then Container | `Foo::run` in the `b.rs` box, then in the `Foo` box |
| Python | `Child.save → Base.save` call; `go → Child.save` call; `Child → Base` type reference (`extends`) |

### F10. Project layouts

| Layout | Expected result |
| --- | --- |
| `lib.rs` with only `pub mod graph; pub mod model;`, where `graph.rs` uses `model` | Two cards, an edge between them, no edge from `lib.rs`, `declares 2 modules` |
| `src-tauri` importing two crates under `crates/` | Two `crate` cards, no `crates/` card |
| FastAPI app plus 40 files with main guards in `scripts/` | App card, one closed `scripts/` card, every script reached |
| Library imported only by its examples and tests | Still an entry |
| TypeScript app and a Python package without a main guard | Both have an entry in one Overview |
| Broken `Cargo.toml` | Entries found by convention |
| Workspace with 30 binaries | One closed card per crate |
| `importlib.import_module(name)` in a reached file | No edge; unreached files mention runtime imports |
| `include("users.urls")` | Lazy edge to `users/urls.py` |
| Folder view of `services/`, used by 12 test files | One closed `Tests · 12 files` card without edges |

### F11. Every fixture, twice

Run each fixture with no server and with a scripted fake server. Both runs must produce identical symbols, IDs, imports and step numbers. Tests against real servers stay opt-in.

## 11. Interaction sequences

| # | Steps | Expected |
| --- | --- | --- |
| J1 | F1: search `fmt`, open `Report::fmt`, then `<Report as Display>::fmt` | Each selects its own ID in its own lane. The other is marked `2 of 2` or `1 of 2`. Query and list stay |
| J2 | F1: with "Types" off, search `Row` and press `Enter` | File view, rail row highlighted, details open, no Trace button, not promoted |
| J3 | F4: trace `router`, select `UserService.create`, lower Depth to 1, then Back | Details stay with "Not shown in this view". The root stays `router`. Back restores the earlier view and selection |
| J4 | F4 with guessed routes: select `_health`, then the server disproves its route | Card moves to Internal, stays selected, details note the move. Trace then Back shows it at the same place on screen |
| J5 | F2: open a trace from `store`, select `<CachedRepo as Repository>::save`, then the server resolves the call to `Database` | The card leaves. Details stay open with "Not shown in this view" |
| J6 | F7: click the `Database` export in the entry file, then Back | `Database` selected in its own file, then the entry file with its earlier selection |
| J7 | F5: search `Mode::Fast` | `Mode` strip opens with the row highlighted. `Mode` stays where it was |
| J8 | F1: select `Report::fmt`, delete it from the source, re-analyze | Selection cleared with a note. `<Report as Display>::fmt` is not selected |
| J9 | F2: delete the root of an open trace, re-analyze | Closest existing folder opens with a note. Its steps are gone from Back |
| J10 | F1: select a method, open Folder view from the breadcrumb, then Back | The file's card is selected, then the method again at the same scroll position and zoom |
| J11 | A type with 30 methods, 8 connected; search selects a hidden one | `Show 22 more` opens and the method is highlighted. A later update does not fold it again |
| J12 | Select three symbols in one file, then Back | The previous view, not the previous symbol |

## 12. Degraded modes

| Situation | Behavior |
| --- | --- |
| Server missing, failed, timed out or crashed | Every view works. Confirmed answers stay. The banner gives the reason, how many calls were answered and one action: Install, Trust or Retry. Each language fails separately |
| Retry | Asks only about unanswered calls. No automatic restart |
| Missing Python packages, or a crate that fails to load | A note, not a failure. No edge is removed because an import did not resolve |
| File edited during the pass | Its late answers are discarded until re-analysis |
| Restricted Mode with `rustc-wrapper` in `.cargo/config.toml` | rust-analyzer does not start. The message names the file |
| Restricted Mode with a project `.venv` | Its packages are read as files. Nothing in it is run |
| Missing or broken manifest | Entries by convention |
| Unparsable file | Listed in Explorer with that reason, never "not reached" |

Server answers are not saved after the app closes. Re-analysis reuses the running server but asks again.

## 13. TypeScript regression

- [`ts_fixtures.rs`](../../crates/maintrail-core/tests/ts_fixtures.rs), `ts_file.rs`, `ts_project.rs` and their snapshots must pass **unchanged**: symbols, IDs, labels, archetypes, edges, step numbers, imports, roles, entries and cycles.
- New optional fields are left out of TypeScript output, so its snapshots do not grow. TypeScript edges never have `syntax` confidence.
- TypeScript keeps its route labels, its narrower rule for functions passed by name, its Container grouping, its traces and its circular-call list.
- Existing Rust and Python snapshots will change. Review each change against this document.
- Frontend tests for the older search, click and history behavior are **replaced** by section 8. Run J2, J3, J10 and J12 on a TypeScript project as well.
- In a mixed project, a TypeScript `invoke("cmd")` still leads to the Rust `#[tauri::command]`, and both files share one Overview.

## 14. Implementation seams

A pointer guide, not tickets. Earlier rows unblock later ones.

| Area | Where | Known gaps to close |
| --- | --- | --- |
| Data model | `crates/maintrail-core/src/model.rs`, `src/types/` | No `syntax` edges, candidates, unresolved calls, owner status or registrations |
| Rust and Python analyzers | `crates/maintrail-core/src/analyzers/{rust,python}/` | Enums become structs; aliases, constants, macros and variants are missing; any path ending in `new` counts as construction; macro contents and decorators are skipped; route attributes match any namespace; main block and module init share one symbol |
| Resolution | `crates/maintrail-core/src/resolve/` | More than five implementations drops the whole list; generic trait arguments are lost |
| Graph and search | `crates/maintrail-core/src/graph/` | `workflow_step` skips enums; `wire` always drops its marks; search covers only traceable symbols and limits before filtering |
| Structure | `crates/maintrail-core/src/structure/` | No manifests; entries found once per repository; `representative` merges sibling crates; no `mod` reachability; file edges come from calls |
| Servers and trust | `crates/maintrail-lsp/`, `src-tauri/src/commands.rs` | Restricted Mode starts rust-analyzer without checking Cargo settings; Pyright gets no interpreter settings; retry means full re-analysis |
| Selection and history | `src/App.tsx`, `src/nav/history.ts`, `src/components/{Sidebar,DetailsPanel}.tsx` | `selectedId` is the trace root; history keeps only the view; details know only what is on the canvas, so whole-project callers need a backend query |
| Labels and layout | `src/details/displayLabel.ts`, `src/layout/{fileView,grouping,viewModel}.ts` | Owners are parsed from IDs; `planCentre` puts Rust and Python in one flat group, and a test locks that in; `isContainer` misses enums, modules and functions |

Restricted Mode is a security fix and can ship first, on its own. Section 8 is independent of the analyzers and can also ship separately.

## 15. Limits and scope

### 15.1 Measure depth again

Depth 7 was measured before the new `wire` and `dispatch` edges existed. Once they do, repeat the measurement in [#110](https://github.com/titaosahraoui/Maintrail/issues/110): up to 600 roots per project, depth 7, no server, on Maintrail's Rust, Python's `asyncio` and `pip`. Keep 7 if the 99th percentile is at most 250 cards in every project (it was 171, 24 and 45). Otherwise, bring the default back for a decision.

### 15.2 Accepted limits

- Functions reached only through a local alias, dynamic lookup (`getattr`) or a parameter call have no edge.
- Uses of constants and unit variants are not tracked.
- A symbol whose ID needs a line suffix, such as a `cfg` duplicate, can lose its selection when a re-analysis follows an edit above it.
- Folder view and File view can disagree, because a method call can cross files without an import.
- An edge into conditional code can differ between machines.

### 15.3 Out of scope

Other languages, frameworks outside the list in section 2.5, macro expansion, generated members, inferring types through return values, saving server answers between sessions, file watching, generated prose summaries, and release work.
