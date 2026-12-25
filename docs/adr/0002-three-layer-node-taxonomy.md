# Three-layer node taxonomy: Node kind, Archetype, and Facets

Maintrail separates symbol classification into three orthogonal dimensions instead of flattening semantic roles and modifiers into `NodeKind`: **`kind`** (syntax declaration form), optional **`archetype`** (architectural/behavioral role), and **`facets`** (independent modifiers: `isExported`, `isDefaultExport`, `isAsync`, `directive: "client" | "server"`, `isAmbient`). File/folder **`Role`** stays separate from individual symbols, while `entryKind` stays strictly for why execution starts at a node.

Extended for Rust and Python by [ADR 0010](0010-rust-python-symbol-identity.md): the `macro` kind and the `task`, `fixture` and `lifecycle` archetypes.

## Considered Options

- **Expand `NodeKind` with flat entries** (`component`, `hook`, `exportedFunction`, `memoComponent`, `nextRoute`, …): rejected because it mixes syntax, framework wrappers, visibility, and semantic roles in one slot (violating Moody's Semiotic Clarity and Graphic Economy) and bloats language-neutral IR for Rust and Python.
- **Infer a `pure` / `sideEffect` facet statically**: rejected because purity cannot be guaranteed reliably in TypeScript/JavaScript without whole-program effects analysis; marking unknowns as pure would mislead readers.
- **Attach `isTypeOnly` to `CodeNode` for `export type { Foo }`**: rejected because the same class or symbol can be imported/exported as a value in one place and as a type in another; type-only erasure belongs on bindings and edges, leaving `isAmbient` solely for `declare …` / `.d.ts` declarations.

## Consequences

- TypeScript adds exactly three `NodeKind` values (`typeAlias`, `enum`, `value`), keeping Rust and Python untouched; object-literal methods reuse `method`, namespaces reuse `module`, and `const enum` shares `enum`.
- `Archetype` stays bounded to 9 entries (`component`, `hook`, `effect`, `handler`, `route`, `middleware`, `context`, `schema`, `test`), with explicit precedence (`test` → `route` → `middleware` → `context` → `schema` → `effect` → `component` → `hook` → `handler` → `None`) and `archetypeConfidence` (`syntax` | `heuristic` | `lsp`) to surface uncertainty honestly.
- Wrapped declarations unwrap for classification (`memo`/`forwardRef` → `function`/`component`, `useCallback` → `function`/`handler` when event-named or event-wired, `lazy(() => import(…))` → `value`/`component`). Built-in state/memo/ref hooks stay out of `Archetype`.
- `isExported` and `isDefaultExport` are separate booleans because a TypeScript symbol can be both named- and default-exported.
- File `Role` gains `types`, `schema`, `config`, and `barrel` (allowing whole-file shape detection for `barrel` and type-only files, without classifying by individual symbol labels).
