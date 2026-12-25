//! Definitions: functions, methods and type containers, with qualified ids.

use crate::analyzers::{DefinedSymbol, TraitImpl};
use crate::model::{
    CodeNode, EntryKind, Language, NodeKind, OwnerLabel, OwnerStatus, RustFacts, RustRow,
};
use std::collections::HashSet;
use tree_sitter::Node;

/// Each defined symbol, in source order, with the syntax node that defines
/// it; and every `impl Trait for Type` in the file.
pub(super) fn collect<'t>(
    rel_path: &str,
    source: &str,
    root: Node<'t>,
) -> (Vec<(DefinedSymbol, Node<'t>)>, Vec<TraitImpl>) {
    let mut collector = Collector {
        rel_path,
        source,
        out: Vec::new(),
        prefixes: Vec::new(),
        used_ids: HashSet::new(),
        trait_impls: Vec::new(),
    };
    collector.items(root, &Scope::default());
    collector.link_methods_to_types();
    (collector.out, collector.trait_impls)
}

/// Where an item sits.
#[derive(Clone, Default)]
struct Scope {
    /// Qualified-name segments of the enclosing scope (`inner`, `Foo<Display>`, `outer`).
    prefix: Vec<String>,
    label: String,
    parent: Option<String>,
    impl_type: Option<String>,
    trait_label: Option<String>,
    /// Owning type (or trait) name inside an `impl` or `trait` block.
    owner: Option<String>,
    /// Implemented trait inside an `impl Trait for Type` block.
    trait_name: Option<String>,
    /// Id of the enclosing function, for items nested in a function body.
    enclosing_fn: Option<String>,
    /// Inline `mod` names enclosing the item, outermost first.
    module: Vec<String>,
}

impl Scope {
    fn nested(&self, segment: String) -> Self {
        let mut prefix = self.prefix.clone();
        let label = if self.label.is_empty() {
            segment.clone()
        } else {
            format!("{}::{segment}", self.label)
        };
        prefix.push(segment);
        Self {
            prefix,
            label,
            parent: None,
            impl_type: None,
            trait_label: None,
            owner: None,
            trait_name: None,
            enclosing_fn: self.enclosing_fn.clone(),
            module: self.module.clone(),
        }
    }
}

struct Collector<'s, 't> {
    rel_path: &'s str,
    source: &'s str,
    out: Vec<(DefinedSymbol, Node<'t>)>,
    /// Scope prefix each symbol in `out` was defined in (parallel to `out`).
    prefixes: Vec<Vec<String>>,
    used_ids: HashSet<String>,
    trait_impls: Vec<TraitImpl>,
}

impl<'s, 't> Collector<'s, 't> {
    fn text(&self, node: Node) -> &'s str {
        &self.source[node.byte_range()]
    }

    fn name_of(&self, item: Node) -> Option<&'s str> {
        item.child_by_field_name("name").map(|n| self.text(n))
    }

    /// Visits the items directly inside `container`.
    fn items(&mut self, container: Node<'t>, scope: &Scope) {
        let mut cursor = container.walk();
        for item in container.named_children(&mut cursor) {
            self.item(item, scope);
        }
    }

    /// Handles `node` if it is an item; returns whether it was one.
    fn item(&mut self, node: Node<'t>, scope: &Scope) -> bool {
        match node.kind() {
            // Trait method declarations have no body but are still nodes.
            "function_item" | "function_signature_item" => self.function(node, scope),
            "struct_item" | "enum_item" => self.container(node, scope),
            "type_item" | "const_item" | "static_item" | "macro_definition" | "enum_variant" => {
                if let Some(name) = self.name_of(node).filter(|name| *name != "_") {
                    let kind = match node.kind() {
                        "type_item" => NodeKind::TypeAlias,
                        "macro_definition" => NodeKind::Macro,
                        _ => NodeKind::Value,
                    };
                    self.push(node, name, kind, scope, None);
                }
            }
            "closure_expression" | "async_block" => {
                let Some(name) = block_name(node, self.source) else {
                    return false;
                };
                let id = self.push(node, &name, NodeKind::Function, scope, None);
                let mut inner = scope.nested(name);
                inner.enclosing_fn = Some(id.clone());
                inner.parent = Some(id);
                self.nested_items(node, &inner);
            }
            "trait_item" => self.trait_block(node, scope),
            "impl_item" => self.impl_block(node, scope),
            "mod_item" => self.module(node, scope),
            _ => return false,
        }
        true
    }

    fn function(&mut self, item: Node<'t>, scope: &Scope) {
        let Some(name) = self.name_of(item) else {
            return;
        };
        let kind = match scope.owner {
            Some(_) => NodeKind::Method,
            None => NodeKind::Function,
        };
        // Only a file-top-level `main` is the program entry point.
        let is_program_main =
            kind == NodeKind::Function && scope.prefix.is_empty() && name == "main";
        let entry_kind = self
            .attribute_paths(item)
            .find_map(entry_kind_of_attribute)
            .or(is_program_main.then_some(EntryKind::Main));
        let id = self.push(item, name, kind, scope, entry_kind);
        if let Some(body) = item.child_by_field_name("body") {
            let mut inner = scope.nested(name.to_string());
            if let Some(trait_name) = &scope.trait_label {
                inner.label = format!("<{} as {trait_name}>::{name}", scope.label);
            }
            inner.parent = Some(id.clone());
            inner.enclosing_fn = Some(id);
            self.nested_items(body, &inner);
        }
    }

    /// Finds items anywhere inside a function body (blocks, branches,
    /// closures), without descending into the items themselves.
    fn nested_items(&mut self, node: Node<'t>, scope: &Scope) {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            if !self.item(child, scope) {
                self.nested_items(child, scope);
            }
        }
    }

    fn container(&mut self, item: Node<'t>, scope: &Scope) {
        if let Some(name) = self.name_of(item) {
            if item.kind() == "enum_item" {
                let id = self.push(item, name, NodeKind::Enum, scope, None);
                if let Some(body) = item.child_by_field_name("body") {
                    let mut inner = scope.nested(name.into());
                    inner.parent = Some(id);
                    inner.owner = Some(name.into());
                    self.items(body, &inner);
                }
            } else {
                self.push(item, name, NodeKind::Struct, scope, None);
            }
        }
    }

    fn trait_block(&mut self, item: Node<'t>, scope: &Scope) {
        let Some(name) = self.name_of(item) else {
            return;
        };
        let id = self.push(item, name, NodeKind::Trait, scope, None);
        if let Some(body) = item.child_by_field_name("body") {
            let mut inner = scope.nested(name.to_string());
            inner.parent = Some(id);
            inner.owner = Some(name.to_string());
            self.items(body, &inner);
        }
    }

    fn impl_block(&mut self, item: Node<'t>, scope: &Scope) {
        let (Some(ty), Some(body)) = (
            item.child_by_field_name("type"),
            item.child_by_field_name("body"),
        ) else {
            return;
        };
        let owner = self.type_name(ty);
        let trait_name = item.child_by_field_name("trait").map(|t| self.type_name(t));
        if let Some(t) = &trait_name {
            self.trait_impls.push(TraitImpl {
                type_name: owner.clone(),
                trait_name: t.clone(),
            });
        }
        let trait_label = item
            .child_by_field_name("trait")
            .map(|t| self.generic_name(t, item, true));
        let type_label = self.generic_name(ty, item, false);
        let segment = match &trait_label {
            Some(t) => format!("{type_label}<{t}>"),
            None => type_label.clone(),
        };
        let mut inner = scope.nested(segment);
        inner.label = scope.nested(type_label).label;
        inner.impl_type = Some(self.text(ty).to_owned());
        inner.trait_label = trait_label;
        inner.owner = Some(owner);
        inner.trait_name = trait_name;
        self.items(body, &inner);
    }

    fn module(&mut self, item: Node<'t>, scope: &Scope) {
        // `mod foo;` has no body: its items live in another file.
        if let (Some(name), Some(body)) = (self.name_of(item), item.child_by_field_name("body")) {
            let mut inner = scope.nested(name.to_string());
            inner.parent = Some(self.push(item, name, NodeKind::Module, scope, None));
            inner.module.push(name.to_string());
            self.items(body, &inner);
        }
    }

    /// Paths of the outer attributes on `item` (`tokio::main`, `get`, …),
    /// nearest first. Comments between attributes and the item are skipped.
    fn attribute_paths(&self, item: Node<'t>) -> impl Iterator<Item = &'s str> {
        let source = self.source;
        std::iter::successors(item.prev_named_sibling(), |n| n.prev_named_sibling())
            .filter(|n| !matches!(n.kind(), "line_comment" | "block_comment"))
            .map_while(move |n| {
                if n.kind() != "attribute_item" {
                    return None;
                }
                let attribute = n.named_child(0).filter(|a| a.kind() == "attribute")?;
                let path = attribute.named_child(0)?;
                Some(&source[path.byte_range()])
            })
    }

    /// The bare name of a type: `W<T>` → `W`, `crate::m::Z` → `Z`,
    /// `&'a Foo` → `Foo`, `dyn Tr` → `Tr`. Types without a name (slices,
    /// tuples, …) keep their source text, minus whitespace.
    fn type_name(&self, ty: Node) -> String {
        let inner = match ty.kind() {
            "generic_type" | "reference_type" | "pointer_type" => ty.child_by_field_name("type"),
            "dynamic_type" | "abstract_type" => ty.child_by_field_name("trait"),
            "scoped_type_identifier" => ty.child_by_field_name("name"),
            _ => None,
        };
        match inner {
            Some(inner) => self.type_name(inner),
            None => self.text(ty).split_whitespace().collect(),
        }
    }

    fn generic_name(&self, ty: Node, item: Node, keep_parameters: bool) -> String {
        let mut name = self.type_name(ty);
        if let Some(args) = ty.child_by_field_name("type_arguments") {
            let mut cursor = args.walk();
            let params = item.child_by_field_name("type_parameters");
            let all_parameters = args.named_children(&mut cursor).all(|arg| {
                params.is_some_and(|p| {
                    let mut c = p.walk();
                    p.named_children(&mut c)
                        .any(|param| self.name_of(param) == Some(self.text(arg)))
                })
            });
            if keep_parameters || !all_parameters {
                name.push_str(&self.text(args).split_whitespace().collect::<String>());
            }
        }
        name
    }

    /// Records a symbol and returns its id.
    fn push(
        &mut self,
        item: Node<'t>,
        name: &str,
        kind: NodeKind,
        scope: &Scope,
        entry_kind: Option<EntryKind>,
    ) -> String {
        let mut qualified = scope.prefix.clone();
        qualified.push(name.to_string());
        let line_range = (item.start_position().row + 1, item.end_position().row + 1);
        let mut id = format!("{}::{}", self.rel_path, qualified.join("."));
        // Collisions (repeated impl blocks, cfg variants): the later one is
        // disambiguated by its start line.
        if !self.used_ids.insert(id.clone()) {
            let base = format!("{id}@L{}", line_range.0);
            id = base.clone();
            // Several collisions on one line: number the rest.
            for n in 2.. {
                if self.used_ids.insert(id.clone()) {
                    break;
                }
                id = format!("{base}.{n}");
            }
        }
        let facts = facts(item, self.source, scope);
        let is_async = has_modifier(item, "async") || item.kind() == "async_block";
        let symbol = DefinedSymbol {
            node: CodeNode {
                id: id.clone(),
                label: name.to_string(),
                kind,
                language: Language::Rust,
                file_path: self.rel_path.to_string(),
                parent_id: scope.parent.clone().or_else(|| scope.enclosing_fn.clone()),
                owner_status: if scope.impl_type.is_some() {
                    Some(OwnerStatus::Unresolved)
                } else {
                    scope.parent.as_ref().map(|_| OwnerStatus::Resolved)
                },
                owner_candidates: Vec::new(),
                rust: Some(Box::new(facts)),
                line_range,
                is_entry_point: entry_kind.is_some(),
                entry_kind,
                display_label: (kind == NodeKind::Macro).then(|| format!("{name}!")),
                archetype: None,
                archetype_confidence: None,
                is_exported: None,
                is_default_export: None,
                is_async: Some(is_async),
                directive: None,
                is_ambient: None,
                summary: None,
                deprecated: None,
                signature: None,
                owner_label: (!scope.label.is_empty()).then(|| OwnerLabel {
                    label: scope.label.clone(),
                    kind: None,
                }),
                overload_count: None,
                hooks: Vec::new(),
                returns: None,
                events: Vec::new(),
                has_outgoing_traversable_edge: None,
                python: None,
            },
            name: name.to_string(),
            owner: scope.owner.clone(),
            trait_name: scope.trait_name.clone(),
            module: scope.module.clone(),
            enclosing_fn: scope.enclosing_fn.clone(),
        };
        self.out.push((symbol, item));
        self.prefixes.push(scope.prefix.clone());
        id
    }

    /// Parents each method to its owning type's node, when that node is in
    /// the same lexical scope. Project indexing follows imports afterwards.
    fn link_methods_to_types(&mut self) {
        struct TypeDef {
            name: String,
            prefix: Vec<String>,
            id: String,
        }
        let types: Vec<TypeDef> = self
            .out
            .iter()
            .zip(&self.prefixes)
            .filter(|((s, _), _)| {
                matches!(
                    s.node.kind,
                    NodeKind::Struct | NodeKind::Enum | NodeKind::TypeAlias | NodeKind::Trait
                )
            })
            .map(|((s, _), prefix)| TypeDef {
                name: s.name.clone(),
                prefix: prefix.clone(),
                id: s.node.id.clone(),
            })
            .collect();
        for ((symbol, _), prefix) in self.out.iter_mut().zip(&self.prefixes) {
            let Some(owner) = &symbol.owner else {
                continue;
            };
            if symbol.node.owner_status == Some(OwnerStatus::Resolved) {
                continue;
            }
            // A method's scope is `<impl's module>.<Type or Type<Trait>>`.
            let impl_module = &prefix[..prefix.len().saturating_sub(1)];
            let mut local = types
                .iter()
                .filter(|t| &t.name == owner && t.prefix == impl_module);
            if let (Some(t), None) = (local.next(), local.next()) {
                symbol.node.owner_status = Some(OwnerStatus::Resolved);
                symbol.node.parent_id = Some(t.id.clone());
            }
        }
    }
}

