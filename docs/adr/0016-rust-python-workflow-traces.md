# Show uncertainty inside Rust and Python traces instead of hiding it

A Rust or Python **Workflow** often reaches a point where the source does not say exactly what runs next. The trace shows what is possible and marks it, rather than picking one answer or leaving the gap unmentioned. This extends [ADR 0009](0009-workflow-trace-consistency.md). TypeScript behavior does not change.

## Considered Options

- **Number each target of a dispatch separately:** rejected because it is one call in the source, and steps 3, 4 and 5 would read as three calls. The declared method and its candidates share one number, and candidates are marked `possible`.
- **Keep the limit of five candidates when tracing a trait or abstract method itself:** rejected because the trace could be empty. The limit keeps other traces readable, but here the implementations are the answer. They are drawn without step numbers, since the method does not call them. These edges exist only in that trace and never affect cycles, counts or File view.
- **Hide macros, enums and schemas, as TypeScript traces do:** rejected because building a response model is often the last meaningful step of a route. They appear as cards where the trace stops.
- **Leave unresolved calls to the details panel only:** rejected because the trace would look complete. The caller's card carries a count, without adding cards or edges.
- **Never put flow marks on `wire` edges, as ADR 0009 does:** rejected for scheduled work, because `tokio::spawn` in a loop does start work on each pass. Handlers, decorators and registrations stay unmarked, and nothing scheduled shows the await mark.
- **Divide a container box into impl lanes, as File view does:** rejected because a trace reads in call order and lanes would break it. The trait appears as a chip on the card.
- **Close a trace whose root can no longer be traced:** rejected because the symbol still exists, and closing would lose the reader's place.

## Consequences

- Grouping by file follows where code is written, and grouping by container follows its logical owner. A cross-file `impl` can therefore sit in different boxes in each mode.
- A return arc that relies on a candidate or a guess reads `↺ possible`, and becomes a plain `↺` once confirmed.
- Views need the number of unresolved calls and of undrawn implementations for each symbol.
- Default depth stays at 7 with no size limit. That was measured before the new `wire` and `dispatch` edges exist, so it must be measured again once they do.

See [Decide Workflow roots, grouping and trace continuity](https://github.com/titaosahraoui/Maintrail/issues/110) for the accepted cases.
