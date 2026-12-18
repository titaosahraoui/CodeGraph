//! Definitions: functions, `const` arrow functions, classes and their
//! methods, interfaces, plus synthetic nodes for Express routes and test
//! blocks; entry points; the default export.

use super::{express_route, is_function_value, test_block, text};
use crate::analyzers::DefinedSymbol;
use crate::model::{CodeNode, EntryKind, Language, NodeKind};
use std::collections::{HashMap, HashSet};
use tree_sitter::Node;

/// What runs when a node runs: the code its call sites come from.
pub(super) enum Body<'t> {
    /// No code (an interface method, an overload with no implementation).
    None,
    /// A function-like node: its `body` field.
    Function(Node<'t>),
    /// A file's top-level code.
    Module(Node<'t>),
    /// An Express route's handlers, in order: references are called,
    /// inline functions run as part of the route.
    Route(Vec<Node<'t>>),
}

pub(super) struct Definitions<'t> {
    /// Each symbol, in source order, with its body.
    pub definitions: Vec<(DefinedSymbol, Body<'t>)>,
    /// Syntax nodes that are (or hold) separate definitions: the call walk
    /// of an enclosing body does not enter them.
    pub boundaries: HashSet<usize>,
    pub default_export: Option<String>,
}

pub(super) fn collect<'t>(rel_path: &str, source: &str, root: Node<'t>) -> Definitions<'t> {
    let mut collector = Collector {
        rel_path,
        source,
        out: Vec::new(),
        boundaries: HashSet::new(),
        used_ids: HashSet::new(),
        signatures: HashMap::new(),
        default_export: None,
        next_route: is_next_route_file(rel_path),
    };
    collector.walk(root, &Scope::default());
    let mut defs = Definitions {
        definitions: collector.out,
        boundaries: collector.boundaries,
        default_export: collector.default_export,
    };
    mark_pages_api_default(rel_path, &mut defs);
    defs
}

/// The synthetic `relpath::<module>` node for a file's top-level code; a
/// module entry point in `index.*` / `main.*`.
pub(super) fn module_node(rel_path: &str, source: &str, root: Node) -> DefinedSymbol {
    let file_name = rel_path.rsplit('/').next().unwrap_or(rel_path);
    let stem = file_name.split('.').next().unwrap_or(file_name);
    let entry_kind = matches!(stem, "index" | "main").then_some(EntryKind::Module);
    let last_line = root.end_position().row + 1;
    let last_line = if source.ends_with('\n') {
        last_line.saturating_sub(1).max(1)
    } else {
        last_line
    };
    DefinedSymbol {
        node: CodeNode {
            id: format!("{rel_path}::<module>"),
            label: "<module>".to_string(),
            kind: NodeKind::Module,
            language: Language::Typescript,
            file_path: rel_path.to_string(),
            parent_id: None,
            line_range: (1, last_line),
            is_entry_point: entry_kind.is_some(),
            entry_kind,
            display_label: None,
            archetype: None,
            archetype_confidence: None,
            is_exported: None,
            is_default_export: None,
            is_async: None,
            directive: None,
            is_ambient: None,
            summary: None,
            signature: None,
            owner_label: None,
            overload_count: None,
            has_outgoing_traversable_edge: None,
        },
        name: "<module>".to_string(),
        owner: None,
        trait_name: None,
        module: Vec::new(),
        enclosing_fn: None,
    }
}

/// Next.js App Router handlers: `app/**/route.{ts,js,…}`.
fn is_next_route_file(rel_path: &str) -> bool {
    let mut parts = rel_path.split('/').rev();
    let file = parts.next().unwrap_or_default();
    file.split('.').next() == Some("route") && parts.any(|d| d == "app")
}

/// Next.js API routes: `pages/api/**`.
fn is_pages_api_file(rel_path: &str) -> bool {
    let parts: Vec<&str> = rel_path.split('/').collect();
    parts.windows(2).any(|w| w == ["pages", "api"])
}

const NEXT_VERBS: &[&str] = &["GET", "POST", "PUT", "DELETE", "PATCH", "HEAD", "OPTIONS"];

#[derive(Clone, Default)]
struct Scope {
    prefix: Vec<String>,
    /// Owning class or interface name, inside its body.
    owner: Option<String>,
    /// Node id of that class or interface.
    owner_id: Option<String>,
    enclosing_fn: Option<String>,
    /// Directly inside an `export` statement.
    exported: bool,
}

impl Scope {
    fn nested(&self, segment: &str, enclosing_fn: Option<String>) -> Self {
        let mut prefix = self.prefix.clone();
        prefix.push(segment.to_string());
        Self {
            prefix,
            owner: None,
            owner_id: None,
            enclosing_fn: enclosing_fn.or_else(|| self.enclosing_fn.clone()),
            exported: false,
        }
    }

