# Research: Current CodeGraph TypeScript Analyzer and View Gaps

- **Ticket:** `titaosahraoui/CodeGraph#53` (under map `#50`)
- **Base commit:** `55d59bd` (`feat(ui): Cursor/VS Code-style workbench with Material file icons`)
- **Method:** Static source audit traced directly against repository files (`file:line` citations below). All 6 fixture traces are derived directly from reading the source code rather than executing modified builds.

---

## Executive Summary

CodeGraph already has a clean TypeScript pipeline—tree-sitter parsing (`analyzers/typescript/*`), shared specifier/tsconfig alias resolution (`resolve/{typescript,tsconfig}.rs`), separate import edges vs. call edges (`structure/imports.rs`, `graph/mod.rs`), `tsserver`-backed `textDocument/definition` + `textDocument/implementation` upgrades (`codegraph-lsp/*`), and role-colored structural views paired with call/render views (`src/map/*`, `src/layout/*`, `src/components/*`).

However, auditing the code against `GLOSSARY.md`, `docs/adr/0001-import-edges-for-structural-views.md`, and `docs/design.md` reveals concrete **bugs**, **dropped TypeScript constructs**, **false-positive/false-negative graph edges**, and **visual flattening** on TS-only projects:

1. **Exports metadata is inverted:** `Analysis::file_details` treats every top-level non-module symbol (unexported helpers, Express synthetic routes, test blocks, unexported interfaces) as an export, ignores `Scope.exported`, drops exported `const`/`type`/`enum`/re-export/default-alias exports, and calls `.dedup()` without sorting.
2. **TypeScript-only import/re-export bugs:** `imports::collect` leaks `import type` / `{ type X }` into `FileAnalysis.imports`; `statement_import` misclassifies `export { type A } from './x'` as a wildcard value re-export (`names: ["*"], type_only: false`); `export { foo as default } from './foo'` fails barrel resolution; `resolve/typescript.rs` conflates private `import` bindings with re-exports; and `export *` stalls on the barrel for non-symbol exports (`const`, `enum`, `type`).
3. **False "not reached" flags in Explorer:** `Structure::reached()` only walks `ImportEdge`s, while `static_edges()` bypasses barrels via `defining_file()`, leaving imported barrel `index.ts` files dimmed as unreached. `Structure::find_entries()` also excludes `EntryKind::Route`, leaving Next.js `app/**/route.ts` and `pages/api/**` unreached.
4. **Silent drops of core TS/React patterns:** `type_alias_declaration`, `enum_declaration`, non-function `const` declarations (`createContext`, `API_URL`, `z.object(...)`, `const app = express()`, `const usersRouter = Router()`), wrapped functions (`useCallback`, `memo`, `forwardRef`), object-literal methods (`export const ctrl = { list() {} }`), interface `property_signature`s, `app.use(authMiddleware)` (no path literal), event/prop references (`onClick={handleClick}`, `.then(setUser)`, `return { logout }`), and `"use client"`/`"use server"` directives are not represented or connected.
5. **LSP `node_modules` and local-variable bugs:** `ProjectFiles::place` treats `<root>/node_modules/**` as `Place::Inside(None)` instead of `Place::Outside`, preventing `SiteAnswer::External`. The local-variable guard in `LspResolver::answer_site` returns `Ok(None)` instead of `SiteAnswer::External`, leaving heuristic false positives intact (contradicting `docs/design.md:121`).
6. **UI flattening and dropped context:** `FlowNode` renders every TS function/component/hook/handler/route/helper with the same `--typescript: #4fc1b0` left stripe and shape; `viewModel.ts` drops `FlowContext::Callback` completely (so `useEffect`/`useMemo`/async callbacks render as direct calls); and `MapDetailsPanel` prints `"Nothing exported that the graph knows."` for barrels, constants, contexts, and type/enum-only files.

---

## High-Priority Bugs & Spec Contradictions

