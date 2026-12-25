# Find Rust and Python entries per project part, from manifests first

Each crate, Python project and JavaScript package finds its own entries. Rust and Python read `Cargo.toml` and `pyproject.toml` as text and fall back to file conventions when a manifest is missing or broken. This extends [ADR 0008](0008-structural-view-alignment.md) and uses the real imports of [ADR 0012](0012-rust-python-relationships.md). TypeScript behavior does not change.

## Considered Options

- **Use file conventions only:** rejected because custom binary paths, library names and declared scripts are written only in the manifest, and imports between crates cannot be matched without the library name.
- **Ask Cargo or Python for the project layout:** rejected because it runs project tooling, which Restricted Mode forbids, and the views must work without it.
- **Find entries once for the whole repository:** rejected because an entry in one language would hide a part that has none.
- **Show every runnable file in Overview:** rejected because dozens of scripts or examples would bury the application. They stay behind closed folder cards but still count for reachability.
- **Draw `mod` lines from a library that only declares modules:** rejected because ADR 0012 keeps them out of the graph. The modules appear as cards without an edge from the library.
- **Show a logical module tree in Explorer, or merge `db.rs` with `db/`:** rejected because the views would stop matching the files on disk.

## Consequences

- A card never stands for several crates or several top-level Python packages.
- Imports from tests, examples, benches and loose scripts do not stop a library from being an entry. Test imports never appear in Overview.
- A file with a main guard is always reached, even when nothing imports it.
- An import that cannot be followed is listed in details and draws no edge. Calls are never used to guess it.
- Modules that frameworks load by name count only with evidence, such as a literal name passed to a known loader or a Django settings file.
- Language servers never change these views.

See [Decide Overview, Folder view and Explorer behavior](https://github.com/titaosahraoui/Maintrail/issues/108) for the accepted cases.
