# Write qualified labels in each language's own syntax and keep handler source names

A qualified label puts a symbol's logical owners in front of its name the way its language writes them: `UserService.create`, `Foo::new`, `<Foo as Display>::fmt`. Rust trait and inherent methods can share a name and owner, so the label itself has to tell them apart in breadcrumbs and other places without chips. The file stays out of the label and is shown separately.

## Considered Options

- **`.` for every language:** rejected because Rust readers write and paste `Foo::new`, and `Foo.fmt` cannot name the trait.
- **`Foo::fmt` with a `Display` chip everywhere:** rejected because breadcrumbs have no chips. Inside the frame of `Foo`, the lane header names the trait. In a Workflow container box, a chip does.
- **Routes as handler labels, as [ADR 0003](0003-canonical-node-card-and-naming.md) does for TypeScript:** rejected for Rust and Python because one named handler can have several routes. The handler keeps its source name and shows routes alongside. TypeScript keeps its route labels.

## Consequences

- Labels come from recorded owner, trait and accessor facts, never from parsing an ID. IDs alone key selection, history and tracing, and breadcrumbs look up the current label by ID, so labels can improve during an analysis (see [ADR 0010](0010-rust-python-symbol-identity.md)).
- Search accepts either separator and also matches source names, module paths, public re-export names and routes.
- Symbols that still share a label are all shown and separated by path, line or `cfg` condition. An unresolved owner keeps its written name.

See [Decide node names, search aliases and disambiguation](https://github.com/titaosahraoui/Maintrail/issues/103) for the accepted cases.
