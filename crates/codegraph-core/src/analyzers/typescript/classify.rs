//! Deterministic Pass 1 archetype classification, confidence scoring,
//! wrapper unwrapping (`memo`, `forwardRef`, `useCallback`, `lazy`),
//! React `useEffect`/`useLayoutEffect` detection, and dependency formatting
//! (ADR 0002, ADR 0003, ADR 0004).

use super::{text, unparenthesized, unwrap_expr};
use crate::analyzers::ImportBinding;
use crate::model::{Archetype, ArchetypeConfidence, EntryKind, EventFact, HookEntry, NodeKind};
use std::collections::{HashMap, HashSet};
use tree_sitter::Node;

const SCHEMA_PACKAGES: &[&str] = &[
    "zod",
    "yup",
    "valibot",
    "joi",
    "@sinclair/typebox",
    "arktype",
    "superstruct",
    "effect/Schema",
];

const TEST_PACKAGES: &[&str] = &[
    "vitest",
    "@jest/globals",
    "node:test",
    "mocha",
    "bun:test",
    "@playwright/test",
];

const REACT_BUILTINS: &[&str] = &[
    "useState",
    "useReducer",
    "useRef",
    "useContext",
    "useEffect",
    "useLayoutEffect",
    "useMemo",
    "useCallback",
    "useId",
    "useTransition",
    "useDeferredValue",
    "useSyncExternalStore",
    "useInsertionEffect",
    "useActionState",
    "useOptimistic",
    "use",
];

const REACT_COMPONENT_TYPES: &[&str] = &[
    "FC",
    "FunctionComponent",
    "VFC",
    "VoidFunctionComponent",
    "ComponentType",
];

const REACT_RETURN_TYPES: &[&str] = &["ReactElement", "ReactNode"];

const SCHEMA_HEURISTIC_RECEIVERS: &[&str] = &["z", "yup", "Joi", "joi"];

const MAX_DEPS_ITEMS: usize = 3;
const MAX_DEPS_CHARS: usize = 36;

/// Known-package import aliases extracted once per file from `ImportBinding`s.
pub(super) struct ImportInfo {
    /// local alias -> original imported name from `"react"`.
    react_named: HashMap<String, String>,
    /// local default/namespace aliases for `"react"`.
    pub(super) react_ns: HashSet<String>,
    /// local aliases bound to `useMemo` from `"react"` (or bare `"useMemo"` when no react import aliases it).
    pub(super) use_memo_names: HashSet<String>,
    /// local aliases bound to a known schema package.
    schema_aliases: HashSet<String>,
    /// local alias -> original imported name from `"express"`.
    express_named: HashMap<String, String>,
    /// local default/namespace aliases for `"express"`.
    express_ns: HashSet<String>,
    /// local aliases imported from `"next/server"`.
    next_server_aliases: HashSet<String>,
    /// local aliases imported from known test frameworks.
    test_aliases: HashSet<String>,
    /// Track whether `"react"` was imported with any conflicting `useMemo` alias.
    has_other_use_memo: bool,
}

impl ImportInfo {
    pub(super) fn from_bindings(bindings: &[ImportBinding]) -> Self {
        let mut info = Self {
            react_named: HashMap::new(),
            react_ns: HashSet::new(),
            use_memo_names: HashSet::new(),
            schema_aliases: HashSet::new(),
            express_named: HashMap::new(),
            express_ns: HashSet::new(),
            next_server_aliases: HashSet::new(),
            test_aliases: HashSet::new(),
            has_other_use_memo: false,
        };
        for b in bindings {
            let [spec, imported] = b.path.as_slice() else {
                continue;
            };
            match spec.as_str() {
                "react" => {
                    if matches!(imported.as_str(), "default" | "*") {
                        info.react_ns.insert(b.local_name.clone());
                    } else {
                        if imported == "useMemo" {
                            info.use_memo_names.insert(b.local_name.clone());
                        }
                        info.react_named
                            .insert(b.local_name.clone(), imported.clone());
                    }
                }
                s if SCHEMA_PACKAGES.contains(&s) => {
                    info.schema_aliases.insert(b.local_name.clone());
                }
                "effect" if imported == "Schema" => {
                    info.schema_aliases.insert(b.local_name.clone());
                }
                "express" => {
                    if matches!(imported.as_str(), "default" | "*") {
                        info.express_ns.insert(b.local_name.clone());
                    } else {
                        info.express_named
                            .insert(b.local_name.clone(), imported.clone());
                    }
                }
                "next/server" => {
                    info.next_server_aliases.insert(b.local_name.clone());
                }
                s if TEST_PACKAGES.contains(&s) => {
                    info.test_aliases.insert(b.local_name.clone());
                }
                _ => {
                    if b.local_name == "useMemo" {
                        info.has_other_use_memo = true;
                    }
                }
            }
        }
        if !info.has_other_use_memo && !info.use_memo_names.contains("useMemo") {
            info.use_memo_names.insert("useMemo".to_string());
        }
        info
    }

