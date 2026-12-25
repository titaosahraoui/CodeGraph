//! Graph data model (design §2). Serialized camelCase; enums lowercase/camelCase.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Language {
    Rust,
    Python,
    Typescript,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NodeKind {
    Function,
    Method,
    Class,
    Struct,
    Trait,
    Interface,
    TypeAlias,
    Enum,
    Value,
    Module,
    Macro,
    External,
}

/// Optional semantic role of an individual symbol, orthogonal to `NodeKind`
/// and file `Role` (ADR 0002).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Archetype {
    Component,
    Hook,
    Effect,
    Handler,
    Route,
    Middleware,
    Context,
    Schema,
    Test,
}

/// Confidence level of a symbol's `Archetype`, ordered monotonically:
/// `Heuristic < Syntax < Lsp` (ADR 0006).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ArchetypeConfidence {
    Heuristic,
    Syntax,
    Lsp,
}

/// Runtime boundary directive (`"use client"` / `"use server"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Directive {
    Client,
    Server,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EdgeKind {
    Call,
    Instantiate,
    Render,
    Dispatch,
    Wire,
    TypeRef,
}

/// Runtime loading mode of a file-level import edge (ADR 0005, ADR 0008).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportMode {
    Static,
    Lazy,
    Mixed,
}

impl ImportMode {
    /// Combines two import modes: identical modes stay unchanged; any mix
    /// yields `ImportMode::Mixed`.
    pub fn merge(self, other: Self) -> Self {
        if self == other { self } else { Self::Mixed }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FlowContext {
    Conditional,
    Loop,
    Callback,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Resolution {
    Lsp,
    Syntax,
    Heuristic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EntryKind {
    Main,
    Route,
    Command,
    Test,
    ReactRoot,
    Module,
}

/// Display metadata for a symbol's enclosing container (ADR 0003).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnerLabel {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<NodeKind>,
}

/// One row of a component or custom hook's `Hooks & state` strip (ADR 0003, ADR 0004).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookEntry {
    /// Hook callee name (`useState`, `useMemo`, `useCallback`, `useAuth`, ...).
    pub name: String,
    /// Display row label: variable binding name, else `memo (on ...)` / `callback (on ...)` / callee name.
    pub label: String,
    /// 1-based line number of the hook call.
    pub line: usize,
    /// Dependency summary when present (e.g. `items, sortBy`, `once`, `every render`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deps: Option<String>,
}

/// One JSX event prop fact attributed to its enclosing component (ADR 0004).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventFact {
    /// Event prop name (`onClick`, `onSubmit`, ...).
    pub prop: String,
    /// Compact handler identifier or inline callback summary.
    pub handler: String,
    /// 1-based line number of the JSX attribute.
    pub line: usize,
    /// True when the handler is an inline arrow/function expression.
    pub inline: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PythonClass {
    Dataclass,
    Enum,
    Abc,
    Protocol,
    TypedDict,
    Pydantic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MethodBinding {
    Instance,
    Class,
    Static,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Accessor {
    Get,
    Set,
    Delete,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PythonRow {
    pub name: String,
    pub line: usize,
    /// Enum members can be selected individually. Ordinary fields cannot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PythonFacts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub specialization: Option<PythonClass>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binding: Option<MethodBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accessor: Option<Accessor>,
    pub non_public: bool,
    pub is_generator: bool,
    pub is_abstract: bool,
    pub is_final: bool,
    pub is_overload: bool,
    pub is_property: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decorators: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<PythonRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OwnerStatus {
    Resolved,
    Unresolved,
    Library,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnerCandidate {
    pub id: String,
    pub file_path: String,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RustRow {
    Variant,
    AssociatedConstant,
}

/// Source facts kept independently of both the physical ID and resolved parent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RustFacts {
    pub visibility: Option<String>,
    pub receiver: Option<String>,
    pub is_unsafe: bool,
    pub is_const: bool,
    pub abi: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub duplicate_label: bool,
    pub cfg: Vec<String>,
    pub derives: Vec<String>,
    pub trait_name: Option<String>,
    pub impl_type: Option<String>,
    pub row: Option<RustRow>,
    pub fields: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeNode {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rust: Option<Box<RustFacts>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_status: Option<OwnerStatus>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owner_candidates: Vec<OwnerCandidate>,
    /// `relpath::Qualified.Path`, always `/` separators.
    pub id: String,
    pub label: String,
    pub kind: NodeKind,
    pub language: Language,
    /// Repo-relative, `/` separators.
    pub file_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    /// 1-based, inclusive.
    pub line_range: (usize, usize),
    pub is_entry_point: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry_kind: Option<EntryKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archetype: Option<Archetype>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archetype_confidence: Option<ArchetypeConfidence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_exported: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_default_export: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_async: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directive: Option<Directive>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_ambient: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// `@deprecated` reason text from TSDoc/JSDoc (empty string when bare `@deprecated`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deprecated: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_label: Option<OwnerLabel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overload_count: Option<usize>,
    /// Non-effect built-in hooks and custom `use*` calls for the `Hooks & state` strip.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hooks: Vec<HookEntry>,
    /// Compact static return shape summary for custom hooks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returns: Option<String>,
    /// JSX `on[A-Z]*` event prop facts attributed to a component.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<EventFact>,
    /// For `kind === "value"` nodes: whether at least one outgoing edge is Workflow-traversable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_outgoing_traversable_edge: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub python: Option<PythonFacts>,
}

impl CodeNode {
    /// True when this node represents a Rust enum variant row.
    pub fn is_rust_variant(&self) -> bool {
        self.rust
            .as_ref()
            .is_some_and(|r| r.row == Some(RustRow::Variant))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallEdge {
    /// `<source>-><target>#<order>`
    pub id: String,
    pub source: String,
    pub target: String,
    /// 1-based evaluation order within the caller.
    pub order: usize,
    pub edge_kind: EdgeKind,
    /// Outermost-first; empty means sequential.
    pub contexts: Vec<FlowContext>,
    pub is_awaited: bool,
    pub resolution: Resolution,
    pub is_back_edge: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Truncation {
    pub node_id: String,
    pub hidden_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphData {
    pub nodes: Vec<CodeNode>,
    pub edges: Vec<CallEdge>,
    pub cycles: Vec<Vec<String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub truncated: Vec<Truncation>,
}
