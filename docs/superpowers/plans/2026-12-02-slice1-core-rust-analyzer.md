# CodeGraph Slice 1 — Core Engine + Rust Analyzer Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Tauri-free Rust library crate `codegraph-core` that walks a project, parses Rust files with tree-sitter, extracts nodes and ordered/context-tagged call sites, resolves them heuristically, and assembles a petgraph with cycles, back-edges, entry points, and depth-limited workflow subgraphs.

**Architecture:** Cargo workspace at repo root with one member, `crates/codegraph-core`. Pipeline: `walk` (ignore + rayon) → `LanguageAnalyzer::analyze_file` (tree-sitter → `FileAnalysis`) → `CallResolver::resolve` (heuristic, via `SymbolIndex`) → `CodeGraph::build` (petgraph). Slices 2–5 (Tauri/UI, LSP resolver, TS, Python) plug into the trait seams defined here.

**Tech Stack:** Rust (stable 1.99), tree-sitter + tree-sitter-rust, ignore, rayon, petgraph, serde/serde_json, thiserror, insta (dev, `json` feature).

**Spec:** `docs/design.md`

## Global Constraints

- `codegraph-core` must not depend on `tauri` or `tokio`.
- All IR structs serialize with `#[serde(rename_all = "camelCase")]`; enums serialize lowercase/camelCase exactly as in design §2 (`"reactRoot"`, `"conditional"`, …).
- Node id = `<relpath>::<Qualified.Path>`; relpath is repo-relative with `/` separators on every OS; nesting joined with `.`; trait impls `Foo<Display>.fmt`; collisions get `@L<line>` suffix.
- `lineRange` is 1-based inclusive. `CallSite.position` is 0-based line + UTF-16 column (LSP convention) of the callee's name identifier.
- `order` is 1-based, evaluation (post-order) order within the caller; one edge per call site; edge id `"<source>-><target>#<order>"`.
- Always skip dirs: `node_modules`, `target`, `.venv`, `venv`, `dist`, `build`, `__pycache__`, `.git` — even if not git-ignored.
- Externals (unresolved targets) are dropped. Macro invocations are ignored.
- Commit after each task. Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. **Syntactically broken files** (mid-edit code, `ERROR` nodes): analyzer still returns the nodes it can see and never panics — Task 3 test `broken_source_still_yields_nodes`.
2. **Unreadable / non-UTF-8 / huge files** with a `.rs` extension: skipped and reported in `ProjectAnalysis.skipped`, analysis continues — Task 2 test `non_utf8_file_is_skipped_not_fatal`.
3. **Ambiguous names** (`new` in two impls, same fn name in two files, method `.run()` on unknown receiver with 2 candidates): heuristic resolver returns *no* edge rather than a wrong one — Task 5 test `ambiguous_global_name_is_unresolved`.
4. **Recursion and mutual recursion**: self-loops and A↔B cycles appear in `cycles`, exactly one edge per cycle path is a back-edge, and `workflow` terminates — Task 6 tests `self_recursion_is_cycle_and_back_edge`, Task 7 `workflow_terminates_on_cycle`.
5. **Non-ASCII source** (UTF-8 identifiers/strings before a call on the same line): `position.column` is UTF-16, not bytes — Task 4 test `position_column_is_utf16`.

---

## File Structure

```text
Cargo.toml                                   # [workspace] members = ["crates/*"], resolver = "2"
.gitignore                                   # target/, node_modules/, dist/
crates/codegraph-core/
  Cargo.toml
  src/lib.rs                                 # module decls + pub fn analyze()
  src/model.rs                               # IR (design §2)
  src/analyzers/mod.rs                       # LanguageAnalyzer, FileAnalysis, CallSite, … , AnalyzerSet
  src/analyzers/rust/mod.rs                  # RustAnalyzer (impl LanguageAnalyzer)
  src/analyzers/rust/defs.rs                 # definitions + entry points
  src/analyzers/rust/calls.rs                # call-site extraction (order, contexts, await)
  src/analyzers/text.rs                      # utf16 column + line helpers (language-agnostic)
  src/walk.rs                                # file collection + parallel analysis
  src/resolve/mod.rs                         # CallResolver trait, ResolvedCall
  src/resolve/index.rs                       # SymbolIndex
  src/resolve/heuristic.rs                   # HeuristicResolver
  src/graph/mod.rs                           # CodeGraph build, entry_points, search, full
  src/graph/cycles.rs                        # SCCs + back-edge marking
  src/graph/workflow.rs                      # depth-limited downstream subgraph
  tests/fixtures/rust/*.rs                   # per-feature snippets
  tests/fixtures/rust_project/               # small multi-file crate for end-to-end
  tests/*.rs                                 # integration tests (one file per task area)
```

---

### Task 1: Workspace scaffold + IR model

**Files:**
- Create: `Cargo.toml`, `.gitignore`, `crates/codegraph-core/Cargo.toml`, `crates/codegraph-core/src/lib.rs`, `crates/codegraph-core/src/model.rs`
- Test: `crates/codegraph-core/tests/model.rs`

