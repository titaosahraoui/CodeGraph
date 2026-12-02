//! Call sites: plain calls, numbered in evaluation (post-order) order per caller.

use crate::analyzers::{CallSite, CalleeExpr, text};
use crate::model::EdgeKind;
use tree_sitter::Node;

/// Call sites made by the function `fn_item`, attributed to `caller_id`.
pub(super) fn collect(caller_id: &str, source: &str, fn_item: Node, out: &mut Vec<CallSite>) {
    let Some(body) = fn_item.child_by_field_name("body") else {
        return;
    };
    let mut walker = Walker {
        caller_id,
        source,
        order: 0,
        out,
    };
    walker.visit(body);
}

struct Walker<'a> {
    caller_id: &'a str,
    source: &'a str,
    order: usize,
    out: &'a mut Vec<CallSite>,
}

impl Walker<'_> {
    fn visit(&mut self, node: Node) {
        match node.kind() {
            // Macros are ignored, token trees included.
            "macro_invocation" => return,
            // Nested named functions are not part of this caller.
            "function_item" => return,
            _ => {}
        }
        // Children first: arguments and the callee expression run before the call.
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            self.visit(child);
        }
        if node.kind() == "call_expression" {
            self.record_call(node);
        }
    }

    fn record_call(&mut self, call: Node) {
        let Some(function) = call.child_by_field_name("function") else {
            return;
        };
        if function.kind() != "identifier" {
            return;
        }
        self.order += 1;
        self.out.push(CallSite {
            caller_id: self.caller_id.to_string(),
            callee: CalleeExpr::Plain {
                name: self.source[function.byte_range()].to_string(),
            },
            order: self.order,
            edge_kind: EdgeKind::Call,
            contexts: Vec::new(),
            is_awaited: false,
            position: text::pos_of(self.source, function.start_byte()),
        });
    }
}
