# Draw Rust and Python relationships from what the source states

Rust and Python keep the six edge kinds of [ADR 0005](0005-edge-kinds-wire-and-type-dependencies.md), and TypeScript behavior does not change. An edge must come from something written in the source, never from implicit execution such as operators or `Drop`. In Overview and Folder view, Rust and Python move from call-derived edges to real imports, which ends the temporary fallback in [ADR 0001](0001-import-edges-for-structural-views.md).

## Considered Options

- **Treat every `X::new()` as construction:** rejected because a name proves nothing. It is a call to `new`, whose body shows the construction.
- **Wire only functions passed to recognized APIs, as TypeScript does:** rejected because Rust and Python pass functions by name to many ordinary calls, and the function would look unused. Any project function or method passed or stored by name is wired, including in a struct field, an attribute, a collection or a `return`. A plain local alias is not. Classes still need a recognized API, since `isinstance(x, User)` runs nothing.
- **Show `spawn(work())` as a call:** rejected because the caller does not wait for `work`. It is wired, while awaited work stays a call.
- **Draw `mod` declarations as file edges:** rejected because they would link a crate root to almost everything. They count for reachability only, so an unreached Rust file is one the crate does not include.
- **Hide all candidates above the display limit:** rejected because it looks like there are none. The declared method stays and the number not drawn is stated.

## Consequences

- One expression gives one relationship, apart from a dispatch and its candidates. Registration takes precedence over decoration, and scheduling over calling.
- A decorated function points to its decorator, so tracing it reveals the wrapper. A router points to its handlers.
- Rust has no module init, so a constant whose initializer calls project code is the source of those edges.
- Routes, tasks and registrations need evidence from a closed list of frameworks. Code using any other framework follows the general rules, without a route or task role.
- A candidate stays possible even when a language server supplied it, until one target is confirmed.
- A cycle that closes only through a candidate or a guess is labelled possible.
- A project call with several plausible targets has no edge. Its candidates appear in the caller's details.
- A method call can cross files without an import, so Folder view and File view can disagree. ADR 0001 already accepts this.

See [Decide runtime edges, type references and structural imports](https://github.com/titaosahraoui/Maintrail/issues/104) for the accepted cases.
