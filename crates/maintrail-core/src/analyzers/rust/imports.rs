//! `use` declarations → import bindings (local name → path segments).

use crate::analyzers::ImportBinding;
use tree_sitter::Node;

/// Bindings from every `use` declaration in the file, in source order.
pub(super) fn collect(source: &str, root: Node) -> Vec<ImportBinding> {
    let mut out = Vec::new();
    find_uses(source, root, &mut out);
    out
}

fn find_uses(source: &str, node: Node, out: &mut Vec<ImportBinding>) {
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if child.kind() == "use_declaration" {
            if let Some(tree) = child.child_by_field_name("argument") {
                expand(source, tree, &[], out);
            }
        } else {
            find_uses(source, child, out);
        }
    }
}

/// Expands one use tree under `prefix` into bindings.
fn expand(source: &str, tree: Node, prefix: &[String], out: &mut Vec<ImportBinding>) {
    match tree.kind() {
        "use_as_clause" => {
            let (Some(path), Some(alias)) = (
                tree.child_by_field_name("path"),
                tree.child_by_field_name("alias"),
            ) else {
                return;
            };
            let alias = &source[alias.byte_range()];
            // `as _` imports a trait for its methods only: nothing to call by name.
            if alias != "_" {
                bind(
                    alias,
                    module_path(joined(prefix, segments(source, path))),
                    out,
                );
            }
        }
        "scoped_use_list" => {
            let mut inner = prefix.to_vec();
            if let Some(path) = tree.child_by_field_name("path") {
                inner.extend(segments(source, path));
            }
            if let Some(list) = tree.child_by_field_name("list") {
                expand(source, list, &inner, out);
            }
        }
        "use_list" => {
            let mut cursor = tree.walk();
            for item in tree.named_children(&mut cursor) {
                expand(source, item, prefix, out);
            }
        }
        // Globs bind no single name.
        "use_wildcard" => {}
        _ => {
            let path = module_path(joined(prefix, segments(source, tree)));
            if let Some(local) = path.last().cloned() {
                bind(&local, path, out);
            }
        }
    }
}

/// `{self}` in a list names the module itself: `a::b::self` → `a::b`.
fn module_path(mut path: Vec<String>) -> Vec<String> {
    if path.len() > 1 && path.last().is_some_and(|s| s == "self") {
        path.pop();
    }
    path
}

fn bind(local_name: &str, path: Vec<String>, out: &mut Vec<ImportBinding>) {
    out.push(ImportBinding {
        local_name: local_name.to_string(),
        path,
        is_type_only: false,
    });
}

fn joined(prefix: &[String], rest: Vec<String>) -> Vec<String> {
    prefix.iter().cloned().chain(rest).collect()
}

/// Segments of a path node: `crate::auth::login` → `["crate", "auth", "login"]`.
fn segments(source: &str, path: Node) -> Vec<String> {
    if path.kind() == "scoped_identifier" {
        let mut out = path
            .child_by_field_name("path")
            .map(|p| segments(source, p))
            .unwrap_or_default();
        if let Some(name) = path.child_by_field_name("name") {
            out.push(source[name.byte_range()].to_string());
        }
        out
    } else {
        vec![source[path.byte_range()].to_string()]
    }
}
