//! Call sites: callee shape, evaluation (post-order) order per caller,
//! control-flow contexts, `await`, `new` and JSX render edges.

use super::classify::is_use_memo_callback;
use super::defs::Body;
use super::{is_function_value, string_value, text, unparenthesized};
use crate::analyzers::{CallSite, CalleeExpr, EntryTarget, Receiver, text as pos};
use crate::model::{EdgeKind, EntryKind, FlowContext};
use std::collections::HashSet;
use tree_sitter::Node;

pub(super) struct Collector<'a> {
    source: &'a str,
    boundaries: &'a HashSet<usize>,
    react_ns: &'a HashSet<String>,
    use_memo_names: &'a HashSet<String>,
    sites: Vec<CallSite>,
    entry_targets: Vec<EntryTarget>,
}

impl<'a> Collector<'a> {
    pub fn new(
        source: &'a str,
        boundaries: &'a HashSet<usize>,
        react_ns: &'a HashSet<String>,
        use_memo_names: &'a HashSet<String>,
    ) -> Self {
        Self {
            source,
            boundaries,
            react_ns,
            use_memo_names,
            sites: Vec::new(),
            entry_targets: Vec::new(),
        }
    }

    /// Records the call sites of `body`, attributed to `caller_id`.
    pub fn body(&mut self, caller_id: &str, body: &Body) {
        let mut walker = Walker {
            caller_id,
            order: 0,
            contexts: Vec::new(),
            collector: self,
        };
        match body {
            Body::None => {}
            Body::Function(function) => {
                if let Some(code) = function.child_by_field_name("body") {
                    walker.visit(code);
                }
            }
            Body::Module(root) => walker.children(*root),
            Body::Route(handlers) => {
                for &handler in handlers {
                    walker.handler(handler);
                }
            }
        }
    }

    pub fn finish(self) -> (Vec<CallSite>, Vec<EntryTarget>) {
        (self.sites, self.entry_targets)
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

    /// An Express handler argument: a reference is called; an inline
    /// function's body is the route's own code.
    fn handler(&mut self, handler: Node) {
        if is_function_value(handler) {
            if let Some(code) = handler.child_by_field_name("body") {
                self.visit(code);
            }
            return;
        }
        if let Some((callee, name)) = self.reference(handler) {
            self.record(callee, name, EdgeKind::Call, false, false);
        } else {
            self.visit(handler);
        }
    }

    fn children(&mut self, node: Node) {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            match governing_context(
                node,
                child,
                self.collector.source,
                self.collector.react_ns,
                self.collector.use_memo_names,
            ) {
                Some(context) => {
                    self.contexts.push(context);
                    self.visit(child);
                    self.contexts.pop();
                }
                None => self.visit(child),
            }
        }
    }

    fn visit(&mut self, node: Node) {
        // Nested definitions are nodes with their own call sites; types
        // never run.
        if self.collector.boundaries.contains(&node.id())
            || matches!(
                node.kind(),
                "class_declaration"
                    | "abstract_class_declaration"
                    | "class"
                    | "interface_declaration"
                    | "type_alias_declaration"
                    | "enum_declaration"
                    | "ambient_declaration"
                    | "type_annotation"
                    | "type_arguments"
                    | "import_statement"
            )
        {
            return;
        }
        // Children first: receivers, callees and arguments run before the call.
        self.children(node);
        match node.kind() {
            "call_expression" => self.call(node),
            "new_expression" => {
                let constructor = node.child_by_field_name("constructor");
                if let Some((callee, name)) = constructor.and_then(|c| self.reference(c)) {
                    self.record(callee, name, EdgeKind::Instantiate, is_awaited(node), false);
                }
            }
            "jsx_element" => {
                let name = node
                    .child_by_field_name("open_tag")
                    .and_then(|t| t.child_by_field_name("name"));
                self.jsx(node, name);
            }
            "jsx_self_closing_element" => self.jsx(node, node.child_by_field_name("name")),
            _ => {}
        }
    }

    fn call(&mut self, call: Node) {
        let Some(function) = call.child_by_field_name("function") else {
            return;
        };
        if let Some((name, literal)) = self.tauri_command(call, function) {
            self.record(
                CalleeExpr::Command { name },
                literal,
                EdgeKind::Call,
                is_awaited(call),
                false,
            );
            return;
        }
        let classified = match function.kind() {
            "identifier" => self.reference(function),
            "member_expression" => self.member(function),
            // `super()`, `import()`, `f()()`, `(a || b)()`: no named callee.
            _ => None,
        };
        if let Some((callee, name)) = classified {
            self.record(
                callee,
                name,
                EdgeKind::Call,
                is_awaited(call),
                is_optional_call(call),
            );
        }
    }

