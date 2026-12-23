//! Declaration, signature, heritage, and `satisfies` `typeRef` extraction
//! (ADR 0005). Never descends into function bodies, so `as` casts and local
//! variable annotations are excluded automatically.

use super::classify::ImportInfo;
use super::defs::PendingSite;
use super::{text, unparenthesized};
use crate::analyzers::{CalleeExpr, text as pos};
use crate::model::EdgeKind;
use crate::resolve::TS_BUILTIN_TYPES;
use std::collections::HashSet;
use tree_sitter::Node;

pub(super) struct TypeRefCtx<'s> {
    source: &'s str,
    imports: &'s ImportInfo,
    caller_id: String,
    local_tparams: HashSet<String>,
    is_component: bool,
    out: &'s mut Vec<PendingSite>,
}

impl<'s> TypeRefCtx<'s> {
    pub(super) fn new(
        source: &'s str,
        imports: &'s ImportInfo,
        caller_id: String,
        outer_tparams: &HashSet<String>,
        is_component: bool,
        out: &'s mut Vec<PendingSite>,
    ) -> Self {
        Self {
            source,
            imports,
            caller_id,
            local_tparams: outer_tparams.clone(),
            is_component,
            out,
        }
    }

    /// Collects type parameter names from `node`'s `type_parameters` child
    /// into `local_tparams` and emits `typeRef` edges for their constraints
    /// and defaults.
    pub(super) fn type_params(&mut self, node: Node) {
        let Some(tparams) = node.child_by_field_name("type_parameters") else {
            return;
        };
        let mut cursor = tparams.walk();
        let params: Vec<Node> = tparams
            .named_children(&mut cursor)
            .filter(|c| c.kind() == "type_parameter")
            .collect();
        // Register all names before walking constraints (handles `<A, B extends A>`).
        for p in &params {
            if let Some(name) = p.child_by_field_name("name") {
                self.local_tparams.insert(text(self.source, name).to_string());
            }
        }
        for p in params {
            if let Some(constraint) = p.child_by_field_name("constraint") {
                self.visit_type(constraint, "generic");
            }
            if let Some(default) = p.child_by_field_name("value") {
                self.visit_type(default, "generic");
            }
        }
    }

    pub(super) fn into_tparams(self) -> HashSet<String> {
        self.local_tparams
    }

    /// Emits `typeRef` edges for a function/method/signature's parameters,
    /// optional variable-declarator type (`const Card: FC<CardProps>`), and
    /// return type.
    pub(super) fn function_sig(&mut self, fn_node: Node, declarator_type: Option<Node>) {
        self.type_params(fn_node);
        if let Some(decl_ty) = declarator_type {
            self.visit_type(decl_ty, "type");
        }
        if let Some(params) = fn_node.child_by_field_name("parameters") {
            let mut cursor = params.walk();
            for (idx, param) in params.named_children(&mut cursor).enumerate() {
                let Some(ty) = param.child_by_field_name("type") else {
                    continue;
                };
                let is_props_param = self.is_component && idx == 0 && is_named_props_param(self.source, param);
                let detail = if is_props_param { "Props" } else { "param" };
                self.visit_type(ty, detail);
            }
        }
        if let Some(ret) = fn_node.child_by_field_name("return_type") {
            self.visit_type(ret, "return");
        }
    }

    /// Emits `typeRef` edges for a class's type parameters, `extends` /
    /// `implements` clauses, and field declarations / `satisfies` initializers.
    pub(super) fn class_decl(&mut self, class_node: Node) {
        self.type_params(class_node);
        let mut cursor = class_node.walk();
        for child in class_node.named_children(&mut cursor) {
            if child.kind() != "class_heritage" {
                continue;
            }
            let mut h = child.walk();
            for clause in child.named_children(&mut h) {
                match clause.kind() {
                    "extends_clause" => self.visit_heritage(clause, "extends"),
                    "implements_clause" => self.visit_heritage(clause, "implements"),
                    _ => {}
                }
            }
        }
        if let Some(body) = class_node.child_by_field_name("body") {
            let mut b = body.walk();
            for member in body.named_children(&mut b) {
                if member.kind() != "public_field_definition" {
                    continue;
                }
                if let Some(ty) = member.child_by_field_name("type") {
                    self.visit_type(ty, "field");
                }
                if let Some(val) = member.child_by_field_name("value") {
                    self.satisfies(val);
                }
            }
        }
    }

