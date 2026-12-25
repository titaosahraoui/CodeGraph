//! Definitions: functions, classes, methods and named nested functions,
//! the `<module>` node, and entry points (`__main__`, routes, tests).

use super::{is_main_guard, text};
use crate::analyzers::DefinedSymbol;
use crate::model::{CodeNode, EntryKind, Language, NodeKind};
use std::collections::HashSet;
use tree_sitter::Node;

pub(super) struct Definitions<'t> {
    /// Each symbol, in source order, with the function definition whose body
    /// holds its code (none for classes).
    pub definitions: Vec<(DefinedSymbol, Option<Node<'t>>)>,
    /// Definitions the call walk of an enclosing body does not enter.
    pub boundaries: HashSet<usize>,
}

pub(super) fn collect<'t>(rel_path: &str, source: &str, root: Node<'t>) -> Definitions<'t> {
    let mut collector = Collector {
        rel_path,
        source,
        out: Vec::new(),
        boundaries: HashSet::new(),
        used_ids: HashSet::new(),
    };
    collector.walk(root, &Scope::default());
    Definitions {
        definitions: collector.out,
        boundaries: collector.boundaries,
    }
}

/// The synthetic `relpath::<module>` node for a file's top-level code; a
/// main entry point when the file has an `if __name__ == "__main__":` block.
pub(super) fn module_node(rel_path: &str, source: &str, root: Node) -> DefinedSymbol {
    let has_main = {
        let mut cursor = root.walk();
        root.named_children(&mut cursor)
            .any(|c| is_main_guard(source, c))
    };
    let entry_kind = has_main.then_some(EntryKind::Main);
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
            language: Language::Python,
            file_path: rel_path.to_string(),
            parent_id: None,
            line_range: (1, last_line),
            is_entry_point: has_main,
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
            deprecated: None,
            signature: None,
            owner_label: None,
            overload_count: None,
            hooks: Vec::new(),
            returns: None,
            events: Vec::new(),
            rust: None,
            owner_status: None,
            owner_candidates: Vec::new(),
            has_outgoing_traversable_edge: None,
        },
        name: "<module>".to_string(),
        owner: None,
        trait_name: None,
        module: Vec::new(),
        enclosing_fn: None,
    }
}

#[derive(Clone, Default)]
struct Scope {
    prefix: Vec<String>,
    /// Owning class name, directly inside its body.
    owner: Option<String>,
    /// Node id of that class.
    owner_id: Option<String>,
    enclosing_fn: Option<String>,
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
        }
    }

    fn top_level(&self) -> bool {
        self.prefix.is_empty()
    }
}

struct Collector<'s, 't> {
    rel_path: &'s str,
    source: &'s str,
    out: Vec<(DefinedSymbol, Option<Node<'t>>)>,
    boundaries: HashSet<usize>,
    used_ids: HashSet<String>,
}

impl<'s, 't> Collector<'s, 't> {
    fn text(&self, node: Node) -> &'s str {
        text(self.source, node)
    }

