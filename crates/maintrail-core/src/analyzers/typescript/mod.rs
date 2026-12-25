//! TypeScript/JavaScript analyzer (tree-sitter): `.ts` with the TypeScript
//! grammar, `.tsx`/`.jsx`/`.js`/`.mjs` with the TSX grammar (JSX allowed).

use super::{FileAnalysis, FileShape, LanguageAnalyzer};
use crate::model::{Directive, Language};
use tree_sitter::Node;

mod calls;
mod classify;
mod defs;
mod docs;
mod imports;
mod type_refs;

pub struct TypeScriptAnalyzer;

impl LanguageAnalyzer for TypeScriptAnalyzer {
    fn language(&self) -> Language {
        Language::Typescript
    }

    fn extensions(&self) -> &[&str] {
        &["ts", "tsx", "js", "jsx", "mjs"]
    }

    fn analyze_file(&self, rel_path: &str, source: &str) -> FileAnalysis {
        let grammar = if rel_path.ends_with(".ts") {
            tree_sitter_typescript::LANGUAGE_TYPESCRIPT
        } else {
            tree_sitter_typescript::LANGUAGE_TSX
        };
        // A parser per call: parsers are not Sync, and files are analyzed in parallel.
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&grammar.into())
            .expect("tree-sitter-typescript grammar matches the tree-sitter version");
        let mut analysis = FileAnalysis {
            file_path: rel_path.to_string(),
            language: Language::Typescript,
            symbols: Vec::new(),
            call_sites: Vec::new(),
            imports: Vec::new(),
            module_imports: Vec::new(),
            trait_impls: Vec::new(),
            default_export: None,
            entry_targets: Vec::new(),
            file_shape: if is_declaration_file(rel_path) {
                FileShape::Types
            } else {
                FileShape::Normal
            },
            export_specs: Vec::new(),
            directive: None,
            wiring_values: Vec::new(),
            pending_python_init: None,
        };
        let Some(tree) = parser.parse(source, None) else {
            return analysis;
        };
        let root = tree.root_node();
        let found = defs::collect(rel_path, source, root);
        let mut calls = calls::Collector::new(
            source,
            &found.boundaries,
            &found.imports,
            &found.router_nodes,
        );
        for (symbol, body) in &found.definitions {
            calls.body(&symbol.node.id, symbol.enclosing_fn.as_deref(), body);
        }
        // The file's own top-level code, as a `<module>` node when it calls anything.
        let module = defs::module_node(rel_path, source, root);
        calls.body(&module.node.id, None, &defs::Body::Module(root));
        calls.extend_pending(found.extra_sites);
        let (call_sites, entry_targets) = calls.finish();
        analysis.symbols = found.definitions.into_iter().map(|(s, _)| s).collect();
        if call_sites.iter().any(|c| c.caller_id == module.node.id) {
            analysis.symbols.push(module);
        }
        analysis.call_sites = call_sites;
        analysis.entry_targets = entry_targets;
        analysis.default_export = found.default_export;
        analysis.wiring_values = found.wiring_values;
        analysis.imports = imports::collect(source, root);
        analysis.module_imports = imports::module_imports(source, root);
        analysis.file_shape = imports::file_shape(rel_path, source, root);
        analysis.directive = prologue_directive(source, root);
        analysis.export_specs = imports::export_specs(source, root);
        analysis
    }
}

fn text<'s>(source: &'s str, node: Node) -> &'s str {
    &source[node.byte_range()]
}

/// The value of a string literal, or of a template literal without
/// substitutions.
fn string_value(source: &str, node: Node) -> Option<String> {
    let literal = node.kind() == "string"
        || (node.kind() == "template_string" && node.named_child_count() == 0);
    if !literal {
        return None;
    }
    let raw = text(source, node);
    Some(raw.get(1..raw.len().saturating_sub(1))?.to_string())
}

/// `node` without the parentheses around it.
fn unparenthesized(mut node: Node) -> Node {
    while node.kind() == "parenthesized_expression" {
        match node.named_child(0) {
            Some(inner) => node = inner,
            None => break,
        }
    }
    node
}

/// `node` stripped of parentheses, `as` casts, `satisfies`, and `<T>` assertions.
fn unwrap_expr(mut node: Node) -> Node {
    loop {
        match node.kind() {
            "parenthesized_expression" | "as_expression" | "satisfies_expression" => {
                match node.named_child(0) {
                    Some(inner) => node = inner,
                    None => break,
                }
            }
            "type_assertion" => match node.named_child(1) {
                Some(inner) => node = inner,
                None => break,
            },
            _ => break,
        }
    }
    node
}

/// Whether `node` has an anonymous token child matching `token` (e.g. `"async"`, `"declare"`, `"default"`).
fn has_token(node: Node, token: &str) -> bool {
    let mut cursor = node.walk();
    node.children(&mut cursor)
        .any(|c| !c.is_named() && c.kind() == token)
}

/// Whether `rel_path` is a TypeScript declaration file (`.d.ts`, `.d.mts`, `.d.cts`).
fn is_declaration_file(rel_path: &str) -> bool {
    rel_path.ends_with(".d.ts") || rel_path.ends_with(".d.mts") || rel_path.ends_with(".d.cts")
}

