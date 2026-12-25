//! Call sites: callee shape, evaluation (post-order) order per caller.

use crate::analyzers::{CallSite, CalleeExpr, Receiver, text};
use crate::model::{EdgeKind, FlowContext};
use tree_sitter::Node;

/// Call sites made by the function `fn_item`, attributed to `caller_id`.
pub(super) fn collect(caller_id: &str, source: &str, fn_item: Node, out: &mut Vec<CallSite>) {
    let Some(body) = fn_item
        .child_by_field_name("body")
        .or_else(|| fn_item.child_by_field_name("value"))
        .or_else(|| {
            fn_item
                .named_child(0)
                .filter(|_| fn_item.kind() == "async_block")
        })
    else {
        return;
    };
    let mut walker = Walker {
        caller_id,
        source,
        order: 0,
        contexts: Vec::new(),
        out,
    };
    walker.visit(body);
}

struct Walker<'a> {
    caller_id: &'a str,
    source: &'a str,
    order: usize,
    /// Control-flow contexts enclosing the current node, outermost first.
    contexts: Vec<FlowContext>,
    out: &'a mut Vec<CallSite>,
}

impl Walker<'_> {
    fn text(&self, node: Node) -> &str {
        text(self.source, node)
    }

    fn visit(&mut self, node: Node) {
        match node.kind() {
            // Macros are ignored, token trees included.
            "macro_invocation" | "const_item" | "static_item" => return,
            "closure_expression" | "async_block"
                if super::defs::block_name(node, self.source).is_some() =>
            {
                return;
            }
            // Nested items are separate symbols with their own call sites.
            "function_item" | "impl_item" | "trait_item" | "mod_item" => return,
            _ => {}
        }
        // Children first: receivers, callee expressions and arguments run
        // before the call itself.
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            match governing_context(node, child, self.source) {
                Some(context) => {
                    self.contexts.push(context);
                    self.visit(child);
                    self.contexts.pop();
                }
                None => self.visit(child),
            }
        }
        let classified = match node.kind() {
            "call_expression" => node
                .child_by_field_name("function")
                .and_then(|f| self.callee(f)),
            "struct_expression" => self.struct_literal(node),
            _ => None,
        };
        if let Some((callee, name_node)) = classified {
            self.record(callee, name_node, is_awaited(node));
        }
    }

    /// The callee of a call and the identifier that names it.
    fn callee<'t>(&self, function: Node<'t>) -> Option<(CalleeExpr, Node<'t>)> {
        match function.kind() {
            "identifier" => Some((
                CalleeExpr::Plain {
                    name: self.text(function).to_string(),
                },
                function,
            )),
            "scoped_identifier" => {
                let name = function.child_by_field_name("name")?;
                Some((
                    CalleeExpr::Path {
                        segments: self.segments(function),
                    },
                    name,
                ))
            }
            "field_expression" => {
                let field = function.child_by_field_name("field")?;
                let receiver = match function.child_by_field_name("value") {
                    Some(v) if v.kind() == "self" => Receiver::SelfValue,
                    _ => Receiver::Other,
                };
                Some((
                    CalleeExpr::Method {
                        receiver,
                        name: self.text(field).to_string(),
                    },
                    field,
                ))
            }
            // `g::<T>()`, `Vec::<u8>::new()`: the turbofish is irrelevant.
            "generic_function" => self.callee(function.child_by_field_name("function")?),
            // Calling a closure, an index expression, …: no named callee.
            _ => None,
        }
    }

    /// `Foo { .. }` / `m::Bar { .. }` → the struct's bare name.
    fn struct_literal<'t>(&self, node: Node<'t>) -> Option<(CalleeExpr, Node<'t>)> {
        let mut name = node.child_by_field_name("name")?;
        loop {
            name = match name.kind() {
                "scoped_type_identifier" => name.child_by_field_name("name")?,
                "generic_type" | "generic_type_with_turbofish" => {
                    name.child_by_field_name("type")?
                }
                _ => break,
            };
        }
        Some((
            CalleeExpr::StructLiteral {
                type_name: self.text(name).to_string(),
            },
            name,
        ))
    }

    /// Path segments, generic arguments stripped: `crate::db::save` →
    /// `["crate", "db", "save"]`, `Vec::<u8>::new` → `["Vec", "new"]`.
    fn segments(&self, path: Node) -> Vec<String> {
        match path.kind() {
            "scoped_identifier" => {
                let mut out = path
                    .child_by_field_name("path")
                    .map(|p| self.segments(p))
                    .unwrap_or_default();
                if let Some(name) = path.child_by_field_name("name") {
                    out.push(self.text(name).to_string());
                }
                out
            }
            "generic_type" => path
                .child_by_field_name("type")
                .map(|t| self.segments(t))
                .unwrap_or_default(),
            _ => vec![self.text(path).to_string()],
        }
    }

    fn record(&mut self, callee: CalleeExpr, name_node: Node, is_awaited: bool) {
        let edge_kind = match &callee {
            CalleeExpr::StructLiteral { .. } => EdgeKind::Instantiate,
            // `Path::new` style construction (only when the last segment is `new`).
            CalleeExpr::Path { segments } if segments.last().is_some_and(|s| s == "new") => {
                EdgeKind::Instantiate
            }
            _ => EdgeKind::Call,
        };
        self.order += 1;
        self.out.push(CallSite {
            caller_id: self.caller_id.to_string(),
            callee,
            order: self.order,
            edge_kind,
            contexts: self.contexts.clone(),
            is_awaited,
            position: text::pos_of(self.source, name_node.start_byte()),
            detail: None,
        });
    }
}

