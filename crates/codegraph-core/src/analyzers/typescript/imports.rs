//! `import` / re-exporting `export … from` / simple `require` → bindings
//! `local name → [specifier, imported name]`.

use super::{string_value, text};
use crate::analyzers::{ImportBinding, ModuleImport};
use tree_sitter::Node;

/// Bindings from the file's top-level imports and re-exports, in source order.
pub(super) fn collect(source: &str, root: Node) -> Vec<ImportBinding> {
    let mut out = Vec::new();
    let mut cursor = root.walk();
    for statement in root.named_children(&mut cursor) {
        match statement.kind() {
            "import_statement" => import(source, statement, &mut out),
            "export_statement" => reexport(source, statement, &mut out),
            "lexical_declaration" | "variable_declaration" => require(source, statement, &mut out),
            _ => {}
        }
    }
    out
}

fn bind(out: &mut Vec<ImportBinding>, local: &str, specifier: &str, imported: &str) {
    out.push(ImportBinding {
        local_name: local.to_string(),
        path: vec![specifier.to_string(), imported.to_string()],
    });
}

fn specifier(source: &str, statement: Node) -> Option<String> {
    string_value(source, statement.child_by_field_name("source")?)
}

fn import(source: &str, statement: Node, out: &mut Vec<ImportBinding>) {
    let Some(spec) = specifier(source, statement) else {
        return;
    };
    let mut cursor = statement.walk();
    for clause in statement.named_children(&mut cursor) {
        if clause.kind() != "import_clause" {
            continue;
        }
        let mut inner = clause.walk();
        for part in clause.named_children(&mut inner) {
            match part.kind() {
                "identifier" => bind(out, text(source, part), &spec, "default"),
                "namespace_import" => {
                    if let Some(local) = part.named_child(0) {
                        bind(out, text(source, local), &spec, "*");
                    }
                }
                "named_imports" => specifiers(source, part, &spec, out),
                _ => {}
            }
        }
    }
}

/// `{ a, b as c }` of an import or export clause.
fn specifiers(source: &str, list: Node, spec: &str, out: &mut Vec<ImportBinding>) {
    let mut cursor = list.walk();
    for item in list.named_children(&mut cursor) {
        let Some(name) = item.child_by_field_name("name") else {
            continue;
        };
        let imported = text(source, name);
        let local = item
            .child_by_field_name("alias")
            .map_or(imported, |a| text(source, a));
        bind(out, local, spec, imported);
    }
}

/// `export { a as b } from './x'`, `export * from './x'`,
/// `export * as ns from './x'`.
fn reexport(source: &str, statement: Node, out: &mut Vec<ImportBinding>) {
    let Some(spec) = specifier(source, statement) else {
        return;
    };
    let mut cursor = statement.walk();
    let mut named = false;
    for part in statement.named_children(&mut cursor) {
        match part.kind() {
            "export_clause" => {
                named = true;
                specifiers(source, part, &spec, out);
            }
            "namespace_export" => {
                named = true;
                if let Some(local) = part.named_child(0) {
                    bind(out, text(source, local), &spec, "*");
                }
            }
            _ => {}
        }
    }
    if !named {
        bind(out, "*", &spec, "*");
    }
}