| # | Area | Actual Behaviour (`file:line`) | Contradicts |
|---|---|---|---|
| B1 | `file_details` exports | Returns all top-level non-module `file.symbols` (`enclosing_fn.is_none() && owner.is_none() && kind != Module`); ignores `Scope.exported`; calls `.dedup()` without sorting (risks duplicate React `key={e}` in `src/components/MapDetailsPanel.tsx:80`). Confirmed by test `crates/codegraph-core/tests/structure.rs:340-346` asserting unexported `audit` is in `exports`. (`crates/codegraph-core/src/structure/mod.rs:544-551`) | `docs/design.md:149` ("exports") |
| B2 | `export { type A } from './x'` | `statement_is_type` is `false` (token sits on specifier, not `export_statement`), `names` stays empty after filtering `item_type`, then `statement.kind() == "export_statement" && names.is_empty() && !statement_is_type` pushes `"*"` with `has_value = true`, leaving `type_only: false`. (`crates/codegraph-core/src/analyzers/typescript/imports.rs:210-215, 241-258, 266-268`) | `ADR 0001:12`, `docs/design.md:79` |
| B3 | `imports::collect` leaks type-only imports | Unlike `statement_import`, `import()` and `reexport()` do not inspect the `type` keyword, so `import type { User }`, `import { type X }`, and `export { type CardProps } from` enter `FileAnalysis.imports`. (`crates/codegraph-core/src/analyzers/typescript/imports.rs:34-100`) | `ADR 0001:12` |
| B4 | Private `import` treated as re-export | `trace_definition` (`resolve/typescript.rs:362-373`) and `export` (`resolve/typescript.rs:447-453`) search `scope.imports` without distinguishing `import` from `export ... from`. A file that privately imports `Foo` from `./foo` is treated as exporting `Foo`. | `ADR 0001:12` |
| B5 | `export { foo as default } from './foo'` | `defs.rs:201-204, 233-249` sets `default_export = Some("foo")` even when `source` is present, while `imports.rs:86` binds `local_name: "default"`. `trace_definition` (`resolve/typescript.rs:351-365`) remaps `"default"` → `"foo"` and misses the `"default"` binding. | `ADR 0001:12`, `docs/design.md:79` |
| B6 | `export *` stalls on barrel for non-symbols | `trace_definition` checks `index.in_file(file, local)` (`resolve/typescript.rs:355-361`). For `const`, `enum`, or `type` exports (no symbol), star-re-export traversal returns `None` and `defining_file` falls back to the barrel itself (`resolve/typescript.rs:341-343, 377-386`). | `ADR 0001:12`, `docs/design.md:79` |
| B7 | Barrels falsely dimmed "not reached" | `static_edges` records the barrel in `StaticImports.imported` (`structure/imports.rs:46-48`) so `find_entries` won't treat it as an entry (`structure/mod.rs:184`), but rewrites consumer edges directly to `defining_file` (`structure/imports.rs:57`). `Structure::reached()` only walks `self.edges` (`structure/mod.rs:222-238`), so the barrel ends up `reached: false`. (`src/components/Explorer.tsx:83, 118`) | `GLOSSARY.md:55-56` ("Unreached file") |
| B8 | Next.js routes excluded from structural entries | `Structure::find_entries()` only checks `EntryKind::Main \| Module \| ReactRoot` (`structure/mod.rs:189-192`), omitting `EntryKind::Route`. `app/**/route.ts` and `pages/api/**` appear `reached: false` unless fallback line 210 fires. | `GLOSSARY.md:55-56`, `docs/design.md:103` |
| B9 | `node_modules` inside root not marked `External` | `ProjectFiles::place` checks `key.strip_prefix(&self.root_key)` (`crates/codegraph-lsp/src/location.rs:48-52`). Definitions in `<root>/node_modules/@types/**` return `Place::Inside(None)`, not `Place::Outside`, so `all_outside` is `false` and `answer_site` returns `Ok(None)` instead of `SiteAnswer::External` (`crates/codegraph-lsp/src/resolve.rs:609-616`). | `GLOSSARY.md:27-29`, `docs/design.md:119` |
| B10 | LSP local-variable guard keeps heuristic edges | When `def_pos.line + 1 != target.node.line_range.0 && encloses_caller(...)`, `answer_site` returns `Ok(None)` (`crates/codegraph-lsp/src/resolve.rs:621-625`), leaving any heuristic edge intact via `overlay()` (`crates/codegraph-core/src/resolve/mod.rs:55-62`) instead of suppressing it. | `docs/design.md:121` ("no edge") |
| B11 | Express `app.use(router)` disconnects workflow | `usersRouter` (`const usersRouter = Router()`) is not a node, so `USE /users`'s `CallSite { callee: Plain("usersRouter") }` drops. `app.use(authMiddleware)` fails `express_route` (no string path, `analyzers/typescript/mod.rs:141`) and drops `authMiddleware` completely. | `docs/design.md:106` |
| B12 | `callback` context dropped in UI | `calls.rs:329-335` records `FlowContext::Callback`, but `CallFlowData` and `edgeLabel()` (`src/layout/viewModel.ts:11-28, 119-128, 157-159`) omit `callback` entirely. | `docs/design.md:87` |
| B13 | TS-only canvas renders uniform language cards | `FlowNode` colors by `lang-${node.language}` (`src/components/FlowNode.tsx:21`, `src/App.css:16, 516-518`) so components, hooks, routes, handlers, async services, and private helpers are visually identical. | `docs/design.md:168` (designed for multi-language canvas) |
| B14 | Role file-name suffix length guard | `from_file_name` checks `lower.len() > name.len()` (`crates/codegraph-core/src/structure/roles.rs:175`). Exact-name files (`middleware.ts`, `route.ts`, `page.tsx`, `layout.tsx`, `api.ts`, `store.ts`, `model.ts`, `utils.ts`, `helpers.ts`) return `None` and fall back to folder name or `Role::Other`. | `GLOSSARY.md:48-50` |
| B15 | Object-literal methods not extracted as nodes | `defs::visit` (`analyzers/typescript/defs.rs:171-186`) has no handler for `method_definition` inside object literals (e.g. `export const adminController = { list(req, res) { ... } }`, see `tests/structure.rs:61`). Calls inside `list` attribute to `<module>` with `FlowContext::Callback` (`calls.rs:337`). | `docs/design.md:88` |

---

## End-to-End Traces of 6 Representative TypeScript Fixtures

### 1. React Component File (`src/UserCard.tsx`)