    /// Checks whether `callee` calls one of the named React APIs (e.g. `memo`, `useEffect`).
    /// Returns `Some(Syntax)` when backed by a `"react"` import, `Some(Heuristic)` on unimported
    /// bare/global `React.<name>` calls, or `None` otherwise.
    pub(super) fn match_react_call(
        &self,
        source: &str,
        call: Node,
        targets: &[&str],
    ) -> Option<(String, ArchetypeConfidence)> {
        let func = call.child_by_field_name("function")?;
        match func.kind() {
            "identifier" => {
                let local = text(source, func);
                if let Some(orig) = self.react_named.get(local) {
                    return targets
                        .contains(&orig.as_str())
                        .then(|| (orig.clone(), ArchetypeConfidence::Syntax));
                }
                targets
                    .contains(&local)
                    .then(|| (local.to_string(), ArchetypeConfidence::Heuristic))
            }
            "member_expression" => {
                let obj = text(source, func.child_by_field_name("object")?);
                let prop = text(source, func.child_by_field_name("property")?);
                if !targets.contains(&prop) {
                    return None;
                }
                if self.react_ns.contains(obj) {
                    Some((prop.to_string(), ArchetypeConfidence::Syntax))
                } else if obj == "React" {
                    Some((prop.to_string(), ArchetypeConfidence::Heuristic))
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn is_react_type(&self, name: &str, allowed: &[&str]) -> Option<ArchetypeConfidence> {
        if let Some(orig) = self.react_named.get(name) {
            return allowed
                .contains(&orig.as_str())
                .then_some(ArchetypeConfidence::Syntax);
        }
        allowed
            .contains(&name)
            .then_some(ArchetypeConfidence::Heuristic)
    }

    fn is_react_ns_member(
        &self,
        source: &str,
        node: Node,
        allowed: &[&str],
    ) -> Option<ArchetypeConfidence> {
        let (left, right) = qualified_type_parts(node)?;
        let left = text(source, left);
        let right = text(source, right);
        if !allowed.contains(&right) {
            return None;
        }
        if self.react_ns.contains(left) {
            return Some(ArchetypeConfidence::Syntax);
        }
        if left == "React" {
            return Some(ArchetypeConfidence::Heuristic);
        }
        None
    }

    pub(super) fn test_confidence(&self, source: &str, call: Node) -> ArchetypeConfidence {
        let Some(func) = call.child_by_field_name("function") else {
            return ArchetypeConfidence::Heuristic;
        };
        let base = match func.kind() {
            "identifier" => func,
            "member_expression" => match func.child_by_field_name("object") {
                Some(o) => o,
                None => return ArchetypeConfidence::Heuristic,
            },
            _ => return ArchetypeConfidence::Heuristic,
        };
        if self.test_aliases.contains(text(source, base)) {
            ArchetypeConfidence::Syntax
        } else {
            ArchetypeConfidence::Heuristic
        }
    }

    pub(super) fn is_express_factory(&self, source: &str, expr: Node) -> bool {
        let expr = unwrap_expr(expr);
        if expr.kind() != "call_expression" {
            return false;
        }
        let Some(func) = expr.child_by_field_name("function") else {
            return false;
        };
        match func.kind() {
            "identifier" => {
                let name = text(source, func);
                self.express_ns.contains(name)
                    || self
                        .express_named
                        .get(name)
                        .is_some_and(|orig| orig == "Router")
            }
            "member_expression" => {
                let (Some(obj), Some(prop)) = (
                    func.child_by_field_name("object"),
                    func.child_by_field_name("property"),
                ) else {
                    return false;
                };
                self.express_ns.contains(text(source, obj)) && text(source, prop) == "Router"
            }
            _ => false,
        }
    }

    /// Whether `expr` constructs an Express `Router()` (imported from `"express"`
    /// or bare `Router()` heuristic when `"express"` isn't imported with another `Router`).
    pub(super) fn is_router_factory(&self, source: &str, expr: Node) -> bool {
        let expr = unwrap_expr(expr);
        if expr.kind() != "call_expression" {
            return false;
        }
        let Some(func) = expr.child_by_field_name("function") else {
            return false;
        };
        match func.kind() {
            "identifier" => {
                let name = text(source, func);
                if let Some(orig) = self.express_named.get(name) {
                    orig == "Router"
                } else {
                    name == "Router"
                }
            }
            "member_expression" => {
                let (Some(obj), Some(prop)) = (
                    func.child_by_field_name("object"),
                    func.child_by_field_name("property"),
                ) else {
                    return false;
                };
                let obj_name = text(source, obj);
                text(source, prop) == "Router"
                    && (self.express_ns.contains(obj_name) || obj_name == "express")
            }
            _ => false,
        }
    }

    fn is_express_type(&self, source: &str, node: Node) -> bool {
        if node.kind() == "type_identifier" {
            return self
                .express_named
                .get(text(source, node))
                .is_some_and(|orig| orig == "NextFunction");
        }
        if let Some((left, right)) = qualified_type_parts(node) {
            return self.express_ns.contains(text(source, left))
                && text(source, right) == "NextFunction";
        }
        false
    }

    fn is_next_server_type(&self, source: &str, node: Node) -> bool {
        node.kind() == "type_identifier" && self.next_server_aliases.contains(text(source, node))
    }

    pub(super) fn is_known_lib_type(&self, name: &str) -> bool {
        self.react_named.contains_key(name)
            || self.express_named.contains_key(name)
            || self.next_server_aliases.contains(name)
            || self.schema_aliases.contains(name)
    }

    pub(super) fn is_known_lib_ns(&self, name: &str) -> bool {
        self.react_ns.contains(name)
            || self.express_ns.contains(name)
            || self.schema_aliases.contains(name)
    }

    fn is_react_hook_call(&self, source: &str, call: Node) -> bool {
        self.match_react_call(source, call, REACT_BUILTINS)
            .is_some_and(|(_, conf)| conf == ArchetypeConfidence::Syntax)
    }

    pub(super) fn is_context_call(
        &self,
        source: &str,
        expr: Node,
    ) -> Option<ArchetypeConfidence> {
        let expr = unwrap_expr(expr);
        if expr.kind() != "call_expression" {
            return None;
        }
        self.match_react_call(source, expr, &["createContext"])
            .map(|(_, conf)| conf)
    }

    pub(super) fn is_schema_call(
        &self,
        source: &str,
        expr: Node,
    ) -> Option<ArchetypeConfidence> {
        let expr = unwrap_expr(expr);
        if expr.kind() != "call_expression" {
            return None;
        }
        let root_id = root_callee_identifier(expr)?;
        let name = text(source, root_id);
        if self.schema_aliases.contains(name) {
            return Some(ArchetypeConfidence::Syntax);
        }
        if SCHEMA_HEURISTIC_RECEIVERS.contains(&name) {
            return Some(ArchetypeConfidence::Heuristic);
        }
        None
    }
}

/// Follows chained method calls (`z.object({...}).min(1)`) back to the root identifier (`z`).
fn root_callee_identifier<'t>(expr: Node<'t>) -> Option<Node<'t>> {
    let mut cur = unwrap_expr(expr);
    loop {
        match cur.kind() {
            "identifier" => return Some(cur),
            "call_expression" => {
                cur = unwrap_expr(cur.child_by_field_name("function")?);
            }
            "member_expression" => {
                cur = unwrap_expr(cur.child_by_field_name("object")?);
            }
            _ => return None,
        }
    }
}

/// Result of unwrapping `memo(...)`, `forwardRef(...)`, `useCallback(...)`, or `lazy(...)`.
pub(super) enum WrappedDecl<'t> {
    Component {
        inner_fn: Option<Node<'t>>,
        confidence: ArchetypeConfidence,
    },
    Callback {
        inner_fn: Option<Node<'t>>,
    },
    LazyComponent {
        inner_fn: Option<Node<'t>>,
        confidence: ArchetypeConfidence,
    },
}

pub(super) fn unwrap_wrapper<'t>(
    source: &str,
    imports: &ImportInfo,
    expr: Node<'t>,
) -> Option<WrappedDecl<'t>> {
    let expr = unwrap_expr(expr);
    if expr.kind() != "call_expression" {
        return None;
    }
    let (name, conf) = imports.match_react_call(
        source,
        expr,
        &["memo", "forwardRef", "useCallback", "lazy"],
    )?;
    let args_node = expr.child_by_field_name("arguments")?;
    let mut args_cursor = args_node.walk();
    let first_arg = args_node
        .named_children(&mut args_cursor)
        .find(|a| a.kind() != "comment")
        .map(unparenthesized);
    match name.as_str() {
        "memo" | "forwardRef" => {
            let inner = first_arg.and_then(|arg| match arg {
                a if super::is_function_value(a) => Some((a, conf)),
                a if a.kind() == "call_expression" => match unwrap_wrapper(source, imports, a) {
                    Some(WrappedDecl::Component { inner_fn, .. }) => inner_fn.map(|f| (f, conf)),
                    _ => None,
                },
                _ => None,
            });
            Some(WrappedDecl::Component {
                inner_fn: inner.map(|(f, _)| f),
                confidence: conf,
            })
        }
        "useCallback" => Some(WrappedDecl::Callback {
            inner_fn: first_arg.filter(|a| super::is_function_value(*a)),
        }),
        "lazy" => {
            let loader = first_arg.filter(|a| super::is_function_value(*a))?;
            let body = loader.child_by_field_name("body")?;
            contains_dynamic_import(body).then_some(WrappedDecl::LazyComponent {
                inner_fn: Some(loader),
                confidence: conf,
            })
        }
        _ => None,
    }
}

