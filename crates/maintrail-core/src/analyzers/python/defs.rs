//! Definitions: functions, classes, methods and named nested functions,
//! the `<module>` node, and entry points (`__main__`, routes, tests).

use super::{facts, is_main_guard, text};
use crate::analyzers::DefinedSymbol;
use crate::model::{
    Accessor, CodeNode, EntryKind, Language, MethodBinding, NodeKind, OwnerLabel, PythonClass,
    PythonFacts, PythonRow,
};
use std::collections::{HashMap, HashSet};
use tree_sitter::Node;

pub(super) struct Definitions<'t> {
    /// Each symbol, in source order, with the function definition whose body
    /// holds its code (none for classes).
    pub definitions: Vec<(DefinedSymbol, Option<Node<'t>>)>,
    /// Definitions the call walk of an enclosing body does not enter.
    pub boundaries: HashSet<usize>,
    pub main: Option<DefinedSymbol>,
    pub init: DefinedSymbol,
}

pub(super) fn collect<'t>(rel_path: &str, source: &str, root: Node<'t>) -> Definitions<'t> {
    let mut collector = Collector {
        rel_path,
        source,
        out: Vec::new(),
        boundaries: HashSet::new(),
        used_ids: HashSet::new(),
        exports: facts::exports(source, root),
        properties: HashMap::new(),
        overloads: HashMap::new(),
    };
    let scope = Scope::default();
    collector.walk(root, &scope);
    let main = root
        .named_children(&mut root.walk())
        .find(|n| is_main_guard(source, *n))
        .map(|guard| collector.synthetic(guard, "<main>", "main block", Some(EntryKind::Main)));
    let init = collector.synthetic(root, "<module>", "module init", None);
    Definitions {
        main,
        init,
        definitions: collector.out,
        boundaries: collector.boundaries,
    }
}

#[derive(Clone, Default)]
struct Scope {
    prefix: Vec<String>,
    /// Owning class name, directly inside its body.
    owner: Option<String>,
    /// Node id of that class.
    owner_id: Option<String>,
    class_index: Option<usize>,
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
            class_index: None,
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
    exports: Option<HashSet<String>>,
    properties: HashMap<(String, String), usize>,
    overloads: HashMap<String, usize>,
}