**Interfaces:**
- Produces (all `pub`, derive `Debug, Clone, PartialEq, Eq, Serialize, Deserialize`; enums also `Copy, Hash`):
  - `enum Language { Rust, Python, Typescript }` → `"rust" | "python" | "typescript"`
  - `enum NodeKind { Function, Method, Class, Struct, Trait, Interface, Module, External }`
  - `enum EdgeKind { Call, Instantiate, Render, Dispatch }`
  - `enum FlowContext { Conditional, Loop, Callback }`
  - `enum Resolution { Lsp, Heuristic }`
  - `enum EntryKind { Main, Route, Command, Test, ReactRoot, Module }` → `"reactRoot"` etc.
  - `struct CodeNode { id: String, label: String, kind: NodeKind, language: Language, file_path: String, parent_id: Option<String>, line_range: (usize, usize), is_entry_point: bool, entry_kind: Option<EntryKind> }` — `parent_id`/`entry_kind` use `skip_serializing_if = "Option::is_none"`.
  - `struct CallEdge { id, source, target: String, order: usize, edge_kind: EdgeKind, contexts: Vec<FlowContext>, is_awaited: bool, resolution: Resolution, is_back_edge: bool }`
  - `struct Truncation { node_id: String, hidden_count: usize }`
  - `struct GraphData { nodes: Vec<CodeNode>, edges: Vec<CallEdge>, cycles: Vec<Vec<String>>, truncated: Vec<Truncation> }` — `truncated` uses `default, skip_serializing_if = "Vec::is_empty"`.

- [ ] **Step 1: Create workspace.** (Repo and `.gitignore` already exist, remote `origin` = github.com/titaosahraoui/CodeGraph.) Root `Cargo.toml` with `[workspace] members = ["crates/*"]`, `resolver = "2"`. In `crates/codegraph-core`: `cargo add serde --features derive`, `cargo add serde_json thiserror`, `cargo add --dev insta --features json`. (Later tasks add the rest.)

- [ ] **Step 2: Write the failing test** `tests/model.rs`:

```rust
#[test]
fn code_node_serializes_camel_case() {
    let n = CodeNode { id: "src/a.rs::Foo.bar".into(), label: "bar".into(), kind: NodeKind::Method,
        language: Language::Rust, file_path: "src/a.rs".into(), parent_id: Some("src/a.rs::Foo".into()),
        line_range: (3, 7), is_entry_point: true, entry_kind: Some(EntryKind::ReactRoot) };
    let v = serde_json::to_value(&n).unwrap();
    assert_eq!(v["filePath"], "src/a.rs");
    assert_eq!(v["parentId"], "src/a.rs::Foo");
    assert_eq!(v["lineRange"], serde_json::json!([3, 7]));
    assert_eq!(v["isEntryPoint"], true);
    assert_eq!(v["entryKind"], "reactRoot");
    assert_eq!(v["kind"], "method");
    assert_eq!(v["language"], "rust");
}

#[test]
fn call_edge_and_graph_data_shape() {
    let e = CallEdge { id: "a->b#1".into(), source: "a".into(), target: "b".into(), order: 1,
        edge_kind: EdgeKind::Instantiate, contexts: vec![FlowContext::Loop, FlowContext::Conditional],
        is_awaited: true, resolution: Resolution::Heuristic, is_back_edge: false };
    let v = serde_json::to_value(&e).unwrap();
    assert_eq!(v["edgeKind"], "instantiate");
    assert_eq!(v["contexts"], serde_json::json!(["loop", "conditional"]));
    assert_eq!(v["isAwaited"], true);
    assert_eq!(v["isBackEdge"], false);
    let g = serde_json::to_value(GraphData { nodes: vec![], edges: vec![e], cycles: vec![], truncated: vec![] }).unwrap();
    assert!(g.get("truncated").is_none());
    let n = CodeNode { parent_id: None, entry_kind: None, ..sample_node() };
    assert!(serde_json::to_value(&n).unwrap().get("parentId").is_none());
}
```
(`sample_node()` is a local helper in the test file.)

- [ ] **Step 3: Run** `cargo test -p codegraph-core --test model` → FAIL (unresolved imports).
- [ ] **Step 4: Implement** `model.rs` per Interfaces; `lib.rs` declares `pub mod model;` and re-exports `pub use model::*;`.
- [ ] **Step 5: Run** `cargo test -p codegraph-core --test model` → PASS.
- [ ] **Step 6: Commit** `feat(core): workspace scaffold and graph IR`.

---

### Task 2: Analyzer trait + file walker

**Files:**
- Create: `src/analyzers/mod.rs`, `src/analyzers/text.rs`, `src/walk.rs`
- Test: `tests/walk.rs`