fn contains_dynamic_import(node: Node) -> bool {
    if node.kind() == "call_expression"
        && node
            .child_by_field_name("function")
            .is_some_and(|f| f.kind() == "import")
    {
        return true;
    }
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .any(contains_dynamic_import)
}

/// Detects `useEffect(cb, deps?)` / `useLayoutEffect(cb, deps?)` with an inline function callback.
pub(super) fn effect_call<'t>(
    source: &str,
    imports: &ImportInfo,
    call: Node<'t>,
) -> Option<(Node<'t>, Option<Node<'t>>, ArchetypeConfidence)> {
    let (_, conf) = imports.match_react_call(source, call, &["useEffect", "useLayoutEffect"])?;
    let args_node = call.child_by_field_name("arguments")?;
    let mut cursor = args_node.walk();
    let mut args = args_node
        .named_children(&mut cursor)
        .filter(|a| a.kind() != "comment");
    let first = unparenthesized(args.next()?);
    if !super::is_function_value(first) {
        return None;
    }
    let deps = args.next();
    Some((first, deps, conf))
}

/// Formats a hook dependency array expression for display labels.
/// For effects: `None` → `"every render"`, `[]` → `"on mount"`, `[a, b]` → `"on a, b"`.
/// For memo/callback: `None` → `"every render"`, `[]` → `"once"`, `[a, b]` → `"a, b"`.
pub(super) fn format_deps(source: &str, deps: Option<Node>, is_effect: bool) -> String {
    let Some(node) = deps.map(unwrap_expr) else {
        return "every render".to_string();
    };
    if node.kind() == "array" {
        let mut cursor = node.walk();
        let items: Vec<String> = node
            .named_children(&mut cursor)
            .filter(|c| c.kind() != "comment")
            .map(|c| super::docs::collapse_ws(text(source, c)))
            .collect();
        if items.is_empty() {
            return if is_effect {
                "on mount".to_string()
            } else {
                "once".to_string()
            };
        }
        let preview = if items.len() > MAX_DEPS_ITEMS {
            format!("{}, …", items[..MAX_DEPS_ITEMS].join(", "))
        } else {
            items.join(", ")
        };
        let preview = super::docs::truncate(&preview, MAX_DEPS_CHARS);
        return if is_effect {
            format!("on {preview}")
        } else {
            preview
        };
    }
    let expr = super::docs::truncate(&super::docs::collapse_ws(text(source, node)), MAX_DEPS_CHARS);
    if is_effect {
        format!("on {expr}")
    } else {
        expr
    }
}

