# Let language servers refine Rust and Python edges, never the set of symbols

Rust and Python keep the two-pass split of [ADR 0006](0006-extraction-tiering-and-lsp-scope.md). Static analysis produces every symbol, ID, kind, import and unresolved entry, and the graph is usable without a server. rust-analyzer and Pyright may change only edge targets, dispatch candidates, guessed archetypes, inferred return types and an owner that static analysis could not resolve. TypeScript behavior does not change.

## Considered Options

- **Keep two edge confidence levels, `heuristic` and `lsp`:** rejected because without a server a call through an explicit import would look as doubtful as a name-only match. Rust and Python edges add `syntax` for targets proven by scope, import, full path or `self`.
- **Lock `syntax` edges against the server, as archetypes are:** rejected because the server sees shadowing, macros and conditional code that static analysis cannot. A definite server answer wins for edges. Archetypes stay locked.
- **Run rust-analyzer in every untrusted project:** rejected because turning off build scripts and proc macros is not enough. Project Cargo and toolchain files can replace `rustc` with any executable.
- **Never run rust-analyzer in an untrusted project:** rejected because every new Rust project would lose precision until trusted. It runs only when those files contain nothing but settings known to be harmless.
- **Treat a class that matches a Python `Protocol` by shape as a candidate:** rejected because it is a guess. Pyright cannot list implementations, so Python candidates come from written inheritance only.
- **Save server answers between sessions:** rejected because it needs rules for spotting outdated answers.

## Consequences

- A definite answer can turn an unresolved call into an edge. Every call keeps its original step number, so a trace can have gaps.
- Guessed routes never count for file reachability in Rust and Python, because disproving one would change Overview.
- Resolving a cross-file owner can improve a Rust label once. This is an exception to ADR 0006, which freezes labels.
- Overview, Folder view, file reachability and circular imports never change during the server pass.
- No answer, an error or an import that fails to resolve keeps the existing edge. Only a definition known to be outside the project removes one.
- When the server disproves a guessed route, its archetype, entry status and registration edge go together. The symbol and its ID stay.
- rust-analyzer sees only code active on the current machine, so conditional code can give a different edge on another machine. The `cfg` chip explains why.
- In Restricted Mode, Pyright never runs an executable from inside the project. Restricted Mode is not a sandbox, and the interface must not claim that it is.

See [Decide static extraction and live language-server upgrades](https://github.com/titaosahraoui/Maintrail/issues/105) for the accepted cases.