**Interfaces:**
- Consumes: Task 1 model.
- Produces (`src/analyzers/mod.rs`):
  ```rust
  pub struct SourcePos { pub line: u32, pub column: u32 }                // 0-based, UTF-16 col
  pub enum Receiver { SelfValue, Other }
  pub enum CalleeExpr {
      Plain { name: String },                                            // foo()
      Path { segments: Vec<String> },                                    // a::b::foo(), Foo::new(), Self::x()
      Method { receiver: Receiver, name: String },                       // x.foo(), self.foo()
      StructLiteral { type_name: String },                               // Foo { .. }
  }
  pub struct CallSite { pub caller_id: String, pub callee: CalleeExpr, pub order: usize,
      pub edge_kind: EdgeKind, pub contexts: Vec<FlowContext>, pub is_awaited: bool, pub position: SourcePos }
  pub struct DefinedSymbol { pub node: CodeNode, pub name: String,
      pub owner: Option<String>,        // impl/class type name for methods ("Foo")
      pub trait_name: Option<String> }  // "Display" for impl Display for Foo
  pub struct ImportBinding { pub local_name: String, pub path: Vec<String> } // use a::b::c as d → ("d", ["a","b","c"])
  pub struct FileAnalysis { pub file_path: String, pub language: Language,
      pub symbols: Vec<DefinedSymbol>, pub call_sites: Vec<CallSite>, pub imports: Vec<ImportBinding> }
  pub trait LanguageAnalyzer: Send + Sync {
      fn language(&self) -> Language;
      fn extensions(&self) -> &[&str];                                   // without dot: ["rs"]
      fn analyze_file(&self, rel_path: &str, source: &str) -> FileAnalysis;
  }
  pub struct AnalyzerSet { /* Vec<Box<dyn LanguageAnalyzer>> */ }
  impl AnalyzerSet { pub fn new(a: Vec<Box<dyn LanguageAnalyzer>>) -> Self;
      pub fn for_extension(&self, ext: &str) -> Option<&dyn LanguageAnalyzer>;
      pub fn extensions(&self) -> Vec<&str>; }
  ```
  All derive `Debug, Clone, PartialEq` (Serialize too, for insta snapshots).
- Produces (`src/analyzers/text.rs`): `pub fn utf16_col(line_text: &str, byte_col: usize) -> u32`; `pub fn pos_of(source: &str, byte_offset: usize) -> SourcePos`.
- Produces (`src/walk.rs`):
  ```rust
  pub const ALWAYS_SKIP: &[&str] = &["node_modules","target",".venv","venv","dist","build","__pycache__",".git"];
  pub struct SkippedFile { pub file_path: String, pub reason: String }
  pub struct ProjectAnalysis { pub root: PathBuf, pub files: Vec<FileAnalysis>, pub skipped: Vec<SkippedFile> }
  pub fn collect_source_files(root: &Path, extensions: &[&str]) -> Vec<PathBuf>;   // sorted
  pub fn rel_path(root: &Path, path: &Path) -> String;                             // "/" separators
  pub fn analyze_files(root: &Path, set: &AnalyzerSet) -> ProjectAnalysis;         // rayon; files sorted by file_path
  pub const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
  ```

- [ ] **Step 1: Add deps** `cargo add ignore rayon` in `crates/codegraph-core`.
- [ ] **Step 2: Write failing tests** `tests/walk.rs` (build trees in `tempfile::TempDir`; `cargo add --dev tempfile`), using a `StubAnalyzer` (ext `"rs"`, returns a `FileAnalysis` with no symbols):
  - `skips_always_skip_dirs_even_without_gitignore`: files `src/a.rs`, `target/x.rs`, `node_modules/y.rs`, `venv/z.rs` → `collect_source_files` returns only `src/a.rs`.
  - `respects_gitignore`: `.gitignore` containing `gen/`, file `gen/g.rs` → excluded. (Create a `.git` dir so `ignore` honours it, or set `WalkBuilder::require_git(false)`.)
  - `filters_by_extension`: `a.rs`, `b.txt` → only `a.rs`.
  - `rel_path_uses_forward_slashes`: `rel_path(root, root.join("src").join("x").join("a.rs")) == "src/x/a.rs"`.
  - `non_utf8_file_is_skipped_not_fatal`: `bad.rs` with bytes `[0xff, 0xfe, 0x00]` and valid `ok.rs` → `files.len()==1`, `skipped[0].file_path=="bad.rs"`.
  - `oversize_file_is_skipped`: file > `MAX_FILE_BYTES` → in `skipped`.
  - `utf16_col_counts_code_units`: `utf16_col("é😀x", "é😀".len()) == 3`.
- [ ] **Step 3: Run** `cargo test -p codegraph-core --test walk` → FAIL.
- [ ] **Step 4: Implement** `analyzers/mod.rs`, `text.rs`, `walk.rs`. Walker: `ignore::WalkBuilder::new(root).require_git(false).filter_entry(|e| !ALWAYS_SKIP.contains(name))`; read with `std::fs::read` then `String::from_utf8` (error → skipped); parse with `rayon::par_iter`.
- [ ] **Step 5: Run** `cargo test -p codegraph-core --test walk` → PASS.
- [ ] **Step 6: Commit** `feat(core): analyzer trait and parallel file walker`.

