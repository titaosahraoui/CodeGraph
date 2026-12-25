//! Call sites: callee shape, evaluation (post-order) order per caller,
//! explicit one-step receiver types, and calls inside listed library macros.

use crate::analyzers::{CallSite, CalleeExpr, Receiver, text};
use crate::model::{EdgeKind, FlowContext};
use std::collections::{HashMap, HashSet};
use tree_sitter::Node;

/// Call sites made by the item `fn_item`, attributed to `caller_id`.
pub(super) fn collect(
    caller_id: &str,
    source: &str,
    fn_item: Node,
    local_macros: &HashSet<&str>,
    out: &mut Vec<CallSite>,
) {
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
    let mut bindings = vec![HashMap::new()];
    bind_parameters(fn_item, source, bindings.last_mut().unwrap());
    let mut walker = Walker {
        caller_id,
        orig_source: source,
        cur_source: source,
        span: None,
        order: 0,
        contexts: Vec::new(),
        bindings,
        local_macros,
        out,
    };
    walker.visit(body);
}

#[derive(Clone)]
struct TypeHint {
    path: Vec<String>,
    only_if_struct: bool,
}

/// Maps byte offsets in a synthetic snippet parsed from a library macro's
/// token tree back into `orig_source`.
#[derive(Clone, Copy)]
struct MacroSpan {
    orig_inner_start: usize,
    syn_prefix_len: usize,
    inner_len: usize,
    fallback_orig_byte: usize,
}

struct Walker<'a> {
    caller_id: &'a str,
    orig_source: &'a str,
    cur_source: &'a str,
    span: Option<MacroSpan>,
    order: usize,
    /// Control-flow contexts enclosing the current node, outermost first.
    contexts: Vec<FlowContext>,
    /// Lexical scopes mapping variable names to explicit one-step receiver types.
    /// `None` marks a shadowed or reassigned variable whose inference was cancelled.
    bindings: Vec<HashMap<String, Option<TypeHint>>>,
    local_macros: &'a HashSet<&'a str>,
    out: &'a mut Vec<CallSite>,
}

