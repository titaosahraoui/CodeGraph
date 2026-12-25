//! Definitions: functions, `const` arrow functions, classes and their
//! methods, interfaces, plus synthetic nodes for Express routes and test
//! blocks; entry points; the default export.

use super::{
    classify::{self, ImportInfo, WrappedDecl},
    docs, express_route, has_token, imports, is_declaration_file, is_function_value,
    prologue_directive, string_value, test_block, text, type_refs::TypeRefCtx, unparenthesized,
    unwrap_expr,
};
use crate::analyzers::{CalleeExpr, DefinedSymbol, Receiver, SourcePos, text as pos};
use crate::model::{
    Archetype, ArchetypeConfidence, CodeNode, Directive, EdgeKind, EntryKind, EventFact, HookEntry,
    Language, NodeKind, OwnerLabel,
};
use std::collections::{HashMap, HashSet};
use tree_sitter::Node;

/// A Pass 1 site emitted directly from `defs.rs` (exact AST target or
/// declaration-level wrapper/lazy/typeRef target).
pub(super) struct PendingSite {
    pub caller_id: String,
    pub callee: CalleeExpr,
    pub edge_kind: EdgeKind,
    pub position: SourcePos,
    pub detail: Option<String>,
}

/// What runs when a node runs: the code its call sites come from.
pub(super) enum Body<'t> {
    /// No code (an interface method, an overload with no implementation).
    None,
    /// A function-like node: its `body` field.
    Function(Node<'t>),
    /// A file's top-level code.
    Module(Node<'t>),
    /// An Express route's handlers, in order: references are wired,
    /// inline functions run as part of the route.
    Route {
        verb: String,
        handlers: Vec<Node<'t>>,
    },
}

pub(super) struct Definitions<'t> {
    /// Each symbol, in source order, with its body.
    pub definitions: Vec<(DefinedSymbol, Body<'t>)>,
    /// Syntax nodes that are (or hold) separate definitions: the call walk
    /// of an enclosing body does not enter them.
    pub boundaries: HashSet<usize>,
    pub default_export: Option<String>,
    pub imports: ImportInfo,
    /// Top-level `Router()` variable names mapped to their `CodeNode.id`.
    pub router_nodes: HashMap<String, String>,
    /// See `FileAnalysis::wiring_values`.
    pub wiring_values: Vec<String>,
    /// Syntactic `wire` / `typeRef` sites emitted during definition collection.
    pub extra_sites: Vec<PendingSite>,
}

pub(super) fn collect<'t>(rel_path: &str, source: &str, root: Node<'t>) -> Definitions<'t> {
    let bindings = imports::collect(source, root);
    let import_info = ImportInfo::from_bindings(&bindings);
    let mut collector = Collector {
        rel_path,
        source,
        imports: import_info,
        out: Vec::new(),
        boundaries: HashSet::new(),
        used_ids: HashSet::new(),
        signatures: HashMap::new(),
        default_export: None,
        named_exports: HashSet::new(),
        default_exports: HashSet::new(),
        express_receivers: HashSet::new(),
        router_nodes: HashMap::new(),
        wiring_values: Vec::new(),
        extra_sites: Vec::new(),
        next_route: is_next_route_file(rel_path),
        file_directive: prologue_directive(source, root),
        is_dts: is_declaration_file(rel_path),
    };
    collector.walk(root, &Scope::default());
    let named_exports = collector.named_exports;
    let default_exports = collector.default_exports;
    let mut defs = Definitions {
        definitions: collector.out,
        boundaries: collector.boundaries,
        default_export: collector.default_export,
        imports: collector.imports,
        router_nodes: collector.router_nodes,
        wiring_values: collector.wiring_values,
        extra_sites: collector.extra_sites,
    };
    apply_export_clauses(&mut defs, &named_exports, &default_exports);
    mark_pages_api_default(rel_path, &mut defs);
    apply_anonymous_default_labels(rel_path, &mut defs);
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
            display_label: Some("module init".to_string()),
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
            python: None,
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

/// Next.js App Router URL path for `app/**/route.{ts,js,…}`, dropping `(routeGroup)` folders.
fn next_app_route_path(rel_path: &str) -> Option<String> {
    let parts: Vec<&str> = rel_path.split('/').collect();
    let file = *parts.last()?;
    if file.split('.').next() != Some("route") {
        return None;
    }
    let dir_parts = &parts[..parts.len() - 1];
    let app_idx = dir_parts.iter().rposition(|&d| d == "app")?;
    let segs: Vec<&str> = dir_parts[app_idx + 1..]
        .iter()
        .copied()
        .filter(|s| !(s.starts_with('(') && s.ends_with(')')))
        .collect();
    if segs.is_empty() {
        Some("/".to_string())
    } else {
        Some(format!("/{}", segs.join("/")))
    }
}

/// Next.js Pages API URL path for `pages/api/**`.
fn next_pages_api_path(rel_path: &str) -> Option<String> {
    let parts: Vec<&str> = rel_path.split('/').collect();
    let pages_idx = parts.windows(2).position(|w| w == ["pages", "api"])?;
    let mut segs: Vec<&str> = parts[pages_idx + 1..].to_vec();
    let last = segs.pop()?;
    let stem = last.split('.').next().unwrap_or(last);
    if stem != "index" {
        segs.push(stem);
    }
    Some(format!("/{}", segs.join("/")))
}

