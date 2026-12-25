//! Call sites: callee shape, evaluation order per caller, control-flow
//! contexts and `await`.

use super::{is_main_guard, text};
use crate::analyzers::{CallSite, CalleeExpr, Receiver, text as pos};
use crate::model::{EdgeKind, FlowContext};
use std::collections::HashSet;
use tree_sitter::Node;

fn startup_statement(source: &str, statement: Node) -> bool {
    match statement.kind() {
        "comment"
        | "import_statement"
        | "import_from_statement"
        | "future_import_statement"
        | "function_definition"
        | "class_definition"
        | "decorated_definition"
        | "type_alias_statement" => false,
        "expression_statement" => match statement.named_child(0) {
            Some(expr)
                if matches!(
                    expr.kind(),
                    "assignment" | "augmented_assignment" | "string" | "concatenated_string"
                ) =>
            {
                false
            }
            Some(expr) if expr.kind() == "call" => {
                !expr.child_by_field_name("function").is_some_and(|f| {
                    matches!(
                        text(source, f).rsplit('.').next(),
                        Some(
                            "include_router"
                                | "register_blueprint"
                                | "add_url_rule"
                                | "add_api_route"
                                | "mount"
                                | "add_route"
                        )
                    )
                })
            }
            _ => true,
        },
        _ => true,
    }
}

pub(super) struct Collector<'a> {
    source: &'a str,
    boundaries: &'a HashSet<usize>,
    sites: Vec<CallSite>,
}

impl<'a> Collector<'a> {
    pub fn new(source: &'a str, boundaries: &'a HashSet<usize>) -> Self {
        Self {
            source,
            boundaries,
            sites: Vec::new(),
        }
    }

    /// Records the calls of a function definition's body, attributed to `caller_id`.
    pub fn function(&mut self, caller_id: &str, function: Node) {
        if let Some(body) = function.child_by_field_name("body") {
            self.walker(caller_id).visit(body);
        }
    }

    /// Keep a separate evaluation order for the guard and for import time.
    pub fn module(&mut self, caller_id: &str, root: Node, main: bool) -> bool {
        let source = self.source;
        let mut walker = self.walker(caller_id);
        let mut executable = false;
        for statement in root.named_children(&mut root.walk()) {
            if is_main_guard(source, statement) {
                if main {
                    if let Some(body) = statement.child_by_field_name("consequence") {
                        walker.visit(body);
                    }
                } else if let Some(other) = statement.child_by_field_name("alternative") {
                    executable = true;
                    walker.visit(other);
                }
            } else if !main {
                executable |= startup_statement(source, statement);
                walker.visit_startup(statement);
            }
        }
        executable
    }

    pub fn finish(self) -> Vec<CallSite> {
        self.sites
    }

    fn walker<'c>(&'c mut self, caller_id: &'c str) -> Walker<'c, 'a> {
        Walker {
            caller_id,
            order: 0,
            contexts: Vec::new(),
            collector: self,
        }
    }
}

struct Walker<'c, 'a> {
    caller_id: &'c str,
    order: usize,
    /// Control-flow contexts enclosing the current node, outermost first.
    contexts: Vec<FlowContext>,
    collector: &'c mut Collector<'a>,
}

impl<'a> Walker<'_, 'a> {
    fn text(&self, node: Node) -> &'a str {
        text(self.collector.source, node)
    }

    fn visit_governed(&mut self, parent: Node, child: Node) {
        match governing_context(parent, child) {
            Some(context) => {
                self.contexts.push(context);
                self.visit(child);
                self.contexts.pop();
            }
            None => self.visit(child),
        }
    }

    // Executing a definition evaluates defaults and class bodies at import
    // time. Skip decorators and never descend into a function body here.
    fn visit_startup(&mut self, node: Node) {
        match node.kind() {
            "decorated_definition" => {
                if let Some(def) = node.child_by_field_name("definition") {
                    self.visit_startup(def);
                }
            }
            "class_definition" => {
                if let Some(body) = node.child_by_field_name("body") {
                    for child in body.named_children(&mut body.walk()) {
                        self.visit_startup(child);
                    }
                }
            }
            "function_definition" => {
                if let Some(params) = node.child_by_field_name("parameters") {
                    self.visit(params);
                }
            }
            _ => self.visit(node),
        }
    }

    fn visit(&mut self, node: Node) {
        // Nested definitions are nodes with their own call sites; decorators
        // run when the definition does, not as steps of this code; imports
        // and annotations are not calls.
        if self.collector.boundaries.contains(&node.id())
            || matches!(
                node.kind(),
                "decorator" | "import_statement" | "import_from_statement" | "type"
            )
        {
            return;
        }
        // Children first: receivers, callees and arguments run before the call.
        for child in evaluation_order(node) {
            self.visit_governed(node, child);
        }
        if node.kind() == "call" {
            self.call(node);
        }
    }

    fn call(&mut self, call: Node) {
        let Some(function) = call.child_by_field_name("function") else {
            return;
        };
        let classified = match function.kind() {
            "identifier" => Some((
                CalleeExpr::Plain {
                    name: self.text(function).to_string(),
                },
                function,
            )),
            "attribute" => self.attribute(function),
            // `f()()`, `handlers[0]()`, `(a or b)()`: no named callee.
            _ => None,
        };
        if let Some((callee, name_node)) = classified {
            let instantiate = looks_like_class(&callee);
            self.record(
                callee,
                name_node,
                if instantiate {
                    EdgeKind::Instantiate
                } else {
                    EdgeKind::Call
                },
                is_awaited(call),
            );
        }
    }

    /// `a.b.c(..)`: `self.c` / `cls.c` is a method of the caller's class,
    /// `a.b.c` a path from a named object, anything else a method of an
    /// unknown receiver.
    fn attribute<'t>(&self, attribute: Node<'t>) -> Option<(CalleeExpr, Node<'t>)> {
        let name_node = attribute.child_by_field_name("attribute")?;
        let name = self.text(name_node).to_string();
        let mut chain = vec![name.clone()];
        let mut object = attribute.child_by_field_name("object")?;
        while object.kind() == "attribute" {
            chain.push(
                self.text(object.child_by_field_name("attribute")?)
                    .to_string(),
            );
            object = object.child_by_field_name("object")?;
        }
        let callee = if object.kind() == "identifier" {
            let root = self.text(object);
            chain.push(root.to_string());
            chain.reverse();
            if matches!(root, "self" | "cls") {
                if chain.len() == 2 {
                    CalleeExpr::Method {
                        receiver: Receiver::SelfValue,
                        name,
                    }
                } else {
                    // `self.repo.save()`: an attribute of unknown type.
                    CalleeExpr::Method {
                        receiver: Receiver::Other,
                        name,
                    }
                }
            } else {
                CalleeExpr::Path { segments: chain }
            }
        } else {
            CalleeExpr::Method {
                receiver: Receiver::Other,
                name,
            }
        };
        Some((callee, name_node))
    }

    fn record(
        &mut self,
        callee: CalleeExpr,
        name_node: Node,
        edge_kind: EdgeKind,
        is_awaited: bool,
    ) {
        self.order += 1;
        self.collector.sites.push(CallSite {
            caller_id: self.caller_id.to_string(),
            callee,
            order: self.order,
            edge_kind,
            contexts: self.contexts.clone(),
            is_awaited,
            position: pos::pos_of(self.collector.source, name_node.start_byte()),
            detail: None,
        });
    }
}

