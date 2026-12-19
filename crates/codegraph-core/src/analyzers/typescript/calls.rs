//! Call sites: callee shape, evaluation (post-order) order per caller,
//! control-flow contexts, `await`, `new` and JSX render edges.

use super::classify::{
    ImportInfo, collect_state_setters, is_jsx_event_prop, is_jsx_render_prop, is_use_memo_callback,
};
use super::defs::{Body, PendingSite, ref_expr};
use super::{
    express_route, is_express_receiver_name, is_function_value, string_value, text,
    unparenthesized, unwrap_expr,
};
use crate::analyzers::{CallSite, CalleeExpr, EntryTarget, Receiver, text as pos};
use crate::model::{EdgeKind, EntryKind, FlowContext};
use std::collections::{HashMap, HashSet};
use tree_sitter::Node;

pub(super) struct Collector<'a> {
    source: &'a str,
    boundaries: &'a HashSet<usize>,
    imports: &'a ImportInfo,
    router_nodes: &'a HashMap<String, String>,
    sites: Vec<CallSite>,
    entry_targets: Vec<EntryTarget>,
    next_order: HashMap<String, usize>,
    setters_by_caller: HashMap<String, HashSet<String>>,
}

impl<'a> Collector<'a> {
    pub fn new(
        source: &'a str,
        boundaries: &'a HashSet<usize>,
        imports: &'a ImportInfo,
        router_nodes: &'a HashMap<String, String>,
    ) -> Self {
        Self {
            source,
            boundaries,
            imports,
            router_nodes,
            sites: Vec::new(),
            entry_targets: Vec::new(),
            next_order: HashMap::new(),
            setters_by_caller: HashMap::new(),
        }
    }

    fn push_site(
        &mut self,
        caller_id: &str,
        callee: CalleeExpr,
        edge_kind: EdgeKind,
        contexts: Vec<FlowContext>,
        is_awaited: bool,
        position: crate::analyzers::SourcePos,
        detail: Option<String>,
    ) {
        let entry = self.next_order.entry(caller_id.to_string()).or_insert(0);
        *entry += 1;
        let order = *entry;
        let (contexts, is_awaited) = if matches!(edge_kind, EdgeKind::Wire | EdgeKind::TypeRef) {
            (Vec::new(), false)
        } else {
            (contexts, is_awaited)
        };
        self.sites.push(CallSite {
            caller_id: caller_id.to_string(),
            callee,
            order,
            edge_kind,
            contexts,
            is_awaited,
            position,
            detail,
        });
    }

    /// Appends syntactic sites emitted directly from `defs.rs`, assigning
    /// strictly unique 1-based orders per `caller_id`.
    pub fn extend_pending(&mut self, pending: Vec<PendingSite>) {
        for site in pending {
            self.push_site(
                &site.caller_id,
                site.callee,
                site.edge_kind,
                Vec::new(),
                false,
                site.position,
                site.detail,
            );
        }
    }