```tsx
"use client";
import { useState, useEffect, useMemo } from "react";
import { fetchUser } from "./api";
import { Avatar } from "./Avatar";
import { Badge } from "./Badge";
import type { User } from "./types";

interface Props {
  userId: string;
  items: string[];
  onSelect: (id: string) => void;
}

export function UserCard({ userId, items, onSelect }: Props) {
  const [user, setUser] = useState<User | null>(null);
  useEffect(() => {
    fetchUser(userId).then(setUser);
  }, [userId]);
  const summary = useMemo(() => formatName(user), [user]);
  const handleClick = () => {
    onSelect(userId);
  };
  return (
    <div onClick={handleClick}>
      <Avatar name={summary} />
      {user && <Badge label="active" />}
      {items.map((item) => (
        <Badge key={item} label={item} />
      ))}
    </div>
  );
}
function formatName(u: User | null) { return u?.name ?? ""; }
```

- **`FileAnalysis`:**
  - `"use client";`: ignored (`defs.rs:171-186`); no directive metadata on `FileAnalysis` or `CodeNode`.
  - `symbols`:
    - `src/UserCard.tsx::Props` (`Interface`, `line_range` covers declaration). All `property_signature`s (`userId`, `items`, `onSelect`) are dropped; only `method_signature` is collected (`defs.rs:429-443`).
    - `src/UserCard.tsx::UserCard` (`Function`, `is_entry_point: false`). `Scope.exported` is `true` during `visit()` (`defs.rs:198`) but discarded (`defs.rs:527-547`).
    - `src/UserCard.tsx::UserCard.handleClick` (`Function`, `parent_id` and `enclosing_fn` = `UserCard`, via `defs.rs:265, 297-299`).
    - `src/UserCard.tsx::formatName` (`Function`, unexported—indistinguishable from `UserCard`).
    - No `<module>` node (no top-level calls; `analyzers/typescript/mod.rs:59-61`).
  - `imports`: `useState`, `useEffect`, `useMemo` (`react`), `fetchUser` (`./api`), `Avatar` (`./Avatar`), `Badge` (`./Badge`), **and leaked `User` (`./types`)** (`imports.rs:34-57`).
  - `module_imports`: `react`, `./api`, `./Avatar`, `./Badge` (`type_only: false`); `./types` (`names: [], type_only: true`, `imports.rs:210-212, 266-268`).
  - `call_sites` on `UserCard`:
    1. `useState` (`Plain`, `Call`, `[]`)
    2. `fetchUser` (`Plain`, `Call`, `[Callback]`) — inside `useEffect` (`calls.rs:329-335`).
    3. `.then` (`Method(Other)`, `Call`, `[Callback]`) — `setUser` passed by reference is dropped.
    4. `useEffect` (`Plain`, `Call`, `[]`)
    5. `formatName` (`Plain`, `Call`, `[Callback]`) — `useMemo` is labeled `Callback` despite running synchronously during render (`calls.rs:329-335`).
    6. `useMemo` (`Plain`, `Call`, `[]`)
    7. `Avatar` (`Plain`, `Render`, `[]`)
    8. `Badge` (`Plain`, `Render`, `[Conditional]`) — `user &&` (`calls.rs:310-312`).
    9. `Badge` (`Plain`, `Render`, `[Loop]`) — `items.map(...)` (`calls.rs:330-332, 342-354`).
    10. `items.map` (`Path`, `Call`, `[]`)
    - **Dropped:** `onClick={handleClick}` (intrinsic `<div>` ignored at `calls.rs:240-243`; identifier prop is not a `call_expression`, so no edge links `UserCard` → `UserCard.handleClick`).
    - `handleClick` records `onSelect` (`Plain`, `Call`, `[]`), which is a prop parameter; heuristic fallback checks unique global TS functions (`resolve/typescript.rs:231-238`), risking false positives if any file defines `onSelect`.