/// Classifies a function/method using ADR 0002 precedence:
/// `test` → `route` → `middleware` → `context` → `schema` → `effect` → `component` → `hook` → `handler` → `None`.
pub(super) fn classify_function(
    source: &str,
    imports: &ImportInfo,
    name: &str,
    kind: NodeKind,
    fn_node: Node,
    declarator_type: Option<Node>,
    entry_kind: Option<EntryKind>,
    is_event_wired: bool,
) -> (Option<Archetype>, Option<ArchetypeConfidence>) {
    // 1. test (handled directly for test blocks too)
    if entry_kind == Some(EntryKind::Test) {
        return (Some(Archetype::Test), Some(ArchetypeConfidence::Heuristic));
    }
    // 2. route (Next.js App Router / Pages API / Express)
    if entry_kind == Some(EntryKind::Route) {
        return (Some(Archetype::Route), Some(ArchetypeConfidence::Syntax));
    }
    // 3. middleware
    if let Some(conf) = detect_middleware(source, imports, fn_node) {
        return (Some(Archetype::Middleware), Some(conf));
    }
    // 4-6. context, schema, effect are classified at their own construction sites.
    // 7. component
    if kind == NodeKind::Function && is_pascal_case(name) {
        if let Some(conf) = detect_component_type(source, imports, fn_node, declarator_type) {
            return (Some(Archetype::Component), Some(conf));
        }
        if let Some(body) = fn_node.child_by_field_name("body")
            && returns_jsx(body)
        {
            return (Some(Archetype::Component), Some(ArchetypeConfidence::Syntax));
        }
    }
    // 8. hook (`name === "use"` or `/^use[A-Z0-9]/`, excluding class/object methods)
    if kind == NodeKind::Function && is_hook_name(name) {
        let conf = if let Some(body) = fn_node.child_by_field_name("body")
            && body_calls_react_hook(source, imports, body)
        {
            ArchetypeConfidence::Syntax
        } else {
            ArchetypeConfidence::Heuristic
        };
        return (Some(Archetype::Hook), Some(conf));
    }
    // 9. handler
    if kind == NodeKind::Function && (is_event_name(name) || is_event_wired) {
        return (Some(Archetype::Handler), Some(ArchetypeConfidence::Heuristic));
    }
    (None, None)
}

/// Classifies a class declaration extending React `Component` / `PureComponent`.
pub(super) fn classify_class(
    source: &str,
    imports: &ImportInfo,
    class_node: Node,
) -> (Option<Archetype>, Option<ArchetypeConfidence>) {
    let mut cursor = class_node.walk();
    for child in class_node.named_children(&mut cursor) {
        if child.kind() != "class_heritage" {
            continue;
        }
        let mut h = child.walk();
        for clause in child.named_children(&mut h) {
            if clause.kind() != "extends_clause" {
                continue;
            }
            let Some(val) = clause.named_child(0) else {
                continue;
            };
            match val.kind() {
                "identifier" => {
                    if let Some(conf) =
                        imports.is_react_type(text(source, val), &["Component", "PureComponent"])
                    {
                        return (Some(Archetype::Component), Some(conf));
                    }
                }
                "member_expression" => {
                    if let (Some(obj), Some(prop)) = (
                        val.child_by_field_name("object"),
                        val.child_by_field_name("property"),
                    ) && matches!(text(source, prop), "Component" | "PureComponent")
                    {
                        let obj_name = text(source, obj);
                        if imports.react_ns.contains(obj_name) {
                            return (Some(Archetype::Component), Some(ArchetypeConfidence::Syntax));
                        }
                        if obj_name == "React" {
                            return (
                                Some(Archetype::Component),
                                Some(ArchetypeConfidence::Heuristic),
                            );
                        }
                    }
                }
                _ => {}
            }
        }
    }
    (None, None)
}

/// Classifies a `value` initializer for `createContext(...)` or schema builders (`z.*`, `yup.*`, ...).
/// Express `express()` / `Router()` intentionally return `(None, None)`.
pub(super) fn classify_value(
    source: &str,
    imports: &ImportInfo,
    init: Option<Node>,
) -> (Option<Archetype>, Option<ArchetypeConfidence>) {
    let Some(init) = init else {
        return (None, None);
    };
    if let Some(conf) = imports.is_context_call(source, init) {
        return (Some(Archetype::Context), Some(conf));
    }
    if let Some(conf) = imports.is_schema_call(source, init) {
        return (Some(Archetype::Schema), Some(conf));
    }
    (None, None)
}