impl Walker<'_> {
    fn text<'s>(&'s self, node: Node) -> &'s str {
        &self.cur_source[node.byte_range()]
    }

    fn orig_byte(&self, cur_byte: usize) -> usize {
        match self.span {
            None => cur_byte,
            Some(span) => {
                if cur_byte >= span.syn_prefix_len
                    && cur_byte <= span.syn_prefix_len + span.inner_len
                {
                    span.orig_inner_start + (cur_byte - span.syn_prefix_len)
                } else {
                    span.fallback_orig_byte
                }
            }
        }
    }

    fn lookup_binding(&self, name: &str) -> Option<&TypeHint> {
        for scope in self.bindings.iter().rev() {
            if let Some(entry) = scope.get(name) {
                return entry.as_ref();
            }
        }
        None
    }

    fn cancel_binding(&mut self, name: &str) {
        for scope in self.bindings.iter_mut().rev() {
            if let Some(entry) = scope.get_mut(name) {
                *entry = None;
                return;
            }
        }
    }

    fn visit(&mut self, node: Node) {
        match node.kind() {
            "const_item" | "static_item" => return,
            "closure_expression" | "async_block"
                if super::defs::block_name(node, self.cur_source).is_some() =>
            {
                return;
            }
            // Nested items are separate symbols with their own call sites.
            "function_item" | "impl_item" | "trait_item" | "mod_item" => return,
            "macro_invocation" => {
                self.visit_macro(node);
                return;
            }
            "block" => {
                self.bindings.push(HashMap::new());
                self.visit_children(node);
                self.bindings.pop();
                return;
            }
            "closure_expression" => {
                self.bindings.push(HashMap::new());
                bind_parameters(node, self.cur_source, self.bindings.last_mut().unwrap());
                self.visit_children(node);
                self.bindings.pop();
                return;
            }
            "let_declaration" => {
                self.visit_let(node);
                return;
            }
            "assignment_expression" => {
                self.visit_assignment(node);
                return;
            }
            _ => {}
        }
        // Children first: receivers, callee expressions and arguments run
        // before the call itself.
        self.visit_children(node);
        let (classified, is_struct_expr) = match node.kind() {
            "call_expression" => (
                node.child_by_field_name("function")
                    .and_then(|f| self.callee(f)),
                false,
            ),
            "struct_expression" => (self.struct_literal(node), true),
            _ => (None, false),
        };
        if let Some((callee, name_node)) = classified {
            self.record(callee, name_node, is_awaited(node), is_struct_expr);
        }
    }

    fn visit_children(&mut self, node: Node) {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            match governing_context(node, child, self.cur_source) {
                Some(context) => {
                    self.contexts.push(context);
                    self.visit(child);
                    self.contexts.pop();
                }
                None => self.visit(child),
            }
        }
    }

    fn visit_let(&mut self, node: Node) {
        // Initializer runs before the new binding enters scope.
        self.visit_children(node);
        let Some(pattern) = node.child_by_field_name("pattern") else {
            return;
        };
        let Some(name) = bound_identifier(pattern, self.cur_source) else {
            return;
        };
        let hint = if let Some(ty) = node.child_by_field_name("type") {
            unwrap_type_path(self.text(ty)).map(|path| TypeHint {
                path,
                only_if_struct: false,
            })
        } else {
            node.child_by_field_name("value")
                .and_then(|v| direct_construction_hint(v, self.cur_source))
        };
        if let Some(scope) = self.bindings.last_mut() {
            scope.insert(name.to_string(), hint);
        }
    }

    fn visit_assignment(&mut self, node: Node) {
        self.visit_children(node);
        let Some(left) = node.child_by_field_name("left") else {
            return;
        };
        if left.kind() != "identifier" {
            return;
        }
        let name = self.text(left).to_string();
        let new_hint = node
            .child_by_field_name("right")
            .and_then(|r| direct_construction_hint(r, self.cur_source));
        let same_type = match (self.lookup_binding(&name), &new_hint) {
            (Some(old), Some(new)) => old.path == new.path,
            _ => false,
        };
        if !same_type {
            self.cancel_binding(&name);
        }
    }

    fn visit_macro(&mut self, node: Node) {
        let Some(mac) = node.child_by_field_name("macro") else {
            return;
        };
        let segments = self.segments(mac);
        if segments.is_empty() {
            return;
        }
        let joined = segments.join("::");
        if is_library_macro(&segments) && !self.local_macros.contains(joined.as_str()) {
            self.visit_library_macro(node);
            return;
        }
        let name_node = match mac.kind() {
            "scoped_identifier" | "scoped_type_identifier" => {
                mac.child_by_field_name("name").unwrap_or(mac)
            }
            _ => mac,
        };
        self.record(CalleeExpr::Macro { segments }, name_node, false, false);
    }

    fn visit_library_macro(&mut self, node: Node) {
        let mut cursor = node.walk();
        let Some(tt) = node
            .named_children(&mut cursor)
            .find(|c| c.kind() == "token_tree")
        else {
            return;
        };
        let raw = self.text(tt);
        if raw.len() < 2 {
            return;
        }
        let delim = raw.as_bytes()[0];
        let inner = &raw[1..raw.len() - 1];
        let (prefix, suffix) = match delim {
            b'[' => ("fn __m() { [", "]; }"),
            _ => ("fn __m() { __mc(", "); }"),
        };
        let fallback_orig_byte = self.orig_byte(tt.start_byte());
        let orig_inner_start = self.orig_byte(tt.start_byte() + 1);
        let mut synthetic = format!("{prefix}{inner}{suffix}");
        let mut prefix_len = prefix.len();
        let mut use_call_args = delim != b'[';

        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&tree_sitter_rust::LANGUAGE.into())
            .expect("tree-sitter-rust grammar matches the tree-sitter version");
        let Some(mut tree) = parser.parse(&synthetic, None) else {
            return;
        };
        if delim == b'{' && tree.root_node().has_error() {
            let block_prefix = "fn __m() { {";
            let block_suffix = "}; }";
            let alt = format!("{block_prefix}{inner}{block_suffix}");
            if let Some(alt_tree) = parser.parse(&alt, None)
                && !alt_tree.root_node().has_error()
            {
                synthetic = alt;
                prefix_len = block_prefix.len();
                use_call_args = false;
                tree = alt_tree;
            }
        }
        let root = tree.root_node();
        let mut root_cursor = root.walk();
        let Some(fn_node) = root
            .named_children(&mut root_cursor)
            .find(|n| n.kind() == "function_item")
        else {
            return;
        };
        let Some(body) = fn_node.child_by_field_name("body") else {
            return;
        };
        // Walk only the arguments of `__mc(...)` so the synthetic wrapper call
        // itself is never recorded as a call site.
        let entry = if use_call_args {
            body.named_child(0)
                .and_then(|stmt| {
                    if stmt.kind() == "expression_statement" {
                        stmt.named_child(0)
                    } else {
                        Some(stmt)
                    }
                })
                .filter(|expr| expr.kind() == "call_expression")
                .and_then(|call| call.child_by_field_name("arguments"))
                .unwrap_or(body)
        } else {
            body
        };
        let prev_source = self.cur_source;
        let prev_span = self.span;
        let span = MacroSpan {
            orig_inner_start,
            syn_prefix_len: prefix_len,
            inner_len: inner.len(),
            fallback_orig_byte,
        };
        // Temporarily walk the synthetic tree while keeping caller context,
        // evaluation order, and active receiver-type bindings.
        let mut sub = Walker {
            caller_id: self.caller_id,
            orig_source: self.orig_source,
            cur_source: &synthetic,
            span: Some(span),
            order: self.order,
            contexts: std::mem::take(&mut self.contexts),
            bindings: std::mem::take(&mut self.bindings),
            local_macros: self.local_macros,
            out: self.out,
        };
        sub.visit(entry);
        self.order = sub.order;
        self.contexts = sub.contexts;
        self.bindings = sub.bindings;
        self.cur_source = prev_source;
        self.span = prev_span;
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
                let receiver = function
                    .child_by_field_name("value")
                    .map(|v| self.receiver_of(v))
                    .unwrap_or(Receiver::Other);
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

    fn receiver_of(&self, value: Node) -> Receiver {
        let value = unwrap_parens_and_refs(value);
        if value.kind() == "self" {
            return Receiver::SelfValue;
        }
        if value.kind() == "field_expression"
            && let Some(inner) = value.child_by_field_name("value")
            && unwrap_parens_and_refs(inner).kind() == "self"
            && let Some(field) = value.child_by_field_name("field")
        {
            return Receiver::SelfField {
                field: self.text(field).to_string(),
            };
        }
        if value.kind() == "identifier"
            && let Some(hint) = self.lookup_binding(self.text(value))
        {
            return Receiver::Typed {
                path: hint.path.clone(),
                only_if_struct: hint.only_if_struct,
            };
        }
        if let Some(hint) = direct_construction_hint(value, self.cur_source) {
            return Receiver::Typed {
                path: hint.path,
                only_if_struct: hint.only_if_struct,
            };
        }
        Receiver::Other
    }

    /// `Foo { .. }` → `StructLiteral`; `m::Bar { .. }` / `Mode::Slow { .. }` →
    /// `Path` (recorded with `EdgeKind::Instantiate`).
    fn struct_literal<'t>(&self, node: Node<'t>) -> Option<(CalleeExpr, Node<'t>)> {
        let mut name = node.child_by_field_name("name")?;
        while let Some(inner) = match name.kind() {
            "generic_type" | "generic_type_with_turbofish" => name.child_by_field_name("type"),
            _ => None,
        } {
            name = inner;
        }
        if name.kind() == "scoped_type_identifier" {
            let field_name = name.child_by_field_name("name")?;
            let segments = self.segments(name);
            return Some((CalleeExpr::Path { segments }, field_name));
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
            "scoped_identifier" | "scoped_type_identifier" => {
                let mut out = path
                    .child_by_field_name("path")
                    .map(|p| self.segments(p))
                    .unwrap_or_default();
                if let Some(name) = path.child_by_field_name("name") {
                    out.push(self.text(name).to_string());
                }
                out
            }
            "generic_type" | "generic_type_with_turbofish" => path
                .child_by_field_name("type")
                .map(|t| self.segments(t))
                .unwrap_or_default(),
            _ => vec![self.text(path).to_string()],
        }
    }

    fn record(
        &mut self,
        callee: CalleeExpr,
        name_node: Node,
        is_awaited: bool,
        is_struct_expr: bool,
    ) {
        let edge_kind = if is_struct_expr {
            EdgeKind::Instantiate
        } else {
            EdgeKind::Call
        };
        let position = text::pos_of(self.orig_source, self.orig_byte(name_node.start_byte()));
        self.order += 1;
        self.out.push(CallSite {
            caller_id: self.caller_id.to_string(),
            callee,
            order: self.order,
            edge_kind,
            contexts: self.contexts.clone(),
            is_awaited,
            position,
            detail: None,
        });
    }
}