/// Reads a leading `"use client"` / `"use server"` directive prologue from a
/// `program` or function `statement_block`. `tree-sitter-typescript` has no
/// dedicated directive AST node.
fn prologue_directive(source: &str, block: Node) -> Option<Directive> {
    let mut cursor = block.walk();
    for child in block.named_children(&mut cursor) {
        if child.kind() == "comment" {
            continue;
        }
        if child.kind() != "expression_statement" {
            break;
        }
        let expr = child.named_child(0)?;
        if expr.kind() != "string" {
            break;
        }
        match string_value(source, expr).as_deref() {
            Some("use client") => return Some(Directive::Client),
            Some("use server") => return Some(Directive::Server),
            _ => continue,
        }
    }
    None
}

/// Functions written as expressions: `() => ..`, `function () {..}`.
fn is_function_value(node: Node) -> bool {
    matches!(
        node.kind(),
        "arrow_function" | "function_expression" | "function" | "generator_function"
    )
}

const HTTP_VERBS: &[&str] = &["get", "post", "put", "delete", "patch", "use", "all"];

/// An Express registration: `app.get('/path', ...handlers)`.
struct ExpressRoute<'t> {
    /// As written: `get`, `use`, …
    verb: String,
    path: String,
    /// The arguments after the path, in order.
    handlers: Vec<Node<'t>>,
}

fn is_express_receiver_name(ident: &str) -> bool {
    let receiver = ident.to_lowercase();
    receiver == "app"
        || receiver == "server"
        || receiver.ends_with("router")
        || receiver.ends_with("app")
}

/// `app.get('/path', ...handlers)` / `router.post(..)`, if `call` is one.
fn express_route<'t>(source: &str, call: Node<'t>) -> Option<ExpressRoute<'t>> {
    let function = call.child_by_field_name("function")?;
    if function.kind() != "member_expression" {
        return None;
    }
    let object = function.child_by_field_name("object")?;
    let verb = text(source, function.child_by_field_name("property")?);
    if object.kind() != "identifier" || !HTTP_VERBS.contains(&verb) {
        return None;
    }
    if !is_express_receiver_name(text(source, object)) {
        return None;
    }
    let args = call.child_by_field_name("arguments")?;
    let mut cursor = args.walk();
    let mut args = args
        .named_children(&mut cursor)
        .filter(|a| a.kind() != "comment");
    let first = args.next()?;
    let handlers: Vec<Node> = args.collect();
    if handlers.is_empty() {
        return None;
    }
    let path = if let Some(lit) = string_value(source, first) {
        lit
    } else if verb == "use" && !is_path_expression(source, first) {
        return None;
    } else {
        docs::collapse_ws(text(source, first))
    };
    Some(ExpressRoute {
        verb: verb.to_string(),
        path,
        handlers,
    })
}

/// Distinguishes pathful dynamic `app.use(USERS_PATH, router)` from pathless
/// middleware registrations like `app.use(authMw, errorMw)` or `app.use(cors())`.
fn is_path_expression(source: &str, node: Node) -> bool {
    let node = unwrap_expr(node);
    match node.kind() {
        "template_string" | "regex" => true,
        "binary_expression" => node
            .child_by_field_name("operator")
            .is_some_and(|op| text(source, op) == "+"),
        "identifier" => is_path_like_ident(text(source, node)),
        "member_expression" => {
            let obj = node
                .child_by_field_name("object")
                .map(|o| text(source, o))
                .unwrap_or("");
            let prop = node
                .child_by_field_name("property")
                .map(|p| text(source, p))
                .unwrap_or("");
            matches!(
                obj.to_ascii_uppercase().as_str(),
                "ROUTES" | "PATHS" | "ENDPOINTS" | "API_ROUTES"
            ) || is_path_like_ident(prop)
        }
        _ => false,
    }
}

fn is_path_like_ident(ident: &str) -> bool {
    if ident.is_empty() {
        return false;
    }
    let all_caps = ident.len() >= 2
        && ident
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
    let lower = ident.to_ascii_lowercase();
    let suffix_match = [
        "path", "prefix", "base", "url", "endpoint", "mount",
    ]
    .iter()
    .any(|s| lower.ends_with(s));
    all_caps && (ident.contains("PATH") || ident.contains("PREFIX") || ident.contains("ROUTE") || ident.contains("URL") || ident.contains("BASE") || ident.contains("ENDPOINT"))
        || suffix_match
}

const TEST_FUNCTIONS: &[&str] = &["describe", "it", "test"];

/// `describe('name', () => {..})`, `it.only(..)`, `test(..)`: the block's
/// name and its function.
fn test_block<'t>(source: &str, call: Node<'t>) -> Option<(String, Node<'t>)> {
    let function = call.child_by_field_name("function")?;
    let base = match function.kind() {
        "identifier" => function,
        // `it.only`, `describe.skip`, `test.concurrent`.
        "member_expression" => function.child_by_field_name("object")?,
        _ => return None,
    };
    if base.kind() != "identifier" || !TEST_FUNCTIONS.contains(&text(source, base)) {
        return None;
    }
    let args = call.child_by_field_name("arguments")?;
    let name = string_value(source, args.named_child(0)?)?;
    let body = args.named_child(1).filter(|f| is_function_value(*f))?;
    Some((name, body))
}