    /// Emits `typeRef` edges for an interface's type parameters, `extends`
    /// clause, and non-method property/index/call/construct signatures.
    pub(super) fn interface_decl(&mut self, iface_node: Node) {
        self.type_params(iface_node);
        let mut cursor = iface_node.walk();
        for child in iface_node.named_children(&mut cursor) {
            if child.kind() == "extends_type_clause" {
                self.visit_heritage(child, "extends");
            }
        }
        if let Some(body) = iface_node.child_by_field_name("body") {
            self.visit_object_members(body);
        }
    }

    /// Emits `typeRef` edges for a type alias's type parameters and RHS type.
    pub(super) fn type_alias_decl(&mut self, alias_node: Node) {
        self.type_params(alias_node);
        if let Some(value) = alias_node.child_by_field_name("value") {
            if value.kind() == "object_type" {
                self.visit_object_members(value);
            } else {
                self.visit_type(value, "alias");
            }
        }
    }

    /// Emits `typeRef` edges for an emitted `value` node's type annotation and
    /// top-level `satisfies` expression (ignoring `as` casts).
    pub(super) fn value_decl(&mut self, declarator_type: Option<Node>, value: Option<Node>) {
        if let Some(ty) = declarator_type {
            self.visit_type(ty, "type");
        }
        if let Some(val) = value {
            self.satisfies(val);
        }
    }

    /// Emits `typeRef` edges for a `satisfies T` expression (looking through parens).
    fn satisfies(&mut self, expr: Node) {
        let unwrapped = unparenthesized(expr);
        if unwrapped.kind() == "satisfies_expression"
            && let Some(ty) = unwrapped.named_child(1)
        {
            self.visit_type(ty, "satisfies");
        }
    }

    fn visit_object_members(&mut self, body: Node) {
        let mut cursor = body.walk();
        for member in body.named_children(&mut cursor) {
            match member.kind() {
                "method_signature" => {} // Own CodeNode emits its own params/return.
                "property_signature" | "index_signature" => {
                    if let Some(ty) = member.child_by_field_name("type") {
                        self.visit_type(ty, "field");
                    }
                }
                "call_signature" | "construct_signature" => {
                    self.function_sig(member, None);
                }
                _ => self.visit_type(member, "field"),
            }
        }
    }

    /// Walks `extends_clause`, `implements_clause`, or `extends_type_clause`.
    /// Unlike general type positions, `extends_clause` uses value AST nodes
    /// (`identifier`, `member_expression`) for the base class name.
    fn visit_heritage(&mut self, clause: Node, detail: &str) {
        let mut cursor = clause.walk();
        for child in clause.named_children(&mut cursor) {
            match child.kind() {
                "type_arguments" => self.visit_type(child, "generic"),
                "identifier" => self.emit_plain(child, detail),
                "member_expression" => self.emit_member(child, detail),
                _ => self.visit_type(child, detail),
            }
        }
    }

    fn visit_type(&mut self, node: Node, detail: &str) {
        match node.kind() {
            // `typeof x` references a value, not a type/interface/enum.
            "type_query" | "literal_type" | "predefined_type" | "this_type" => {}
            // Inline function type literals can introduce local generic params.
            "function_type" | "constructor_type" => {
                let mut inner = self.local_tparams.clone();
                if let Some(tp) = node.child_by_field_name("type_parameters") {
                    let mut c = tp.walk();
                    for p in tp.named_children(&mut c) {
                        if let Some(name) = p.child_by_field_name("name") {
                            inner.insert(text(self.source, name).to_string());
                        }
                    }
                }
                let prev = std::mem::replace(&mut self.local_tparams, inner);
                let mut c = node.walk();
                for child in node.named_children(&mut c) {
                    self.visit_type(child, detail);
                }
                self.local_tparams = prev;
            }
            "object_type" => self.visit_object_members(node),
            "type_arguments" => {
                let mut cursor = node.walk();
                for child in node.named_children(&mut cursor) {
                    self.visit_type(child, "generic");
                }
            }
            "generic_type" => {
                if let Some(name) = node.child_by_field_name("name") {
                    self.visit_type(name, detail);
                }
                if let Some(args) = node.child_by_field_name("type_arguments") {
                    self.visit_type(args, "generic");
                }
            }
            "type_identifier" => {
                let name = text(self.source, node);
                let eff_detail = if self.is_component
                    && name.ends_with("Props")
                    && matches!(detail, "generic" | "param")
                {
                    "Props"
                } else {
                    detail
                };
                self.emit_plain(node, eff_detail);
            }
            "nested_type_identifier" | "qualified_name" => {
                self.emit_qualified(node, detail);
            }
            _ => {
                let mut cursor = node.walk();
                for child in node.named_children(&mut cursor) {
                    self.visit_type(child, detail);
                }
            }
        }
    }