fn is_library_macro(segments: &[String]) -> bool {
    let trimmed = match segments {
        [first, rest @ ..] if matches!(first.as_str(), "std" | "core" | "alloc") => rest,
        other => other,
    };
    let refs: Vec<&str> = trimmed.iter().map(String::as_str).collect();
    matches!(
        refs.as_slice(),
        ["println"]
            | ["eprintln"]
            | ["print"]
            | ["eprint"]
            | ["format"]
            | ["write"]
            | ["writeln"]
            | ["assert"]
            | ["assert_eq"]
            | ["assert_ne"]
            | ["vec"]
            | ["dbg"]
            | ["tokio", "join"]
    )
}

fn bind_parameters(item: Node, source: &str, scope: &mut HashMap<String, Option<TypeHint>>) {
    let Some(params) = item.child_by_field_name("parameters") else {
        return;
    };
    let mut cursor = params.walk();
    for param in params.named_children(&mut cursor) {
        if param.kind() != "parameter" {
            continue;
        }
        let (Some(pattern), Some(ty)) = (
            param.child_by_field_name("pattern"),
            param.child_by_field_name("type"),
        ) else {
            continue;
        };
        let Some(name) = bound_identifier(pattern, source) else {
            continue;
        };
        if let Some(path) = unwrap_type_path(&source[ty.byte_range()]) {
            scope.insert(
                name.to_string(),
                Some(TypeHint {
                    path,
                    only_if_struct: false,
                }),
            );
        }
    }
}