fn detect_middleware(
    source: &str,
    imports: &ImportInfo,
    fn_node: Node,
) -> Option<ArchetypeConfidence> {
    let params = fn_node.child_by_field_name("parameters")?;
    let mut cursor = params.walk();
    let list: Vec<Node> = params
        .named_children(&mut cursor)
        .filter(|c| matches!(c.kind(), "required_parameter" | "optional_parameter" | "identifier"))
        .collect();
    if list.is_empty() {
        return None;
    }
    // Check explicit type signals from `express` (`NextFunction`) or `next/server` (`NextRequest`/`NextResponse`).
    for p in &list {
        if let Some(ty) = p.child_by_field_name("type")
            && contains_type_matching(source, ty, &|n| {
                imports.is_express_type(source, n) || imports.is_next_server_type(source, n)
            })
        {
            return Some(ArchetypeConfidence::Syntax);
        }
    }
    // Parameter-name heuristic: `(req, res, next)` or `(err, req, res, next)` (ignoring leading `_`).
    let names: Vec<String> = list
        .iter()
        .filter_map(|p| {
            let pat = if p.kind() == "identifier" {
                *p
            } else {
                p.child_by_field_name("pattern")?
            };
            (pat.kind() == "identifier")
                .then(|| text(source, pat).trim_start_matches('_').to_lowercase())
        })
        .collect();
    let is_3 = names.len() == 3 && names[0] == "req" && names[1] == "res" && names[2] == "next";
    let is_4 = names.len() == 4
        && (names[0] == "err" || names[0] == "error")
        && names[1] == "req"
        && names[2] == "res"
        && names[3] == "next";
    (is_3 || is_4).then_some(ArchetypeConfidence::Heuristic)
}

fn contains_type_matching(source: &str, node: Node, pred: &dyn Fn(Node) -> bool) -> bool {
    if pred(node) {
        return true;
    }
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .any(|c| contains_type_matching(source, c, pred))
}

fn detect_component_type(
    source: &str,
    imports: &ImportInfo,
    fn_node: Node,
    declarator_type: Option<Node>,
) -> Option<ArchetypeConfidence> {
    if let Some(ty) = declarator_type
        && let Some(conf) = find_react_type_in(source, imports, ty, REACT_COMPONENT_TYPES)
    {
        return Some(conf);
    }
    if let Some(rt) = fn_node.child_by_field_name("return_type") {
        if let Some(conf) = find_react_type_in(source, imports, rt, REACT_RETURN_TYPES) {
            return Some(conf);
        }
        if contains_jsx_element_type(source, rt) {
            return Some(ArchetypeConfidence::Syntax);
        }
    }
    None
}

fn find_react_type_in(
    source: &str,
    imports: &ImportInfo,
    node: Node,
    allowed: &[&str],
) -> Option<ArchetypeConfidence> {
    match node.kind() {
        "type_identifier" => return imports.is_react_type(text(source, node), allowed),
        "qualified_name" | "nested_type_identifier" => {
            return imports.is_react_ns_member(source, node, allowed);
        }
        "type_annotation" => {
            if let Some(inner) = node.named_child(0) {
                return find_react_type_in(source, imports, inner, allowed);
            }
        }
        "generic_type" => {
            if let Some(name) = node.child_by_field_name("name") {
                return find_react_type_in(source, imports, name, allowed);
            }
        }
        _ => {}
    }
    None
}

fn contains_jsx_element_type(source: &str, node: Node) -> bool {
    if node.kind() == "nested_type_identifier" || node.kind() == "qualified_name" {
        let t = text(source, node);
        if t == "JSX.Element" || t.ends_with(".JSX.Element") {
            return true;
        }
    }
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .any(|c| contains_jsx_element_type(source, c))
}

fn returns_jsx(body: Node) -> bool {
    if body.kind() == "statement_block" {
        has_return_with_jsx(body)
    } else {
        expr_contains_jsx(body)
    }
}

fn is_scope_boundary(node: Node) -> bool {
    matches!(
        node.kind(),
        "arrow_function"
            | "function_expression"
            | "function"
            | "generator_function"
            | "function_declaration"
            | "generator_function_declaration"
            | "class_declaration"
            | "class"
    )
}

fn has_return_with_jsx(node: Node) -> bool {
    if is_scope_boundary(node) {
        return false;
    }
    if node.kind() == "return_statement" {
        return node.named_child(0).is_some_and(expr_contains_jsx);
    }
    let mut cursor = node.walk();
    node.named_children(&mut cursor).any(has_return_with_jsx)
}

fn expr_contains_jsx(node: Node) -> bool {
    if matches!(node.kind(), "jsx_element" | "jsx_self_closing_element") {
        return true;
    }
    if is_scope_boundary(node) {
        return false;
    }
    let mut cursor = node.walk();
    node.named_children(&mut cursor).any(expr_contains_jsx)
}

fn body_calls_react_hook(source: &str, imports: &ImportInfo, node: Node) -> bool {
    if is_scope_boundary(node) {
        return false;
    }
    if node.kind() == "call_expression" && imports.is_react_hook_call(source, node) {
        return true;
    }
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .any(|c| body_calls_react_hook(source, imports, c))
}

