//! TypeScript/JavaScript analyzer (tree-sitter): `.ts` with the TypeScript
//! grammar, `.tsx`/`.jsx`/`.js`/`.mjs` with the TSX grammar (JSX allowed).

use super::{FileAnalysis, LanguageAnalyzer};
use crate::model::Language;
use tree_sitter::Node;

mod calls;
mod defs;
mod imports;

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
        };
        let Some(tree) = parser.parse(source, None) else {
            return analysis;
        };
        let root = tree.root_node();
        let found = defs::collect(rel_path, source, root);
        let mut calls = calls::Collector::new(source, &found.boundaries);
        for (symbol, body) in &found.definitions {
            calls.body(&symbol.node.id, body);
        }
        // The file's own top-level code, as a `<module>` node when it calls anything.
        let module = defs::module_node(rel_path, source, root);
        calls.body(&module.node.id, &defs::Body::Module(root));
        let (call_sites, entry_targets) = calls.finish();
        analysis.symbols = found.definitions.into_iter().map(|(s, _)| s).collect();
        if call_sites.iter().any(|c| c.caller_id == module.node.id) {
            analysis.symbols.push(module);
        }
        analysis.call_sites = call_sites;
        analysis.entry_targets = entry_targets;
        analysis.default_export = found.default_export;
        analysis.imports = imports::collect(source, root);
        analysis.module_imports = imports::module_imports(source, root);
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
    let receiver = text(source, object).to_lowercase();
    if !(receiver == "app"
        || receiver == "server"
        || receiver.ends_with("router")
        || receiver.ends_with("app"))
    {
        return None;
    }
    let args = call.child_by_field_name("arguments")?;
    let mut cursor = args.walk();
    let mut args = args
        .named_children(&mut cursor)
        .filter(|a| a.kind() != "comment");
    let path = string_value(source, args.next()?)?;
    let handlers: Vec<Node> = args.collect();
    if handlers.is_empty() {
        return None;
    }
    Some(ExpressRoute {
        verb: verb.to_string(),
        path,
        handlers,
    })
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