    /// Records the call sites of `body`, attributed to `caller_id`, inheriting
    /// `useState` setter exclusions from `enclosing_fn` when nested.
    pub fn body(&mut self, caller_id: &str, enclosing_fn: Option<&str>, body: &Body) {
        let mut state_setters = enclosing_fn
            .and_then(|p| self.setters_by_caller.get(p))
            .cloned()
            .unwrap_or_default();
        let own_setters = match body {
            Body::Function(function) => function
                .child_by_field_name("body")
                .map(|code| collect_state_setters(self.source, self.imports, code))
                .unwrap_or_default(),
            Body::Module(root) => collect_state_setters(self.source, self.imports, *root),
            Body::None | Body::Route { .. } => HashSet::new(),
        };
        state_setters.extend(own_setters);
        if !state_setters.is_empty() {
            self.setters_by_caller
                .insert(caller_id.to_string(), state_setters.clone());
        }
        let mut walker = Walker {
            caller_id,
            contexts: Vec::new(),
            state_setters,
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
            Body::Route { verb, handlers } => {
                let detail = if verb == "use" { "mount" } else { verb.as_str() };
                for &handler in handlers {
                    walker.handler(handler, detail);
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
    /// Control-flow contexts enclosing the current node, outermost first.
    contexts: Vec<FlowContext>,
    state_setters: HashSet<String>,
    collector: &'c mut Collector<'a>,
}

impl<'a> Walker<'_, 'a> {
    fn text(&self, node: Node) -> &'a str {
        text(self.collector.source, node)
    }

    /// An Express handler argument: a reference is wired; an inline
    /// function's body is the route's own code.
    fn handler(&mut self, handler: Node, detail: &str) {
        let unwrapped = unwrap_expr(handler);
        if is_function_value(unwrapped) {
            if let Some(code) = unwrapped.child_by_field_name("body") {
                self.visit(code);
            }
            return;
        }
        if let Some((callee, name)) = self.reference(unwrapped) {
            self.record_wire(callee, name, detail);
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
                &self.collector.imports.react_ns,
                &self.collector.imports.use_memo_names,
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
        self.wire_call_args(call, function);
    }

    /// Extracts `wire` edges from recognized deferred/registration callbacks,
    /// `useEffect(fnRef)`, `useContext(Ctx)`, and pathless Express `.use(mw)`.
    fn wire_call_args(&mut self, call: Node, function: Node) {
        let Some(args_node) = call.child_by_field_name("arguments") else {
            return;
        };
        let mut cursor = args_node.walk();
        let args: Vec<Node> = args_node
            .named_children(&mut cursor)
            .filter(|a| a.kind() != "comment")
            .collect();
        if args.is_empty() {
            return;
        }
        // React `useEffect(fnRef)` / `useLayoutEffect(fnRef)` / `useContext(Ctx)`.
        if let Some((hook, _)) = self.collector.imports.match_react_call(
            self.collector.source,
            call,
            &["useEffect", "useLayoutEffect", "useContext"],
        ) {
            let first = unwrap_expr(args[0]);
            if let Some((callee, pos_node)) = self.reference(first) {
                self.record_wire(callee, pos_node, &hook);
            }
            return;
        }
        if function.kind() != "member_expression" {
            return;
        }
        let Some(prop_node) = function.child_by_field_name("property") else {
            return;
        };
        let prop = self.text(prop_node);
        match prop {
            "then" | "catch" | "finally" => {
                let limit = if prop == "then" { 2 } else { 1 };
                for &arg in args.iter().take(limit) {
                    let unwrapped = unwrap_expr(arg);
                    if let Some((callee, pos_node)) = self.reference(unwrapped) {
                        self.record_wire(callee, pos_node, prop);
                    }
                }
            }
            "on" | "once" | "addEventListener" => {
                if let Some(&handler) = args.get(1) {
                    let unwrapped = unwrap_expr(handler);
                    if let Some((callee, pos_node)) = self.reference(unwrapped) {
                        self.record_wire(callee, pos_node, prop);
                    }
                }
            }
            "use"
                if express_route(self.collector.source, call).is_none()
                    && let Some(obj) = function.child_by_field_name("object")
                    && obj.kind() == "identifier"
                    && (self.collector.router_nodes.contains_key(self.text(obj))
                        || is_express_receiver_name(self.text(obj))) =>
            {
                let obj_name = self.text(obj);
                let router_id = self.collector.router_nodes.get(obj_name).map(String::as_str);
                for &arg in &args {
                    let unwrapped = unwrap_expr(arg);
                    if let Some((callee, pos_node)) = self.reference(unwrapped) {
                        let caller = router_id.unwrap_or(self.caller_id);
                        self.record_wire_for(caller, callee, pos_node, "use");
                    }
                }
            }
            _ => {}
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

    /// A name, `object.name`, or `this.name` that refers to a symbol.
    fn reference<'t>(&self, node: Node<'t>) -> Option<(CalleeExpr, Node<'t>)> {
        ref_expr(self.collector.source, node)
    }

    /// A JSX element: emits `wire` edges for event/render prop references on
    /// both intrinsic and component tags, and a `render` edge for component tags.
    fn jsx(&mut self, element: Node, name: Option<Node>) {
        let attr_host = if element.kind() == "jsx_element" {
            element.child_by_field_name("open_tag")
        } else {
            Some(element)
        };
        if let Some(host) = attr_host {
            let mut cursor = host.walk();
            for attr in host.named_children(&mut cursor) {
                if attr.kind() != "jsx_attribute" {
                    continue;
                }
                let (Some(prop_node), Some(val_node)) = (attr.named_child(0), attr.named_child(1))
                else {
                    continue;
                };
                let prop = self.text(prop_node);
                if !(is_jsx_event_prop(prop) || is_jsx_render_prop(prop)) {
                    continue;
                }
                if val_node.kind() != "jsx_expression" {
                    continue;
                }
                let Some(expr) = val_node.named_child(0).map(unwrap_expr) else {
                    continue;
                };
                if let Some((callee, pos_node)) = self.reference(expr) {
                    self.record_wire(callee, pos_node, prop);
                }
            }
        }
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

    fn record_wire(&mut self, callee: CalleeExpr, name_node: Node, detail: &str) {
        self.record_wire_for(self.caller_id, callee, name_node, detail);
    }

    fn record_wire_for(
        &mut self,
        caller_id: &str,
        callee: CalleeExpr,
        name_node: Node,
        detail: &str,
    ) {
        if let CalleeExpr::Plain { ref name } = callee
            && self.state_setters.contains(name)
        {
            return;
        }
        self.collector.push_site(
            caller_id,
            callee,
            EdgeKind::Wire,
            Vec::new(),
            false,
            pos::pos_of(self.collector.source, name_node.start_byte()),
            Some(detail.to_string()),
        );
    }

    fn record(
        &mut self,
        callee: CalleeExpr,
        name_node: Node,
        edge_kind: EdgeKind,
        is_awaited: bool,
        optional: bool,
    ) {
        let mut contexts = self.contexts.clone();
        if optional {
            contexts.push(FlowContext::Conditional);
        }
        self.collector.push_site(
            self.caller_id,
            callee,
            edge_kind,
            contexts,
            is_awaited,
            pos::pos_of(self.collector.source, name_node.start_byte()),
            None,
        );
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
