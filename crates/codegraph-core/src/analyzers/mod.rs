//! Language analyzer contract: one analyzer per language turns a source file
//! into a [`FileAnalysis`] (symbols, call sites, imports).

mod rust;
pub(crate) mod text;

pub use rust::RustAnalyzer;

use crate::model::{CodeNode, EdgeKind, FlowContext, Language};
use serde::Serialize;

/// 0-based line and UTF-16 column (LSP convention).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SourcePos {
    pub line: u32,
    pub column: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Receiver {
    SelfValue,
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportBinding {
    pub local_name: String,
    pub path: Vec<String>,
}

/// `impl Trait for Type`, by bare names, even when the block is empty
/// (all methods defaulted).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TraitImpl {
    pub type_name: String,
    pub trait_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileAnalysis {
    pub file_path: String,
    pub language: Language,
    pub symbols: Vec<DefinedSymbol>,
    pub call_sites: Vec<CallSite>,
    pub imports: Vec<ImportBinding>,
    pub trait_impls: Vec<TraitImpl>,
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

/// The analyzers shipped with the engine (Rust only for now).
pub fn default_analyzers() -> AnalyzerSet {
    AnalyzerSet::new(vec![Box::new(RustAnalyzer)])
}
