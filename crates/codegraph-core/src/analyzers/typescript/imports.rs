//! `import` / re-exporting `export … from` / simple `require` → bindings
//! `local name → [specifier, imported name]`.

use super::{has_token, string_value, text};
use crate::analyzers::{ImportBinding, ModuleImport, SourcePos, text as pos};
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

fn bind(
    out: &mut Vec<ImportBinding>,
    local: &str,
    specifier: &str,
    imported: &str,
    is_type_only: bool,
) {
    out.push(ImportBinding {
        local_name: local.to_string(),
        path: vec![specifier.to_string(), imported.to_string()],
        is_type_only,
    });
}

fn specifier(source: &str, statement: Node) -> Option<String> {
    string_value(source, statement.child_by_field_name("source")?)
}

fn import(source: &str, statement: Node, out: &mut Vec<ImportBinding>) {
    let Some(spec) = specifier(source, statement) else {
        return;
    };
    let stmt_type = has_token(statement, "type");
    let mut cursor = statement.walk();
    for clause in statement.named_children(&mut cursor) {
        if clause.kind() != "import_clause" {
            continue;
        }
        let mut inner = clause.walk();
        for part in clause.named_children(&mut inner) {
            match part.kind() {
                "identifier" => bind(out, text(source, part), &spec, "default", stmt_type),
                "namespace_import" => {
                    if let Some(local) = part.named_child(0) {
                        bind(out, text(source, local), &spec, "*", stmt_type);
                    }
                }
                "named_imports" => specifiers(source, part, &spec, stmt_type, out),
                _ => {}
            }
        }
    }
}

/// `{ a, b as c, type d }` of an import or export clause.
fn specifiers(
    source: &str,
    list: Node,
    spec: &str,
    stmt_type: bool,
    out: &mut Vec<ImportBinding>,
) {
    let mut cursor = list.walk();
    for item in list.named_children(&mut cursor) {
        let Some(name) = item.child_by_field_name("name") else {
            continue;
        };
        let imported = text(source, name);
        let local = item
            .child_by_field_name("alias")
            .map_or(imported, |a| text(source, a));
        let item_type = stmt_type || has_token(item, "type");
        bind(out, local, spec, imported, item_type);
    }
}

/// `export { a as b } from './x'`, `export * from './x'`,
/// `export * as ns from './x'`, `export type { T } from './x'`.
fn reexport(source: &str, statement: Node, out: &mut Vec<ImportBinding>) {
    let Some(spec) = specifier(source, statement) else {
        return;
    };
    let stmt_type = has_token(statement, "type");
    let mut cursor = statement.walk();
    let mut named = false;
    for part in statement.named_children(&mut cursor) {
        match part.kind() {
            "export_clause" => {
                named = true;
                specifiers(source, part, &spec, stmt_type, out);
            }
            "namespace_export" => {
                named = true;
                if let Some(local) = part.named_child(0) {
                    bind(out, text(source, local), &spec, "*", stmt_type);
                }
            }
            _ => {}
        }
    }
    if !named {
        bind(out, "*", &spec, "*", stmt_type);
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
            "identifier" => bind(out, text(source, name), &spec, "*", false),
            "object_pattern" => {
                let mut inner = name.walk();
                for prop in name.named_children(&mut inner) {
                    match prop.kind() {
                        "shorthand_property_identifier_pattern" => {
                            let n = text(source, prop);
                            bind(out, n, &spec, n, false);
                        }
                        "pair_pattern" => {
                            let (Some(key), Some(local)) = (
                                prop.child_by_field_name("key"),
                                prop.child_by_field_name("value"),
                            ) else {
                                continue;
                            };
                            if local.kind() == "identifier" {
                                bind(out, text(source, local), &spec, text(source, key), false);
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
                statement_imports(source, node, spec, out);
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
        name_positions: Vec::new(),
        type_only: false,
        lazy,
    })
}

/// `import … from 's'` / `export … from 's'`, splitting mixed value + `type`
/// specifier lists into separate value and type-only `ModuleImport` entries.
fn statement_imports(
    source: &str,
    statement: Node,
    specifier: String,
    out: &mut Vec<ModuleImport>,
) {
    let statement_is_type = has_token(statement, "type");
    let mut value_names: Vec<String> = Vec::new();
    let mut value_positions: Vec<Option<SourcePos>> = Vec::new();
    let mut type_names: Vec<String> = Vec::new();
    let mut type_positions: Vec<Option<SourcePos>> = Vec::new();
    let mut push = |name: String, pos: Option<SourcePos>, is_type: bool| {
        if is_type {
            type_names.push(name);
            type_positions.push(pos);
        } else {
            value_names.push(name);
            value_positions.push(pos);
        }
    };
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
                    push(
                        "default".to_string(),
                        Some(pos::pos_of(source, part.start_byte())),
                        statement_is_type,
                    );
                }
                "namespace_import" | "namespace_export" => {
                    push(
                        "*".to_string(),
                        part.named_child(0)
                            .map(|n| pos::pos_of(source, n.start_byte())),
                        statement_is_type,
                    );
                }
                "named_imports" | "export_clause" => {
                    let mut items = part.walk();
                    for item in part.named_children(&mut items) {
                        let Some(name) = item.child_by_field_name("name") else {
                            continue;
                        };
                        push(
                            text(source, name).to_string(),
                            Some(pos::pos_of(source, name.start_byte())),
                            statement_is_type || has_token(item, "type"),
                        );
                    }
                }
                _ => {}
            }
        }
    }
    let had_clause = statement.named_children(&mut statement.walk()).any(|c| {
        matches!(
            c.kind(),
            "import_clause" | "export_clause" | "namespace_export"
        )
    });
    if statement.kind() == "export_statement" && !had_clause {
        // `export * from './x'` or `export type * from './x'`
        if statement_is_type {
            type_names.push("*".to_string());
        } else {
            value_names.push("*".to_string());
        }
    }
    // Side-effect import `import './setup'` (no clause, empty names) stays value / static.
    if !had_clause && value_names.is_empty() && type_names.is_empty() {
        out.push(ModuleImport {
            specifier,
            names: Vec::new(),
            name_positions: Vec::new(),
            type_only: false,
            lazy: false,
        });
        return;
    }
    if !value_names.is_empty() {
        out.push(ModuleImport {
            specifier: specifier.clone(),
            names: value_names,
            name_positions: value_positions,
            type_only: false,
            lazy: false,
        });
    }
    if !type_names.is_empty() {
        out.push(ModuleImport {
            specifier,
            names: type_names,
            name_positions: type_positions,
            type_only: true,
            lazy: false,
        });
    }
}
