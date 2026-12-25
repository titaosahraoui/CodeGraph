# Import edges for structural views, call edges for behavioural views

The overview and folder view are built from **import edges** (file A imports a project file B), while the file view and the workflow stay on **call edges**. Calls alone miss how most apps are wired: `app.use(authMiddleware)`, `router.use("/admin", adminRouter)` and lazily loaded pages pass functions by reference and never call them, so a call-only overview would show `app` disconnected from its middleware, routers and pages. Imports answer "what depends on what", which a newcomer needs first; calls answer "what happens, in what order", which matters once they've picked a file.

The call-based fallback for Rust and Python ends with [ADR 0012](0012-rust-python-relationships.md), which gives them real import edges.

## Considered Options

- **Aggregate call edges by file/folder** (no new edge kind): rejected because it drops reference-passing wiring, the exact links the overview must show. Kept only as a temporary fallback for languages whose import edges don't exist yet (Rust, Python).
- **Import edges everywhere**: rejected for the file view, because imports can't say which function uses which, or in what order.

## Consequences

- Library imports, type-only imports and barrel re-exports are filtered or followed so import edges stay meaningful (see GLOSSARY: Library, Lazy import). **Revised by [ADR 0005](./0005-edge-kinds-wire-and-type-dependencies.md):** type-only imports are now retained in the IR (`isTypeOnly: true`) and counted for file reachability, while staying hidden by default behind a `"Types"` toggle.
- TypeScript specifier resolution must understand tsconfig/jsconfig `paths` and `baseUrl`, otherwise aliased imports would be misclassified as libraries.
- Two edge sources can disagree (a file imported but never called). That is expected, not a bug.
