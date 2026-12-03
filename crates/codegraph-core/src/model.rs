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
    Module,
    External,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EdgeKind {
    Call,
    Instantiate,
    Render,
    Dispatch,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeNode {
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