/// `const x = require('./y')` and `const { a, b: c } = require('./y')`.
fn require(source: &str, statement: Node, out: &mut Vec<ImportBinding>) {
    let mut cursor = statement.walk();
    for declarator in statement.named_children(&mut cursor) {
        let (Some(name), Some(value)) = (
            declarator.child_by_field_name("name"),
            declarator.child_by_field_name("value"),
        ) else {
            continue;
        };
        let Some(spec) = required_specifier(source, value) else {
            continue;
        };
        match name.kind() {
            "identifier" => bind(out, text(source, name), &spec, "*"),
            "object_pattern" => {
                let mut inner = name.walk();
                for prop in name.named_children(&mut inner) {
                    match prop.kind() {
                        "shorthand_property_identifier_pattern" => {
                            let n = text(source, prop);
                            bind(out, n, &spec, n);
                        }
                        "pair_pattern" => {
                            let (Some(key), Some(local)) = (
                                prop.child_by_field_name("key"),
                                prop.child_by_field_name("value"),
                            ) else {
                                continue;
                            };
                            if local.kind() == "identifier" {
                                bind(out, text(source, local), &spec, text(source, key));
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}

fn required_specifier(source: &str, value: Node) -> Option<String> {
    if value.kind() != "call_expression" {
        return None;
    }
    let function = value.child_by_field_name("function")?;
    if function.kind() != "identifier" || text(source, function) != "require" {
        return None;
    }
    string_value(
        source,
        value.child_by_field_name("arguments")?.named_child(0)?,
    )
}

/// Every module the file depends on, one entry per `import`, re-export,
/// `require` and literal `import('…')`, in source order.
pub(super) fn module_imports(source: &str, root: Node) -> Vec<ModuleImport> {
    let mut out = Vec::new();
    visit(source, root, &mut out);
    out
}

fn visit(source: &str, node: Node, out: &mut Vec<ModuleImport>) {
    match node.kind() {
        "import_statement" | "export_statement" => {
            if let Some(spec) = specifier(source, node) {
                out.push(statement_import(source, node, spec));
            }
        }
        "call_expression" => {
            if let Some(m) = call_import(source, node) {
                out.push(m);
            }
        }
        _ => {}
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        visit(source, child, out);
    }
}

/// `import(..)` with a literal specifier, or `require(..)`.
fn call_import(source: &str, call: Node) -> Option<ModuleImport> {
    let function = call.child_by_field_name("function")?;
    let lazy = match function.kind() {
        "import" => true,
        "identifier" if text(source, function) == "require" => false,
        _ => return None,
    };
    let specifier = string_value(
        source,
        call.child_by_field_name("arguments")?.named_child(0)?,
    )?;
    Some(ModuleImport {
        specifier,
        names: Vec::new(),
        type_only: false,
        lazy,
    })
}

/// `import … from 's'` / `export … from 's'`.
fn statement_import(source: &str, statement: Node, specifier: String) -> ModuleImport {
    let mut cursor = statement.walk();
    let statement_is_type = statement
        .children(&mut cursor)
        .any(|c| !c.is_named() && c.kind() == "type");
    let mut names = Vec::new();
    let mut all_type = statement_is_type;
    let mut has_value = false;
    let mut cursor = statement.walk();
    for clause in statement.named_children(&mut cursor) {
        let mut inner = clause.walk();
        let parts: Vec<Node> = if clause.kind() == "import_clause" {
            clause.named_children(&mut inner).collect()
        } else {
            vec![clause]
        };
        for part in parts {
            match part.kind() {
                "identifier" => {
                    names.push("default".to_string());
                    has_value = true;
                }
                "namespace_import" | "namespace_export" => {
                    names.push("*".to_string());
                    has_value = true;
                }
                "named_imports" | "export_clause" => {
                    let mut items = part.walk();
                    for item in part.named_children(&mut items) {
                        let Some(name) = item.child_by_field_name("name") else {
                            continue;
                        };
                        let mut c = item.walk();
                        let item_type = item
                            .children(&mut c)
                            .any(|c| !c.is_named() && c.kind() == "type");
                        if !(item_type || statement_is_type) {
                            names.push(text(source, name).to_string());
                            has_value = true;
                        }
                    }
                }
                _ => {}
            }
        }
    }
    if statement.kind() == "export_statement" && names.is_empty() && !statement_is_type {
        // `export * from './x'`
        names.push("*".to_string());
        has_value = true;
    }
    // `import { type A } from` has only type specifiers; `import './x'` none.
    let had_clause = statement.named_children(&mut statement.walk()).any(|c| {
        matches!(
            c.kind(),
            "import_clause" | "export_clause" | "namespace_export"
        )
    });
    if had_clause && !has_value {
        all_type = true;
    }
    ModuleImport {
        specifier,
        names,
        type_only: all_type,
        lazy: false,
    }
}
