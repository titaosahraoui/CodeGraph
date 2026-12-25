# Keep one selection across views, and open search results in File view

Maintrail has one selection at a time: a symbol, a file or a folder. The highlight and the details panel always show the same thing. Search and entry points open File view with the symbol selected, and starting a Workflow is a separate action. These rules apply to TypeScript, Rust and Python alike.

This revises [ADR 0009](0009-workflow-trace-consistency.md), where search listed only traceable symbols and a click started a Workflow. Which symbols can be traced does not change, nor do TypeScript symbols, labels, edges and layout.

## Considered Options

- **Keep opening search results as a Workflow:** rejected because structs, traits, enums and data classes cannot be traced, so they could never be found. Rows that can be traced get a Trace button instead.
- **Apply the new rules to Rust and Python only:** rejected because search, clicks and Back are shared, and a mixed project would behave differently from one row to the next.
- **Clear the selection when its card is hidden:** rejected because folding a group, a filter or a server update would close what the user is reading.
- **Add a Back step for each selection:** rejected because Back would walk through clicks instead of views. Each step remembers its last selection instead.
- **Follow a deleted symbol to another with the same name:** rejected because labels are not identity, as [ADR 0010](0010-rust-python-symbol-identity.md) records.

## Consequences

- Re-export and `mod` rows are links, not symbols. One click opens their target, while every other rail row selects.
- Entry points no longer start a trace on a plain click.
- Details need callers and callees from the whole project, not only from the view on the canvas.
- The root of a Workflow is separate from the selection.
- History keeps the selection, position, zoom and folds of each step, and drops steps whose file or root is gone.
- A renamed symbol counts as deleted.

See [Decide search, click, inspection and selection persistence](https://github.com/titaosahraoui/Maintrail/issues/109) for the accepted cases.
