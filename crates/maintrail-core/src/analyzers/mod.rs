//! Language analyzer contract: one analyzer per language turns a source file
//! into a [`FileAnalysis`] (symbols, call sites, imports).

mod python;
mod rust;
pub(crate) mod text;
mod typescript;

pub use python::PythonAnalyzer;
pub use rust::RustAnalyzer;
pub(crate) use rust::unwrap_type_path as unwrap_rust_type_path;
pub use typescript::TypeScriptAnalyzer;

use crate::model::{CodeNode, Directive, EdgeKind, EntryKind, FlowContext, Language};
use serde::Serialize;

/// 0-based line and UTF-16 column (LSP convention).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SourcePos {
    pub line: u32,
    pub column: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Receiver {
    SelfValue,
    /// `self.field.method()`: explicit one-step field receiver on the owning type.
    SelfField { field: String },
    /// `x.method()` where `x` has an explicit one-step receiver type path
    /// (annotation or direct construction). `only_if_struct` restricts
    /// `let x = Foo(..)` so function return values never infer a type.
    Typed {
        path: Vec<String>,
        only_if_struct: bool,
    },
    Other,
}

/// How a call site names its callee, before resolution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum CalleeExpr {
    /// `foo()`
    Plain { name: String },
    /// `a::b::foo()`, `Foo::new()`, `Self::x()`
    Path { segments: Vec<String> },
    /// `x.foo()`, `self.foo()`
    Method { receiver: Receiver, name: String },
    /// `Foo { .. }`
    StructLiteral { type_name: String },
    /// `foo!(..)` or `a::b::foo!(..)`: invocation of a macro.
    Macro { segments: Vec<String> },
    /// `invoke("name", ..)` in a Tauri front end: the Rust command `name`.
    Command { name: String },
    /// Exact intra-file target symbol id known syntactically in Pass 1
    /// (e.g. `Comp -> effect`, `router -> GET /`, `router -> authMw`).
    Node { id: String },
    /// Cross-file module export target (e.g. `lazy(() => import("./Page"))`).
    ModuleExport {
        specifier: String,
        export_name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CallSite {
    pub caller_id: String,
    pub callee: CalleeExpr,
    /// 1-based evaluation order within the caller.
    pub order: usize,
    pub edge_kind: EdgeKind,
    /// Outermost-first; empty means sequential.
    pub contexts: Vec<FlowContext>,
    pub is_awaited: bool,
    /// Position of the identifier naming the callee.
    pub position: SourcePos,
    /// Short relationship cue for `wire` / `typeRef` edges (ADR 0005).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DefinedSymbol {
    pub node: CodeNode,
    /// Plain (unqualified) name.
    pub name: String,
    /// Owning impl/trait type name, for methods.
    pub owner: Option<String>,
    /// Implemented trait, for trait-impl methods (`Display`).
    pub trait_name: Option<String>,
    /// Inline `mod` blocks enclosing the item within its file, outermost
    /// first (`mod a { mod b { fn f() {} } }` gives `["a", "b"]` for `f`).
    pub module: Vec<String>,
    /// Id of the function whose body declares the item, if any: such items
    /// are visible only inside that function.
    pub enclosing_fn: Option<String>,
}

/// `use a::b::c as d` gives `{ local_name: "d", path: ["a", "b", "c"] }`.
///
/// TS/JS bindings are `[specifier, imported name]`: `import { a as b } from
/// './x'` gives `{ local_name: "b", path: ["./x", "a"] }`; a default import
/// names `default`, a namespace import `*`. Re-exports (`export { a } from`)
/// bind the exported name the same way, and `export * from './x'` binds `*`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportBinding {
    pub local_name: String,
    pub path: Vec<String>,
    /// True when the binding was declared explicitly type-only
    /// (`import type`, `{ type A }`, `export type { A } from`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_type_only: bool,
}

/// One file-level dependency of a TS/JS file on a module, before it is
/// resolved to a project file: the raw material of import edges.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModuleImport {
    /// As written: `./x`, `@/services/admin`, `react`.
    pub specifier: String,
    /// Imported names (`default`, `*`, `a`); empty for `import './x'` and
    /// dynamic `import('./x')`.
    pub names: Vec<String>,
    /// 0-based positions aligned with `names` when available (used to flag
    /// ambiguous untagged bindings for Pass 2 LSP).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub name_positions: Vec<Option<SourcePos>>,
    /// Every name is type-only (`import type`, `{ type A }`).
    pub type_only: bool,
    /// `import('./x')`: loaded when the code runs, not when the file loads.
    pub lazy: bool,
}

/// `impl Trait for Type`, by bare names, even when the block is empty
/// (all methods defaulted).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TraitImpl {
    pub type_name: String,
    pub trait_name: String,
}