fn bound_identifier<'s>(mut pattern: Node, source: &'s str) -> Option<&'s str> {
    loop {
        match pattern.kind() {
            "identifier" => return Some(&source[pattern.byte_range()]),
            "mut_pattern" | "ref_pattern" => {
                pattern = pattern.named_child(0)?;
            }
            _ => return None,
        }
    }
}

fn unwrap_parens_and_refs(mut node: Node) -> Node {
    loop {
        match node.kind() {
            "parenthesized_expression" => match node.named_child(0) {
                Some(inner) => node = inner,
                None => return node,
            },
            "reference_expression" => match node.child_by_field_name("value") {
                Some(inner) => node = inner,
                None => return node,
            },
            _ => return node,
        }
    }
}

fn direct_construction_hint(expr: Node, source: &str) -> Option<TypeHint> {
    let expr = unwrap_parens_and_refs(expr);
    match expr.kind() {
        "struct_expression" => {
            let mut name = expr.child_by_field_name("name")?;
            while let Some(inner) = match name.kind() {
                "generic_type" | "generic_type_with_turbofish" => name.child_by_field_name("type"),
                _ => None,
            } {
                name = inner;
            }
            let path = segments_from_node(name, source);
            (!path.is_empty()).then_some(TypeHint {
                path,
                only_if_struct: false,
            })
        }
        "call_expression" => {
            let mut func = expr.child_by_field_name("function")?;
            if func.kind() == "generic_function" {
                func = func.child_by_field_name("function")?;
            }
            if !matches!(func.kind(), "identifier" | "scoped_identifier") {
                return None;
            }
            let path = segments_from_node(func, source);
            let looks_like_type = path
                .last()
                .is_some_and(|s| s == "Self" || s.starts_with(|c: char| c.is_ascii_uppercase()));
            // `Foo::new()` or `make_foo()` returns a value and must never infer
            // a receiver type; only actual tuple struct constructors qualify.
            looks_like_type.then_some(TypeHint {
                path,
                only_if_struct: true,
            })
        }
        _ => None,
    }
}