/// Display label for anonymous `export default`: `default (<stem>)` or
/// `default (<parent>/<stem>)` for generic `index`/`page`/`layout`/`route`.
fn anonymous_default_label(rel_path: &str) -> String {
    let mut parts: Vec<&str> = rel_path.split('/').collect();
    let file = parts.pop().unwrap_or(rel_path);
    let stem = file.split('.').next().unwrap_or(file);
    if matches!(stem, "index" | "page" | "layout" | "route")
        && let Some(parent) = parts.last()
        && !parent.is_empty()
    {
        return format!("default ({parent}/{stem})");
    }
    format!("default ({stem})")
}

const NEXT_VERBS: &[&str] = &["GET", "POST", "PUT", "DELETE", "PATCH", "HEAD", "OPTIONS"];

#[derive(Clone, Default)]
struct Scope {
    prefix: Vec<String>,
    /// Owning class, interface, or object-literal container name, inside its body.
    owner: Option<String>,
    /// Node id of that owner or enclosing TS `namespace`.
    owner_id: Option<String>,
    /// Display owner metadata attached to nested symbols (ADR 0003).
    owner_label: Option<OwnerLabel>,
    enclosing_fn: Option<String>,
    /// Directly inside an `export` statement.
    exported: bool,
    /// Directly inside an `export default` statement.
    default_exported: bool,
    /// Inside an `ambient_declaration` (`declare …`).
    ambient: bool,
    /// Identifier names wired directly to JSX `on[A-Z]*` attributes in the enclosing function.
    event_handlers: HashSet<String>,
    /// Generic type parameter names in scope from enclosing classes/interfaces.
    tparams: HashSet<String>,
}

impl Scope {
    fn nested_with_owner(
        &self,
        segment: &str,
        owner_label: OwnerLabel,
        enclosing_fn: Option<String>,
    ) -> Self {
        let mut prefix = self.prefix.clone();
        prefix.push(segment.to_string());
        Self {
            prefix,
            owner: None,
            owner_id: None,
            owner_label: Some(owner_label),
            enclosing_fn: enclosing_fn.or_else(|| self.enclosing_fn.clone()),
            exported: false,
            default_exported: false,
            ambient: self.ambient,
            event_handlers: HashSet::new(),
            tparams: self.tparams.clone(),
        }
    }

    fn exported(&self, is_default: bool) -> Self {
        Self {
            exported: true,
            default_exported: is_default,
            ..self.clone()
        }
    }

    fn ambient(&self) -> Self {
        Self {
            ambient: true,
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
    imports: ImportInfo,
    out: Vec<(DefinedSymbol, Body<'t>)>,
    boundaries: HashSet<usize>,
    used_ids: HashSet<String>,
    /// Ids of overload signatures still waiting for their implementation →
    /// `(index into out, declared overload signature count)`.
    signatures: HashMap<String, (usize, usize)>,
    default_export: Option<String>,
    named_exports: HashSet<String>,
    default_exports: HashSet<String>,
    /// Top-level identifiers initialized by `express()` / `Router()` imported from `"express"`.
    express_receivers: HashSet<String>,
    /// Top-level `Router()` identifiers mapped to their `CodeNode.id` for `router -> route/use` wiring.
    router_nodes: HashMap<String, String>,
    wiring_values: Vec<String>,
    extra_sites: Vec<PendingSite>,
    next_route: bool,
    file_directive: Option<Directive>,
    is_dts: bool,
}

/// What a new node is.
struct NodeSpec<'a> {
    name: &'a str,
    kind: NodeKind,
    entry_kind: Option<EntryKind>,
    display_label: Option<String>,
    archetype: Option<Archetype>,
    archetype_confidence: Option<ArchetypeConfidence>,
    summary: Option<String>,
    deprecated: Option<String>,
    signature: Option<String>,
    is_async: Option<bool>,
    directive: Option<Directive>,
    is_ambient: bool,
    hooks: Vec<HookEntry>,
    returns: Option<String>,
    events: Vec<EventFact>,
}

impl<'a> NodeSpec<'a> {
    fn plain(name: &'a str, kind: NodeKind) -> Self {
        Self {
            name,
            kind,
            entry_kind: None,
            display_label: None,
            archetype: None,
            archetype_confidence: None,
            summary: None,
            deprecated: None,
            signature: None,
            is_async: None,
            directive: None,
            is_ambient: false,
            hooks: Vec::new(),
            returns: None,
            events: Vec::new(),
        }
    }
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
            "ambient_declaration" => {
                let ambient = scope.ambient();
                self.walk(node, &ambient);
            }
            "function_declaration" | "generator_function_declaration" => {
                if let Some(name) = node.child_by_field_name("name") {
                    let name = self.text(name);
                    self.function(node, name, scope);
                }
            }
            "function_signature" => self.signature(node, scope),
            "class_declaration" | "abstract_class_declaration" | "class" => self.class(node, scope),
            "interface_declaration" => self.interface(node, scope),
            "type_alias_declaration" => self.type_alias(node, scope),
            "enum_declaration" => self.enum_decl(node, scope),
            "internal_module" | "module" => self.namespace(node, scope),
            "lexical_declaration" | "variable_declaration" => self.lexical(node, scope),
            "call_expression" => self.call(node, scope),
            _ => self.walk(node, scope),
        }
    }

    fn is_ambient(&self, item: Node, scope: &Scope) -> bool {
        self.is_dts || scope.ambient || has_token(item, "declare")
    }

    fn runtime_directive(&self, item: Node, scope: &Scope, fn_body: Option<Node>) -> Option<Directive> {
        if self.is_ambient(item, scope) {
            return None;
        }
        let local = fn_body.and_then(|b| prologue_directive(self.source, b));
        local.or(self.file_directive)
    }