/// Whole-file structural shape used by role classification (ADR 0008).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FileShape {
    #[default]
    Normal,
    /// Pure re-export file (optional directives/comments/empty statements plus
    /// re-exports or pure import-then-export statements).
    Barrel,
    /// Declaration file (`.d.ts`/`.d.mts`/`.d.cts`) or declaration-only type
    /// file with zero runtime statements.
    Types,
}

/// One raw TS/JS export declaration, clause, default export, or re-export item
/// collected from the AST, resolved against local symbols and `SymbolIndex`
/// when building `ExportEntry[]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ExportSpec {
    /// A directly exported local declaration (`export fn/class/const/interface/type/enum/namespace`).
    Direct { local_name: String },
    /// A non-identifier `export default <decl|expr>` (matches symbols with `is_default_export`).
    DefaultExport,
    /// Local `export { local as exported }` / `export type { local as exported }`.
    /// Turns into a re-export when `local` matches an import binding and not a local symbol.
    LocalClause {
        local_name: String,
        exported_name: String,
        is_type_only: bool,
        line: usize,
    },
    /// `export default ident` (local symbol or re-exported import binding).
    DefaultRef { local_name: String, line: usize },
    /// Direct re-export `export { orig as exported } from 'spec'`,
    /// `export * from 'spec'` (`imported_name: "*"`, `exported_name: "*"`),
    /// or `export * as ns from 'spec'` (`imported_name: "*"`, `exported_name: "ns"`).
    Reexport {
        specifier: String,
        imported_name: String,
        exported_name: String,
        is_type_only: bool,
        line: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileAnalysis {
    pub file_path: String,
    pub language: Language,
    pub symbols: Vec<DefinedSymbol>,
    pub call_sites: Vec<CallSite>,
    pub imports: Vec<ImportBinding>,
    /// TS/JS: the file's dependencies on modules (static, re-exported and
    /// dynamic), one per statement.
    pub module_imports: Vec<ModuleImport>,
    pub trait_impls: Vec<TraitImpl>,
    /// TS/JS: the local name the file's default export refers to.
    pub default_export: Option<String>,
    /// Call sites whose target, once resolved, is an entry point of this
    /// kind (the component a React root renders).
    pub entry_targets: Vec<EntryTarget>,
    /// TS/JS: whole-file structural shape (`Normal` for Rust/Python).
    pub file_shape: FileShape,
    /// TS/JS: the `"use client"` / `"use server"` the file opens with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directive: Option<Directive>,
    /// TS/JS: explicit export declarations, clauses, default exports, and
    /// direct re-exports (empty for Rust/Python).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub export_specs: Vec<ExportSpec>,
    /// TS/JS: ids of the plain `value` symbols that hold a server or router
    /// instance (`express()`, `Router()`) or a wrapped symbol
    /// (`withAuth(Card)`), rather than data (ADR 0004).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub wiring_values: Vec<String>,
    /// Assignment-only startup candidate retained for incremental resolution.
    #[serde(skip)]
    pub pending_python_init: Option<(DefinedSymbol, Vec<CallSite>)>,
}

/// Call site `site_idx` (into `call_sites`) makes its target an entry point.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EntryTarget {
    pub site_idx: usize,
    pub kind: EntryKind,
}

pub trait LanguageAnalyzer: Send + Sync {
    fn language(&self) -> Language;
    /// Extensions without the dot, e.g. `["rs"]`.
    fn extensions(&self) -> &[&str];
    /// `rel_path` is repo-relative with `/` separators. Must never panic,
    /// even on syntactically broken source.
    fn analyze_file(&self, rel_path: &str, source: &str) -> FileAnalysis;
}

/// Dispatches files to analyzers by extension.
pub struct AnalyzerSet {
    analyzers: Vec<Box<dyn LanguageAnalyzer>>,
}

impl AnalyzerSet {
    pub fn new(analyzers: Vec<Box<dyn LanguageAnalyzer>>) -> Self {
        Self { analyzers }
    }

    pub fn for_extension(&self, ext: &str) -> Option<&dyn LanguageAnalyzer> {
        self.analyzers
            .iter()
            .find(|a| a.extensions().contains(&ext))
            .map(|a| a.as_ref())
    }

    pub fn extensions(&self) -> Vec<&str> {
        self.analyzers
            .iter()
            .flat_map(|a| a.extensions().iter().copied())
            .collect()
    }
}

/// The analyzers shipped with the engine.
pub fn default_analyzers() -> AnalyzerSet {
    AnalyzerSet::new(vec![
        Box::new(RustAnalyzer),
        Box::new(TypeScriptAnalyzer),
        Box::new(PythonAnalyzer),
    ])
}