    /// `invoke("cmd", ..)` / `x.invoke("cmd", ..)`: the command and its literal.
    fn tauri_command<'t>(&self, call: Node<'t>, function: Node<'t>) -> Option<(String, Node<'t>)> {
        let name = match function.kind() {
            "identifier" => function,
            "member_expression" => function.child_by_field_name("property")?,
            _ => return None,
        };
        if self.text(name) != "invoke" {
            return None;
        }
        let literal = call.child_by_field_name("arguments")?.named_child(0)?;
        let command = string_value(self.collector.source, literal)?;
        (!command.is_empty()).then_some((command, literal))
    }

    /// `a.b()`: `this.b` is a method of the caller's class, `ns.b` a path
    /// from a named object, anything else a method of an unknown receiver.
    fn member<'t>(&self, member: Node<'t>) -> Option<(CalleeExpr, Node<'t>)> {
        let property = member.child_by_field_name("property")?;
        let object = unparenthesized(member.child_by_field_name("object")?);
        let name = self.text(property).to_string();
        let callee = match object.kind() {
            "this" => CalleeExpr::Method {
                receiver: Receiver::SelfValue,
                name,
            },
            "identifier" => CalleeExpr::Path {
                segments: vec![self.text(object).to_string(), name],
            },
            _ => CalleeExpr::Method {
                receiver: Receiver::Other,
                name,
            },
        };
        Some((callee, property))
    }

    /// A name or `object.name` that refers to a function, class or component.
    fn reference<'t>(&self, node: Node<'t>) -> Option<(CalleeExpr, Node<'t>)> {
        match node.kind() {
            "identifier" => Some((
                CalleeExpr::Plain {
                    name: self.text(node).to_string(),
                },
                node,
            )),
            "member_expression" => {
                let object = node.child_by_field_name("object")?;
                let property = node.child_by_field_name("property")?;
                (object.kind() == "identifier").then(|| {
                    (
                        CalleeExpr::Path {
                            segments: vec![
                                self.text(object).to_string(),
                                self.text(property).to_string(),
                            ],
                        },
                        property,
                    )
                })
            }
            _ => None,
        }
    }

    /// A JSX element: a render edge when its tag names a component
    /// (capitalized, or `<Foo.Bar>`); intrinsic elements are ignored.
    fn jsx(&mut self, element: Node, name: Option<Node>) {
        let Some(name) = name else { return };
        let (callee, name_node) = match name.kind() {
            "identifier"
                if self
                    .text(name)
                    .starts_with(|c: char| c.is_ascii_uppercase()) =>
            {
                match self.reference(name) {
                    Some(r) => r,
                    None => return,
                }
            }
            "member_expression" => match self.reference(name) {
                Some(r) => r,
                None => return,
            },
            _ => return,
        };
        self.record(callee, name_node, EdgeKind::Render, false, false);
        if renders_a_react_root(self.collector.source, element) {
            self.collector.entry_targets.push(EntryTarget {
                site_idx: self.collector.sites.len() - 1,
                kind: EntryKind::ReactRoot,
            });
        }
    }

    fn record(
        &mut self,
        callee: CalleeExpr,
        name_node: Node,
        edge_kind: EdgeKind,
        is_awaited: bool,
        optional: bool,
    ) {
        self.order += 1;
        let mut contexts = self.contexts.clone();
        if optional {
            contexts.push(FlowContext::Conditional);
        }
        self.collector.sites.push(CallSite {
            caller_id: self.caller_id.to_string(),
            callee,
            order: self.order,
            edge_kind,
            contexts,
            is_awaited,
            position: pos::pos_of(self.collector.source, name_node.start_byte()),
        });
    }
}