/// The context `parent` imposes on calls inside its `child`, if any. Only the
/// governed part gets it: an `if` condition or `match` scrutinee stays
/// sequential, while branches and arms may not run.
fn governing_context(parent: Node, child: Node, source: &str) -> Option<FlowContext> {
    let is_field = |field: &str| parent.child_by_field_name(field) == Some(child);
    match parent.kind() {
        // An `else if` is already inside the outer `else`: its branches are
        // the same level of choice, not a deeper one.
        "if_expression" if is_else_if(parent) => None,
        "if_expression" if is_field("consequence") || is_field("alternative") => {
            Some(FlowContext::Conditional)
        }
        // `let PAT = v else { .. }`: the else block runs only on a mismatch.
        "let_declaration" if is_field("alternative") => Some(FlowContext::Conditional),
        "match_expression" if is_field("body") => Some(FlowContext::Conditional),
        "for_expression" if is_field("body") => Some(FlowContext::Loop),
        "while_expression" if is_field("condition") || is_field("body") => Some(FlowContext::Loop),
        "loop_expression" if is_field("body") => Some(FlowContext::Loop),
        "closure_expression" if is_field("body") => Some(if is_iterator_callback(parent, source) {
            FlowContext::Loop
        } else {
            FlowContext::Callback
        }),
        // May never run (or run later, elsewhere).
        "async_block" => Some(FlowContext::Callback),
        "binary_expression" if is_field("right") => {
            let operator = parent.child_by_field_name("operator")?;
            matches!(text(source, operator), "&&" | "||").then_some(FlowContext::Conditional)
        }
        _ => None,
    }
}

/// Iterator adaptors and consumers whose closure argument runs once per item.
const ITERATOR_METHODS: &[&str] = &[
    "map",
    "for_each",
    "filter",
    "filter_map",
    "flat_map",
    "fold",
    "any",
    "all",
    "find",
    "inspect",
    "take_while",
    "skip_while",
    "retain",
    "sort_by",
    "sort_by_key",
    "for_each_concurrent",
    "then",
    "and_then",
];

/// Whether `closure` is an argument of a call to an iterator method (`.map(|x| ..)`).
fn is_iterator_callback(closure: Node, source: &str) -> bool {
    let call = closure
        .parent()
        .filter(|args| args.kind() == "arguments")
        .and_then(|args| args.parent())
        .filter(|call| call.kind() == "call_expression");
    let mut function = call.and_then(|call| call.child_by_field_name("function"));
    // `.map::<T, _>(..)`: look through the turbofish.
    if let Some(generic) = function.filter(|f| f.kind() == "generic_function") {
        function = generic.child_by_field_name("function");
    }
    let method = function
        .filter(|f| f.kind() == "field_expression")
        .and_then(|f| f.child_by_field_name("field"));
    method.is_some_and(|m| ITERATOR_METHODS.contains(&text(source, m)))
}

/// Whether `call` is awaited: `call.await`, `call?.await`, `(call).await`,
/// looking through `?` and parentheses.
fn is_awaited(call: Node) -> bool {
    let mut parent = call.parent();
    while let Some(p) =
        parent.filter(|p| matches!(p.kind(), "try_expression" | "parenthesized_expression"))
    {
        parent = p.parent();
    }
    parent.is_some_and(|p| p.kind() == "await_expression")
}

/// An `if` that is the body of an `else` clause.
fn is_else_if(if_expr: Node) -> bool {
    if_expr.parent().is_some_and(|p| p.kind() == "else_clause")
}

fn text<'s>(source: &'s str, node: Node) -> &'s str {
    &source[node.byte_range()]
}