- **`CodeGraph` / `StaticImports`:**
  - `StaticImports`: edges to `./api`, `./Avatar`, `./Badge`; `react` and type-only `./types` dropped (`structure/imports.rs:42-45`).
  - `CodeGraph`: `UserCard -> fetchUser` (`Call`, `[Callback]`), `UserCard -> formatName` (`Call`, `[Callback]`), `UserCard -> Avatar` (`Render`, `[]`), two `UserCard -> Badge` (`Render`, `[Conditional]` #8 and `[Loop]` #9). `handleClick` is orphaned (0 incoming edges).
  - Under `tsserver`, `useState`/`useEffect`/`useMemo` resolve into `<root>/node_modules/@types/react/index.d.ts`, hitting B9 (`location.rs:48-52`, `resolve.rs:613-616`).
- **`Overview` / `FileView` / `Workflow` / `FileDetails`:**
  - Role at `src/UserCard.tsx`: `Role::Other` (`column: None`). `Role::Component` only matches `components/`/`component/` folders (`roles.rs:114-115, 152-189`).
  - `FileDetails.exports`: `["Props", "UserCard", "formatName"]` (B1: includes unexported `Props` and `formatName`).
  - `FileView`: shows all 4 nodes including unconnected `Props` and orphaned `handleClick` (`mapElements.ts:149-154` does not filter `CONTAINER_KINDS`, unlike `viewModel.ts:69`).
  - `Workflow(UserCard)`: hides `Props` (`viewModel.ts:69`) and omits `handleClick` (no edge). `Workflow(handleClick)`: `add_ancestors` (`graph/workflow.rs:80-94`) drags `UserCard` in as an unconnected parent.
  - Edge merging (`viewModel.ts:119-128`): `Badge` edges #8 (`Conditional`) and #9 (`Loop`) merge into `"8, 9 ⟳"` with `conditional: false` (`group.every`), losing the conditional dashed pattern.
- **UI Cards Rendered:**
  - `UserCard`, `handleClick`, `formatName`: identical 200×48 teal-striped cards (`FlowNode.tsx:7-28`, `App.css:497-518`).
  - `Props`: `kind-container` rounded card with teal header (`App.css:528-542`), visually indistinguishable from a `class`.
  - `fetchUser` and `formatName` edges draw as plain solid lines (B12 drops `Callback`).

---

### 2. Custom Hook File (`src/hooks/useAuth.ts`)

```ts
import { useState, useEffect, useContext, useCallback } from "react";
import { AuthContext } from "../context/AuthContext";
import { apiLogin } from "../api/auth";

export function useAuth() {
  const ctx = useContext(AuthContext);
  const [user, setUser] = useState(null);
  useEffect(() => {
    setUser(ctx.currentUser);
  }, [ctx]);
  const login = useCallback(async (email: string) => {
    const u = await apiLogin(email);
    setUser(u);
  }, []);
  const logout = () => setUser(null);
  return { user, login, logout };
}
```

- **`FileAnalysis`:**
  - `symbols`: `useAuth` (`Function`), `useAuth.logout` (`Function`, `parent_id: useAuth`).
  - **Asymmetry:** `const login = useCallback(async () => ...)` is a `call_expression`, not `is_function_value` (`defs.rs:265`), so **no `useAuth.login` node is created**—its `await apiLogin(email)` and `setUser(u)` calls flatten directly onto `useAuth` with `contexts: [Callback]` (`is_awaited: true` for `apiLogin`). Meanwhile `const logout = () => ...` becomes a separate child node.
  - `call_sites`: `useContext`, `useState`, `setUser` (`Callback`), `useEffect`, `apiLogin` (`Callback`, `is_awaited: true`), `setUser` (`Callback`), `useCallback`; `logout` has `setUser` (`[]`). `return { user, login, logout }` produces no edge to `logout`.
- **`CodeGraph` / `StaticImports`:**
  - `StaticImports`: edges to `AuthContext.tsx` (`["AuthContext"]`) and `api/auth.ts` (`["apiLogin"]`).
  - `CodeGraph`: `useAuth -> apiLogin` (`Call`, `[Callback]`, `isAwaited: true`). **Missing:** `useAuth -> AuthContext` (no `AuthContext` node, expected ADR 0001 divergence) and `useAuth -> useAuth.logout` (returned by reference).
  - **Local-setter hazard:** `setUser` is not a node, so `HeuristicResolver` runs unique global lookup (`resolve/typescript.rs:231-238`). Under `tsserver`, `answer_site` detects `setUser` inside `useAuth` and returns `Ok(None)` (`resolve.rs:621-625`), **keeping** any false-positive heuristic edge (B10).
- **`Overview` / `FileView` / `Workflow` / `FileDetails`:**
  - Role: `Role::Hook` (`column: 4`, `#d46fd0`) via `use`+uppercase (`roles.rs:163-170`) and `hooks/` folder (`roles.rs:97`).
  - `FileDetails.exports`: `["useAuth"]` (incidentally accurate only because `useAuth` is the sole top-level node).
  - `FileView`: shows `useAuth` + orphaned `logout` (no `login` node, no edge to `logout` or `AuthContext`).
  - `Workflow(useAuth)`: reaches `apiLogin` (`⏱`, no `callback` badge); omits `logout`.
- **UI Cards Rendered:** `useAuth` and `logout` render as identical teal `function` cards (`FlowNode.tsx:21`), with no Hook badge.

---

### 3. Express / Next.js Server & Business-Logic Module

```ts
// server/index.ts
import express from "express";
import { authMiddleware } from "./middleware";
import { usersRouter } from "./routes/users";

export const app = express();
app.use(authMiddleware);
app.use("/users", usersRouter);
app.get("/health", async (req, res) => {
  const status = await checkHealth();
  res.json(status);
});
async function checkHealth() { return formatStatus({ ok: true }); }
export async function listUsers() { return queryDb(); }
function formatStatus(s: { ok: boolean }) { return s; }
export default function createApp() { return app; }

// app/api/users/route.ts
export async function GET(req: Request) { return listUsers(); }
export const POST = async (req: Request) => { return createUser(); };
function internalHelper() {}
```

- **`FileAnalysis`:**
  - `export const app = express()`: no `app` node (`defs.rs:265`); `express()` belongs to `<module>`.
  - `app.use(authMiddleware)`: rejected by `express_route` (arg 0 is not a string literal, `analyzers/typescript/mod.rs:141`). Recorded under `<module>`, and `authMiddleware` is **never extracted as a `CallSite`** (test `tests/ts_file.rs:466, 480-482` locks in `<module>` fallthrough for `app.use(express.json())`).
  - `app.use("/users", usersRouter)`: synthetic `server/index.ts::USE /users` (`Function`, `EntryKind::Route`, `defs.rs:450-467`), `CallSite { callee: Plain("usersRouter") }` (`calls.rs:79-80`).
  - `app.get("/health", ...)`: synthetic `GET /health` (`EntryKind::Route`), calls `checkHealth` (`is_awaited: true`) and `res.json`. Note `express_route` only accepts receivers `app`, `server`, `*router`, `*app` (`analyzers/typescript/mod.rs:128-135`).
  - `checkHealth`, `listUsers`, `formatStatus`, `createApp`: all `NodeKind::Function`; `Scope.exported` discarded; no `isAsync` field on `CodeNode` (`model.rs:63-78`). `default_export = Some("createApp")` (`defs.rs:195-197`).
  - `<module>`: `EntryKind::Module` (stem `"index"`, `defs.rs:59`).
  - `app/api/users/route.ts`: `GET` and `POST` get `EntryKind::Route` (`defs.rs:87-91, 99, 303-307`); `internalHelper` gets `None`. `pages/api/**` default export also gets `EntryKind::Route` (`defs.rs:94-97, 555-573`). Next.js `page.tsx`, `layout.tsx`, `middleware.ts`, and `"use server"` actions get no `EntryKind`.
- **`CodeGraph` / `StaticImports`:**
  - `StaticImports`: `server/index.ts -> ./middleware.ts` (`["authMiddleware"]`) and `-> ./routes/users.ts` (`["usersRouter"]`). (Overview shows wiring per ADR 0001.)
  - `CodeGraph`: `USE /users` → `usersRouter` **drops** (`usersRouter` is a `const`, not a node; B11). `<module>` has no edge to `authMiddleware`. `res.json` drops (`json` in `BUILTIN_METHODS`, `resolve/typescript.rs:164`). `GET /health -> checkHealth` (`⏱`) `-> formatStatus`.
  - Express `server/index.ts` note: `tests/ts_project.rs:238` tests the route workflow from `server/routes/users.ts::POST /`, not from `server/index.ts::USE /users`, masking the disconnect.
- **`Overview` / `FileView` / `Workflow` / `FileDetails`:**
  - Roles:
    - `server/index.ts`: `Role::Entry` if un-imported with outgoing edges (`structure/mod.rs:202-206`).
    - `server/middleware.ts`: `Role::Other` (B14: exact-name `"middleware"` fails `lower.len() > name.len()`).
    - `app/api/users/route.ts`: `Role::Api` (`route` fails B14, falls up to enclosing `api/` folder at `roles.rs:103, 127-131`), **not** `Role::Router` and **not** `Role::Entry` (B8: `EntryKind::Route` omitted from `find_entries`, leaving it `reached: false` in Explorer!).
    - `app/page.tsx` and `app/layout.tsx`: `Role::Other` (B14) and `reached: false` (not in `find_entries`).
  - `FileDetails.exports`:
    - `server/index.ts`: `["USE /users", "GET /health", "checkHealth", "listUsers", "formatStatus", "createApp"]` (B1: includes synthetic routes and private helpers; omits `app`).
    - `app/api/users/route.ts`: `["GET", "POST", "internalHelper"]` (B1).
- **UI Cards Rendered:** `GET /health` and `USE /users` get `entry-point` border + `▶ ` with `kind: "function"` (`DetailsPanel.tsx:56`, no Route/HTTP-method badge). `export async function listUsers` and private sync `formatStatus` are identical teal cards (`FlowNode.tsx`).

---

### 4. Types-Only File (`src/types.ts` + `src/consumer.ts`)

```ts
// src/types.ts
export type UserId = string;
export interface User {
  id: UserId;
  name: string;
  greet(msg: string): string;
}
export enum Role {
  Admin = "admin",
  Member = "member",
}

// src/consumer.ts
import type { User, UserId } from "./types";
import { type User as U, Role } from "./types";
import type { Role as RoleType } from "./types";
```

- **`FileAnalysis`:**
  - `src/types.ts`:
    - `UserId` (`type_alias_declaration`): **dropped** (`defs.rs:171-186`).
    - `User` (`interface_declaration`): creates `Interface` node; `id` and `name` `property_signature`s dropped; `greet` creates `src/types.ts::User.greet` (`Method`, `Body::None`, `defs.rs:429-443`).
    - `Role` (`enum_declaration`): **dropped** (`defs.rs:171-186`), even though TS `enum` emits a runtime value object.
  - `src/consumer.ts`:
    - `imports` (B3): leaks `User`, `UserId`, `U`, `Role`, `RoleType` all into `FileAnalysis.imports` (`imports.rs:34-57`).
    - `module_imports`: `import type { User, UserId }` → `names: [], type_only: true`; `import { type User as U, Role }` → `names: ["Role"], type_only: false`; `import type { Role as RoleType }` → `names: [], type_only: true`.
- **`CodeGraph` / `StaticImports`:**
  - Files imported solely via `import type` get zero incoming `ImportEdge`s (`structure/imports.rs:42`) → `reached: false` ("not reached") in Explorer.
  - `consumer.ts` importing runtime `enum Role` creates `consumer.ts -> types.ts` (`names: ["Role"]`), even though `Role` is absent from `CodeGraph`.
  - A file with only `export type` and `export enum` (no `interface`) has `nodes: []`, rendering an empty `"types.ts (this file)"` group box (`src/map/mapElements.ts:131-145`).
- **`FileDetails` & Role:** `exports: ["User"]` (misses `UserId`, `Role`; would include unexported helper interfaces). Role is `Role::Other` (no `type`/`types` role in `roles.rs`).
- **UI Cards Rendered:** `User` renders as `kind-container` (same as `class`); `User.greet` renders as an unconnected teal `function` card; `UserId` and `Role` do not appear.

---

### 5. Barrel Re-export File (`src/components/index.ts`)

```ts
// src/components/index.ts
export * from "./Button";
export * from "./config";      // config.ts: `export const API_URL = "..."`
export { Card } from "./Card";
export { type CardProps } from "./Card";
export { default as Modal } from "./Modal";
```

- **`FileAnalysis`:**
  - `symbols`: `[]` (no declarations, no `<module>` node).
  - `imports`: `* -> ./Button:*`, `* -> ./config:*`, `Card -> ./Card:Card`, **leaked `CardProps -> ./Card:CardProps`** (B3), `Modal -> ./Modal:default` (`imports.rs:76-100`).
  - `module_imports`: `./Button` (`["*"]`), `./config` (`["*"]`), `./Card` (`["Card"]`), **bugged `./Card` from `export { type CardProps }`** (`names: ["*"], type_only: false`, B2 at `imports.rs:254-258`), `./Modal` (`["default"]`).
  - Related barrel bugs: `export { foo as default } from "./foo"` breaks default tracing (B5); private `import` bindings in a barrel are treated as re-exports (B4).
- **`CodeGraph` / `StaticImports`:**
  - Consumer `import { Card } from "./components"` inserts `src/components/index.ts` into `StaticImports.imported` (`structure/imports.rs:47`), then `defining_file` redirects the edge directly to `src/components/Card.tsx` (`structure/imports.rs:57`). Result: **B7**—`index.ts` has zero incoming edges in `self.edges`, so `Structure::reached()` marks it `reached: false` ("not reached") in Explorer and `FileDetails`.
  - Consumer `import { API_URL } from "./components"` (re-exported via `export * from "./config"`): `API_URL` is not a symbol, so `index.in_file(".../config.ts", "API_URL")` is empty, star loop returns `None`, and `defining_file` stalls at `src/components/index.ts` (B6).
  - Outgoing edges from `index.ts` itself merge `Card` + bugged `*` onto `index.ts -> Card.tsx` (`names: ["*", "Card"]`) because `name == "*"` does not follow `defining_file` (`structure/imports.rs:54-58`).
- **`Overview` / `FileView` / `FileDetails`:**
  - `overview`: expanding `dir:components` hides `index.ts` when only `Card.tsx` is a `defining_file` target (explicitly tested in `tests/structure.rs:227-235`).
  - `FileDetails.exports`: `[]` (B1); `MapDetailsPanel.tsx:76` prints `"Nothing exported that the graph knows."`.
  - `FileView`: `nodes: []`, renders an empty `"index.ts (this file)"` group box (`mapElements.ts:131-145`).
  - Role: `Role::Component` (inherited from `components/`); a root `src/index.ts` becomes `Role::Entry` only if un-imported with outgoing edges (`structure/mod.rs:202-206`), else `Role::Other`.
- **UI Cards Rendered:** Empty group box in `FileView`; dimmed `"not reached"` row in `Explorer` whenever all consumers resolve through `defining_file`.

---

### 6. Constants / Context / Schema File (`src/context/AuthContext.tsx` & `src/config.ts`)

```tsx
// src/context/AuthContext.tsx
import { createContext } from "react";
export const AuthContext = createContext({ user: null });
export const DEFAULT_USER = { name: "Guest" };

// src/config.ts
import { z } from "zod";
export const API_URL = "https://api.example.com";
export const userSchema = z.object({ id: z.string() });
export const ROUTES = { home: "/", login: "/login" } as const;
```

- **`FileAnalysis`:**
  - Zero symbol nodes for `AuthContext`, `DEFAULT_USER`, `API_URL`, `userSchema`, or `ROUTES` (`defs.rs:265` only keeps `const` whose value `is_function_value`).
  - Both files get synthetic `<module>` nodes (`NodeKind::Module`, `is_entry_point: false`) purely because `createContext(...)` and `z.object({ id: z.string() })` are top-level calls (`analyzers/typescript/mod.rs:55-61`). A pure constants file with no calls (`export const API_URL = "..."`) gets `symbols: []`.
- **`CodeGraph` / `StaticImports`:**
  - Direct consumers get `ImportEdge`s (`consumer -> AuthContext.tsx` / `config.ts`), unless imported through an `export *` barrel (B6).
  - `CodeGraph` has zero edges touching either file: `createContext` and `z.string`/`z.object` are external packages, and none of the exported `const` bindings are nodes.
- **`FileView` / `FileDetails` / Roles:**
  - `AuthContext.tsx`: `Role::Store` (`column: 5`, suffix `context` at `roles.rs:67` and folder `context`/`contexts` at `roles.rs:100-101`).
  - `config.ts`: `Role::Other` (`column: None`; no `config`/`constants`/`schema` role in `roles.rs`).
  - `FileDetails.exports`: `[]` for both files (B1 skips `NodeKind::Module`); `MapDetailsPanel.tsx:76` prints `"Nothing exported that the graph knows."`.
  - `FileView`: shows a lone `<module>` pill with zero edges (or an empty box when there are no top-level calls).
  - `LspResolver`: `index.definition_at` skips `Module` and finds no node on `const` lines (`resolve/index.rs:149-155`), returning `None` (`resolve.rs:609-616`).
- **UI Cards Rendered:** Lone teal `<module>` pill (`kind-module`, `App.css:521-525`) with no indication of any exported context, constant, or schema.

---

## Layer-by-Layer Gap Summary

### IR & Model (`crates/codegraph-core/src/model.rs`, `src/types/{graph,structure}.ts`)
- No `is_exported` / `is_default_export` / `is_async` on `CodeNode` (`model.rs:63-78`).
- `NodeKind` (`model.rs:15-24`) has no `Type`, `Enum`, `Constant`, `Context`, `Component`, `Hook`, or `Route` (only `Function`, `Method`, `Class`, `Struct`, `Trait`, `Interface`, `Module`, `External`).
- `FileAnalysis` (`analyzers/mod.rs:111-126`) lacks distinct `reexports`, `exports`, and `type_only` on `ImportBinding` (`analyzers/mod.rs:82-85`).

### TypeScript Analyzer (`crates/codegraph-core/src/analyzers/typescript/*`)
- Extensions `["ts", "tsx", "js", "jsx", "mjs"]` (`mod.rs:20`) omit `.cjs`, `.cts`, `.mts`, even though `codegraph-lsp/src/resolve.rs:719` already maps `.cjs` → `"javascript"`.
- `defs.rs`: discards `Scope.exported` (`defs.rs:109-131, 527-547`); omits `type_alias_declaration`, `enum_declaration`, non-function `const`, wrapped function calls (`useCallback`, `memo`, `forwardRef`), `let f = () => {}`, object-literal methods (B15), and interface `property_signature`s (`defs.rs:429`).
- `calls.rs`: no identifier-reference edges for JSX handler props (`onClick={handleClick}`), Express `app.use(middleware)`, `.then(cb)`, or returned hook objects (`return { logout }`). `useMemo` tagged as `Callback` (`calls.rs:329-335`). `is_iteration_callback` (`calls.rs:342-354`) only matches direct method calls on `ITERATION_METHODS`.
- `imports.rs`: `collect()` only scans top-level statements (`imports.rs:12`) and leaks type-only imports (B3); `module_imports()` walks recursively everywhere (catching nested `require(...)` as non-lazy) and has B2 (`export { type A }`).

### Resolution & tsconfig (`crates/codegraph-core/src/resolve/*`)
- `tsconfig.rs`: skips solution-style `tsconfig.json` (`references` without `paths`/`baseUrl`, `tsconfig.rs:50`), ignores non-relative `extends` (package configs, `tsconfig.rs:113`), ignores TS 5+ array `extends`, and `strip_jsonc` (`tsconfig.rs:193`) checks `bytes[i - 1] != '\\'` (can mis-handle `\\"` escaped backslash before closing quote).
- `typescript.rs`: `EXTENSIONS` omits `.cjs`/`.cts`/`.mts` (`typescript.rs:195`); `plain()` and `any_method()` fall back to project-wide unique-name matches (`typescript.rs:231-238, 324-335`); `BUILTIN_METHODS` (`typescript.rs:110-189`) suppresses legitimate project methods named `get`, `set`, `find`, `filter`, `send`, `status`, `json`, `resolve`, `next`, `test`, `add`, `delete`, `match`, `exec`, `write`, `on`, `emit` on untyped receivers; `follow()` maps any non-relative unresolved specifier to `Found::External` (`typescript.rs:410-415`), misclassifying workspace/subpath `#imports` as packages; plus B4, B5, B6.

### Structure, Roles & Graph (`crates/codegraph-core/src/structure/*`, `crates/codegraph-core/src/graph/*`)
- `structure/mod.rs`: B1 (`file_details`), B7 (`reached` vs. bypassed barrels), B8 (`find_entries` omits `EntryKind::Route`).
- `structure/roles.rs`: B14 (`lower.len() > name.len()`); missing `types`, `config`, `constants`, `schema` roles; no `.tsx` component rule outside `components/`.
- `graph/mod.rs` & `graph/workflow.rs`: `search_nodes` limits to `Function | Method` (`graph/mod.rs:164`); `add_ancestors` pulls unconnected parent functions into workflows (`graph/workflow.rs:80-94`).

### LSP (`crates/codegraph-lsp/src/*`)
- Only invokes `textDocument/definition` (`resolve.rs:593`) and `textDocument/implementation` (`resolve.rs:637`); does not use `documentSymbol`, `hover`, `references`, or `typeDefinition`.
- B9 (`location.rs:48-52`, `resolve.rs:613-616`): `<root>/node_modules/**` returns `Place::Inside(None)` instead of `Place::Outside`.
- B10 (`resolve.rs:621-625`): local-variable guard returns `Ok(None)` instead of `SiteAnswer::External`.
- `resolve.rs:299`: only sends `didOpen` for files with `call_sites` (zero-call `types.ts`/barrels are never opened, though tsconfig projects usually still resolve them).
- `servers.rs:72`: pins `typescript@6` (no TypeScript 7 native port without `tsserver.js`); untrusted mode refuses project TS if no bundled `tsserver.js` exists (`resolve.rs:454-459`).

### Frontend (`src/*`)
- `FlowNode.tsx:7-28` & `App.css:497-547`: uniform `--typescript: #4fc1b0` card styling on TS-only canvas (B13); repeats `filePath:line` even inside `FileView`'s centre group (`FlowNode.tsx:41`).
- `viewModel.ts:11-28, 119-134, 157-159`: drops `callback` (B12); `conditional` uses `group.every` while `loop`/`awaited`/`backEdge` use `group.some`; `backEdge` overwrites `RENDER_EDGE_COLOR` (`viewModel.ts:132-133`); hides unconnected `CONTAINER_KINDS` (`viewModel.ts:69`) whereas `mapElements.ts:149-154` keeps them in `FileView`.
- `grouping.ts:166-175`: `"class"` grouping only walks `CONTAINER_KINDS`, so nested component functions (`UserCard.handleClick`) are ungrouped.
- `App.tsx:606-619`: `Group` dropdown remains enabled on structural views even though `groupElements` is only called for `view` (`App.tsx:141-148`).
- `details/signature.ts:7-26`: does not track `<`/`>` angle brackets or return-type object braces, truncating generic signatures like `function foo<T extends { id: string }>(x: T)` or `function foo(): { a: number }`.
- `DetailsPanel.tsx:56`: displays raw `node.kind` (no exported/async/route/hook/component badge or `isEntryPoint` indicator).
- `MapDetailsPanel.tsx:76, 80`: `"Nothing exported that the graph knows."` for barrels/constants/contexts/types; `key={e}` collides if B1 produces non-consecutive duplicates.
- `Explorer.tsx:83, 118`: dims and labels barrels, type-only files, and Next.js routes as `"not reached"` due to B7/B8.

---

## Existing Test Coverage Audit (`crates/codegraph-core/tests/*`)

| Test file | Covers | Notable gaps / locked-in bugs |
|---|---|---|
| `ts_file.rs` | Functions, `const` arrow/fn, classes, `#private`, class arrow fields, interfaces (methods only), overloads, nested fns, `<module>`, `index`/`main` entries, contexts, `await`, callee shapes, Tauri `invoke`, JSX render/loop, React root, Express routes, Next.js `route.ts`/`pages/api`, tests, `imports::collect` | Does **not** test `"use client"`, `type`/`enum`, `const` non-fn (`createContext`/schema), `useCallback`/`memo`/`forwardRef`, `onClick={handleClick}`, `import type`, `export { type A }`, or object-literal methods. Locks in `app.use(express.json())` falling through to `<module>` (`ts_file.rs:466, 480-482`). |
| `ts_project.rs` | Cross-file imports, namespace import, default class `new`, `this.x()`, barrel `export *`, `.js`→`.tsx`, React root workflow, route workflow from `users.ts::POST /`, Tauri invoke, `<Layout.Header />` | Does **not** test workflow starting from `server/index.ts::USE /users` (disconnected, B11), `export { foo as default } from`, non-symbol `export *` (B6), or `types.ts`/`config.ts`/`AuthContext.tsx`. |
| `structure.rs` | Overview, expand dir/file, barrel following, lazy dashed edges, folder view, file view, project tree, `tsconfig` `extends`/`baseUrl`/`paths`, test exclusion from `reached` | **Locks in B1** (`assert_eq!(d.exports, vec!["getAdmins", "audit"])`, `structure.rs:344`). Does **not** assert `reached` on `server/controllers/index.ts` (B7) or `server/types/config.ts`. Does not cover Next.js `route.ts` (B8). |
| `roles.rs` | Dotted suffixes, camel/snake suffixes, `use*` hook rule, folder rules, column ordering | Does not test exact-name files (`middleware.ts`, `route.ts`, `page.tsx`, `layout.tsx`, B14), `types.ts`, `config.ts`, or root `UserCard.tsx`. |
| `answers.rs` | `with_answers` overlay, `External`, dispatch, `definition_at` | All fixtures are Rust; no TS `node_modules` (B9) or local hook setter (B10) tests. |

---

## Reusable Seams to Build On Cleanly

1. **`Scope.exported` → `DefinedSymbol` / `CodeNode`** (`analyzers/typescript/defs.rs:109-131`, `analyzers/mod.rs:59-73`, `model.rs:63-78`): visibility tracking already exists in `defs.rs`; persisting it plus adding explicit `FileAnalysis.exports` fixes B1 without rewriting traversal.
2. **Separate `FileAnalysis` import/re-export lists** (`analyzers/mod.rs:82-126`): `imports` (call resolution), `module_imports` (structural edges), `default_export`, and `entry_targets` are already cleanly separated—ready to split `reexports`, carry `type_only` on `ImportBinding`, and fix B2–B5 in one place.
3. **Shared `resolve_specifier` / `defining_file` / `PathAliases` seam** (`resolve/mod.rs:11`, `resolve/{typescript,tsconfig}.rs`): both `HeuristicResolver` and `structure::static_edges` already share one resolver, so fixing `tsconfig` edge cases, `.cjs`/`.cts`/`.mts`, and B6 lifts both views together.
4. **Post-resolution `EntryTarget` seam** (`analyzers/mod.rs:130-133`, `graph/mod.rs:66-74`): already marks `ReactRoot` after resolution; extendable to wrapped components or route registrations (`app.use("/users", router)`).
5. **`LspResolver` + generic `Client::request`** (`codegraph-lsp/src/client.rs:167-172`, `codegraph-lsp/src/resolve.rs:103-108, 163-186, 576-663`, `location.rs:43-55`): persistent `Session`, batched `SiteRef`/`SiteAnswer` overlay (`lib.rs:42-51`), and single `ProjectFiles::place` boundary make B9/B10 and any future LSP query (`documentSymbol`, `typeDefinition`, `hover`) minimal, isolated additions.
6. **Frontend view-model & node-component seams**: `src/layout/viewModel.ts` (single edge-merging/style transform for B12), `src/map/roleColors.ts` (shared role palette), `src/components/{FlowNode,MapNodes,DetailsPanel,MapDetailsPanel}.tsx` (isolated card/panel renderers), and `src/types/{graph,structure}.ts` (1:1 mirror of Rust IR).