    fn walk(&mut self, node: Node<'t>, scope: &Scope) {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            self.visit(child, scope);
        }
    }

    fn visit(&mut self, node: Node<'t>, scope: &Scope) {
        match node.kind() {
            "function_definition" => self.function(node, None, scope),
            "class_definition" => self.class(node, scope),
            "decorated_definition" => {
                let Some(definition) = node.child_by_field_name("definition") else {
                    return;
                };
                match definition.kind() {
                    "function_definition" => self.function(definition, Some(node), scope),
                    "class_definition" => self.class(definition, scope),
                    _ => {}
                }
            }
            // Definitions inside `if`, `try`, `with`, …
            _ => self.walk(node, scope),
        }
    }

    fn function(&mut self, item: Node<'t>, decorated: Option<Node<'t>>, scope: &Scope) {
        self.boundaries.insert(item.id());
        if let Some(decorated) = decorated {
            self.boundaries.insert(decorated.id());
        }
        let Some(name) = item.child_by_field_name("name") else {
            return;
        };
        let name = self.text(name);
        let kind = match scope.owner {
            Some(_) => NodeKind::Method,
            None => NodeKind::Function,
        };
        let entry_kind = self.entry_kind(name, decorated, kind, scope);
        let id = self.push(item, name, kind, entry_kind, scope, Some(item));
        if let Some(body) = item.child_by_field_name("body") {
            let inner = scope.nested(name, Some(id));
            self.walk(body, &inner);
        }
    }

    fn class(&mut self, item: Node<'t>, scope: &Scope) {
        self.boundaries.insert(item.id());
        let Some(name) = item.child_by_field_name("name") else {
            return;
        };
        let name = self.text(name);
        let id = self.push(item, name, NodeKind::Class, None, scope, None);
        let Some(body) = item.child_by_field_name("body") else {
            return;
        };
        let mut inner = scope.nested(name, None);
        inner.owner = Some(name.to_string());
        inner.owner_id = Some(id);
        self.walk(body, &inner);
    }

    /// Route handlers (by decorator) and tests (by name).
    fn entry_kind(
        &self,
        name: &str,
        decorated: Option<Node<'t>>,
        kind: NodeKind,
        scope: &Scope,
    ) -> Option<EntryKind> {
        if scope.enclosing_fn.is_some() {
            return None;
        }
        if let Some(decorated) = decorated
            && self.has_route_decorator(decorated)
        {
            return Some(EntryKind::Route);
        }
        let is_test = match kind {
            NodeKind::Method => {
                name.starts_with("test") && scope.owner.as_deref().is_some_and(is_test_class)
            }
            _ => scope.top_level() && name.starts_with("test_"),
        };
        is_test.then_some(EntryKind::Test)
    }

    /// `@app.get("/x")`, `@router.post(..)`, `@app.route(..)`, `@bp.route(..)`.
    fn has_route_decorator(&self, decorated: Node) -> bool {
        let mut cursor = decorated.walk();
        decorated
            .named_children(&mut cursor)
            .filter(|d| d.kind() == "decorator")
            .filter_map(|d| d.named_child(0))
            .filter(|call| call.kind() == "call")
            .filter_map(|call| call.child_by_field_name("function"))
            .any(|function| self.is_route_registration(function))
    }

    fn is_route_registration(&self, function: Node) -> bool {
        if function.kind() != "attribute" {
            return false;
        }
        let (Some(object), Some(method)) = (
            function.child_by_field_name("object"),
            function.child_by_field_name("attribute"),
        ) else {
            return false;
        };
        let method = self.text(method);
        if !ROUTE_METHODS.contains(&method) {
            return false;
        }
        // `@api.router.get`: the last name before the verb.
        let receiver = match object.kind() {
            "identifier" => self.text(object),
            "attribute" => match object.child_by_field_name("attribute") {
                Some(name) => self.text(name),
                None => return false,
            },
            _ => return false,
        };
        // `route` is Flask's; the verbs are shared with caches and clients,
        // so those need a receiver that is plausibly an app or router.
        method == "route" || is_router_name(receiver)
    }

    fn qualified_id(&self, name: &str, scope: &Scope) -> String {
        let mut qualified = scope.prefix.clone();
        qualified.push(name.to_string());
        format!("{}::{}", self.rel_path, qualified.join("."))
    }

    /// Records a symbol and returns its id. A name used before in the same
    /// scope is told apart by its start line.
    fn push(
        &mut self,
        item: Node<'t>,
        name: &str,
        kind: NodeKind,
        entry_kind: Option<EntryKind>,
        scope: &Scope,
        function: Option<Node<'t>>,
    ) -> String {
        let line_range = (item.start_position().row + 1, item.end_position().row + 1);
        let mut id = self.qualified_id(name, scope);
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
        let symbol = DefinedSymbol {
            node: CodeNode {
                id: id.clone(),
                label: name.to_string(),
                kind,
                language: Language::Python,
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
                deprecated: None,
                signature: None,
                owner_label: None,
                overload_count: None,
                hooks: Vec::new(),
                returns: None,
                events: Vec::new(),
                rust: None,
                owner_status: None,
                owner_candidates: Vec::new(),
                has_outgoing_traversable_edge: None,
            },
            name: name.to_string(),
            owner: scope.owner.clone(),
            trait_name: None,
            module: Vec::new(),
            enclosing_fn: scope.enclosing_fn.clone(),
        };
        self.out.push((symbol, function));
        id
    }
}

const ROUTE_METHODS: &[&str] = &["get", "post", "put", "delete", "patch", "route"];

fn is_test_class(name: &str) -> bool {
    name.starts_with("Test")
}

/// `app`, `router`, `bp`, `api`, `blueprint`, `my_router`, `users_bp`, …
fn is_router_name(name: &str) -> bool {
    let name = name.to_lowercase();
    ["app", "router", "bp", "api", "blueprint"]
        .iter()
        .any(|n| name == *n || name.ends_with(&format!("_{n}")))
}
