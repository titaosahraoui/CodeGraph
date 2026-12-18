# TypeScript and React AST Idioms and Static Classification Signals

Research note for [CodeGraph#52](https://github.com/titaosahraoui/CodeGraph/issues/52) (under map [#50](https://github.com/titaosahraoui/CodeGraph/issues/50)).

**Scope & alignment:** Grounded in primary sources (React documentation, `tree-sitter-typescript` `v0.23.2` — the exact crate pinned in [`crates/codegraph-core/Cargo.toml`](../../crates/codegraph-core/Cargo.toml) — TypeScript Handbook / Release Notes / TSConfig reference, Microsoft DevBlogs for TypeScript 6.0 and 7.0, Next.js App & Pages Router docs, Express 4/5 guides, MDN ECMAScript module docs, TSDoc spec, LSP 3.17 specification, and `typescript-language-server`). Terminology follows [`GLOSSARY.md`](../../GLOSSARY.md) (`import edge`, `render edge`, `call edge`, `role`, `library`) and [`docs/adr/0001-import-edges-for-structural-views.md`](../adr/0001-import-edges-for-structural-views.md).

---

## 1. React Component & Hook Idioms

### 1.1 Component declaration shapes

| Idiom | Representative syntax | Key static signals & version caveats | Primary `tree-sitter-typescript` (`tsx`) AST |
| --- | --- | --- | --- |
| Function declaration | `export function Card(props: Props) { return <div />; }` | PascalCase identifier (`^[A-Z]`) + returns JSX | `function_declaration` (`name`, `parameters`, `return_type`, `body`) |
| Arrow function in `const` | `export const Card = ({ title }: Props) => <h1>{title}</h1>;` | `const` binding to `arrow_function` with expression or block body returning JSX | `lexical_declaration` (`kind: "const"`) → `variable_declarator` (`name`, `type`, `value: arrow_function`) |
| Function expression | `export const Card = function Card(props: Props) { ... };` | Named or anonymous `function_expression` assigned to PascalCase binding | `variable_declarator` (`name`, `value: function_expression`) |
| `React.FC` / `FunctionComponent` | `export const Card: React.FC<Props> = ({ title }) => ...;` | Type annotation `FC<...>` / `FunctionComponent<...>` on `variable_declarator.type`. **`@types/react` 18+ removed implicit `children`** (must be explicit or `PropsWithChildren<P>`). `@types/react` 18+ also disallowed arbitrary functions as `ReactNode`. | `variable_declarator` (`type: type_annotation` → `generic_type` containing `type_identifier` / `nested_type_identifier`) |
| `React.memo` | `const Card = memo(function Card(props: Props) { ... });` | Outer `call_expression` with callee `memo` or `React.memo`; first arg is inner component function or identifier; optional second arg is `arePropsEqual` comparator. Accepts components that take `ref` as a prop in React 19. | `variable_declarator` → `call_expression` (`function`, `arguments`) |
| `React.forwardRef` | `const Input = forwardRef<HTMLInputElement, Props>((props, ref) => ...);` | Legacy wrapper in **React 19** (moved to Legacy APIs; planned deprecation because `ref` is now a regular prop on function components). Takes a 2-arg render function `(props, ref)` with optional `type_arguments`. | `variable_declarator` → `call_expression` (`function`, `type_arguments`, `arguments`) |
| `createContext` | `export const ThemeContext = createContext<'light' \| 'dark'>('light');` | Non-function value export defining a context object. In **React 19**, `<ThemeContext value="dark">` renders directly as a provider; `<ThemeContext.Provider value="dark">` is legacy. | `lexical_declaration` → `variable_declarator` → `call_expression` (`createContext`) |

Sources: [`react.dev` `memo`](https://react.dev/reference/react/memo), [`react.dev` `forwardRef`](https://react.dev/reference/react/forwardRef), [`react.dev` `createContext`](https://react.dev/reference/react/createContext), [`@types/react` React 18/19 `FunctionComponent` / `ReactNode` discussions](https://github.com/DefinitelyTyped/DefinitelyTyped).

### 1.2 JSX return shapes

A component may return JSX in any of these syntactic forms (none require type checking to recognize in the `tsx` dialect):

- **Direct return:** `return <Box />;` or concise arrow `() => <Box />`.
- **Conditional / branching returns:** `if (loading) return <Spinner />; return <Content />;`, ternary `return ok ? <A /> : <B />;`, short-circuit `return show && <Banner />;`, or `switch` arms.
- **Null / primitive early returns:** `return null;`, `return false;`, strings/numbers (valid `ReactNode` values, so the absence of JSX on *one* branch must not disqualify a component).
- **Helper functions returning JSX:** `function renderRow(item: Item) { return <Row key={item.id} />; }`. Lowercase name (`render*`) distinguishes render helpers from components, which React requires to be capitalized when invoked as JSX tags.
- **JSX fragments (`<>...</>`):** Critical `tree-sitter-typescript@0.23.2` grammar detail — there is **no `jsx_fragment` node**. A fragment parses as `jsx_element` whose `open_tag` (`jsx_opening_element`) and `close_tag` (`jsx_closing_element`) omit their optional `name` field.

### 1.3 Built-in hooks & React 19 `use` API

| Hook / API | Canonical call signature | Destructured return signal | Dependency array? | Primary behavior category |
| --- | --- | --- | --- | --- |
| `useState` | `useState(initialState)` | `[state, setState]` | No | Local state; triggers re-render on setter |
| `useReducer` | `useReducer(reducer, initialArg, init?)` | `[state, dispatch]` | No | State machine / reducer-driven state |
| `useRef` | `useRef(initialValue)` | `ref` (`.current`) | No | Mutable ref across renders without re-render |
| `useContext` | `useContext(SomeContext)` | `value` | No | Subscribes to enclosing context provider |
| `useEffect` | `useEffect(setup, dependencies?)` | `void` | Optional arg 2 | Post-paint synchronization with external system |
| `useLayoutEffect` | `useLayoutEffect(setup, dependencies?)` | `void` | Optional arg 2 | Synchronous post-DOM-mutation, pre-paint effect |
| `useMemo` | `useMemo(calculateValue, dependencies)` | `cachedValue` | Yes (arg 2) | Memoized derived computation |
| `useCallback` | `useCallback(fn, dependencies)` | `cachedFn` | Yes (arg 2) | Memoized callback identity |
| `useSyncExternalStore` | `useSyncExternalStore(subscribe, getSnapshot, getServerSnapshot?)` | `snapshot` | No | Concurrent-safe subscription to external store |
| `useId` | `useId()` | `id` | No | Stable SSR/client accessibility ID |
| `useTransition` | `useTransition()` | `[isPending, startTransition]` | No | Non-blocking concurrent state transition |
| `useActionState` | `useActionState(fn, initialState, permalink?)` | `[state, formAction, isPending]` | No | Async Action / form state (React 19; formerly `useFormState`) |
| `use` *(API, not a Hook)* | `use(promiseOrContext)` | `value` | No | Reads Promise or Context; **may be called inside conditionals and loops** (exempt from top-level rule) |

Sources: [`react.dev/reference/react`](https://react.dev/reference/react), [`useState`](https://react.dev/reference/react/useState), [`useReducer`](https://react.dev/reference/react/useReducer), [`useEffect`](https://react.dev/reference/react/useEffect), [`useMemo`](https://react.dev/reference/react/useMemo), [`useCallback`](https://react.dev/reference/react/useCallback), [`useSyncExternalStore`](https://react.dev/reference/react/useSyncExternalStore), [`useId`](https://react.dev/reference/react/useId), [`useTransition`](https://react.dev/reference/react/useTransition), [`useActionState`](https://react.dev/reference/react/useActionState).

### 1.4 Custom hooks & Rules of Hooks

- **Naming rule:** Custom Hooks must start with `use` followed by a capital letter (e.g., `useOnlineStatus`). React's own linter (`eslint-plugin-react-hooks` in [`facebook/react`](https://github.com/facebook/react)) defines:
  ```ts
  function isHookName(s: string): boolean {
    return s === 'use' || /^use[A-Z0-9]/.test(s);
  }
  ```
- **Caveat on `use`:** Matching bare `use` catches React's `use(resource)` API, but can produce false positives on unrelated methods/functions named `use` (e.g., `app.use(...)` in Express, or library `.use()` helpers). Always exclude `member_expression` calls like `app.use(...)` / `router.use(...)` unless the object is `React`.
- **Two Rules of Hooks:**
  1. Call Hooks only at the **top level** of a React function component or custom Hook — never inside loops, conditions, nested functions, or `try`/`catch`/`finally`, and before early returns (exception: `use` may run conditionally/in loops).
  2. Call Hooks only from React function components or custom Hooks (never regular functions).

Sources: [`react.dev` Rules of Hooks](https://react.dev/reference/react/rules-of-hooks), [`facebook/react` `eslint-plugin-react-hooks`](https://github.com/facebook/react).

### 1.5 `"use client"` and `"use server"` directives (RSC)

| Directive | Allowed placement | Quotes & syntax rules | Semantic meaning |
| --- | --- | --- | --- |
| `"use client"` | Top of file, above all imports and code (comments allowed) | Single or double quotes only (no backticks) | Establishes a **server→client boundary**: this module and all its transitive imports are part of the client bundle. |
| `"use server"` | Top of file **or** top of an individual `async` function body | Single or double quotes only (no backticks) | Marks **Server Functions** callable from Client Components over an async network boundary. Must be `async`. |

- **Common misconception:** There is **no** directive to mark a component as a Server Component — Server Components are the default in an RSC environment without `"use client"`.
- **AST note:** `tree-sitter-typescript@0.23.2` has **no dedicated directive node**. Directives parse as ordinary `expression_statement` nodes containing a `string` literal at the beginning of `program` (module-level) or `statement_block` (inline `"use server"`).

Sources: [`react.dev/reference/rsc/directives`](https://react.dev/reference/rsc/directives), [`react.dev/reference/rsc/use-client`](https://react.dev/reference/rsc/use-client), [`react.dev/reference/rsc/use-server`](https://react.dev/reference/rsc/use-server).

### 1.6 Event handlers & JSX prop wiring

- **Prop naming convention:** React event props use **camelCase** starting with `on` (`onClick`, `onMouseEnter`, `onSubmit`) and receive a **function** value rather than a string.
- **Handler naming convention:** Handler functions typically use `handle` + event name (`handleClick`, `handleSubmit`), wired via `onClick={handleClick}` (passed by reference — creates a reference/handler relationship rather than a direct call at render time).
- **Inline forms:** Inline concise arrows (`onClick={() => setCount(c => c + 1)}`) and inline function expressions (`onClick={function handleClick() { ... }}`).
- **AST shape:** Inside `jsx_opening_element` / `jsx_self_closing_element`, each attribute is a `jsx_attribute` (with a `property_identifier` or `jsx_namespace_name` name) whose value is a `jsx_expression` wrapping either an `identifier`/`member_expression` (wired handler reference), `arrow_function`, or `function_expression`. Spread attributes (`{...props}`) appear directly as `jsx_expression` containing `spread_element` in the element's `attribute` field.

Source: [`react.dev` Responding to Events](https://react.dev/learn/responding-to-events).

---

## 2. Server & Business-Logic Idioms

### 2.1 Named, default, and re-export forms

Per the ECMAScript module specification (MDN) and verified in `tree-sitter-typescript@0.23.2` `grammar.json`:

| Export form | Example | `export_statement` structure in `tree-sitter-typescript@0.23.2` | Runtime / import-edge effect |
| --- | --- | --- | --- |
| Named declaration | `export function f() {}`, `export const x = 1;` | `declaration` field holds the declaration node | Exports bound identifier |
| Named export clause | `export { a, b as c };` | `export_clause` → `export_specifier` (`name`, optional `alias`) | Local bindings exposed under `alias ?? name` |
| Default declaration | `export default function Foo() {}` | Anonymous `"default"` token + `declaration` (or `value` expression) | Exports under name `"default"` (one per module) |
| Default expression | `export default expr;` | Anonymous `"default"` token + `value` field (`expression`) | Anonymous/indirect default export; requires following `expr` for symbol identity |
| Wildcard re-export | `export * from "./mod";` | Anonymous `"*"` token + `source` (`string`) | Re-exports all **named** exports; **does NOT re-export `default`** |
| Namespace re-export | `export * as ns from "./mod";` | `namespace_export` child + `source` (`string`) | Re-exports all named exports grouped under `ns` (TS 3.8+) |
| Named re-export | `export { a as b } from "./mod";` | `export_clause` + `source` (`string`) | Pass-through re-export (barrel link) |
| Type-only export | `export type { A } from "./mod";` | Anonymous `"type"` token + `export_clause` + optional `source` | **Erased at runtime** — drop from runtime import edges |
| Inline type specifier | `export { type A, val };` | `export_specifier` with anonymous `"type"` / `"typeof"` token | Drop `A`, keep `val` |
| CommonJS / legacy TS | `export = expr;` / `export as namespace Foo;` | Anonymous `"="` or `"as" "namespace"` tokens | Legacy TS/CJS; disallowed under `erasableSyntaxOnly` (TS 5.8+) |

Sources: [MDN `export`](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Statements/export), [MDN `import`](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Statements/import), [TS 3.8 Release Notes](https://www.typescriptlang.org/docs/handbook/release-notes/typescript-3-8.html), [`tree-sitter-typescript` `define-grammar.js`](https://github.com/tree-sitter/tree-sitter-typescript/blob/f975a621f4e7f532fe322e13c4f79495e0a7b2e7/common/define-grammar.js).

### 2.2 `async` functions

- `async` is an **anonymous string token** (`"async"`) on `function_declaration`, `arrow_function`, `function_expression`, and `method_definition` — not a named field.
- `await` expressions parse as `await_expression` (with `expression` field).
- Note on Express 5: returned/awaited rejected promises from `async` route handlers and middleware are **automatically caught** and forwarded to error-handling middleware (no `try/catch` or `express-async-handler` wrapper needed); detached fire-and-forget promises are still unhandled rejections.

### 2.3 Express routes & middleware signatures

| Idiom | Signature / pattern | Static classification signal |
| --- | --- | --- |
| Route registration | `app.get(path, ...handlers)`, `router.post(path, mw, handler)` (`get`, `post`, `put`, `patch`, `delete`, `all`, etc.) | `call_expression` with `member_expression` callee whose property is an HTTP verb / `all`; arg 0 is path literal (string/RegExp/array); remaining args are handler references or inline functions. |
| Mount / middleware | `app.use(mw)`, `app.use("/api", adminRouter)` | `call_expression` with `.use`; connects routers and middleware **by reference** (no direct call site in `app` — motivates ADR 0001 import edges). |
| Router creation | `const router = express.Router();` | Marks `router` as a sub-router receiver for subsequent `router.VERB(...)` calls. |
| Standard middleware | `(req, res, next) => { ... next(); }` | 2- or 3-parameter function (calling `next()`). |
| Error-handling middleware | `(err, req, res, next) => { ... }` | **Exactly 4 parameters** — Express inspects function arity (`fn.length === 4`) at runtime to identify error handlers, so `next` is mandatory even if unused. |

Sources: [Express Routing](https://expressjs.com/en/guide/routing.html), [Express Writing Middleware](https://expressjs.com/en/guide/writing-middleware.html), [Express Error Handling](https://expressjs.com/en/guide/error-handling.html), [Migrating to Express 5](https://expressjs.com/en/guide/migrating-5.html).

### 2.4 Next.js App Router & Pages Router conventions

**App Router (`app/`):**

| File convention | Exports / signatures recognized | Static role / entry-point signal |
| --- | --- | --- |
| `route.ts` / `route.js` | Named exports for HTTP methods: `GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `HEAD`, `OPTIONS` (Web `Request`/`NextRequest`, optional `{ params }` context). Cannot coexist with `page.tsx` in the same segment. | HTTP route entry points (one per exported HTTP verb). If `OPTIONS` is omitted, Next.js auto-implements it. |
| `page.tsx` / `page.jsx` | Default export React component (Server Component by default unless `"use client"`) | Route UI page entry; makes the segment publicly accessible |
| `layout.tsx` / `layout.jsx` | Default export React component accepting `{ children }`; root `app/layout.tsx` renders `<html>` and `<body>` | Shared persistent layout wrapper across descendant segments |
| `proxy.ts` *(replaces deprecated `middleware.ts` in Next.js 16)* | Named `proxy(request: NextRequest)` export (legacy `middleware`) + `export const config = { matcher: [...] }` | Single request-interception boundary at project root (or `src/`) |
| Metadata exports (in `page.tsx` / `layout.tsx`) | `export const metadata: Metadata = { ... }` or `export async function generateMetadata(...)` | Static/dynamic SEO metadata — **not** a UI component or route handler |
| File-based metadata | `favicon.ico`, `icon.tsx`, `apple-icon.tsx`, `opengraph-image.tsx`, `twitter-image.tsx`, `robots.txt`, `sitemap.xml` | Special metadata asset conventions |
| Route segment config exports | `dynamic` (`'auto' \| 'force-dynamic' \| 'error' \| 'force-static'`), `dynamicParams` (`boolean`), `revalidate` (`false \| 0 \| number`), `fetchCache`, `runtime` (`'nodejs' \| 'edge'`, Edge deprecated), `preferredRegion` (deprecated on many platforms), `maxDuration` (`number`) | Declarative framework config exports (note: Next.js 16 Cache Components can disable/supersede `dynamic`, `revalidate`, and `fetchCache`) |

**Pages Router (`pages/api/`):**

- Any file under `pages/api/*` maps to `/api/*` as a server-only endpoint with a **default export handler**:
  ```ts
  export default function handler(req: NextApiRequest, res: NextApiResponse<T>) { ... }
  ```
- HTTP verbs are branched **inside** the handler body (`if (req.method === 'POST')`), not via named verb exports.
- Dynamic routes use bracket filenames (`pages/api/posts/[id].ts`, read via `req.query.id`).

Sources: [App Router `route.ts`](https://nextjs.org/docs/app/api-reference/file-conventions/route), [App Router `page.tsx`](https://nextjs.org/docs/app/api-reference/file-conventions/page), [App Router `layout.tsx`](https://nextjs.org/docs/app/api-reference/file-conventions/layout), [App Router `proxy.ts`](https://nextjs.org/docs/app/api-reference/file-conventions/proxy), [Route Segment Config](https://nextjs.org/docs/app/api-reference/route-segment-config), [Pages Router API Routes](https://nextjs.org/docs/pages/building-your-application/routing/api-routes).

### 2.5 Classes & methods

- `class_declaration` / `abstract_class_declaration` (fields: `name`, `type_parameters`, `decorator`, `body`; child `class_heritage` for `extends` / `implements`).
- Members inside `class_body`: `method_definition` (`name`, `parameters`, `return_type`, `body`, `type_parameters`, child `accessibility_modifier` / `override_modifier`), `public_field_definition` (includes arrow-function class fields!), and `abstract_method_signature`.
- Class **parameter properties** (`constructor(public x: number)`) generate runtime assignments and are disallowed under `--erasableSyntaxOnly` (TS 5.8+).

### 2.6 Top-level module side effects

- **Side-effect-only imports:** `import "./styles.css";`, `import "./polyfill";` (`import_statement` with `source` field and **no** `import_clause`). Per ECMAScript spec, all imported modules are evaluated for side effects unless marked otherwise.
- **Top-level execution:** `expression_statement` nodes directly under `program` (e.g., `app.listen(...)`, `createRoot(...).render(...)`, global registry `.register(...)`, prototype mutation) represent module-init behavior.
- **`package.json` `"sideEffects"` vs barrel files:** With `"sideEffects": false` (or an explicit allowlist like `["*.css"]`), bundlers may bypass unused `export * from "./B"` targets in barrels; without it, spec semantics assume evaluating a barrel evaluates every re-exported module.

---

## 3. Types, Schemas & Value Exports

### 3.1 Syntax taxonomy & runtime presence

| Construct | `tree-sitter-typescript@0.23.2` node | Emits runtime JS? | TypeScript version / flag note |
| --- | --- | --- | --- |
| `type Foo = ...` | `type_alias_declaration` (`name`, `type_parameters`, `value`) | No (erased) | Always erasable |
| `interface Foo { ... }` | `interface_declaration` (`name`, `type_parameters`, `body`) | No (erased) | Always erasable |
| `enum E { A, B }` | `enum_declaration` (`name`, `body`) | **Yes** (emits JS object) | Forbidden under `--erasableSyntaxOnly` (TS 5.8+) |
| `const enum E { A, B }` | `enum_declaration` + anonymous `"const"` token | Inlined at compile time (no object, requires transform) | Forbidden under `--erasableSyntaxOnly`; problematic for transpile-only tools |
| `namespace N { ... }` | `internal_module` (`name`, `body`) | **Yes** if it contains runtime values | Forbidden under `--erasableSyntaxOnly` when containing runtime code |
| `declare ...` / `.d.ts` | `ambient_declaration` (wraps `declaration`, `global statement_block`, or `module.prop: type`) | No (ambient declarations only) | Entire `.d.ts` files carry zero runtime code |
| `import type { A } from "./x"` | `import_statement` + anonymous `"type"` token | No (erased) | TS 3.8+; required for type-only imports under `--verbatimModuleSyntax` (TS 5.0+) |
| `import { type A, b } from "./x"` | `import_specifier` + anonymous `"type"` token | Mixed (`b` kept, `A` erased) | TS 4.5+; note grammar aliases literal `type` when used as binding name (`import { type }`) |
| `export type { A }` / `export { type A }` | `export_statement` / `export_specifier` + anonymous `"type"` token | No (for type-marked items) | TS 3.8+ / TS 4.5+ |
| `export const CONFIG = { ... } as const` | `as_expression` with anonymous `"const"` token (not a `type` node!) | Yes (immutable literal value) | TS 3.4+; JSDoc equivalent `/** @type {const} */ (...)` (TS 4.5+); modern replacement for `enum` |
| `export const cfg = { ... } satisfies Config` | `satisfies_expression` (`expression`, `type` children) | Yes | TS 4.9+ |
| Runtime schema / builder export | `export const UserSchema = z.object({ ... });` | Yes (value export initialized by `call_expression`) | Often paired with `export type User = z.infer<typeof UserSchema>;` |

Sources: [TS 3.8](https://www.typescriptlang.org/docs/handbook/release-notes/typescript-3-8.html), [TS 4.5](https://www.typescriptlang.org/docs/handbook/release-notes/typescript-4-5.html), [TS 4.9](https://www.typescriptlang.org/docs/handbook/release-notes/typescript-4-9.html), [TS 5.0](https://www.typescriptlang.org/docs/handbook/release-notes/typescript-5-0.html), [TS 5.8](https://www.typescriptlang.org/docs/handbook/release-notes/typescript-5-8.html), [`verbatimModuleSyntax`](https://www.typescriptlang.org/tsconfig/verbatimModuleSyntax), [`erasableSyntaxOnly`](https://www.typescriptlang.org/tsconfig/erasableSyntaxOnly), [JSDoc Reference](https://www.typescriptlang.org/docs/handbook/jsdoc-supported-types.html).

### 3.2 Barrel files (`index.ts` / `index.tsx`)

- **Pure barrel:** Contains only re-export `export_statement` nodes (`export * from`, `export * as ns from`, `export { x } from`, `export type { T } from`) and optionally type-only exports or comments — defines no local functions/components of its own.
- **Mixed barrel:** Combines re-exports with local declarations/value exports or top-level side effects; cannot be skipped blindly when resolving symbols or side effects.
- **Key semantic rule:** `export * from "./mod"` omits `default`. Re-exporting a default requires `export { default as Foo } from "./mod"`.

### 3.3 Compiler flags shaping static syntax

- **`verbatimModuleSyntax` (TS 5.0+):** Replaced `importsNotUsedAsValues` and `preserveValueImports`. Imports/exports *without* `type` are preserved verbatim; those *with* `type` are erased. When this flag is **off**, an untagged `import { Foo } from "./foo"` can still be a type-only import that TS erases silently — tree-sitter alone **cannot** tell without inspecting `./foo`'s exports or asking LSP.
- **`erasableSyntaxOnly` (TS 5.8+):** Aligns TS with native type-stripping (e.g., Node.js). Forbids `enum`, runtime `namespace`/`module`, class parameter properties, `import =` / `export =`, and angle-bracket `<T>expr` assertions.

---

## 4. Deterministic "What It Does" Signals

| Signal | Where extracted | Concrete information yielded | Reliability / caveats |
| --- | --- | --- | --- |
| **TSDoc / JSDoc comment** | `comment` node (`/** ... */`) immediately preceding declaration/export | **Summary section** (opening prose before first block tag), `@param name - desc`, `@returns` / `@return`, `@deprecated`, `@remarks`, `@throws` / `@exception`, `@example` (first line = title). In `.js`, TS also reads JSDoc type tags (`@type {const}`, `@satisfies`, `@param {T}`). | High when present. Remember `comment` is an *extra* node (not a field on `function_declaration`), so match by immediately preceding line/sibling position. |
| **TS signatures & props** | `parameters`, `return_type`, `type_parameters` on declarations; `object_pattern` on first param of React components | Parameter names/types, destructured prop names (`{ title, onClose }`), optionality (`optional_parameter`), rest (`rest_pattern`), return type (e.g., `Promise<User>`, `JSX.Element`, `NextResponse`). | High for annotated code; missing when return type is inferred (requires LSP `hover`). |
| **Hook destructuring & deps** | `variable_declarator.name` (`array_pattern`) + `call_expression.arguments` | `[state, setState]` (state variable + setter), `[state, dispatch]`, `[isPending, startTransition]`, `[state, formAction, isPending]`. For `useEffect`/`useLayoutEffect`/`useMemo`/`useCallback`: arg 2 **absent** (every render) vs `[]` (mount-only / once) vs `[a, b]` (reactive inputs). | High for direct built-in hook calls; shadowed/aliased imports need LSP to confirm identity. |
| **HTTP verb + route path** | Express `app.VERB("/path", ...)` / `router.VERB(...)`; Next.js `app/<segments>/route.ts` exported verb name | Concrete endpoint summary, e.g., `POST /users/:id` (Express) or `GET /api/items` (Next.js App Router, derived from relative filesystem path). | High for string-literal paths; dynamic path variables/template literals require fallback display. |
| **Rendered JSX element names** | `jsx_opening_element.name` & `jsx_self_closing_element.name` | Distinguishes **custom components** (PascalCase `identifier` or `member_expression` like `<ThemeContext.Provider>`, `<UI.Button>`) from **intrinsic DOM/SVG tags** (lowercase, e.g. `<div>`, `<button>`, `<svg>`) and **fragments** (`<>`, absent `name` field). | High syntactically; resolving *which* component definition a tag refers to (esp. through barrels/aliases) requires import/LSP resolution. |
| **Module directives & framework exports** | Leading `expression_statement` (`"use client"`, `"use server"`), exported `metadata` / `generateMetadata` / segment configs | Marks RSC boundary (client vs server-callable action) and framework config without fabricating call edges. | Exact for literal prologue strings and known Next.js filenames. |

Sources: [`tsdoc.org`](https://tsdoc.org/), [TypeScript JSDoc Reference](https://www.typescriptlang.org/docs/handbook/jsdoc-supported-types.html), [`react.dev` `useEffect`](https://react.dev/reference/react/useEffect).

---

## 5. `tree-sitter-typescript` vs `typescript-language-server` Boundary

### 5.1 Verified `tree-sitter-typescript@0.23.2` grammar details

Inspected directly from the pinned crate's `node-types.json` and `grammar.json` (`tree-sitter-typescript` `v0.23.2`, commit `f975a621f4e7f532fe322e13c4f79495e0a7b2e7`):

- **Two separate dialects:** `typescript` (324 node types) vs `tsx` (334 node types). The 10 TSX-only types are `jsx_element`, `jsx_self_closing_element`, `jsx_opening_element`, `jsx_closing_element`, `jsx_attribute`, `jsx_expression`, `jsx_namespace_name`, `jsx_text`, `html_character_reference`, plus anonymous tokens `/>` and `</`. Use the `tsx` dialect for `.tsx`/`.jsx` (otherwise JSX fails to parse); in `.ts`, `<T>expr` is parsed as `type_assertion`.
- **Anonymous-token pitfalls (not exposed as named fields):**
  - `async` on `function_declaration` / `arrow_function`
  - `type` / `typeof` on `import_statement`, `import_specifier`, `export_statement`, `export_specifier`
  - `default` and `*` on `export_statement`
  - `const` on `enum_declaration` and `as_expression` (`as const`)
  - Missing nodes to watch for: **no `jsx_fragment`** (use `jsx_element` with absent `open_tag.name`), **no `rest_parameter`** (`rest_pattern` lives inside `required_parameter`), **no `directive` node** (`"use client"` / `"use server"` are plain `expression_statement > string`).
- **Overload signatures vs implementations:** `function_signature` / `method_signature` / `abstract_method_signature` appear as separate siblings preceding the implementation (`function_declaration` / `method_definition`).

### 5.2 Extraction boundary matrix

| Signal / task | `tree-sitter-typescript` alone? | Limit without type checker | LSP method that fills the gap |
| --- | --- | --- | --- |
| Declarations, nesting, line ranges, decorators, `async`/`await` | Yes | None | — |
| Control-flow contexts (`if`, ternary, loops, callbacks), evaluation order | Yes | None | — |
| Explicit `import type` / `export type` / `as const` / `satisfies` | Yes (check anonymous tokens) | Cannot detect **implicit** type-only imports when `verbatimModuleSyntax` is off | `textDocument/definition` + checking target declaration node (`type`/`interface`/`.d.ts`), or `textDocument/semanticTokens` |
| JSX tags, `on*` event wiring, fragments, `"use client"` / `"use server"` | Yes (`tsx` dialect) | Cannot confirm whether an imported PascalCase value is a component vs class/namespace/non-component, or whether a JSX prop expects a callback | `textDocument/definition`, `textDocument/hover` |
| Built-in/custom hook calls (`use*`) & destructuring / deps arrays | Yes (syntactic match) | Cannot detect aliased imports (`import { useState as s }`) or disambiguate non-React `use()` methods | `textDocument/definition`, `textDocument/hover` |
| Annotated signatures, TSDoc/JSDoc comments | Yes | Cannot determine **inferred** return types, generic instantiations, or types of imported symbols | `textDocument/hover` (returns formatted TS signature + JSDoc) |
| Callee / render target resolution across files, barrels, `paths` aliases | Heuristic only | Fails on re-exports with aliasing, overloaded/merged symbols, `this.method()` on typed values, or variables typed via interfaces | `textDocument/definition`, `textDocument/typeDefinition` |
| Interface / abstract class concrete implementations | No | Cannot enumerate implementing classes project-wide | `textDocument/implementation` |
| Project-wide callers / "Used by" & symbol outlines | Heuristic / local only | Misses dynamic or aliased references across workspace | `textDocument/references`, `textDocument/prepareCallHierarchy` + `callHierarchy/{incoming,outgoing}Calls`, `textDocument/documentSymbol` |
| Distinguishing Express/Next/Zod values from arbitrary calls | Heuristic (name matching) | Cannot verify receiver type is actually `express.Application`/`Router` or `z.ZodType` | `textDocument/typeDefinition`, `textDocument/hover` |

### 5.3 Standard LSP 3.17 methods exposed by `typescript-language-server`

`typescript-language-server` translates standard LSP 3.17 requests to `tsserver` commands:

| LSP 3.17 method | Response shape | `typescript-language-server` backing / note |
| --- | --- | --- |
| `textDocument/hover` | `Hover \| null` (`MarkupContent` / `MarkedString`) | `tsserver` `quickinfo` — type signature + JSDoc/TSDoc. Supports optional `supportsHoverVerbosity` (TS 5.9+). |
| `textDocument/documentSymbol` | `DocumentSymbol[] \| SymbolInformation[] \| null` | `CommandTypes.NavTree`; hierarchical when client advertises `hierarchicalDocumentSymbolSupport`. |
| `textDocument/semanticTokens/{full,delta,range}` | `SemanticTokens \| null` (delta-encoded `uinteger[]` + token legend) | Implemented via `src/features/semantic-tokens.ts`; classifies declarations/modifiers (`readonly`, `static`, `type`, etc.). |
| `textDocument/definition` | `Location \| Location[] \| LocationLink[] \| null` | Translates via `Position.toFileLocationRequestArgs` to `tsserver` definition lookup. |
| `textDocument/implementation` | `Location \| Location[] \| LocationLink[] \| null` | Finds concrete implementations of interfaces / abstract members. |
| `textDocument/references` | `Location[] \| null` | Project-wide references (`includeDeclaration` flag). |
| `textDocument/typeDefinition` | `Location \| Location[] \| LocationLink[] \| null` | Jumps to underlying type/interface declaration of a value/expression. |
| `textDocument/prepareCallHierarchy` + `callHierarchy/incomingCalls` + `callHierarchy/outgoingCalls` | `CallHierarchyItem[]` / incoming & outgoing call arrays | Added in LSP 3.17; mapped via `fromProtocolCallHierarchyItem` in `typescript-language-server`. |

Key `initializationOptions` in `typescript-language-server` (`docs/configuration.md`):
- `tsserver.path` / `tsserver.fallbackPath` — explicit path to `lib/tsserver.js` (critical for untrusted projects and TS 6 pinning).
- `plugins` — TSServer plugin registrations (leave empty when untrusted to avoid running arbitrary project code).
- `disableAutomaticTypingAcquisition`, `maxTsServerMemory`, `supportsHoverVerbosity`.

Sources: [LSP 3.17 Specification](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/), [`typescript-language-server` `docs/configuration.md`](https://github.com/typescript-language-server/typescript-language-server/blob/master/docs/configuration.md), [`src/lsp-server.ts`](https://github.com/typescript-language-server/typescript-language-server/blob/master/src/lsp-server.ts), [`src/features/semantic-tokens.ts`](https://github.com/typescript-language-server/typescript-language-server/blob/master/src/features/semantic-tokens.ts).

### 5.4 TypeScript 6 vs TypeScript 7 version constraint

- **TypeScript 6.0 (March 2026):** Released as the **bridge and final release** built on the legacy JavaScript/Node.js codebase. Still ships `lib/tsserver.js` and remains compatible with `typescript-language-server`.
- **TypeScript 7.0 (July 2026, Project Corsa / `typescript-go`):** Native Go rewrite delivering ~8–12× speedups and shared-memory multithreading. **Does NOT ship `lib/tsserver.js`** and replaces the proprietary TSServer protocol with built-in native LSP (`tsgo lsp -stdio` / `tsc --lsp --stdio`). Legacy `tsserver.js` plugins do not run under TS 7.
- **Practical constraint:** `typescript-language-server` **cannot initialize against a pure TypeScript 7 installation**. Any host using `typescript-language-server` must pair it with TypeScript 6.x (via `tsserver.path` when untrusted, `tsserver.fallbackPath` when trusted — matching [`docs/design.md`](../design.md) §4) until switching directly to the native TypeScript 7 LSP binary.

Sources: [Announcing TypeScript 6.0](https://devblogs.microsoft.com/typescript/announcing-typescript-6-0/), [Announcing TypeScript 7.0](https://devblogs.microsoft.com/typescript/announcing-typescript-7-0/), [`microsoft/typescript-go`](https://github.com/microsoft/typescript-go).

---

## 6. Key Implications for Downstream Work

- **Exact anonymous-token inspection is mandatory** when walking `tree-sitter-typescript@0.23.2`: checking only named fields drops `async`, `default`, `*`, `type`/`typeof` import/export modifiers, `const enum`, and `as const`.
- **Do not look for `jsx_fragment`, `rest_parameter`, or `directive` nodes** — fragments are `jsx_element` with empty tag names, rest params are `rest_pattern`, and `"use client"` / `"use server"` are prologue `expression_statement > string` nodes.
- **Keep structural vs behavioral signals distinct** (per ADR 0001 and `GLOSSARY.md`): `"use client"`, `metadata`, segment configs, `createContext`, `as const`, and type-only exports annotate nodes/files or filter import edges; they must not fabricate fake call edges.
- **LSP fill-in target:** `hover` (inferred signatures + TSDoc), `definition` / `typeDefinition` (implicit type-only imports, aliased hooks/components), and `implementation` (dispatch) close every genuine gap left by tree-sitter without executing untrusted project code — provided `typescript-language-server` is pinned to TypeScript 6.x or replaced by TS 7's native LSP.

---

## 7. Sources

1. React Docs — Reference overview: <https://react.dev/reference/react>
2. React Docs — Rules of Hooks: <https://react.dev/reference/react/rules-of-hooks>
3. React Docs — `useState`, `useReducer`, `useEffect`, `useMemo`, `useCallback`, `useSyncExternalStore`, `useId`, `useTransition`, `useActionState`, `memo`, `forwardRef`, `createContext`: <https://react.dev/reference/react/useState>, <https://react.dev/reference/react/useReducer>, <https://react.dev/reference/react/useEffect>, <https://react.dev/reference/react/useMemo>, <https://react.dev/reference/react/useCallback>, <https://react.dev/reference/react/useSyncExternalStore>, <https://react.dev/reference/react/useId>, <https://react.dev/reference/react/useTransition>, <https://react.dev/reference/react/useActionState>, <https://react.dev/reference/react/memo>, <https://react.dev/reference/react/forwardRef>, <https://react.dev/reference/react/createContext>
4. React Docs — RSC Directives: <https://react.dev/reference/rsc/directives>, <https://react.dev/reference/rsc/use-client>, <https://react.dev/reference/rsc/use-server>
5. React Docs — Responding to Events: <https://react.dev/learn/responding-to-events>
6. `facebook/react` (`eslint-plugin-react-hooks` `isHookName`): <https://github.com/facebook/react>
7. `tree-sitter/tree-sitter-typescript` `v0.23.2` (`common/define-grammar.js`, `tsx/src/node-types.json`, `tsx/src/grammar.json`): <https://github.com/tree-sitter/tree-sitter-typescript/blob/f975a621f4e7f532fe322e13c4f79495e0a7b2e7/common/define-grammar.js>
8. MDN — `export` & `import` statements: <https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Statements/export>, <https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Statements/import>
9. Express Docs — Routing, Writing Middleware, Error Handling, Migrating to 5: <https://expressjs.com/en/guide/routing.html>, <https://expressjs.com/en/guide/writing-middleware.html>, <https://expressjs.com/en/guide/error-handling.html>, <https://expressjs.com/en/guide/migrating-5.html>
10. Next.js Docs — App Router `route.ts`, `page.tsx`, `layout.tsx`, `proxy.ts`, Route Segment Config, Pages Router API Routes: <https://nextjs.org/docs/app/api-reference/file-conventions/route>, <https://nextjs.org/docs/app/api-reference/file-conventions/page>, <https://nextjs.org/docs/app/api-reference/file-conventions/layout>, <https://nextjs.org/docs/app/api-reference/file-conventions/proxy>, <https://nextjs.org/docs/app/api-reference/route-segment-config>, <https://nextjs.org/docs/pages/building-your-application/routing/api-routes>
11. TypeScript Release Notes & TSConfig: <https://www.typescriptlang.org/docs/handbook/release-notes/typescript-3-8.html>, <https://www.typescriptlang.org/docs/handbook/release-notes/typescript-4-5.html>, <https://www.typescriptlang.org/docs/handbook/release-notes/typescript-4-9.html>, <https://www.typescriptlang.org/docs/handbook/release-notes/typescript-5-0.html>, <https://www.typescriptlang.org/docs/handbook/release-notes/typescript-5-8.html>, <https://www.typescriptlang.org/tsconfig/verbatimModuleSyntax>, <https://www.typescriptlang.org/tsconfig/erasableSyntaxOnly>, <https://www.typescriptlang.org/docs/handbook/jsdoc-supported-types.html>
12. TSDoc specification: <https://tsdoc.org/>
13. LSP 3.17 Specification: <https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/>
14. `typescript-language-server`: <https://github.com/typescript-language-server/typescript-language-server/blob/master/docs/configuration.md>, <https://github.com/typescript-language-server/typescript-language-server/blob/master/src/lsp-server.ts>, <https://github.com/typescript-language-server/typescript-language-server/blob/master/src/features/semantic-tokens.ts>
15. TypeScript 6.0 & 7.0 announcements and `typescript-go`: <https://devblogs.microsoft.com/typescript/announcing-typescript-6-0/>, <https://devblogs.microsoft.com/typescript/announcing-typescript-7-0/>, <https://github.com/microsoft/typescript-go>