/// The context `parent` imposes on calls inside its `child`, if any. Only the
/// governed part gets it: an `if` condition or `switch` value stays
/// sequential, while branches and cases may not run.
fn governing_context(
    parent: Node,
    child: Node,
    source: &str,
    react_ns: &HashSet<String>,
    use_memo_names: &HashSet<String>,
) -> Option<FlowContext> {
    let is_field = |field: &str| parent.child_by_field_name(field) == Some(child);
    let operator = || {
        parent
            .child_by_field_name("operator")
            .map(|o| text(source, o))
    };
    match parent.kind() {
        // An `else if` is already inside the outer `else`.
        "if_statement" if parent.parent().is_some_and(|p| p.kind() == "else_clause") => None,
        "if_statement" | "ternary_expression"
            if is_field("consequence") || is_field("alternative") =>
        {
            Some(FlowContext::Conditional)
        }
        "switch_statement" if is_field("body") => Some(FlowContext::Conditional),
        "try_statement" if is_field("handler") => Some(FlowContext::Conditional),
        "binary_expression" if is_field("right") => {
            matches!(operator()?, "&&" | "||" | "??").then_some(FlowContext::Conditional)
        }
        "augmented_assignment_expression" if is_field("right") => {
            matches!(operator()?, "&&=" | "||=" | "??=").then_some(FlowContext::Conditional)
        }
        // `a?.b(x())`: the arguments run only when `a` is there.
        "call_expression" if is_field("arguments") && is_optional_call(parent) => {
            Some(FlowContext::Conditional)
        }
        "for_statement" if is_field("condition") || is_field("increment") || is_field("body") => {
            Some(FlowContext::Loop)
        }
        "for_in_statement" if is_field("body") => Some(FlowContext::Loop),
        "while_statement" | "do_statement" if is_field("condition") || is_field("body") => {
            Some(FlowContext::Loop)
        }
        // Anonymous functions: synchronous inside `useMemo`, loop per item for
        // array iteration methods, callback otherwise.
        _ if is_function_value(parent) && is_field("body") => {
            if is_use_memo_callback(parent, source, react_ns, use_memo_names) {
                None
            } else if is_iteration_callback(parent, source) {
                Some(FlowContext::Loop)
            } else {
                Some(FlowContext::Callback)
            }
        }
        // Object-literal methods.
        "method_definition" if is_field("body") => Some(FlowContext::Callback),
        _ => None,
    }
}

const ITERATION_METHODS: &[&str] = &[
    "map",
    "forEach",
    "filter",
    "reduce",
    "reduceRight",
    "some",
    "every",
    "find",
    "findIndex",
    "findLast",
    "flatMap",
];

/// Whether `function` is an argument of an array iteration method (`.map(x => ..)`).
fn is_iteration_callback(function: Node, source: &str) -> bool {
    let method = function
        .parent()
        .filter(|args| args.kind() == "arguments")
        .and_then(|args| args.parent())
        .filter(|call| call.kind() == "call_expression")
        .and_then(|call| call.child_by_field_name("function"))
        .filter(|f| f.kind() == "member_expression")
        .and_then(|f| f.child_by_field_name("property"));
    method.is_some_and(|m| ITERATION_METHODS.contains(&text(source, m)))
}

/// `f?.()` or `a?.f()`: the call happens only when the value is there.
fn is_optional_call(call: Node) -> bool {
    let has_chain = |node: Node| {
        let mut cursor = node.walk();
        node.children(&mut cursor)
            .any(|c| c.kind() == "optional_chain" || c.kind() == "?.")
    };
    has_chain(call)
        || call
            .child_by_field_name("function")
            .is_some_and(|f| f.kind() == "member_expression" && has_chain(f))
}

/// Whether `call` is awaited, looking through parentheses.
fn is_awaited(call: Node) -> bool {
    let mut parent = call.parent();
    while let Some(p) = parent.filter(|p| p.kind() == "parenthesized_expression") {
        parent = p.parent();
    }
    parent.is_some_and(|p| p.kind() == "await_expression")
}

/// Whether `element` is (or is nested in) the first argument of a React
/// root render: `createRoot(el).render(<X/>)`, `root.render(<X/>)`,
/// `ReactDOM.render(<X/>, el)`.
fn renders_a_react_root(source: &str, element: Node) -> bool {
    let mut node = element;
    while let Some(parent) = node.parent() {
        match parent.kind() {
            "jsx_element" | "jsx_expression" | "parenthesized_expression" => node = parent,
            "arguments" => {
                let is_first = parent.named_child(0) == Some(node);
                let call = parent.parent().filter(|c| c.kind() == "call_expression");
                return is_first && call.is_some_and(|c| is_root_render(source, c));
            }
            _ => return false,
        }
    }
    false
}

fn is_root_render(source: &str, call: Node) -> bool {
    let Some(function) = call
        .child_by_field_name("function")
        .filter(|f| f.kind() == "member_expression")
    else {
        return false;
    };
    let is_render = function
        .child_by_field_name("property")
        .is_some_and(|p| text(source, p) == "render");
    let Some(object) = function.child_by_field_name("object") else {
        return false;
    };
    let receiver = match object.kind() {
        // `createRoot(el).render(..)`, `ReactDOM.createRoot(el).render(..)`.
        "call_expression" => object
            .child_by_field_name("function")
            .is_some_and(|f| text(source, f).ends_with("createRoot")),
        "identifier" => {
            let name = text(source, object);
            name == "ReactDOM" || name.to_lowercase().contains("root")
        }
        _ => false,
    };
    is_render && receiver
}