/// Collects non-effect hook rows (`Hooks & state` strip) directly inside a
/// component or custom hook body without descending into nested functions or classes.
pub(super) fn extract_hooks(source: &str, imports: &ImportInfo, body: Node) -> Vec<HookEntry> {
    let mut out = Vec::new();
    collect_hooks(source, imports, body, &mut out);
    out
}

fn collect_hooks(source: &str, imports: &ImportInfo, node: Node, out: &mut Vec<HookEntry>) {
    if is_scope_boundary(node) {
        return;
    }
    if node.kind() == "call_expression" {
            if let Some(name) = hook_call_name(source, imports, node)
                && !matches!(name.as_str(), "useEffect" | "useLayoutEffect")
            {
                let args_node = node.child_by_field_name("arguments");
                let mut first_arg = None;
                let mut second_arg = None;
                if let Some(args) = args_node {
                    let mut c = args.walk();
                    let mut it = args.named_children(&mut c).filter(|a| a.kind() != "comment");
                    first_arg = it.next();
                    second_arg = it.next();
                }
                let deps = matches!(name.as_str(), "useMemo" | "useCallback")
                    .then(|| format_deps(source, second_arg, false));
                let bound_name = enclosing_declarator_name(source, node);
                let label = if let Some(b) = bound_name {
                    b
                } else if let Some(ref d) = deps {
                    let short = if name == "useMemo" { "memo" } else { "callback" };
                    if d == "once" || d == "every render" {
                        format!("{short} ({d})")
                    } else {
                        format!("{short} (on {d})")
                    }
                } else if name == "useContext"
                    && let Some(ctx) = first_arg.map(unwrap_expr)
                    && matches!(ctx.kind(), "identifier" | "member_expression")
                {
                    super::docs::collapse_ws(text(source, ctx))
                } else {
                    name.clone()
                };
                out.push(HookEntry {
                    name,
                    label,
                    line: node.start_position().row + 1,
                    deps,
                });
            }
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        collect_hooks(source, imports, child, out);
    }
}

fn hook_call_name(source: &str, imports: &ImportInfo, call: Node) -> Option<String> {
    let func = call.child_by_field_name("function")?;
    match func.kind() {
        "identifier" => {
            let local = text(source, func);
            if let Some(orig) = imports.react_named.get(local) {
                return is_hook_name(orig).then(|| orig.clone());
            }
            is_hook_name(local).then(|| local.to_string())
        }
        "member_expression" => {
            let obj = text(source, func.child_by_field_name("object")?);
            let prop = text(source, func.child_by_field_name("property")?);
            ((obj == "React" || imports.react_ns.contains(obj)) && is_hook_name(prop))
                .then(|| prop.to_string())
        }
        _ => None,
    }
}

fn enclosing_declarator_name(source: &str, call: Node) -> Option<String> {
    let mut cur = call;
    while let Some(parent) = cur.parent() {
        if matches!(
            parent.kind(),
            "parenthesized_expression" | "as_expression" | "satisfies_expression" | "type_assertion"
        ) {
            cur = parent;
        } else if parent.kind() == "variable_declarator"
            && parent.child_by_field_name("value") == Some(cur)
        {
            let pat = parent.child_by_field_name("name")?;
            return Some(super::docs::truncate(
                &super::docs::collapse_ws(text(source, pat)),
                60,
            ));
        } else {
            return None;
        }
    }
    None
}

/// Compact static return-shape summary for custom hooks (ADR 0004).
pub(super) fn extract_hook_returns(source: &str, body: Node) -> Option<String> {
    let mut shapes = Vec::new();
    if body.kind() == "statement_block" {
        collect_hook_returns(source, body, &mut shapes);
    } else {
        shapes.push(format_return_shape(source, body));
    }
    let mut unique = Vec::new();
    for s in shapes {
        if !s.is_empty() && !unique.contains(&s) {
            unique.push(s);
        }
    }
    if unique.is_empty() {
        None
    } else {
        Some(super::docs::truncate(&unique.join(" | "), 100))
    }
}

fn collect_hook_returns(source: &str, node: Node, out: &mut Vec<String>) {
    if is_scope_boundary(node) {
        return;
    }
    if node.kind() == "return_statement" {
        if let Some(expr) = node.named_child(0) {
            out.push(format_return_shape(source, expr));
        }
        return;
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        collect_hook_returns(source, child, out);
    }
}

fn format_return_shape(source: &str, expr: Node) -> String {
    let expr = unwrap_expr(expr);
    match expr.kind() {
        "object" => {
            let mut keys = Vec::new();
            let mut cursor = expr.walk();
            for member in expr.named_children(&mut cursor) {
                match member.kind() {
                    "shorthand_property_identifier" => {
                        keys.push(text(source, member).to_string());
                    }
                    "pair" => {
                        if let Some(k) = member.child_by_field_name("key") {
                            keys.push(super::docs::collapse_ws(text(source, k)));
                        }
                    }
                    "method_definition" => {
                        if let Some(n) = member.child_by_field_name("name") {
                            keys.push(text(source, n).to_string());
                        }
                    }
                    "spread_element" => {
                        keys.push(super::docs::collapse_ws(text(source, member)));
                    }
                    _ => {}
                }
            }
            if keys.is_empty() {
                "{}".to_string()
            } else {
                format!("{{ {} }}", keys.join(", "))
            }
        }
        "array" => {
            let mut elems = Vec::new();
            let mut cursor = expr.walk();
            for el in expr.named_children(&mut cursor) {
                if el.kind() != "comment" {
                    elems.push(super::docs::collapse_ws(text(source, el)));
                }
            }
            format!("[{}]", elems.join(", "))
        }
        _ => super::docs::truncate(&super::docs::collapse_ws(text(source, expr)), 80),
    }
}

