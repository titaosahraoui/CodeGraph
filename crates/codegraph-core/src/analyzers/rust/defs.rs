//! Definitions: free functions at file top level.

use crate::analyzers::DefinedSymbol;
use crate::model::{CodeNode, EntryKind, Language, NodeKind};
use tree_sitter::Node;

/// Each defined symbol with the syntax node that defines it.
pub(super) fn collect<'t>(
    rel_path: &str,
    source: &str,
    root: Node<'t>,
) -> Vec<(DefinedSymbol, Node<'t>)> {
    let mut out = Vec::new();
    let mut cursor = root.walk();
    for item in root.named_children(&mut cursor) {
        if item.kind() != "function_item" {
            continue;
        }
        let Some(name_node) = item.child_by_field_name("name") else {
            continue;
        };
        let name = &source[name_node.byte_range()];
        // Only a file-top-level `main` is the program entry point.
        let entry_kind = (name == "main").then_some(EntryKind::Main);
        let symbol = DefinedSymbol {
            node: CodeNode {
                id: format!("{rel_path}::{name}"),
                label: name.to_string(),
                kind: NodeKind::Function,
                language: Language::Rust,
                file_path: rel_path.to_string(),
                parent_id: None,
                line_range: (item.start_position().row + 1, item.end_position().row + 1),
                is_entry_point: entry_kind.is_some(),
                entry_kind,
            },
            name: name.to_string(),
            owner: None,
            trait_name: None,
        };
        out.push((symbol, item));
    }
    out
}
