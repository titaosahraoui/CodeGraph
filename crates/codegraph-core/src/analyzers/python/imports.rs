//! `import` / `from … import` → bindings `local name → [module, imported name]`.
//!
//! The module is dotted, with leading dots for relative imports (`..pkg`).
//! `import a.b as c` binds `c` to `["a.b", "*"]` (the module itself);
//! `import a.b` binds both `a` and `a.b`; `from m import *` binds `*`.

use super::text;
use crate::analyzers::ImportBinding;
use tree_sitter::Node;

/// Bindings from every import in the file, in source order. Imports inside
/// functions count for the whole file.
pub(super) fn collect(source: &str, root: Node) -> Vec<ImportBinding> {
    let mut out = Vec::new();
    walk(source, root, &mut out);
    out
}

fn walk(source: &str, node: Node, out: &mut Vec<ImportBinding>) {
    match node.kind() {
        "import_statement" => import(source, node, out),
        "import_from_statement" => import_from(source, node, out),
        _ => {
            let mut cursor = node.walk();
            for child in node.named_children(&mut cursor) {
                walk(source, child, out);
            }
        }
    }
}

fn compact(source: &str, node: Node) -> String {
    text(source, node)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

fn bind(out: &mut Vec<ImportBinding>, local: &str, module: &str, imported: &str) {
    out.push(ImportBinding {
        local_name: local.to_string(),
        path: vec![module.to_string(), imported.to_string()],
        is_type_only: false,
    });
}

/// `import a.b`, `import a.b as c`.
fn import(source: &str, statement: Node, out: &mut Vec<ImportBinding>) {
    let mut cursor = statement.walk();
    for part in statement.children_by_field_name("name", &mut cursor) {
        match part.kind() {
            "aliased_import" => {
                let (Some(name), Some(alias)) = (
                    part.child_by_field_name("name"),
                    part.child_by_field_name("alias"),
                ) else {
                    continue;
                };
                bind(out, text(source, alias), &compact(source, name), "*");
            }
            "dotted_name" => {
                let module = compact(source, part);
                if let Some((first, _)) = module.split_once('.') {
                    bind(out, first, first, "*");
                }
                bind(out, &module, &module, "*");
            }
            _ => {}
        }
    }
}

/// `from m import a, b as c`, `from . import x`, `from m import *`.
fn import_from(source: &str, statement: Node, out: &mut Vec<ImportBinding>) {
    let Some(module_node) = statement.child_by_field_name("module_name") else {
        return;
    };
    let module = compact(source, module_node);
    let mut cursor = statement.walk();
    for part in statement.named_children(&mut cursor) {
        match part.kind() {
            "wildcard_import" => bind(out, "*", &module, "*"),
            "dotted_name"
                if part.id()
                    != statement
                        .child_by_field_name("module_name")
                        .map_or(0, |m| m.id()) =>
            {
                let name = compact(source, part);
                bind(out, &name, &module, &name);
            }
            "aliased_import" => {
                let (Some(name), Some(alias)) = (
                    part.child_by_field_name("name"),
                    part.child_by_field_name("alias"),
                ) else {
                    continue;
                };
                bind(out, text(source, alias), &module, &compact(source, name));
            }
            _ => {}
        }
    }
}