impl<'s, 't> Collector<'s, 't> {
    fn text(&self, node: Node) -> &'s str {
        text(self.source, node)
    }

    fn synthetic(
        &mut self,
        item: Node<'t>,
        name: &str,
        label: &str,
        entry: Option<EntryKind>,
    ) -> DefinedSymbol {
        self.push(item, name, NodeKind::Module, entry, &Scope::default(), None);
        let (mut symbol, _) = self.out.pop().unwrap();
        let node = &mut symbol.node;
        node.display_label = Some(label.to_owned());
        node.is_exported = None;
        if item.kind() == "module" {
            node.line_range = (1, self.source.lines().count().max(1));
        } else {
            node.label = "__main__".to_owned();
            symbol.name = node.label.clone();
        }
        symbol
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
            "class_definition" => self.class(node, None, scope),
            "decorated_definition" => {
                let Some(definition) = node.child_by_field_name("definition") else {
                    return;
                };
                match definition.kind() {
                    "function_definition" => self.function(definition, Some(node), scope),
                    "class_definition" => self.class(definition, Some(node), scope),
                    _ => {}
                }
            }
            "assignment" | "type_alias_statement" => self.assignment(node, scope),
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
        let decorators = facts::decorators(self.source, decorated);
        let mut facts = facts::declaration(decorators);
        facts.is_generator = item.child_by_field_name("body").is_some_and(facts::yields);
        let mut parent = None;
        let mut segment = name.to_owned();
        if let Some(owner) = &scope.owner_id {
            facts.binding = Some(if facts.has("classmethod") {
                MethodBinding::Class
            } else if facts.has("staticmethod") {
                MethodBinding::Static
            } else {
                MethodBinding::Instance
            });
            if let Some((property, role)) = facts::accessor(name, &facts.decorators) {
                let key = (owner.clone(), property.to_owned());
                let index = if let Some(&i) = self.properties.get(&key) {
                    i
                } else {
                    let i = self.out.len();
                    self.push(item, property, NodeKind::Value, None, scope, None);
                    self.out[i].0.node.python.as_mut().unwrap().is_property = true;
                    self.properties.insert(key, i);
                    i
                };
                let prop = &mut self.out[index].0.node;
                prop.line_range.1 = item.end_position().row + 1;
                parent = Some(prop.id.clone());
                facts.accessor = Some(role);
                let suffix = match role {
                    Accessor::Get => "get",
                    Accessor::Set => "set",
                    Accessor::Delete => "delete",
                };
                segment = format!("{property} ({suffix})");
            }
        }
        let key = self.qualified_id(&segment, scope);
        let overloads = if facts.is_overload {
            *self.overloads.entry(key).or_default() += 1;
            None
        } else {
            self.overloads.remove(&key)
        };
        let id = self.push(item, &segment, kind, entry_kind, scope, Some(item));
        let symbol = &mut self.out.last_mut().unwrap().0;
        if let Some(parent) = parent {
            symbol.node.parent_id = Some(parent);
            symbol.node.display_label = Some(segment.clone());
            symbol.node.label = name.to_owned();
            symbol.name = name.to_owned();
        }
        symbol.node.is_async = Some(item.child(0).is_some_and(|c| c.kind() == "async"));
        symbol.node.overload_count = overloads;
        facts.non_public = name.starts_with('_');
        symbol.node.python = Some(facts);
        if let Some(body) = item.child_by_field_name("body") {
            let inner = scope.nested(&segment, Some(id));
            self.walk(body, &inner);
        }
    }

    fn class(&mut self, item: Node<'t>, decorated: Option<Node<'t>>, scope: &Scope) {
        self.boundaries.insert(item.id());
        let Some(name) = item.child_by_field_name("name") else {
            return;
        };
        let name = self.text(name);
        let id = self.push(item, name, NodeKind::Class, None, scope, None);
        let mut facts = facts::declaration(facts::decorators(self.source, decorated));
        facts.non_public = name.starts_with('_');
        facts.specialization = facts::specialization(self.source, item, &facts);
        facts.is_abstract |= facts.specialization == Some(PythonClass::Abc);
        self.out.last_mut().unwrap().0.node.python = Some(facts);
        let Some(body) = item.child_by_field_name("body") else {
            return;
        };
        let mut inner = scope.nested(name, None);
        inner.owner = Some(name.to_string());
        inner.owner_id = Some(id);
        inner.class_index = Some(self.out.len() - 1);
        self.walk(body, &inner);
    }

    fn assignment(&mut self, item: Node<'t>, scope: &Scope) {
        let alias = item.kind() == "type_alias_statement";
        let Some(left) = item
            .child_by_field_name("left")
            .or_else(|| item.named_child(0))
        else {
            return;
        };
        if !alias && left.kind() != "identifier" {
            return;
        }
        let name = self.text(left).split('[').next().unwrap().trim();
        let right = item.child_by_field_name("right");
        let mut value = right;
        while let Some(inner) = value.filter(|v| v.kind() == "parenthesized_expression") {
            value = inner.named_child(0);
        }
        if let Some(lambda) = value.filter(|n| n.kind() == "lambda") {
            self.boundaries.insert(lambda.id());
            self.push(item, name, NodeKind::Function, None, scope, Some(lambda));
            let node = &mut self.out.last_mut().unwrap().0.node;
            node.is_async = Some(false);
            node.python.as_mut().unwrap().is_generator = lambda
                .child_by_field_name("body")
                .is_some_and(facts::yields);
        } else if alias
            || item
                .child_by_field_name("type")
                .is_some_and(|n| self.text(n).rsplit('.').next() == Some("TypeAlias"))
        {
            self.push(item, name, NodeKind::TypeAlias, None, scope, None);
        } else if let Some(i) = scope.class_index {
            let class = &mut self.out[i].0.node;
            let facts = class.python.as_mut().unwrap();
            let member = facts.specialization == Some(PythonClass::Enum)
                && right.is_some()
                && !name.starts_with("__")
                && !(name.starts_with('_') && name.ends_with('_'));
            facts.rows.push(PythonRow {
                name: name.to_owned(),
                line: item.start_position().row + 1,
                id: member.then(|| format!("{}.{}", class.id, name)),
            });
        } else if scope.top_level() && name != "__all__" {
            self.push(item, name, NodeKind::Value, None, scope, None);
        }
        if let Some(nested) = right.filter(|n| n.kind() == "assignment") {
            self.assignment(nested, scope);
        }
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
                is_exported: self
                    .exports
                    .as_ref()
                    .filter(|_| scope.top_level())
                    .map(|names| names.contains(name)),
                is_default_export: None,
                is_async: None,
                directive: None,
                is_ambient: None,
                summary: None,
                deprecated: None,
                signature: None,
                owner_label: (!scope.top_level()).then(|| OwnerLabel {
                    label: scope.prefix.join("."),
                    kind: Some(if scope.owner.is_some() {
                        NodeKind::Class
                    } else {
                        NodeKind::Function
                    }),
                }),
                overload_count: None,
                hooks: Vec::new(),
                returns: None,
                events: Vec::new(),
                rust: None,
                owner_status: None,
                owner_candidates: Vec::new(),
                has_outgoing_traversable_edge: None,
                python: Some(PythonFacts {
                    non_public: name.starts_with('_'),
                    ..Default::default()
                }),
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