    fn should_skip_name(&self, name: &str) -> bool {
        self.local_tparams.contains(name)
            || TS_BUILTIN_TYPES.contains(&name)
            || self.imports.is_known_lib_type(name)
    }

    fn emit_plain(&mut self, node: Node, detail: &str) {
        let name = text(self.source, node);
        if self.should_skip_name(name) {
            return;
        }
        self.out.push(PendingSite {
            caller_id: self.caller_id.clone(),
            callee: CalleeExpr::Plain {
                name: name.to_string(),
            },
            edge_kind: EdgeKind::TypeRef,
            position: pos::pos_of(self.source, node.start_byte()),
            detail: Some(detail.to_string()),
        });
    }

    fn emit_path(&mut self, segments: Vec<String>, pos_node: Node, detail: &str) {
        let Some(root) = segments.first() else {
            return;
        };
        if root == "React" || root == "JSX" || self.imports.is_known_lib_ns(root) {
            return;
        }
        self.out.push(PendingSite {
            caller_id: self.caller_id.clone(),
            callee: CalleeExpr::Path { segments },
            edge_kind: EdgeKind::TypeRef,
            position: pos::pos_of(self.source, pos_node.start_byte()),
            detail: Some(detail.to_string()),
        });
    }

    fn emit_member(&mut self, node: Node, detail: &str) {
        let (Some(obj), Some(prop)) = (
            node.child_by_field_name("object"),
            node.child_by_field_name("property"),
        ) else {
            return;
        };
        let mut segments = Vec::new();
        collect_member_segments(self.source, obj, &mut segments);
        if segments.is_empty() {
            return;
        }
        segments.push(text(self.source, prop).to_string());
        self.emit_path(segments, prop, detail);
    }

    fn emit_qualified(&mut self, node: Node, detail: &str) {
        let mut segments = Vec::new();
        let Some(pos_node) = collect_qualified_segments(self.source, node, &mut segments) else {
            return;
        };
        if segments.len() < 2 {
            return;
        }
        self.emit_path(segments, pos_node, detail);
    }
}

fn collect_member_segments(source: &str, node: Node, out: &mut Vec<String>) {
    match node.kind() {
        "identifier" => out.push(text(source, node).to_string()),
        "member_expression" => {
            if let (Some(obj), Some(prop)) = (
                node.child_by_field_name("object"),
                node.child_by_field_name("property"),
            ) {
                collect_member_segments(source, obj, out);
                if !out.is_empty() {
                    out.push(text(source, prop).to_string());
                }
            }
        }
        _ => {}
    }
}

fn collect_qualified_segments<'t>(
    source: &str,
    node: Node<'t>,
    out: &mut Vec<String>,
) -> Option<Node<'t>> {
    match node.kind() {
        "qualified_name" => {
            let left = node.child_by_field_name("left")?;
            let right = node.child_by_field_name("right")?;
            collect_qualified_segments(source, left, out)?;
            out.push(text(source, right).to_string());
            Some(right)
        }
        "nested_type_identifier" => {
            let left = node.child_by_field_name("module")?;
            let right = node.child_by_field_name("name")?;
            collect_qualified_segments(source, left, out)?;
            out.push(text(source, right).to_string());
            Some(right)
        }
        "identifier" | "type_identifier" => {
            out.push(text(source, node).to_string());
            Some(node)
        }
        _ => None,
    }
}

fn is_named_props_param(source: &str, param: Node) -> bool {
    param
        .child_by_field_name("pattern")
        .is_some_and(|pat| pat.kind() == "identifier" && text(source, pat) == "props")
        && param
            .child_by_field_name("type")
            .and_then(|ty| ty.named_child(0))
            .is_some_and(|inner| inner.kind() == "type_identifier")
}