---

### Task 3: Rust analyzer — definitions and entry points

**Files:**
- Create: `src/analyzers/rust/mod.rs`, `src/analyzers/rust/defs.rs`
- Create fixtures: `tests/fixtures/rust/defs.rs`, `tests/fixtures/rust/entry_points.rs`, `tests/fixtures/rust/broken.rs`
- Test: `tests/rust_defs.rs` (+ insta snapshots)

**Interfaces:**
- Consumes: Task 2 trait/types.
- Produces: `pub struct RustAnalyzer;` implementing `LanguageAnalyzer` (`extensions() == ["rs"]`, `language() == Rust`). `analyze_file` fills `symbols` and `imports` here (`call_sites` in Task 4).

Rules (tree-sitter-rust node kinds):
- `function_item` at file/`mod_item` level → `Function`; inside `impl_item` → `Method` with `owner = Some(type name)`, `trait_name` from `impl Trait for Type`; `function_signature_item` / `function_item` inside `trait_item` → `Method`, owner = trait name; `struct_item`, `enum_item` → `Struct`; `trait_item` → `Trait`; `function_item` nested in a function body → `Function`, qualified under the outer fn. Closures produce nothing.
- Qualified path: `mod` names, then type (`Foo` or `Foo<Display>` for trait impls), then fn names, joined with `.`. Id `"{rel_path}::{qualified}"`; on duplicate id within the file append `@L{start_line}` to the later one.
- `parent_id`: method → id of `Struct`/`Trait` node with that name **in the same file** if present, else `None`; nested fn → outer fn id; items in `mod` → `None` (mod is not a node in v1).
- Entry points (look at consecutive `attribute_item` siblings directly preceding the `function_item`; match on the attribute path text): `main` fn at file top level → `Main`; `tokio::main`, `actix_web::main` → `Main`; `get|post|put|delete|patch|head|options|route` (bare or any `xxx::get` path) → `Route`; `tauri::command` → `Command`; `test`, `tokio::test` → `Test`.
- Imports: `use_declaration` → one `ImportBinding` per leaf, expanding `use_list`/`scoped_use_list`; `as` alias becomes `local_name`; skip globs (`*`) and `self` leaves (bind `self` leaf as the module's last segment).

- [ ] **Step 1: Add deps** `cargo add tree-sitter tree-sitter-rust`; confirm `cargo build -p codegraph-core` succeeds (grammar and core versions must be compatible; pick the newest pair that builds).
- [ ] **Step 2: Write fixtures + failing tests.** `defs.rs` fixture contains: top-level `fn helper`, `struct Foo`, `impl Foo { fn new() ; fn run(&self) }`, `impl std::fmt::Display for Foo { fn fmt }`, `trait Store { fn save(&self); }`, `mod inner { pub fn deep() {} }`, a fn containing nested `fn local()`, two free fns that would collide via macro-free duplication (`fn dup` in `mod a` and duplicate `impl Foo { fn run }` in a second impl block). Tests:
  - `rust_defs_snapshot`: `insta::assert_json_snapshot!(RustAnalyzer.analyze_file("src/defs.rs", FIXTURE).symbols)`.
  - `method_ids_and_parents`: asserts ids exist: `src/defs.rs::Foo.new`, `src/defs.rs::Foo<Display>.fmt`, `src/defs.rs::Store.save`, `src/defs.rs::inner.deep`, `src/defs.rs::outer.local`; `Foo.new` parent is `src/defs.rs::Foo`; `Foo.new` kind `Method`, owner `Some("Foo")`; `fmt` trait_name `Some("Display")`.
  - `duplicate_ids_get_line_suffix`: second `Foo.run` id ends with `@L<its start line>`.
  - `line_range_is_one_based_inclusive`: `helper` declared on line 1–3 of a 3-line snippet → `(1, 3)`.
  - `entry_points_detected` on `entry_points.rs` (fns: `main`, `#[tokio::main] async fn main2`, `#[get("/")] fn index`, `#[actix_web::post("/x")] fn create`, `#[tauri::command] fn greet`, `#[test] fn t1`, `#[tokio::test] async fn t2`, plain `fn not_entry`): expected `entry_kind`s `Main, Main, Route, Route, Command, Test, Test, None`; `main` inside `mod m {}` is **not** an entry.
  - `imports_expand_lists_and_aliases`: `use crate::auth::{login, session::Session as S}; use super::db;` → bindings `("login", ["crate","auth","login"])`, `("S", ["crate","auth","session","Session"])`, `("db", ["super","db"])`.
  - `broken_source_still_yields_nodes`: `fn ok() {}\nfn broken( {\nstruct Later;` → symbols include `ok` and `Later`; no panic.
- [ ] **Step 3: Run** `cargo test -p codegraph-core --test rust_defs` → FAIL.
- [ ] **Step 4: Implement** `RustAnalyzer` + `defs.rs` per rules. Create a `tree_sitter::Parser` per call (parsers are not `Sync`).
- [ ] **Step 5: Run** `cargo test -p codegraph-core --test rust_defs`; review new snapshot with `cargo insta review` (or inspect `.snap.new`) and accept → PASS.
- [ ] **Step 6: Commit** `feat(core): rust analyzer definitions and entry points`.

---

### Task 4: Rust analyzer — call sites, order, contexts

**Files:**
- Create: `src/analyzers/rust/calls.rs`
- Create fixtures: `tests/fixtures/rust/calls.rs`
- Test: `tests/rust_calls.rs`

**Interfaces:**
- Consumes: Task 3 symbols (caller id = innermost enclosing named fn/method symbol id).
- Produces: `FileAnalysis.call_sites` filled by `RustAnalyzer::analyze_file`.

Rules:
- **Callee classification** of `call_expression.function`: `identifier` → `Plain`; `scoped_identifier` → `Path` (segments incl. `Self`, `crate`, generics stripped); `field_expression` → `Method` (`receiver = SelfValue` iff value is `self`); `generic_function` → unwrap. `struct_expression` → `StructLiteral { type_name }` with `edge_kind = Instantiate`. `Path` whose last segment is `new` → `edge_kind = Instantiate`; everything else `Call`. `macro_invocation` → ignored (and its token tree not descended).
- **Order:** post-order DFS per caller; counter increments when a call node is *finished* (after its function expression and arguments). `a(b(), c())` → b=1, c=2, a=3; `x.foo().bar()` → foo=1, bar=2. Calls in a nested named fn belong to that fn and do not consume the outer counter.
- **Contexts** (stack, outermost-first, pushed when descending into the governed child only):
  - `if_expression`: `consequence` and `alternative` → `Conditional` (condition is not). `if let` same.
  - `match_expression`: arm bodies → `Conditional` (scrutinee is not).
  - `binary_expression` with `&&`/`||`: right operand → `Conditional`.
  - `while_expression`: condition and body → `Loop`; `loop_expression` body → `Loop`; `for_expression`: body → `Loop` (iterable is not).
  - `closure_expression`: if it is an argument of a method call whose name ∈ `ITERATOR_METHODS = ["map","for_each","filter","filter_map","flat_map","fold","any","all","find","inspect","take_while","skip_while","retain","sort_by","sort_by_key","for_each_concurrent","then","and_then"]` → `Loop`, else `Callback`. `async_block` → `Callback`.
  - `try_expression` (`?`) is **not** a context in v1 (it would dash nearly every Rust edge; revisit with UI feedback).
- **Await:** `is_awaited = true` when the call is the `value` of an `await_expression`, looking through a wrapping `try_expression` (`foo().await?`).
- **Position:** the identifier naming the callee (last path segment / field name / struct type name), via `text::pos_of`.

- [ ] **Step 1: Write failing tests** (each analyzes a small inline snippet as `"src/c.rs"` and inspects `call_sites` for the given caller):
  - `evaluation_order_is_post_order`: `fn f() { a(b(), c()); d(); }` → `[(b,1),(c,2),(a,3),(d,4)]`.
  - `method_chain_order`: `fn f(x: X) { x.foo().bar(); }` → foo=1 `Method{Other}`, bar=2.
  - `self_method_receiver`: `impl S { fn f(&self) { self.g(); } }` → `Method{SelfValue,"g"}`, caller `src/c.rs::S.f`.
  - `path_and_new_are_classified`: `Foo::new()` → `Path(["Foo","new"])` + `Instantiate`; `crate::db::save()` → `Path(["crate","db","save"])` + `Call`; `Foo { a: 1 }` → `StructLiteral("Foo")` + `Instantiate`.
  - `if_condition_is_sequential_branches_conditional`: `if check() { yes() } else { no() }` → check `[]`, yes/no `[Conditional]`.
  - `match_and_short_circuit`: `match v() { A => x(), _ => y() }; ok() && z();` → v `[]`, x/y `[Conditional]`, ok `[]`, z `[Conditional]`.
  - `nested_contexts_outermost_first`: `for i in items() { if p(i) { q().await; } }` in an async fn → items `[]`, p `[Loop]`, q `[Loop, Conditional]` with `is_awaited`.
  - `iterator_closure_is_loop_other_closure_is_callback`: `v.iter().map(|x| h(x)); spawn(move || k());` → h `[Loop]`, k `[Callback]`, map/iter/spawn `[]`.
  - `await_through_try`: `fetch().await?;` → fetch `is_awaited`.
  - `macros_ignored`: `println!("{}", a());` → no call sites.
  - `nested_fn_calls_belong_to_nested_fn`: `fn outer() { a(); fn inner() { b(); } c(); }` → outer: a=1, c=2; `outer.inner`: b=1.
  - `position_column_is_utf16`: `fn f() { let s = "é😀"; g(); }` on one line → `g` position column equals the UTF-16 index of `g`.
  - `calls_snapshot`: `insta::assert_json_snapshot!` of `call_sites` for `tests/fixtures/rust/calls.rs` (a realistic ~40-line fixture combining all of the above).
- [ ] **Step 2: Run** `cargo test -p codegraph-core --test rust_calls` → FAIL.
- [ ] **Step 3: Implement** `calls.rs` per rules (single recursive walker carrying `(caller_id, &mut counter, contexts: Vec<FlowContext>)`; switch caller/counter when entering a nested named fn).
- [ ] **Step 4: Run** `cargo test -p codegraph-core --test rust_calls`, accept snapshot → PASS; rerun `--test rust_defs` → still PASS.
- [ ] **Step 5: Commit** `feat(core): rust call-site extraction with order and flow context`.

---

### Task 5: SymbolIndex + heuristic resolver

**Files:**
- Create: `src/resolve/mod.rs`, `src/resolve/index.rs`, `src/resolve/heuristic.rs`
- Test: `tests/resolve.rs`

**Interfaces:**
- Consumes: `ProjectAnalysis` (Task 2), Rust symbols/call sites (Tasks 3–4).
- Produces:
  ```rust
  pub struct ResolvedCall { pub file_idx: usize, pub site_idx: usize, pub target_id: String, pub resolution: Resolution }
  pub trait CallResolver: Send + Sync {
      fn resolve(&self, project: &ProjectAnalysis, index: &SymbolIndex) -> Vec<ResolvedCall>;
  }
  pub struct SymbolIndex { /* built once */ }
  impl SymbolIndex {
      pub fn build(project: &ProjectAnalysis) -> Self;
      pub fn get(&self, id: &str) -> Option<&DefinedSymbol>;
      pub fn in_file(&self, file: &str, name: &str) -> Vec<&DefinedSymbol>;      // top-level (owner None) by name
      pub fn methods_of(&self, owner: &str, name: &str) -> Vec<&DefinedSymbol>;  // all files
      pub fn by_name(&self, name: &str) -> Vec<&DefinedSymbol>;                  // global, any owner
      pub fn type_named(&self, name: &str) -> Vec<&DefinedSymbol>;               // Struct/Class/Trait/Interface
      pub fn node_at(&self, file: &str, line: usize) -> Option<&DefinedSymbol>;  // innermost callable whose lineRange contains line (1-based); used by LSP slice
  }
  pub struct HeuristicResolver;  // impl CallResolver, resolution = Heuristic
  ```

Resolution order per `CalleeExpr` (first unique hit wins; >1 candidates at a step ⇒ **unresolved**, stop):
- `Plain{name}`: same-file top-level fn → import binding with `local_name == name` (resolve its path's last segment: same-file/`in_file` of a file whose path stem matches the second-to-last segment, else unique `by_name` among top-level fns) → unique global top-level fn by name. If `name` is a type (`type_named`, unique) → that type node, `Instantiate` already decided by the analyzer only for `new`/literals; tuple-struct calls `Foo(x)` resolve to the struct.
- `Path{segments}`: `["Self", m]` → `methods_of(caller's owner, m)` → if exactly 1 per owner prefer the non-trait-impl one; `[.., T, m]` where `T` resolves via `type_named`/import to a type → `methods_of(T, m)`; otherwise treat last segment as `Plain` restricted to files whose path stem equals the second-to-last segment (or `mod.rs` in a dir of that name); else unique global fn.
- `Method{SelfValue, m}`: `methods_of(caller owner, m)`; if none and caller owner implements traits, the trait method declarations named `m`.
- `Method{Other, m}`: unique `methods_of(*, m)` across the project (i.e. `by_name(m)` filtered to methods) — exactly one candidate, else unresolved.
- `StructLiteral{T}`: unique `type_named(T)` (prefer same file).
- Multiple identical-score candidates where one is in the caller's file → pick the same-file one.

- [ ] **Step 1: Write failing tests** building a `ProjectAnalysis` from in-memory sources with `RustAnalyzer` (helper `project(&[("src/a.rs", "..."), ...])`):
  - `same_file_fn_resolves`: `fn a(){ b(); } fn b(){}` → target `src/a.rs::b`.
  - `imported_fn_resolves_across_files`: `src/main.rs`: `use crate::auth::login; fn main(){ login(); }`; `src/auth.rs`: `pub fn login(){}` → `src/auth.rs::login`.
  - `module_path_call_resolves`: `crate::auth::login()` with no `use` → `src/auth.rs::login`; also `src/auth/mod.rs` layout.
  - `self_method_resolves_to_sibling`: `impl S { fn a(&self){ self.b(); } fn b(&self){} }` → `S.b`.
  - `type_assoc_fn_resolves`: `Foo::new()` with `impl Foo { fn new() }` in another file imported via `use crate::foo::Foo;` → `src/foo.rs::Foo.new`.
  - `unique_method_on_unknown_receiver_resolves`: `x.persist()` with exactly one `persist` method in project → resolves.
  - `ambiguous_global_name_is_unresolved`: two `impl`s each with `fn run`, call `x.run()` → no `ResolvedCall` for that site; two files each with top-level `fn helper`, unimported `helper()` from a third file → unresolved.
  - `same_file_wins_tie`: `helper` defined in caller's file and another file → caller's file.
  - `external_calls_dropped`: `std::fs::read()`, `Vec::new()`, `v.push(1)` (no project `push`) → unresolved.
  - `node_at_returns_innermost`: `outer` lines 1–5 with nested `inner` lines 2–4 → `node_at(file, 3)` is `outer.inner`.
  - every resolved call has `resolution == Resolution::Heuristic`.
- [ ] **Step 2: Run** `cargo test -p codegraph-core --test resolve` → FAIL.
- [ ] **Step 3: Implement** `index.rs`, `heuristic.rs`, `resolve/mod.rs` per rules.
- [ ] **Step 4: Run** `cargo test -p codegraph-core --test resolve` → PASS.
- [ ] **Step 5: Commit** `feat(core): symbol index and heuristic call resolver`.

---

### Task 6: Graph assembly, cycles, back-edges, queries

**Files:**
- Create: `src/graph/mod.rs`, `src/graph/cycles.rs`
- Test: `tests/graph.rs`

**Interfaces:**
- Consumes: `ProjectAnalysis`, `ResolvedCall` (Task 5).
- Produces:
  ```rust
  pub struct CodeGraph { /* DiGraph<CodeNode, CallEdge>, id → NodeIndex, cycles */ }
  impl CodeGraph {
      pub fn build(project: &ProjectAnalysis, resolved: &[ResolvedCall]) -> Self;
      pub fn node(&self, id: &str) -> Option<&CodeNode>;
      pub fn entry_points(&self) -> Vec<&CodeNode>;                 // sorted by (language, entry_kind, file_path, line)
      pub fn search(&self, query: &str, limit: usize) -> Vec<&CodeNode>; // case-insensitive substring on label then id; exact label matches first
      pub fn full(&self) -> GraphData;
      pub fn cycles(&self) -> &[Vec<String>];
  }
  ```

Rules: every `DefinedSymbol.node` becomes a graph node; each `ResolvedCall` becomes an edge with id `"{source}->{target}#{order}"`, copying order/edge_kind/contexts/is_awaited from the `CallSite`, resolution from `ResolvedCall`. `cycles` = petgraph `tarjan_scc` components with >1 node or a self-loop, ids sorted within each, components sorted. Back-edges: iterative DFS starting from entry points (in `entry_points()` order), then from every remaining unvisited node in id order; an edge to a node currently on the DFS stack gets `is_back_edge = true`. Container nodes (Struct/Trait) participate as nodes even without edges.

- [ ] **Step 1: Write failing tests** (build via analyzer + heuristic resolver from in-memory sources):
  - `edges_carry_call_site_data`: `async fn main(){ if c() { a().await; } }` + `async fn a(){}` + `fn c()->bool{true}` → edge `src/m.rs::main->src/m.rs::a#2` with contexts `[Conditional]`, `is_awaited`, `Heuristic`.
  - `one_edge_per_call_site`: `fn f(){ g(); g(); }` → edges `#1` and `#2`.
  - `self_recursion_is_cycle_and_back_edge`: `fn main(){ r(); } fn r(){ r(); }` → `cycles == [["src/m.rs::r"]]`, edge `r->r#1` is back-edge, `main->r#1` is not.
  - `mutual_recursion_one_back_edge`: `fn main(){ a(); } fn a(){ b(); } fn b(){ a(); }` → cycle `[a, b]`; exactly one of `a->b`, `b->a` is a back-edge, and it is `b->a`.
  - `entry_points_sorted_and_filtered`: only `is_entry_point` nodes returned.
  - `search_ranks_exact_label_first`: nodes `login`, `login_user`, `relogin` → query `login` yields `login` first; `limit` respected.
  - `full_graph_round_trips_json`: `serde_json::to_string(&g.full())` parses back equal.
- [ ] **Step 2: Run** `cargo test -p codegraph-core --test graph` → FAIL.
- [ ] **Step 3: Add dep and implement:** `cargo add petgraph`; implement `graph/mod.rs`, `graph/cycles.rs`.
- [ ] **Step 4: Run** `cargo test -p codegraph-core --test graph` → PASS.
- [ ] **Step 5: Commit** `feat(core): petgraph assembly with cycles and back-edges`.

---

### Task 7: Downstream workflow subgraph

**Files:**
- Create: `src/graph/workflow.rs`
- Test: `tests/workflow.rs`

**Interfaces:**
- Consumes: `CodeGraph` (Task 6).
- Produces: `impl CodeGraph { pub fn workflow(&self, root_id: &str, max_depth: Option<usize>) -> Option<GraphData>; }` (`None` if `root_id` unknown).

Rules: BFS from root over outgoing edges, **not following back-edges for expansion** (they are still included if both endpoints are in the result). Depth of root = 0; nodes at depth ≤ `max_depth` included (`None` = unlimited). For each included node at depth == `max_depth` with out-neighbours not in the result, emit `Truncation { node_id, hidden_count: number of distinct such neighbours }`. Included edges: all edges whose both endpoints are included. Add ancestor container nodes (`parent_id` chain) of included nodes, so the UI can group by class. `cycles`: only those whose members are all in the result.

- [ ] **Step 1: Write failing tests** on `main → a → b → c`, plus `main → d`:
  - `unlimited_depth_returns_all_downstream`: nodes `{main,a,b,c,d}`; unrelated fn `z` excluded.
  - `depth_limit_truncates_with_count`: `max_depth = Some(1)` → nodes `{main,a,d}`, `truncated == [Truncation{ node_id: a, hidden_count: 1 }]`, no edge to `b`.
  - `includes_parent_containers`: `main` calls `Foo::new` → result includes `src/m.rs::Foo` struct node though it has no edges.
  - `workflow_terminates_on_cycle`: `main → a → b → a` with `max_depth = None` → returns, nodes `{main,a,b}`, back-edge `b->a` included, cycle `[a,b]` included.
  - `unknown_root_is_none`.
- [ ] **Step 2: Run** `cargo test -p codegraph-core --test workflow` → FAIL.
- [ ] **Step 3: Implement** `workflow.rs`.
- [ ] **Step 4: Run** `cargo test -p codegraph-core --test workflow` → PASS.
- [ ] **Step 5: Commit** `feat(core): depth-limited workflow subgraph`.

---

### Task 8: `analyze()` pipeline + end-to-end fixture

**Files:**
- Modify: `src/lib.rs`
- Create: `tests/fixtures/rust_project/{Cargo.toml,src/main.rs,src/auth.rs,src/db/mod.rs,src/routes.rs}`
- Test: `tests/end_to_end.rs`

**Interfaces:**
- Consumes: everything above.
- Produces (slice 2 calls these):
  ```rust
  pub fn default_analyzers() -> AnalyzerSet;    // [RustAnalyzer] for now
  pub struct Analysis { pub project: ProjectAnalysis, pub index: SymbolIndex, pub graph: CodeGraph }
  pub fn analyze(root: &Path, resolver: &dyn CallResolver) -> Analysis;
  ```

- [ ] **Step 1: Create fixture project:** `main.rs` (`#[tokio::main] async fn main` calling `routes::serve()` then a loop calling `auth::login(...)` under `if`), `auth.rs` (`pub fn login` → `db::find_user` → `Session::new`, `struct Session`), `db/mod.rs` (`pub fn find_user`, recursive `fn retry`), `routes.rs` (`#[get("/")] fn index` calling `auth::login`, `#[tauri::command] fn greet`). Add `target/ignored.rs` to prove skipping.
- [ ] **Step 2: Write failing tests:**
  - `end_to_end_snapshot`: `insta::assert_json_snapshot!(analyze(fixture_root, &HeuristicResolver).graph.full())`.
  - `entry_points_in_fixture`: `main`, `index`, `greet` with kinds `Main, Route, Command`.
  - `workflow_from_main`: `graph.workflow("src/main.rs::main", None)` contains `src/auth.rs::login`, `src/db/mod.rs::find_user`, `src/auth.rs::Session.new`; edge `main->login` contexts `[Loop, Conditional]`.
  - `ids_never_contain_backslashes`: every node id and file_path lacks `\\`.
  - `self_analysis_smoke`: `analyze(Path::new(env!("CARGO_MANIFEST_DIR")), &HeuristicResolver)` → ≥ 20 nodes, ≥ 20 edges, `project.skipped` empty, completes < 5 s.
- [ ] **Step 3: Run** `cargo test -p codegraph-core --test end_to_end` → FAIL.
- [ ] **Step 4: Implement** `default_analyzers`, `Analysis`, `analyze` in `lib.rs` (walk → index → resolve → build).
- [ ] **Step 5: Run** full suite `cargo test -p codegraph-core` → all PASS; `cargo clippy -p codegraph-core -- -D warnings` → clean.
- [ ] **Step 6: Commit** `feat(core): analyze pipeline with end-to-end fixture`.

---

## Following plans (written after this slice lands)

2. Tauri shell + UI (consumes `analyze`, `CodeGraph::{entry_points, search, full, workflow}`, `SymbolIndex::node_at` unused until 3).
3. LSP resolver (`crates/codegraph-lsp`, implements `CallResolver` using `SourcePos` + `SymbolIndex::node_at`).
4. TypeScript analyzer. 5. Python analyzer.