/// Collects JSX `on[A-Z]*` event prop facts attributed to a component body
/// (without descending into nested functions or classes).
pub(super) fn extract_jsx_events(source: &str, body: Node) -> Vec<EventFact> {
    let mut out = Vec::new();
    collect_jsx_event_facts(source, body, &mut out);
    out
}

fn collect_jsx_event_facts(source: &str, node: Node, out: &mut Vec<EventFact>) {
    if is_scope_boundary(node) {
        return;
    }
    if node.kind() == "jsx_attribute" {
        if let (Some(name_node), Some(val_node)) = (node.named_child(0), node.named_child(1)) {
            let prop = text(source, name_node);
            if is_jsx_event_prop(prop)
                && val_node.kind() == "jsx_expression"
                && let Some(expr) = val_node.named_child(0).map(unwrap_expr)
            {
                let inline = super::is_function_value(expr);
                let handler =
                    super::docs::truncate(&super::docs::collapse_ws(text(source, expr)), 60);
                out.push(EventFact {
                    prop: prop.to_string(),
                    handler,
                    line: node.start_position().row + 1,
                    inline,
                });
            }
        }
        return;
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        collect_jsx_event_facts(source, child, out);
    }
}

/// Collects identifier names wired directly to JSX `on[A-Z]*` attributes in `body`
/// (without descending into nested functions or classes).
pub(super) fn jsx_event_handlers(source: &str, body: Node) -> HashSet<String> {
    extract_jsx_events(source, body)
        .into_iter()
        .filter(|e| !e.inline && e.handler.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$'))
        .map(|e| e.handler)
        .collect()
}

fn has_prefix_upper(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .and_then(|rest| rest.chars().next())
        .is_some_and(|c| c.is_ascii_uppercase())
}

pub(super) fn is_jsx_event_prop(name: &str) -> bool {
    has_prefix_upper(name, "on")
}

pub(super) fn is_jsx_render_prop(name: &str) -> bool {
    name == "render" || has_prefix_upper(name, "render")
}

pub(super) fn is_hoc_name(name: &str) -> bool {
    has_prefix_upper(name, "with")
}

/// Collects local `useState` setter binding names declared directly in `body`
/// (`const [value, setValue] = useState(...)`), without entering nested scopes.
pub(super) fn collect_state_setters(source: &str, imports: &ImportInfo, body: Node) -> HashSet<String> {
    let mut out = HashSet::new();
    collect_state_setters_in(source, imports, body, &mut out);
    out
}

fn collect_state_setters_in(
    source: &str,
    imports: &ImportInfo,
    node: Node,
    out: &mut HashSet<String>,
) {
    if is_scope_boundary(node) {
        return;
    }
    if node.kind() == "variable_declarator"
        && let (Some(pat), Some(val)) = (
            node.child_by_field_name("name"),
            node.child_by_field_name("value").map(unwrap_expr),
        )
        && pat.kind() == "array_pattern"
        && val.kind() == "call_expression"
        && imports
            .match_react_call(source, val, &["useState"])
            .is_some()
        && let Some(setter) = pat.named_child(1)
        && setter.kind() == "identifier"
    {
        out.insert(text(source, setter).to_string());
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        collect_state_setters_in(source, imports, child, out);
    }
}

/// Extracts a wrapped component reference from `memo(Card)`, `forwardRef(Card)`,
/// or `withAuth(Card)` (recursing through nested wrappers). Returns the target
/// node and the innermost wrapper name that directly wraps it.
pub(super) fn hoc_wrapped_target<'t>(
    source: &str,
    imports: &ImportInfo,
    expr: Node<'t>,
) -> Option<(Node<'t>, String)> {
    let expr = unwrap_expr(expr);
    if expr.kind() != "call_expression" {
        return None;
    }
    let wrapper_name = if let Some((name, _)) =
        imports.match_react_call(source, expr, &["memo", "forwardRef"])
    {
        name
    } else {
        let func = expr.child_by_field_name("function")?;
        if func.kind() != "identifier" {
            return None;
        }
        let name = text(source, func);
        if !is_hoc_name(name) {
            return None;
        }
        name.to_string()
    };
    let args = expr.child_by_field_name("arguments")?;
    let mut cursor = args.walk();
    let first = unwrap_expr(
        args.named_children(&mut cursor)
            .find(|a| a.kind() != "comment")?,
    );
    match first.kind() {
        "identifier" | "member_expression" => Some((first, wrapper_name)),
        "call_expression" => hoc_wrapped_target(source, imports, first),
        _ => None,
    }
}

/// Extracts `(specifier, export_name, position_node)` from a `lazy(() => import("./X"))`
/// loader, recognizing `.then(m => ({ default: m.Named }))`.
pub(super) fn lazy_import_target<'t>(
    source: &str,
    loader: Node<'t>,
) -> Option<(String, String, Node<'t>)> {
    let body = loader.child_by_field_name("body")?;
    find_lazy_import(source, body)
}