/// `Name(..)` / `mod.Name(..)` with a capitalized name may construct a
/// class. Whether it does is for resolution to say: calls that resolve to
/// anything but a class (or its `__init__`) stay plain calls.
fn looks_like_class(callee: &CalleeExpr) -> bool {
    let name = match callee {
        CalleeExpr::Plain { name } => name,
        CalleeExpr::Path { segments } => match segments.last() {
            Some(name) => name,
            None => return false,
        },
        _ => return false,
    };
    name.trim_start_matches('_')
        .starts_with(|c: char| c.is_ascii_uppercase())
}

/// The named children of `node` in the order they run: a conditional
/// expression tests before it chooses; a comprehension loops before it
/// yields.
fn evaluation_order(node: Node) -> Vec<Node> {
    let mut cursor = node.walk();
    let mut children: Vec<Node> = node.named_children(&mut cursor).collect();
    match node.kind() {
        // `a if test else b`: [a, test, b].
        "conditional_expression" if children.len() == 3 => children.swap(0, 1),
        "list_comprehension"
        | "set_comprehension"
        | "dictionary_comprehension"
        | "generator_expression" => {
            if let Some(body) = node.child_by_field_name("body")
                && let Some(i) = children.iter().position(|c| *c == body)
            {
                let body = children.remove(i);
                children.push(body);
            }
        }
        _ => {}
    }
    children
}

/// The context `parent` imposes on calls inside its `child`, if any. Only
/// the governed part gets it: an `if` condition or `match` subject stays
/// sequential, while branches and cases may not run.
fn governing_context(parent: Node, child: Node) -> Option<FlowContext> {
    let is_field = |field: &str| parent.child_by_field_name(field) == Some(child);
    match parent.kind() {
        // An `elif` / `else` holds its own tests and bodies; it is
        // conditional as a whole.
        "if_statement" => (is_field("consequence")
            || matches!(child.kind(), "elif_clause" | "else_clause"))
        .then_some(FlowContext::Conditional),
        "conditional_expression" => {
            // [consequence, condition, alternative]
            let mut cursor = parent.walk();
            let position = parent.named_children(&mut cursor).position(|c| c == child);
            matches!(position, Some(0 | 2)).then_some(FlowContext::Conditional)
        }
        "boolean_operator" if is_field("right") => Some(FlowContext::Conditional),
        "try_statement"
            if matches!(
                child.kind(),
                "except_clause" | "except_group_clause" | "finally_clause"
            ) =>
        {
            Some(FlowContext::Conditional)
        }
        _ if child.kind() == "case_clause" => Some(FlowContext::Conditional),
        "for_statement" if is_field("body") => Some(FlowContext::Loop),
        "while_statement" if is_field("condition") || is_field("body") => Some(FlowContext::Loop),
        "list_comprehension"
        | "set_comprehension"
        | "dictionary_comprehension"
        | "generator_expression" => {
            // The first iterable runs once, before the loop.
            let first_clause = {
                let mut cursor = parent.walk();
                parent
                    .named_children(&mut cursor)
                    .find(|c| c.kind() == "for_in_clause")
            };
            (first_clause != Some(child)).then_some(FlowContext::Loop)
        }
        // Lambdas are part of their enclosing function, but run later, if at all.
        "lambda" if is_field("body") => Some(FlowContext::Callback),
        _ => None,
    }
}

/// Whether `call` is awaited, looking through parentheses.
fn is_awaited(call: Node) -> bool {
    let mut parent = call.parent();
    while let Some(p) = parent.filter(|p| p.kind() == "parenthesized_expression") {
        parent = p.parent();
    }
    parent.is_some_and(|p| p.kind() == "await")
}