    fn exported(&self) -> Self {
        Self {
            exported: true,
            ..self.clone()
        }
    }

    fn top_level(&self) -> bool {
        self.prefix.is_empty()
    }
}

struct Collector<'s, 't> {
    rel_path: &'s str,
    source: &'s str,
    out: Vec<(DefinedSymbol, Body<'t>)>,
    boundaries: HashSet<usize>,
    used_ids: HashSet<String>,
    /// Ids of overload signatures still waiting for their implementation →
    /// index into `out`.
    signatures: HashMap<String, usize>,
    default_export: Option<String>,
    next_route: bool,
}

/// What a new node is.
struct NodeSpec<'a> {
    name: &'a str,
    kind: NodeKind,
    entry_kind: Option<EntryKind>,
}

impl<'s, 't> Collector<'s, 't> {
    fn text(&self, node: Node) -> &'s str {
        text(self.source, node)
    }

    /// Finds definitions in `node`'s subtree.
    fn walk(&mut self, node: Node<'t>, scope: &Scope) {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            self.visit(child, scope);
        }
    }

    fn visit(&mut self, node: Node<'t>, scope: &Scope) {
        match node.kind() {
            "export_statement" => self.export(node, scope),
            "function_declaration" | "generator_function_declaration" => {
                if let Some(name) = node.child_by_field_name("name") {
                    let name = self.text(name);
                    self.function(node, name, scope);
                }
            }
            "function_signature" => self.signature(node, scope),
            "class_declaration" | "abstract_class_declaration" | "class" => self.class(node, scope),
            "interface_declaration" => self.interface(node, scope),
            "lexical_declaration" => self.lexical(node, scope),
            "call_expression" => self.call(node, scope),
            _ => self.walk(node, scope),
        }
    }

    fn export(&mut self, node: Node<'t>, scope: &Scope) {
        let is_default = (0..node.child_count())
            .filter_map(|i| node.child(i))
            .any(|c| c.kind() == "default");
        let exported = scope.exported();
        if let Some(declaration) = node.child_by_field_name("declaration") {
            if is_default && let Some(name) = declaration.child_by_field_name("name") {
                self.default_export = Some(self.text(name).to_string());
            }
            self.visit(declaration, &exported);
            return;
        }
        let Some(value) = node.child_by_field_name("value") else {
            // `export { a as default }`.
            self.export_clause_default(node);
            return;
        };
        if !is_default {
            return self.walk(node, scope);
        }
        let value = super::unparenthesized(value);
        match value.kind() {
            "identifier" => self.default_export = Some(self.text(value).to_string()),
            // `export default function () {}`, `export default async () => {}`.
            _ if is_function_value(value) => {
                let name = match value.child_by_field_name("name") {
                    Some(n) => self.text(n),
                    None => "default",
                };
                self.default_export = Some(name.to_string());
                self.function(value, name, &exported);
            }
            "class" => {
                let name = match value.child_by_field_name("name") {
                    Some(n) => self.text(n),
                    None => "default",
                };
                self.default_export = Some(name.to_string());
                self.class(value, &exported);
            }
            _ => self.walk(node, scope),
        }
    }

    fn export_clause_default(&mut self, node: Node<'t>) {
        let mut cursor = node.walk();
        for clause in node.named_children(&mut cursor) {
            if clause.kind() != "export_clause" {
                continue;
            }
            let mut inner = clause.walk();
            for spec in clause.named_children(&mut inner) {
                let alias = spec.child_by_field_name("alias").map(|a| self.text(a));
                if alias == Some("default")
                    && let Some(name) = spec.child_by_field_name("name")
                {
                    self.default_export = Some(self.text(name).to_string());
                }
            }
        }
    }

    /// `const f = () => {..}` / `const f = function () {..}` are nodes; any
    /// other declaration is searched for definitions.
    fn lexical(&mut self, node: Node<'t>, scope: &Scope) {
        let is_const = node.child(0).is_some_and(|c| c.kind() == "const");
        let mut cursor = node.walk();
        for declarator in node.named_children(&mut cursor) {
            let (Some(name), Some(value)) = (
                declarator.child_by_field_name("name"),
                declarator.child_by_field_name("value"),
            ) else {
                self.walk(declarator, scope);
                continue;
            };
            let value = super::unparenthesized(value);
            if is_const && name.kind() == "identifier" && is_function_value(value) {
                let name = self.text(name);
                // Line range from the declaration: where servers point.
                self.function_at(node, value, name, scope);
            } else {
                self.walk(declarator, scope);
            }
        }
    }

    fn function(&mut self, item: Node<'t>, name: &str, scope: &Scope) {
        self.function_at(item, item, name, scope);
    }

    /// A function node spanning `item`, whose code is `function`'s body.
    fn function_at(&mut self, item: Node<'t>, function: Node<'t>, name: &str, scope: &Scope) {
        self.boundaries.insert(function.id());
        let kind = match scope.owner {
            Some(_) => NodeKind::Method,
            None => NodeKind::Function,
        };
        let entry_kind = self.function_entry(name, kind, scope);
        let id = self.push(
            item,
            NodeSpec {
                name,
                kind,
                entry_kind,
            },
            scope,
            Body::Function(function),
        );
        if let Some(body) = function.child_by_field_name("body") {
            self.walk_nested(body, name, id, scope);
        }
    }

    /// Next.js route handlers among a file's exported functions.
    fn function_entry(&self, name: &str, kind: NodeKind, scope: &Scope) -> Option<EntryKind> {
        let exported_fn = kind == NodeKind::Function && scope.top_level() && scope.exported;
        let next_verb = self.next_route && NEXT_VERBS.contains(&name);
        (exported_fn && next_verb).then_some(EntryKind::Route)
    }

    /// Definitions inside the body of the node `id` named `name`.
    fn walk_nested(&mut self, body: Node<'t>, name: &str, id: String, scope: &Scope) {
        let inner = scope.nested(name, Some(id));
        if is_function_value(body) || body.kind() != "statement_block" {
            self.visit(body, &inner);
        } else {
            self.walk(body, &inner);
        }
    }

    /// An overload signature: a node of its own until the implementation
    /// comes, which then takes it over.
    fn signature(&mut self, item: Node<'t>, scope: &Scope) {
        let Some(name) = item.child_by_field_name("name") else {
            return;
        };
        let name = self.text(name);
        let kind = match scope.owner {
            Some(_) => NodeKind::Method,
            None => NodeKind::Function,
        };
        let id = self.qualified_id(name, scope);
        if self.signatures.contains_key(&id) {
            return; // A further overload: the first one already stands for them.
        }
        let entry_kind = self.function_entry(name, kind, scope);
        let id = self.push(
            item,
            NodeSpec {
                name,
                kind,
                entry_kind,
            },
            scope,
            Body::None,
        );
        self.signatures.insert(id, self.out.len() - 1);
    }

    fn class(&mut self, item: Node<'t>, scope: &Scope) {
        self.boundaries.insert(item.id());
        let name = match item.child_by_field_name("name") {
            Some(n) => self.text(n),
            None => "default",
        };
        let id = self.push(
            item,
            NodeSpec {
                name,
                kind: NodeKind::Class,
                entry_kind: None,
            },
            scope,
            Body::None,
        );
        let Some(body) = item.child_by_field_name("body") else {
            return;
        };
        let mut inner = scope.nested(name, None);
        inner.owner = Some(name.to_string());
        inner.owner_id = Some(id);
        let mut cursor = body.walk();
        for member in body.named_children(&mut cursor) {
            let member_name = member.child_by_field_name("name").map(|n| self.text(n));
            match (member.kind(), member_name) {
                ("method_definition", Some(m)) => self.function(member, m, &inner),
                ("method_signature", Some(_)) => self.signature(member, &inner),
                ("abstract_method_signature", Some(m)) => {
                    self.push(
                        member,
                        NodeSpec {
                            name: m,
                            kind: NodeKind::Method,
                            entry_kind: None,
                        },
                        &inner,
                        Body::None,
                    );
                }
                // `handle = () => {..}`: a method in all but syntax.
                ("public_field_definition", Some(m)) => {
                    match member
                        .child_by_field_name("value")
                        .map(super::unparenthesized)
                    {
                        Some(value) if is_function_value(value) => {
                            self.function_at(member, value, m, &inner)
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }

    fn interface(&mut self, item: Node<'t>, scope: &Scope) {
        self.boundaries.insert(item.id());
        let Some(name) = item.child_by_field_name("name") else {
            return;
        };
        let name = self.text(name);
        let id = self.push(
            item,
            NodeSpec {
                name,
                kind: NodeKind::Interface,
                entry_kind: None,
            },
            scope,
            Body::None,
        );
        let Some(body) = item.child_by_field_name("body") else {
            return;
        };
        let mut inner = scope.nested(name, None);
        inner.owner = Some(name.to_string());
        inner.owner_id = Some(id);
        let mut cursor = body.walk();
        for member in body.named_children(&mut cursor) {
            if member.kind() == "method_signature"
                && let Some(m) = member.child_by_field_name("name")
            {
                let m = self.text(m);
                self.push(
                    member,
                    NodeSpec {
                        name: m,
                        kind: NodeKind::Method,
                        entry_kind: None,
                    },
                    &inner,
                    Body::None,
                );
            }
        }
    }

    /// Express routes and test blocks become nodes; other calls are
    /// searched for definitions.
    fn call(&mut self, call: Node<'t>, scope: &Scope) {
        if let Some(super::ExpressRoute {
            verb,
            path,
            handlers,
        }) = express_route(self.source, call)
        {
            self.boundaries.insert(call.id());
            let name = format!("{} {path}", verb.to_uppercase());
            let id = self.push(
                call,
                NodeSpec {
                    name: &name,
                    kind: NodeKind::Function,
                    entry_kind: Some(EntryKind::Route),
                },
                scope,
                Body::Route(handlers.clone()),
            );
            let inner = scope.nested(&name, Some(id));
            for handler in handlers {
                match handler.child_by_field_name("body") {
                    Some(body) if is_function_value(handler) => self.visit(body, &inner),
                    _ => self.visit(handler, &inner),
                }
            }
            return;
        }
        if let Some((name, function)) = test_block(self.source, call) {
            self.boundaries.insert(call.id());
            let id = self.push(
                call,
                NodeSpec {
                    name: &name,
                    kind: NodeKind::Function,
                    entry_kind: Some(EntryKind::Test),
                },
                scope,
                Body::Function(function),
            );
            if let Some(body) = function.child_by_field_name("body") {
                self.walk_nested(body, &name, id, scope);
            }
            return;
        }
        self.walk(call, scope);
    }

    fn qualified_id(&self, name: &str, scope: &Scope) -> String {
        let mut qualified = scope.prefix.clone();
        qualified.push(name.to_string());
        format!("{}::{}", self.rel_path, qualified.join("."))
    }

    /// Records a symbol and returns its id. An implementation following its
    /// overload signatures takes over the signatures' node.
    fn push(&mut self, item: Node<'t>, spec: NodeSpec, scope: &Scope, body: Body<'t>) -> String {
        let line_range = (item.start_position().row + 1, item.end_position().row + 1);
        let mut id = self.qualified_id(spec.name, scope);
        let implements_signature = !matches!(body, Body::None);
        if implements_signature && let Some(i) = self.signatures.remove(&id) {
            let (symbol, old_body) = &mut self.out[i];
            symbol.node.line_range.1 = line_range.1;
            *old_body = body;
            return id;
        }
        // Collisions: the later one is disambiguated by its start line.
        if !self.used_ids.insert(id.clone()) {
            let base = format!("{id}@L{}", line_range.0);
            id = base.clone();
            for n in 2.. {
                if self.used_ids.insert(id.clone()) {
                    break;
                }
                id = format!("{base}.{n}");
            }
        }
        let entry_kind = spec.entry_kind;
        let symbol = DefinedSymbol {
            node: CodeNode {
                id: id.clone(),
                label: spec.name.to_string(),
                kind: spec.kind,
                language: Language::Typescript,
                file_path: self.rel_path.to_string(),
                parent_id: scope
                    .owner_id
                    .clone()
                    .or_else(|| scope.enclosing_fn.clone()),
                line_range,
                is_entry_point: entry_kind.is_some(),
                entry_kind,
                display_label: None,
                archetype: None,
                archetype_confidence: None,
                is_exported: None,
                is_default_export: None,
                is_async: None,
                directive: None,
                is_ambient: None,
                summary: None,
                signature: None,
                owner_label: None,
                overload_count: None,
                has_outgoing_traversable_edge: None,
            },
            name: spec.name.to_string(),
            owner: scope.owner.clone(),
            trait_name: None,
            module: Vec::new(),
            enclosing_fn: scope.enclosing_fn.clone(),
        };
        self.out.push((symbol, body));
        id
    }
}

/// Marks the `pages/api` default export as a route once the whole file is
/// known (`export default handler` may come after `handler`).
fn mark_pages_api_default(rel_path: &str, defs: &mut Definitions) {
    if !is_pages_api_file(rel_path) {
        return;
    }
    let Some(name) = defs.default_export.clone() else {
        return;
    };
    for (symbol, _) in &mut defs.definitions {
        let node = &mut symbol.node;
        if symbol.name == name
            && symbol.owner.is_none()
            && symbol.enclosing_fn.is_none()
            && node.kind == NodeKind::Function
            && node.entry_kind.is_none()
        {
            node.is_entry_point = true;
            node.entry_kind = Some(EntryKind::Route);
        }
    }
}
