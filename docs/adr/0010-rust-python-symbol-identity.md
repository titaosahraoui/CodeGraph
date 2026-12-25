# Preserve symbol identity across ownership and presentation changes

Rust trait and inherent methods can share a name and owner, and Python getters and setters can even share a property. Give each declaration or independently meaningful executable block its own identity throughout an analysis. Keep source location, logical ownership, visibility and eligibility to start a Workflow separate so that refining the graph preserves selection.

## Consequences

- Extend [the three-layer taxonomy](0002-three-layer-node-taxonomy.md) for Rust and Python with the `macro` kind and the `task`, `fixture` and `lifecycle` archetypes. Preserve TypeScript classification and the existing color families. Require evidence for semantic roles.
- A Rust implementation can refine a method's owner across files. Keep the trait context and source location, and leave ambiguous owners unresolved. Python property grouping preserves each accessor. Several route registrations can point to one handler.
- An inspectable enum variant can appear as a row. A selected symbol retains its identity across card and row changes, views and language-server updates. This guarantee covers one analysis session, with persistence across arbitrary edits outside its scope.

See [Decide shared node kinds, roles and ownership for Rust and Python](https://github.com/titaosahraoui/Maintrail/issues/101) for the accepted cases and fixture requirements.
