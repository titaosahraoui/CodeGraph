//! Definitions: functions, methods and type containers, with qualified ids.

use crate::analyzers::{DefinedSymbol, TraitImpl};
use crate::model::{CodeNode, EntryKind, Language, NodeKind};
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
        prefix.push(segment);
        Self {
            prefix,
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
            self.push(item, name, NodeKind::Struct, scope, None);
        }
    }

    fn trait_block(&mut self, item: Node<'t>, scope: &Scope) {
        let Some(name) = self.name_of(item) else {
            return;
        };
        self.push(item, name, NodeKind::Trait, scope, None);
        if let Some(body) = item.child_by_field_name("body") {
            let mut inner = scope.nested(name.to_string());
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
        let segment = match &trait_name {
            Some(t) => format!("{owner}<{t}>"),
            None => owner.clone(),
        };
        let mut inner = scope.nested(segment);
        inner.owner = Some(owner);
        inner.trait_name = trait_name;
        self.items(body, &inner);
    }

    fn module(&mut self, item: Node<'t>, scope: &Scope) {
        // `mod foo;` has no body: its items live in another file.
        if let (Some(name), Some(body)) = (self.name_of(item), item.child_by_field_name("body")) {
            let mut inner = scope.nested(name.to_string());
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
        let symbol = DefinedSymbol {
            node: CodeNode {
                id: id.clone(),
                label: name.to_string(),
                kind,
                language: Language::Rust,
                file_path: self.rel_path.to_string(),
                parent_id: scope.enclosing_fn.clone(),
                line_range,
                is_entry_point: entry_kind.is_some(),
                entry_kind,
                display_label: None,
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
    /// this file: the one in the same module as the `impl`, else the only one
    /// with that name. Otherwise the method keeps its enclosing-fn parent, if any.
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
            .filter(|((s, _), _)| matches!(s.node.kind, NodeKind::Struct | NodeKind::Trait))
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
            // A method's scope is `<impl's module>.<Type or Type<Trait>>`.
            let impl_module = &prefix[..prefix.len().saturating_sub(1)];
            let named: Vec<&TypeDef> = types.iter().filter(|t| &t.name == owner).collect();
            let found = named.iter().find(|t| t.prefix == impl_module).or_else(|| {
                if named.len() == 1 {
                    named.first()
                } else {
                    None
                }
            });
            if let Some(t) = found {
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