fn segments_from_node(path: Node, source: &str) -> Vec<String> {
    match path.kind() {
        "scoped_identifier" | "scoped_type_identifier" => {
            let mut out = path
                .child_by_field_name("path")
                .map(|p| segments_from_node(p, source))
                .unwrap_or_default();
            if let Some(name) = path.child_by_field_name("name") {
                out.push(source[name.byte_range()].to_string());
            }
            out
        }
        "generic_type" | "generic_type_with_turbofish" => path
            .child_by_field_name("type")
            .map(|t| segments_from_node(t, source))
            .unwrap_or_default(),
        _ => vec![source[path.byte_range()].to_string()],
    }
}

/// Auto-deref wrappers peeled off when extracting an explicit receiver type
/// path (never collection wrappers like `Vec` or `Option`).
const DEREF_WRAPPERS: &[&str] = &[
    "Box",
    "Arc",
    "Rc",
    "Cow",
    "Pin",
    "Ref",
    "RefMut",
    "MutexGuard",
    "RwLockReadGuard",
    "RwLockWriteGuard",
];

/// Extracts a receiver type path from a written Rust type annotation, peeling
/// references, raw pointers, `dyn`/`impl`, trait bounds after `+`, and
/// auto-deref smart-pointer wrappers.
pub(crate) fn unwrap_type_path(raw: &str) -> Option<Vec<String>> {
    let mut s = raw.trim();
    loop {
        if let Some(rest) = s.strip_prefix('&') {
            s = rest.trim_start();
            if s.starts_with('\'') {
                let end = s
                    .find(|c: char| c.is_whitespace())
                    .unwrap_or(s.len());
                s = s[end..].trim_start();
            }
            if let Some(rest) = s.strip_prefix("mut")
                && rest.starts_with(|c: char| c.is_whitespace())
            {
                s = rest.trim_start();
            }
            continue;
        }
        if let Some(rest) = s
            .strip_prefix("*const")
            .or_else(|| s.strip_prefix("*mut"))
            && rest.starts_with(|c: char| c.is_whitespace())
        {
            s = rest.trim_start();
            continue;
        }
        if let Some(rest) = s
            .strip_prefix("dyn")
            .or_else(|| s.strip_prefix("impl"))
            && rest.starts_with(|c: char| c.is_whitespace())
        {
            s = rest.trim_start();
            continue;
        }
        break;
    }
    if s.is_empty()
        || matches!(
            s.as_bytes()[0],
            b'(' | b'[' | b'!' | b'\'' | b'_'
        )
    {
        return None;
    }
    // Strip trailing `+ Send + Sync` bounds at depth 0.
    let s = split_top_level(s, '+').next()?.trim();
    let (head, args) = match s.find('<') {
        Some(open) => {
            let head = s[..open].trim().strip_suffix("::").unwrap_or(&s[..open]).trim();
            let rest = &s[open + 1..];
            let mut depth = 1usize;
            let mut close = None;
            for (i, ch) in rest.char_indices() {
                match ch {
                    '<' => depth += 1,
                    '>' => {
                        depth -= 1;
                        if depth == 0 {
                            close = Some(i);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            (head, Some(&rest[..close?]))
        }
        None => (s, None),
    };
    let segments: Vec<&str> = head
        .split("::")
        .map(str::trim)
        .filter(|seg| !seg.is_empty())
        .collect();
    if segments.is_empty()
        || !segments
            .iter()
            .all(|seg| seg.chars().all(|c| c.is_alphanumeric() || c == '_'))
    {
        return None;
    }
    if let (Some(last), Some(args)) = (segments.last(), args)
        && DEREF_WRAPPERS.contains(last)
    {
        for arg in split_top_level(args, ',') {
            let arg = arg.trim();
            if arg.is_empty() || arg.starts_with('\'') || arg.contains('=') {
                continue;
            }
            return unwrap_type_path(arg);
        }
        return None;
    }
    Some(segments.into_iter().map(String::from).collect())
}

fn split_top_level(input: &str, delim: char) -> impl Iterator<Item = &str> {
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut done = false;
    let mut indices = input.char_indices();
    std::iter::from_fn(move || {
        if done {
            return None;
        }
        for (i, ch) in indices.by_ref() {
            match ch {
                '<' => depth += 1,
                '>' => depth = depth.saturating_sub(1),
                c if c == delim && depth == 0 => {
                    let part = &input[start..i];
                    start = i + ch.len_utf8();
                    return Some(part);
                }
                _ => {}
            }
        }
        done = true;
        Some(&input[start..])
    })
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
