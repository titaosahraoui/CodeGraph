//! `import` / re-exporting `export … from` / simple `require` → bindings
//! `local name → [specifier, imported name]`.

use super::{has_token, is_declaration_file, string_value, text, unparenthesized};
use crate::analyzers::{ExportSpec, FileShape, ImportBinding, ModuleImport, SourcePos, text as pos};
use std::collections::HashSet;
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

/// Whole-file shape for role classification (ADR 0008): declaration files and
/// declaration-only type files → `Types`; pure re-export files (with optional
/// leading directives, comments, empty statements, and pure import-then-export)
/// → `Barrel`; otherwise `Normal`.
pub(super) fn file_shape(rel_path: &str, source: &str, root: Node) -> FileShape {
    if is_declaration_file(rel_path) {
        return FileShape::Types;
    }
    if root.has_error() {
        return FileShape::Normal;
    }
    let mut in_prologue = true;
    let mut all_barrel = true;
    let mut all_types = true;
    let mut has_direct_reexport = false;
    let mut has_type_reexport = false;
    let mut has_type_decl = false;
    let mut value_imports: HashSet<String> = HashSet::new();
    let mut type_imports: HashSet<String> = HashSet::new();
    let mut reexported_value_locals: HashSet<String> = HashSet::new();
    let mut reexported_type_locals: HashSet<String> = HashSet::new();
    let mut local_type_names: HashSet<String> = HashSet::new();

    let mut cursor = root.walk();
    for stmt in root.named_children(&mut cursor) {
        match stmt.kind() {
            "comment" | "empty_statement" => continue,
            "expression_statement" if in_prologue && is_directive_stmt(source, stmt) => continue,
            _ => in_prologue = false,
        }
        match stmt.kind() {
            "import_statement" => {
                let Some(clause) = stmt
                    .named_children(&mut stmt.walk())
                    .find(|c| c.kind() == "import_clause")
                else {
                    // Side-effect `import './setup'`.
                    all_barrel = false;
                    all_types = false;
                    continue;
                };
                let stmt_type = has_token(stmt, "type");
                let mut inner = clause.walk();
                for part in clause.named_children(&mut inner) {
                    match part.kind() {
                        "identifier" => {
                            let name = text(source, part).to_string();
                            if stmt_type {
                                type_imports.insert(name);
                            } else {
                                value_imports.insert(name);
                            }
                        }
                        "namespace_import" => {
                            if let Some(local) = part.named_child(0) {
                                let name = text(source, local).to_string();
                                if stmt_type {
                                    type_imports.insert(name);
                                } else {
                                    value_imports.insert(name);
                                }
                            }
                        }
                        "named_imports" => {
                            let mut items = part.walk();
                            for item in part.named_children(&mut items) {
                                let Some(name_node) = item
                                    .child_by_field_name("alias")
                                    .or_else(|| item.child_by_field_name("name"))
                                else {
                                    continue;
                                };
                                let name = text(source, name_node).to_string();
                                if stmt_type || has_token(item, "type") {
                                    type_imports.insert(name);
                                } else {
                                    value_imports.insert(name);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            "export_statement" => {
                if stmt.child_by_field_name("source").is_some() {
                    has_direct_reexport = true;
                    if has_token(stmt, "type") || export_clause_all_type(stmt) {
                        has_type_reexport = true;
                    } else {
                        all_types = false;
                    }
                } else if let Some(decl) = stmt.child_by_field_name("declaration") {
                    all_barrel = false;
                    if is_type_only_decl(decl) {
                        has_type_decl = true;
                        collect_declared_names(source, decl, &mut local_type_names);
                    } else {
                        all_types = false;
                    }
                } else if stmt.child_by_field_name("value").is_some() {
                    all_barrel = false;
                    all_types = false;
                } else {
                    let stmt_type = has_token(stmt, "type");
                    let mut inner = stmt.walk();
                    for part in stmt.named_children(&mut inner) {
                        if part.kind() != "export_clause" {
                            continue;
                        }
                        let mut items = part.walk();
                        for item in part.named_children(&mut items) {
                            let Some(name_node) = item.child_by_field_name("name") else {
                                continue;
                            };
                            let name = text(source, name_node).to_string();
                            if stmt_type || has_token(item, "type") {
                                reexported_type_locals.insert(name);
                            } else {
                                reexported_value_locals.insert(name);
                            }
                        }
                    }
                }
            }
            _ if is_type_only_decl(stmt) => {
                all_barrel = false;
                has_type_decl = true;
                collect_declared_names(source, stmt, &mut local_type_names);
            }
            _ => {
                all_barrel = false;
                all_types = false;
            }
        }
    }

    let has_import_reexport =
        !reexported_value_locals.is_empty() || !reexported_type_locals.is_empty();
    let barrel_imports_reexported = value_imports
        .iter()
        .all(|n| reexported_value_locals.contains(n) || reexported_type_locals.contains(n));
    let barrel_clauses_from_imports = reexported_value_locals
        .iter()
        .chain(reexported_type_locals.iter())
        .all(|n| value_imports.contains(n) || type_imports.contains(n));
    if all_barrel
        && (has_direct_reexport || has_import_reexport)
        && barrel_imports_reexported
        && barrel_clauses_from_imports
    {
        return FileShape::Barrel;
    }
    let value_clauses_are_types = reexported_value_locals
        .iter()
        .all(|n| local_type_names.contains(n) || type_imports.contains(n));
    if all_types
        && (has_type_decl || has_type_reexport || !reexported_type_locals.is_empty())
        && value_clauses_are_types
    {
        return FileShape::Types;
    }
    FileShape::Normal
}

fn is_directive_stmt(source: &str, stmt: Node) -> bool {
    let Some(expr) = stmt.named_child(0) else {
        return false;
    };
    expr.kind() == "string"
        && matches!(
            string_value(source, expr).as_deref(),
            Some("use client" | "use server")
        )
}

fn export_clause_all_type(stmt: Node) -> bool {
    let mut found_item = false;
    let mut cursor = stmt.walk();
    for part in stmt.named_children(&mut cursor) {
        if part.kind() != "export_clause" {
            continue;
        }
        let mut items = part.walk();
        for item in part.named_children(&mut items) {
            if item.kind() != "export_specifier" {
                continue;
            }
            found_item = true;
            if !has_token(item, "type") {
                return false;
            }
        }
    }
    found_item
}

fn is_type_only_decl(node: Node) -> bool {
    matches!(
        node.kind(),
        "interface_declaration" | "type_alias_declaration" | "ambient_declaration"
    ) || has_token(node, "declare")
}

fn collect_declared_names(source: &str, node: Node, out: &mut HashSet<String>) {
    if node.kind() == "ambient_declaration" {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            collect_declared_names(source, child, out);
        }
        return;
    }
    if matches!(node.kind(), "lexical_declaration" | "variable_declaration") {
        let mut cursor = node.walk();
        for declarator in node.named_children(&mut cursor) {
            if declarator.kind() == "variable_declarator"
                && let Some(name) = declarator.child_by_field_name("name")
                && name.kind() == "identifier"
            {
                out.insert(text(source, name).to_string());
            }
        }
        return;
    }
    if let Some(name) = node.child_by_field_name("name") {
        out.insert(text(source, name).to_string());
    }
}

/// Top-level export declarations, clauses, default exports, and direct
/// re-exports in source order, for building `FileDetails.exports: ExportEntry[]`.
pub(super) fn export_specs(source: &str, root: Node) -> Vec<ExportSpec> {
    let mut out = Vec::new();
    let mut cursor = root.walk();
    for stmt in root.named_children(&mut cursor) {
        if stmt.kind() != "export_statement" {
            continue;
        }
        let stmt_type = has_token(stmt, "type");
        if let Some(spec) = specifier(source, stmt) {
            let mut named = false;
            let mut inner = stmt.walk();
            for part in stmt.named_children(&mut inner) {
                match part.kind() {
                    "export_clause" => {
                        named = true;
                        let mut items = part.walk();
                        for item in part.named_children(&mut items) {
                            let Some(name_node) = item.child_by_field_name("name") else {
                                continue;
                            };
                            let imported_name = text(source, name_node).to_string();
                            let exported_name = item
                                .child_by_field_name("alias")
                                .map_or_else(|| imported_name.clone(), |a| text(source, a).to_string());
                            out.push(ExportSpec::Reexport {
                                specifier: spec.clone(),
                                imported_name,
                                exported_name,
                                is_type_only: stmt_type || has_token(item, "type"),
                                line: item.start_position().row + 1,
                            });
                        }
                    }
                    "namespace_export" => {
                        named = true;
                        if let Some(local) = part.named_child(0) {
                            out.push(ExportSpec::Reexport {
                                specifier: spec.clone(),
                                imported_name: "*".to_string(),
                                exported_name: text(source, local).to_string(),
                                is_type_only: stmt_type,
                                line: part.start_position().row + 1,
                            });
                        }
                    }
                    _ => {}
                }
            }
            if !named {
                out.push(ExportSpec::Reexport {
                    specifier: spec,
                    imported_name: "*".to_string(),
                    exported_name: "*".to_string(),
                    is_type_only: stmt_type,
                    line: stmt.start_position().row + 1,
                });
            }
        } else if let Some(decl) = stmt.child_by_field_name("declaration") {
            if has_token(stmt, "default") {
                out.push(ExportSpec::DefaultExport);
            } else {
                let mut names = HashSet::new();
                collect_declared_names(source, decl, &mut names);
                for local_name in names {
                    out.push(ExportSpec::Direct { local_name });
                }
            }
        } else if let Some(value) = stmt.child_by_field_name("value") {
            if has_token(stmt, "default") {
                let value = unparenthesized(value);
                if value.kind() == "identifier" {
                    out.push(ExportSpec::DefaultRef {
                        local_name: text(source, value).to_string(),
                        line: value.start_position().row + 1,
                    });
                } else {
                    out.push(ExportSpec::DefaultExport);
                }
            }
        } else {
            let mut inner = stmt.walk();
            for part in stmt.named_children(&mut inner) {
                if part.kind() != "export_clause" {
                    continue;
                }
                let mut items = part.walk();
                for item in part.named_children(&mut items) {
                    let Some(name_node) = item.child_by_field_name("name") else {
                        continue;
                    };
                    let local_name = text(source, name_node).to_string();
                    let exported_name = item
                        .child_by_field_name("alias")
                        .map_or_else(|| local_name.clone(), |a| text(source, a).to_string());
                    out.push(ExportSpec::LocalClause {
                        local_name,
                        exported_name,
                        is_type_only: stmt_type || has_token(item, "type"),
                        line: item.start_position().row + 1,
                    });
                }
            }
        }
    }
    out
}