    fn type_ref_ctx<'a>(
        &'a mut self,
        caller_id: String,
        outer_tparams: &HashSet<String>,
        is_component: bool,
    ) -> TypeRefCtx<'a>
    where
        's: 'a,
    {
        TypeRefCtx::new(
            self.source,
            &self.imports,
            caller_id,
            outer_tparams,
            is_component,
            &mut self.extra_sites,
        )
    }

    fn export(&mut self, node: Node<'t>, scope: &Scope) {
        let is_default = has_token(node, "default");
        let is_reexport = node.child_by_field_name("source").is_some();
        let exported = scope.exported(is_default);
        if let Some(declaration) = node.child_by_field_name("declaration") {
            if is_default && let Some(name) = declaration.child_by_field_name("name") {
                self.default_export = Some(self.text(name).to_string());
            }
            self.visit(declaration, &exported);
            return;
        }
        if is_reexport {
            return;
        }
        let Some(value) = node.child_by_field_name("value") else {
            // `export { a, b as default }` / `export type { T }`.
            self.export_clause(node);
            return;
        };
        if !is_default {
            return self.walk(node, scope);
        }
        let value = super::unparenthesized(value);
        match value.kind() {
            "identifier" => {
                let name = self.text(value).to_string();
                self.default_export = Some(name.clone());
                self.default_exports.insert(name);
            }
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
            _ => {
                if let Some(wrapped) = classify::unwrap_wrapper(self.source, &self.imports, value)
                {
                    match wrapped {
                        WrappedDecl::Component {
                            inner_fn,
                            confidence,
                        } => {
                            let name = inner_fn
                                .and_then(|f| f.child_by_field_name("name"))
                                .map(|n| self.text(n))
                                .unwrap_or("default");
                            self.default_export = Some(name.to_string());
                            self.wrapped_component(node, inner_fn, name, confidence, &exported);
                            if inner_fn.is_none() {
                                self.boundaries.insert(value.id());
                                // Top-level `export default memo(Card)` emits `module init -> Card` (ADR 0005).
                                self.push_hoc_wire(
                                    format!("{}::<module>", self.rel_path),
                                    value,
                                );
                            }
                            return;
                        }
                        WrappedDecl::LazyComponent {
                            inner_fn,
                            confidence,
                        } => {
                            self.default_export = Some("default".to_string());
                            self.lazy_component(node, inner_fn, "default", confidence, &exported);
                            return;
                        }
                        WrappedDecl::Callback { .. } => {}
                    }
                }
                if scope.top_level() {
                    let mod_id = format!("{}::<module>", self.rel_path);
                    self.type_ref_ctx(mod_id.clone(), &scope.tparams, false)
                        .value_decl(None, Some(value));
                    if self.push_hoc_wire(mod_id, value) {
                        return;
                    }
                }
                self.walk(node, scope);
            }
        }
    }

    fn export_clause(&mut self, node: Node<'t>) {
        let mut cursor = node.walk();
        for clause in node.named_children(&mut cursor) {
            if clause.kind() != "export_clause" {
                continue;
            }
            let mut inner = clause.walk();
            for spec in clause.named_children(&mut inner) {
                let Some(name_node) = spec.child_by_field_name("name") else {
                    continue;
                };
                let name = self.text(name_node).to_string();
                let alias = spec.child_by_field_name("alias").map(|a| self.text(a));
                if alias == Some("default") {
                    self.default_export = Some(name.clone());
                    self.default_exports.insert(name);
                } else {
                    self.named_exports.insert(name);
                }
            }
        }
    }

    /// `const f = () => {..}` / `const f = function () {..}` become functions;
    /// top-level `const` (and exported/ambient `let`/`var`) become `value` nodes
    /// (with object-literal method children when initialized to an object).
    fn lexical(&mut self, node: Node<'t>, scope: &Scope) {
        let is_const = has_token(node, "const");
        let is_ambient = self.is_ambient(node, scope);
        let emit_value = scope.enclosing_fn.is_none() && (is_const || scope.exported || is_ambient);
        let mut cursor = node.walk();
        for declarator in node.named_children(&mut cursor) {
            if declarator.kind() != "variable_declarator" {
                continue;
            }
            let Some(name_node) = declarator.child_by_field_name("name") else {
                self.walk(declarator, scope);
                continue;
            };
            let raw_value = declarator.child_by_field_name("value");
            let value = raw_value.map(super::unparenthesized);
            let decl_type = declarator.child_by_field_name("type");
            if is_const
                && name_node.kind() == "identifier"
                && let Some(v) = value
                && is_function_value(v)
            {
                let name = self.text(name_node);
                // Line range from the declaration: where servers point.
                self.function_at_typed(node, v, name, decl_type, None, scope);
            } else if is_const
                && name_node.kind() == "identifier"
                && let Some(raw_v) = raw_value
                && let Some(wrapped) = classify::unwrap_wrapper(self.source, &self.imports, raw_v)
            {
                let name = self.text(name_node);
                match wrapped {
                    WrappedDecl::Component {
                        inner_fn,
                        confidence,
                    } => {
                        let id =
                            self.wrapped_component(node, inner_fn, name, confidence, scope);
                        if inner_fn.is_none()
                            && self.push_hoc_wire(id, raw_v)
                        {
                            self.boundaries.insert(raw_v.id());
                        }
                    }
                    WrappedDecl::Callback { inner_fn, .. } => {
                        let is_handler = classify::is_event_name(name)
                            || scope.event_handlers.contains(name);
                        let archetype = is_handler.then_some(Archetype::Handler);
                        let conf = is_handler.then_some(ArchetypeConfidence::Heuristic);
                        if let Some(f) = inner_fn {
                            self.function_at_typed(
                                node,
                                f,
                                name,
                                decl_type,
                                Some((archetype, conf)),
                                scope,
                            );
                        } else {
                            let doc = docs::extract_doc(self.source, node);
                            self.push(
                                node,
                                NodeSpec {
                                    archetype,
                                    archetype_confidence: conf,
                                    summary: doc.summary,
                                    deprecated: doc.deprecated,
                                    signature: docs::value_type_annotation(self.source, declarator),
                                    is_async: Some(false),
                                    directive: self.runtime_directive(node, scope, None),
                                    is_ambient,
                                    ..NodeSpec::plain(name, NodeKind::Function)
                                },
                                scope,
                                Body::None,
                            );
                        }
                    }
                    WrappedDecl::LazyComponent {
                        inner_fn,
                        confidence,
                    } if scope.enclosing_fn.is_none() => {
                        self.lazy_component(node, inner_fn, name, confidence, scope);
                    }
                    WrappedDecl::LazyComponent { .. } => self.walk(declarator, scope),
                }
            } else if emit_value && name_node.kind() == "identifier" {
                let name = self.text(name_node);
                let is_express =
                    raw_value.is_some_and(|v| self.imports.is_express_factory(self.source, v));
                if is_express {
                    self.express_receivers.insert(name.to_string());
                }
                let doc = docs::extract_doc(self.source, node);
                let signature = docs::value_type_annotation(self.source, declarator);
                let directive = self.runtime_directive(node, scope, None);
                let (archetype, archetype_confidence) =
                    classify::classify_value(self.source, &self.imports, raw_value);
                let id = self.push(
                    node,
                    NodeSpec {
                        archetype,
                        archetype_confidence,
                        summary: doc.summary,
                        deprecated: doc.deprecated,
                        signature,
                        directive,
                        is_ambient,
                        ..NodeSpec::plain(name, NodeKind::Value)
                    },
                    scope,
                    Body::None,
                );
                let is_router =
                    raw_value.is_some_and(|v| self.imports.is_router_factory(self.source, v));
                if scope.top_level() && is_router {
                    self.router_nodes.insert(name.to_string(), id.clone());
                }
                if let Some(v) = raw_value {
                    let wraps = self.push_hoc_wire(id.clone(), v);
                    if archetype.is_none() && (is_express || is_router || wraps) {
                        self.wiring_values.push(id.clone());
                    }
                    self.type_ref_ctx(id.clone(), &scope.tparams, false)
                        .value_decl(decl_type, Some(v));
                    let unwrapped = unwrap_expr(v);
                    if unwrapped.kind() == "object" {
                        self.object_methods(unwrapped, name, id, scope);
                    } else {
                        self.walk(v, scope);
                    }
                } else if decl_type.is_some() {
                    self.type_ref_ctx(id, &scope.tparams, false)
                        .value_decl(decl_type, None);
                }
            } else {
                self.walk(declarator, scope);
            }
        }
    }

    fn object_methods(&mut self, obj: Node<'t>, owner_name: &str, owner_id: String, scope: &Scope) {
        let mut inner = scope.nested_with_owner(
            owner_name,
            OwnerLabel {
                label: owner_name.to_string(),
                kind: Some(NodeKind::Value),
            },
            None,
        );
        inner.owner = Some(owner_name.to_string());
        inner.owner_id = Some(owner_id);
        let mut cursor = obj.walk();
        for member in obj.named_children(&mut cursor) {
            match member.kind() {
                "method_definition" => {
                    if let Some(m) = member.child_by_field_name("name") {
                        self.function(member, self.text(m), &inner);
                    }
                }
                "pair" => {
                    let (Some(key), Some(val)) = (
                        member.child_by_field_name("key"),
                        member.child_by_field_name("value"),
                    ) else {
                        continue;
                    };
                    let val = super::unparenthesized(val);
                    if is_function_value(val) {
                        self.function_at(member, val, self.text(key), &inner);
                    } else {
                        self.walk(val, scope);
                    }
                }
                _ => {}
            }
        }
    }

    fn push_hoc_wire(&mut self, caller_id: String, expr: Node<'t>) -> bool {
        let Some((target, wrapper_name)) =
            classify::hoc_wrapped_target(self.source, &self.imports, expr)
        else {
            return false;
        };
        let Some((callee, pos_node)) = ref_expr(self.source, target) else {
            return false;
        };
        self.extra_sites.push(PendingSite {
            caller_id,
            callee,
            edge_kind: EdgeKind::Wire,
            position: pos::pos_of(self.source, pos_node.start_byte()),
            detail: Some(wrapper_name),
        });
        true
    }

    fn wrapped_component(
        &mut self,
        item: Node<'t>,
        inner_fn: Option<Node<'t>>,
        name: &str,
        confidence: ArchetypeConfidence,
        scope: &Scope,
    ) -> String {
        if let Some(f) = inner_fn {
            self.function_at_typed(
                item,
                f,
                name,
                None,
                Some((Some(Archetype::Component), Some(confidence))),
                scope,
            )
        } else {
            let doc = docs::extract_doc(self.source, item);
            self.push(
                item,
                NodeSpec {
                    archetype: Some(Archetype::Component),
                    archetype_confidence: Some(confidence),
                    summary: doc.summary,
                    deprecated: doc.deprecated,
                    is_async: Some(false),
                    directive: self.runtime_directive(item, scope, None),
                    is_ambient: self.is_ambient(item, scope),
                    ..NodeSpec::plain(name, NodeKind::Function)
                },
                scope,
                Body::None,
            )
        }
    }

    fn lazy_component(
        &mut self,
        item: Node<'t>,
        inner_fn: Option<Node<'t>>,
        name: &str,
        confidence: ArchetypeConfidence,
        scope: &Scope,
    ) {
        if let Some(f) = inner_fn {
            self.boundaries.insert(f.id());
        }
        let doc = docs::extract_doc(self.source, item);
        let id = self.push(
            item,
            NodeSpec {
                archetype: Some(Archetype::Component),
                archetype_confidence: Some(confidence),
                summary: doc.summary,
                deprecated: doc.deprecated,
                directive: self.runtime_directive(item, scope, None),
                is_ambient: self.is_ambient(item, scope),
                ..NodeSpec::plain(name, NodeKind::Value)
            },
            scope,
            Body::None,
        );
        if let Some(loader) = inner_fn
            && let Some((specifier, export_name, pos_node)) =
                classify::lazy_import_target(self.source, loader)
        {
            self.extra_sites.push(PendingSite {
                caller_id: id,
                callee: CalleeExpr::ModuleExport {
                    specifier,
                    export_name,
                },
                edge_kind: EdgeKind::Wire,
                position: pos::pos_of(self.source, pos_node.start_byte()),
                detail: Some("lazy".to_string()),
            });
        }
    }

    fn type_alias(&mut self, item: Node<'t>, scope: &Scope) {
        self.boundaries.insert(item.id());
        let Some(name_node) = item.child_by_field_name("name") else {
            return;
        };
        let doc = docs::extract_doc(self.source, item);
        let signature = docs::type_alias_signature(self.source, item);
        let is_ambient = self.is_ambient(item, scope);
        let id = self.push(
            item,
            NodeSpec {
                summary: doc.summary,
                deprecated: doc.deprecated,
                signature,
                is_ambient,
                ..NodeSpec::plain(self.text(name_node), NodeKind::TypeAlias)
            },
            scope,
            Body::None,
        );
        self.type_ref_ctx(id, &scope.tparams, false)
            .type_alias_decl(item);
    }

    fn enum_decl(&mut self, item: Node<'t>, scope: &Scope) {
        self.boundaries.insert(item.id());
        let Some(name_node) = item.child_by_field_name("name") else {
            return;
        };
        let doc = docs::extract_doc(self.source, item);
        let signature = docs::enum_signature(self.source, item);
        let is_ambient = self.is_ambient(item, scope);
        self.push(
            item,
            NodeSpec {
                summary: doc.summary,
                deprecated: doc.deprecated,
                signature,
                is_ambient,
                ..NodeSpec::plain(self.text(name_node), NodeKind::Enum)
            },
            scope,
            Body::None,
        );
    }

    fn namespace(&mut self, item: Node<'t>, scope: &Scope) {
        let Some(name_node) = item.child_by_field_name("name") else {
            return;
        };
        let raw_name = self.text(name_node);
        let name = string_value(self.source, name_node).unwrap_or_else(|| raw_name.to_string());
        let doc = docs::extract_doc(self.source, item);
        let is_ambient = self.is_ambient(item, scope);
        let directive = self.runtime_directive(item, scope, None);
        let id = self.push(
            item,
            NodeSpec {
                summary: doc.summary,
                deprecated: doc.deprecated,
                directive,
                is_ambient,
                ..NodeSpec::plain(&name, NodeKind::Module)
            },
            scope,
            Body::None,
        );
        if let Some(body) = item.child_by_field_name("body") {
            let mut inner = scope.nested_with_owner(
                &name,
                OwnerLabel {
                    label: name.clone(),
                    kind: Some(NodeKind::Module),
                },
                None,
            );
            inner.owner_id = Some(id);
            inner.ambient = is_ambient;
            self.walk(body, &inner);
        }
    }

    fn function(&mut self, item: Node<'t>, name: &str, scope: &Scope) {
        self.function_at(item, item, name, scope);
    }

    /// A function node spanning `item`, whose code is `function`'s body.
    fn function_at(&mut self, item: Node<'t>, function: Node<'t>, name: &str, scope: &Scope) {
        self.function_at_typed(item, function, name, None, None, scope);
    }

    fn function_at_typed(
        &mut self,
        item: Node<'t>,
        function: Node<'t>,
        name: &str,
        declarator_type: Option<Node<'t>>,
        override_archetype: Option<(Option<Archetype>, Option<ArchetypeConfidence>)>,
        scope: &Scope,
    ) -> String {
        self.boundaries.insert(function.id());
        let kind = match scope.owner {
            Some(_) => NodeKind::Method,
            None => NodeKind::Function,
        };
        let entry_kind = self.function_entry(name, kind, scope);
        let display_label = self.route_display_label(name, entry_kind, scope);
        let doc = docs::extract_doc(self.source, item);
        let signature = docs::function_signature(self.source, function);
        let is_ambient = self.is_ambient(item, scope);
        let fn_body = function.child_by_field_name("body");
        let directive = self.runtime_directive(item, scope, fn_body);
        let (archetype, archetype_confidence) = override_archetype.unwrap_or_else(|| {
            classify::classify_function(
                self.source,
                &self.imports,
                name,
                kind,
                function,
                declarator_type,
                entry_kind,
                scope.event_handlers.contains(name),
            )
        });
        let (hooks, returns, events) = if let Some(body) = fn_body {
            let hooks = if matches!(archetype, Some(Archetype::Component | Archetype::Hook)) {
                classify::extract_hooks(self.source, &self.imports, body)
            } else {
                Vec::new()
            };
            let returns = if archetype == Some(Archetype::Hook) {
                classify::extract_hook_returns(self.source, body)
            } else {
                None
            };
            let events = if archetype == Some(Archetype::Component) {
                classify::extract_jsx_events(self.source, body)
            } else {
                Vec::new()
            };
            (hooks, returns, events)
        } else {
            (Vec::new(), None, Vec::new())
        };
        let id = self.push(
            item,
            NodeSpec {
                entry_kind,
                display_label,
                archetype,
                archetype_confidence,
                summary: doc.summary,
                deprecated: doc.deprecated,
                signature,
                is_async: Some(has_token(function, "async")),
                directive,
                is_ambient,
                hooks,
                returns,
                events,
                ..NodeSpec::plain(name, kind)
            },
            scope,
            Body::Function(function),
        );
        let mut ty_ctx = self.type_ref_ctx(
            id.clone(),
            &scope.tparams,
            archetype == Some(Archetype::Component),
        );
        ty_ctx.function_sig(function, declarator_type);
        let fn_tparams = ty_ctx.into_tparams();
        if let Some(body) = fn_body {
            let mut nested_scope = scope.clone();
            nested_scope.tparams = fn_tparams;
            self.walk_nested(body, name, kind, id.clone(), &nested_scope);
        }
        id
    }

    fn route_display_label(
        &self,
        name: &str,
        entry_kind: Option<EntryKind>,
        scope: &Scope,
    ) -> Option<String> {
        if entry_kind == Some(EntryKind::Route)
            && self.next_route
            && scope.top_level()
            && !scope.default_exported
        {
            return next_app_route_path(self.rel_path).map(|p| format!("{name} {p}"));
        }
        None
    }

    /// Next.js route handlers among a file's exported functions (ignoring `default`).
    fn function_entry(&self, name: &str, kind: NodeKind, scope: &Scope) -> Option<EntryKind> {
        let exported_fn = kind == NodeKind::Function
            && scope.top_level()
            && scope.exported
            && !scope.default_exported;
        let next_verb = self.next_route && NEXT_VERBS.contains(&name);
        (exported_fn && next_verb).then_some(EntryKind::Route)
    }

    /// Definitions inside the body of the node `id` named `name`.
    fn walk_nested(
        &mut self,
        body: Node<'t>,
        name: &str,
        owner_kind: NodeKind,
        id: String,
        scope: &Scope,
    ) {
        let mut inner = scope.nested_with_owner(
            name,
            OwnerLabel {
                label: name.to_string(),
                kind: Some(owner_kind),
            },
            Some(id),
        );
        inner.event_handlers = classify::jsx_event_handlers(self.source, body);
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
        let is_public = !is_non_public_member(self.source, item);
        if let Some((idx, count)) = self.signatures.get_mut(&id) {
            if is_public {
                *count += 1;
                self.out[*idx].0.node.overload_count = (*count >= 2).then_some(*count);
            }
            return; // A further overload: the first one already stands for them.
        }
        let entry_kind = self.function_entry(name, kind, scope);
        let display_label = self.route_display_label(name, entry_kind, scope);
        let doc = docs::extract_doc(self.source, item);
        let signature = docs::function_signature(self.source, item);
        let is_ambient = self.is_ambient(item, scope);
        let id = self.push(
            item,
            NodeSpec {
                entry_kind,
                display_label,
                summary: doc.summary,
                deprecated: doc.deprecated,
                signature,
                is_async: Some(has_token(item, "async")),
                is_ambient,
                ..NodeSpec::plain(name, kind)
            },
            scope,
            Body::None,
        );
        self.type_ref_ctx(id.clone(), &scope.tparams, false)
            .function_sig(item, None);
        self.signatures.insert(id, (self.out.len() - 1, usize::from(is_public)));
    }

    fn class(&mut self, item: Node<'t>, scope: &Scope) {
        self.boundaries.insert(item.id());
        let name = match item.child_by_field_name("name") {
            Some(n) => self.text(n),
            None => "default",
        };
        let doc = docs::extract_doc(self.source, item);
        let is_ambient = self.is_ambient(item, scope);
        let directive = self.runtime_directive(item, scope, None);
        let (archetype, archetype_confidence) =
            classify::classify_class(self.source, &self.imports, item);
        let id = self.push(
            item,
            NodeSpec {
                archetype,
                archetype_confidence,
                summary: doc.summary,
                deprecated: doc.deprecated,
                directive,
                is_ambient,
                ..NodeSpec::plain(name, NodeKind::Class)
            },
            scope,
            Body::None,
        );
        let mut ty_ctx = self.type_ref_ctx(
            id.clone(),
            &scope.tparams,
            archetype == Some(Archetype::Component),
        );
        ty_ctx.class_decl(item);
        let class_tparams = ty_ctx.into_tparams();
        let Some(body) = item.child_by_field_name("body") else {
            return;
        };
        let mut inner = scope.nested_with_owner(
            name,
            OwnerLabel {
                label: name.to_string(),
                kind: Some(NodeKind::Class),
            },
            None,
        );
        inner.owner = Some(name.to_string());
        inner.owner_id = Some(id);
        inner.tparams = class_tparams;
        let mut cursor = body.walk();
        for member in body.named_children(&mut cursor) {
            let member_name = member.child_by_field_name("name").map(|n| self.text(n));
            match (member.kind(), member_name) {
                ("method_definition", Some(m)) => self.function(member, m, &inner),
                ("method_signature", Some(_)) => self.signature(member, &inner),
                ("abstract_method_signature", Some(m)) => {
                    let doc = docs::extract_doc(self.source, member);
                    let signature = docs::function_signature(self.source, member);
                    let m_id = self.push(
                        member,
                        NodeSpec {
                            summary: doc.summary,
                            deprecated: doc.deprecated,
                            signature,
                            is_async: Some(has_token(member, "async")),
                            is_ambient,
                            ..NodeSpec::plain(m, NodeKind::Method)
                        },
                        &inner,
                        Body::None,
                    );
                    self.type_ref_ctx(m_id, &inner.tparams, false)
                        .function_sig(member, None);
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
        let doc = docs::extract_doc(self.source, item);
        let is_ambient = self.is_ambient(item, scope);
        let id = self.push(
            item,
            NodeSpec {
                summary: doc.summary,
                deprecated: doc.deprecated,
                is_ambient,
                ..NodeSpec::plain(name, NodeKind::Interface)
            },
            scope,
            Body::None,
        );
        let mut ty_ctx = self.type_ref_ctx(id.clone(), &scope.tparams, false);
        ty_ctx.interface_decl(item);
        let iface_tparams = ty_ctx.into_tparams();
        let Some(body) = item.child_by_field_name("body") else {
            return;
        };
        let mut inner = scope.nested_with_owner(
            name,
            OwnerLabel {
                label: name.to_string(),
                kind: Some(NodeKind::Interface),
            },
            None,
        );
        inner.owner = Some(name.to_string());
        inner.owner_id = Some(id);
        inner.tparams = iface_tparams;
        let mut cursor = body.walk();
        for member in body.named_children(&mut cursor) {
            if member.kind() == "method_signature"
                && member.child_by_field_name("name").is_some()
            {
                self.signature(member, &inner);
            }
        }
    }

    /// Express routes and test blocks become nodes; other calls are
    /// searched for definitions.
    fn call(&mut self, call: Node<'t>, scope: &Scope) {
        if let Some((callback, deps, confidence)) =
            classify::effect_call(self.source, &self.imports, call)
        {
            self.boundaries.insert(callback.id());
            let inner_name = callback.child_by_field_name("name").map(|n| self.text(n));
            let spec_name = inner_name.unwrap_or("effect");
            let display_label = match inner_name {
                Some(n) => Some(n.to_string()),
                None => Some(format!(
                    "effect ({})",
                    classify::format_deps(self.source, deps, true)
                )),
            };
            let fn_body = callback.child_by_field_name("body");
            let id = self.push(
                call,
                NodeSpec {
                    display_label,
                    archetype: Some(Archetype::Effect),
                    archetype_confidence: Some(confidence),
                    is_async: Some(has_token(callback, "async")),
                    directive: self.runtime_directive(call, scope, fn_body),
                    is_ambient: self.is_ambient(call, scope),
                    ..NodeSpec::plain(spec_name, NodeKind::Function)
                },
                scope,
                Body::Function(callback),
            );
            if let Some(parent_id) = scope.enclosing_fn.as_ref() {
                self.extra_sites.push(PendingSite {
                    caller_id: parent_id.clone(),
                    callee: CalleeExpr::Node { id: id.clone() },
                    edge_kind: EdgeKind::Wire,
                    position: pos::pos_of(self.source, call.start_byte()),
                    detail: Some("effect".to_string()),
                });
            }
            if let Some(body) = fn_body {
                self.walk_nested(body, spec_name, NodeKind::Function, id, scope);
            }
            return;
        }
        if let Some(super::ExpressRoute {
            verb,
            path,
            handlers,
        }) = express_route(self.source, call)
        {
            self.boundaries.insert(call.id());
            let receiver_name = call
                .child_by_field_name("function")
                .and_then(|f| f.child_by_field_name("object"))
                .map(|o| self.text(o));
            let route_conf = if receiver_name
                .is_some_and(|r| self.express_receivers.contains(r))
            {
                ArchetypeConfidence::Syntax
            } else {
                ArchetypeConfidence::Heuristic
            };
            let name = format!("{} {path}", verb.to_uppercase());
            let id = self.push(
                call,
                NodeSpec {
                    entry_kind: Some(EntryKind::Route),
                    display_label: Some(name.clone()),
                    archetype: Some(Archetype::Route),
                    archetype_confidence: Some(route_conf),
                    is_async: Some(
                        handlers
                            .iter()
                            .any(|h| is_function_value(*h) && has_token(*h, "async")),
                    ),
                    directive: self.file_directive,
                    ..NodeSpec::plain(&name, NodeKind::Function)
                },
                scope,
                Body::Route {
                    verb,
                    handlers: handlers.clone(),
                },
            );
            if let Some(r) = receiver_name
                && let Some(router_id) = self.router_nodes.get(r)
            {
                self.extra_sites.push(PendingSite {
                    caller_id: router_id.clone(),
                    callee: CalleeExpr::Node { id: id.clone() },
                    edge_kind: EdgeKind::Wire,
                    position: pos::pos_of(self.source, call.start_byte()),
                    detail: Some("route".to_string()),
                });
            }
            let inner = scope.nested_with_owner(
                &name,
                OwnerLabel {
                    label: name.clone(),
                    kind: Some(NodeKind::Function),
                },
                Some(id),
            );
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
            let test_conf = self.imports.test_confidence(self.source, call);
            let id = self.push(
                call,
                NodeSpec {
                    entry_kind: Some(EntryKind::Test),
                    archetype: Some(Archetype::Test),
                    archetype_confidence: Some(test_conf),
                    is_async: Some(has_token(function, "async")),
                    ..NodeSpec::plain(&name, NodeKind::Function)
                },
                scope,
                Body::Function(function),
            );
            if let Some(body) = function.child_by_field_name("body") {
                self.walk_nested(body, &name, NodeKind::Function, id, scope);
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
        if implements_signature && let Some((i, count)) = self.signatures.remove(&id) {
            let (symbol, old_body) = &mut self.out[i];
            symbol.node.line_range.1 = line_range.1;
            if symbol.node.summary.is_none() {
                symbol.node.summary = spec.summary;
            }
            if symbol.node.deprecated.is_none() {
                symbol.node.deprecated = spec.deprecated;
            }
            if symbol.node.signature.is_none() {
                symbol.node.signature = spec.signature;
            }
            if symbol.node.entry_kind.is_none() {
                symbol.node.entry_kind = spec.entry_kind;
                symbol.node.is_entry_point = spec.entry_kind.is_some();
            }
            if symbol.node.display_label.is_none() {
                symbol.node.display_label = spec.display_label;
            }
            if spec.archetype.is_some() {
                symbol.node.archetype = spec.archetype;
                symbol.node.archetype_confidence = spec.archetype_confidence;
            }
            if !spec.hooks.is_empty() {
                symbol.node.hooks = spec.hooks;
            }
            if spec.returns.is_some() {
                symbol.node.returns = spec.returns;
            }
            if !spec.events.is_empty() {
                symbol.node.events = spec.events;
            }
            if count >= 2 {
                symbol.node.overload_count = Some(count);
            }
            symbol.node.is_async = spec.is_async;
            symbol.node.directive = spec.directive;
            symbol.node.is_ambient = Some(spec.is_ambient);
            if scope.exported {
                symbol.node.is_exported = Some(true);
            }
            if scope.default_exported {
                symbol.node.is_default_export = Some(true);
            }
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
                display_label: spec.display_label,
                archetype: spec.archetype,
                archetype_confidence: spec.archetype_confidence,
                is_exported: Some(scope.exported || scope.default_exported),
                is_default_export: Some(scope.default_exported),
                is_async: spec.is_async,
                directive: spec.directive,
                is_ambient: Some(spec.is_ambient),
                summary: spec.summary,
                deprecated: spec.deprecated,
                signature: spec.signature,
                owner_label: scope.owner_label.clone(),
                overload_count: None,
                hooks: spec.hooks,
                returns: spec.returns,
                events: spec.events,
                rust: None,
                owner_status: None,
                owner_candidates: Vec::new(),
                has_outgoing_traversable_edge: None,
                python: None,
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

/// Extracts a `Plain` / `Path` / `this.prop` reference callee and position node.
pub(super) fn ref_expr<'t>(source: &str, node: Node<'t>) -> Option<(CalleeExpr, Node<'t>)> {
    let node = unparenthesized(node);
    match node.kind() {
        "identifier" => Some((
            CalleeExpr::Plain {
                name: text(source, node).to_string(),
            },
            node,
        )),
        "member_expression" => {
            let object = unparenthesized(node.child_by_field_name("object")?);
            let property = node.child_by_field_name("property")?;
            match object.kind() {
                "this" => Some((
                    CalleeExpr::Method {
                        receiver: Receiver::SelfValue,
                        name: text(source, property).to_string(),
                    },
                    property,
                )),
                "identifier" => Some((
                    CalleeExpr::Path {
                        segments: vec![
                            text(source, object).to_string(),
                            text(source, property).to_string(),
                        ],
                    },
                    property,
                )),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Whether a class method signature carries `private` or `protected` accessibility.
fn is_non_public_member(source: &str, item: Node) -> bool {
    let mut cursor = item.walk();
    item.children(&mut cursor).any(|c| {
        c.kind() == "accessibility_modifier" && matches!(text(source, c), "private" | "protected")
    })
}

/// Applies deferred `export { foo }`, `export type { Bar }`, `export { foo as default }`,
/// and `export default foo` clauses to matching top-level symbols in the file.
fn apply_export_clauses(
    defs: &mut Definitions,
    named_exports: &HashSet<String>,
    default_exports: &HashSet<String>,
) {
    for (symbol, _) in &mut defs.definitions {
        if symbol.owner.is_some() || symbol.enclosing_fn.is_some() {
            continue;
        }
        if named_exports.contains(&symbol.name) {
            symbol.node.is_exported = Some(true);
        }
        if default_exports.contains(&symbol.name) {
            symbol.node.is_exported = Some(true);
            symbol.node.is_default_export = Some(true);
        }
    }
}

/// Marks the `pages/api` default export as a route once the whole file is
/// known (`export default handler` may come after `handler`).
fn mark_pages_api_default(rel_path: &str, defs: &mut Definitions) {
    let Some(api_path) = next_pages_api_path(rel_path) else {
        return;
    };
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
            node.archetype = Some(Archetype::Route);
            node.archetype_confidence = Some(ArchetypeConfidence::Syntax);
            node.display_label = Some(format!("ANY {api_path}"));
        }
    }
}

/// Gives anonymous `export default` nodes `default (<stem>)` or
/// `default (<parent>/<stem>)` when no framework route label already applies.
fn apply_anonymous_default_labels(rel_path: &str, defs: &mut Definitions) {
    let label = anonymous_default_label(rel_path);
    for (symbol, _) in &mut defs.definitions {
        let node = &mut symbol.node;
        if symbol.name == "default"
            && symbol.owner.is_none()
            && symbol.enclosing_fn.is_none()
            && node.is_default_export == Some(true)
            && node.display_label.is_none()
        {
            node.display_label = Some(label.clone());
        }
    }
}