fn find_lazy_import<'t>(source: &str, node: Node<'t>) -> Option<(String, String, Node<'t>)> {
    if node.kind() == "call_expression" {
        if let Some(func) = node.child_by_field_name("function") {
            if func.kind() == "import"
                && let Some(arg) = node
                    .child_by_field_name("arguments")
                    .and_then(|a| a.named_child(0))
                && let Some(spec) = super::string_value(source, arg)
            {
                return Some((spec, "default".to_string(), arg));
            }
            if func.kind() == "member_expression"
                && let (Some(obj), Some(prop)) = (
                    func.child_by_field_name("object"),
                    func.child_by_field_name("property"),
                )
                && text(source, prop) == "then"
                && let Some((spec, _, pos_node)) = find_lazy_import(source, obj)
            {
                let named = node
                    .child_by_field_name("arguments")
                    .and_then(|a| a.named_child(0))
                    .and_then(|cb| then_default_export_name(source, cb));
                return Some((spec, named.unwrap_or_else(|| "default".to_string()), pos_node));
            }
        }
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if let Some(found) = find_lazy_import(source, child) {
            return Some(found);
        }
    }
    None
}

fn then_default_export_name(source: &str, callback: Node) -> Option<String> {
    let cb = unwrap_expr(callback);
    if !super::is_function_value(cb) {
        return None;
    }
    let param_name = cb
        .child_by_field_name("parameters")
        .and_then(|p| p.named_child(0))
        .and_then(|p| {
            if p.kind() == "identifier" {
                Some(text(source, p))
            } else {
                p.child_by_field_name("pattern")
                    .filter(|n| n.kind() == "identifier")
                    .map(|n| text(source, n))
            }
        })
        .or_else(|| {
            cb.child_by_field_name("parameter")
                .filter(|n| n.kind() == "identifier")
                .map(|n| text(source, n))
        })?;
    let body = cb.child_by_field_name("body")?;
    let expr = if body.kind() == "statement_block" {
        let mut cursor = body.walk();
        let ret = body
            .named_children(&mut cursor)
            .find(|c| c.kind() == "return_statement")?;
        unwrap_expr(ret.named_child(0)?)
    } else {
        unwrap_expr(body)
    };
    if expr.kind() != "object" {
        return None;
    }
    let mut cursor = expr.walk();
    for member in expr.named_children(&mut cursor) {
        if member.kind() != "pair" {
            continue;
        }
        let (Some(key), Some(val)) = (
            member.child_by_field_name("key"),
            member.child_by_field_name("value").map(unwrap_expr),
        ) else {
            continue;
        };
        let key_name = super::string_value(source, key).unwrap_or_else(|| text(source, key).to_string());
        if key_name != "default" {
            continue;
        }
        if val.kind() == "member_expression"
            && let (Some(obj), Some(prop)) = (
                val.child_by_field_name("object"),
                val.child_by_field_name("property"),
            )
            && text(source, obj) == param_name
        {
            return Some(text(source, prop).to_string());
        }
    }
    None
}

pub(super) fn is_event_name(name: &str) -> bool {
    name.strip_prefix("handle")
        .or_else(|| name.strip_prefix("on"))
        .and_then(|rest| rest.chars().next())
        .is_some_and(|c| c.is_ascii_uppercase())
}

pub(super) fn is_hook_name(name: &str) -> bool {
    name == "use"
        || name
            .strip_prefix("use")
            .and_then(|rest| rest.chars().next())
            .is_some_and(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

fn is_pascal_case(name: &str) -> bool {
    name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
}

/// Checks whether a call node is a `useMemo` callback argument (`useMemo(() => ..., deps)`
/// or `<react_ns>.useMemo(...)` / `React.useMemo(...)`).
pub(super) fn is_use_memo_callback(
    function: Node,
    source: &str,
    react_ns: &HashSet<String>,
    use_memo_names: &HashSet<String>,
) -> bool {
    let Some(args) = function.parent().filter(|a| a.kind() == "arguments") else {
        return false;
    };
    let mut cursor = args.walk();
    if args
        .named_children(&mut cursor)
        .find(|a| a.kind() != "comment")
        != Some(function)
    {
        return false;
    }
    let Some(callee) = args
        .parent()
        .filter(|c| c.kind() == "call_expression")
        .and_then(|c| c.child_by_field_name("function"))
    else {
        return false;
    };
    match callee.kind() {
        "identifier" => use_memo_names.contains(text(source, callee)),
        "member_expression" => {
            let (Some(obj), Some(prop)) = (
                callee.child_by_field_name("object"),
                callee.child_by_field_name("property"),
            ) else {
                return false;
            };
            let obj_name = text(source, obj);
            text(source, prop) == "useMemo" && (obj_name == "React" || react_ns.contains(obj_name))
        }
        _ => false,
    }
}

fn qualified_type_parts(node: Node) -> Option<(Node, Node)> {
    match node.kind() {
        "qualified_name" => Some((
            node.child_by_field_name("left")?,
            node.child_by_field_name("right")?,
        )),
        "nested_type_identifier" => Some((
            node.child_by_field_name("module")?,
            node.child_by_field_name("name")?,
        )),
        _ => None,
    }
}