const ROUTE_ATTRIBUTES: &[&str] = &[
    "get", "post", "put", "delete", "patch", "head", "options", "route",
];

/// The entry kind an attribute path marks, if any. Route attributes may be
/// bare (`get`) or path-qualified (`actix_web::get`).
fn entry_kind_of_attribute(path: &str) -> Option<EntryKind> {
    match path {
        "tokio::main" | "actix_web::main" => Some(EntryKind::Main),
        "tauri::command" => Some(EntryKind::Command),
        "test" | "tokio::test" => Some(EntryKind::Test),
        _ => {
            let last = path.rsplit("::").next().unwrap_or(path);
            ROUTE_ATTRIBUTES.contains(&last).then_some(EntryKind::Route)
        }
    }
}

fn child<'t>(node: Node<'t>, kind: &str) -> Option<Node<'t>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).find(|n| n.kind() == kind)
}

fn has_modifier(item: Node, kind: &str) -> bool {
    let modifiers = child(item, "function_modifiers").unwrap_or(item);
    let mut cursor = modifiers.walk();
    modifiers.children(&mut cursor).any(|n| n.kind() == kind)
}

fn facts(item: Node, source: &str, scope: &Scope) -> RustFacts {
    let text = |n: Node| source[n.byte_range()].to_owned();
    let mut facts = RustFacts {
        visibility: child(item, "visibility_modifier").map(text),
        is_const: item.kind() == "const_item" || has_modifier(item, "const"),
        is_unsafe: has_modifier(item, "unsafe"),
        abi: child(item, "function_modifiers")
            .and_then(|m| child(m, "extern_modifier"))
            .map(text),
        trait_name: scope.trait_label.clone(),
        impl_type: scope.impl_type.clone(),
        row: match item.kind() {
            "enum_variant" => Some(RustRow::Variant),
            "const_item" if scope.owner.is_some() => Some(RustRow::AssociatedConstant),
            _ => None,
        },
        ..Default::default()
    };
    if let Some(first) = item
        .child_by_field_name("parameters")
        .and_then(|p| p.named_child(0))
    {
        if first.kind() == "self_parameter"
            || first
                .child_by_field_name("pattern")
                .is_some_and(|n| n.kind() == "self")
        {
            facts.receiver = Some(text(first));
        }
    }
    if matches!(item.kind(), "struct_item" | "enum_variant")
        && let Some(body) = item.child_by_field_name("body")
    {
        let mut cursor = body.walk();
        for (i, field) in body.named_children(&mut cursor).enumerate() {
            if field.kind() == "field_declaration" {
                facts.fields.push(text(field));
            } else if body.field_name_for_named_child(i as u32) == Some("type") {
                // In tuple structs visibility is a sibling of the field type.
                let start = field
                    .prev_named_sibling()
                    .filter(|prev| prev.kind() == "visibility_modifier")
                    .unwrap_or(field)
                    .start_byte();
                facts
                    .fields
                    .push(source[start..field.end_byte()].to_owned());
            }
        }
    }
    for ancestor in std::iter::successors(Some(item), |n| n.parent()) {
        for attr in std::iter::successors(ancestor.prev_named_sibling(), |n| n.prev_named_sibling())
            .filter(|n| !matches!(n.kind(), "line_comment" | "block_comment"))
            .take_while(|n| n.kind() == "attribute_item")
            .filter_map(|n| n.named_child(0))
        {
            match attr.named_child(0).map(text).as_deref() {
                Some("cfg") => facts.cfg.push(text(attr)),
                Some("derive") if ancestor == item => facts.derives.push(text(attr)),
                _ => {}
            }
        }
    }
    facts.cfg.reverse();
    facts
}

/// Only independently named, registered or scheduled blocks own calls.
pub(super) fn block_name(node: Node, source: &str) -> Option<String> {
    let parent = node.parent()?;
    if matches!(parent.kind(), "let_declaration" | "assignment_expression")
        && node.kind() == "closure_expression"
    {
        let binding = parent
            .child_by_field_name("pattern")
            .or_else(|| parent.child_by_field_name("left"))?;
        return (binding.kind() == "identifier").then(|| source[binding.byte_range()].to_owned());
    }
    if parent.kind() != "arguments" {
        return None;
    }
    let function = parent.parent()?.child_by_field_name("function")?;
    let callee = &source[function.byte_range()];
    match callee {
        "tokio::spawn" | "tokio::task::spawn" | "std::thread::spawn" | "thread::spawn" => {
            Some(format!("task ({callee})"))
        }
        _ if callee.starts_with("on_") && node.kind() == "closure_expression" => {
            Some(format!("callback ({callee})"))
        }
        _ => None,
    }
}
