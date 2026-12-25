//! Static declaration facts. Never execute decorators or evaluate exports.
use super::text;
use crate::model::{Accessor, PythonClass, PythonFacts};
use std::collections::HashSet;
use tree_sitter::Node;

pub(super) fn decorators(source: &str, decorated: Option<Node>) -> Vec<String> {
    let Some(node) = decorated else { return vec![] };
    node.named_children(&mut node.walk())
        .filter(|n| n.kind() == "decorator")
        .map(|n| text(source, n).to_owned())
        .collect()
}

impl PythonFacts {
    pub(super) fn has(&self, name: &str) -> bool {
        self.decorators.iter().any(|d| {
            let path = d.trim_start_matches('@').split('(').next().unwrap().trim();
            path == name || matches!(path.split_once('.'), Some(("typing" | "typing_extensions" | "abc" | "dataclasses" | "builtins", n)) if n == name)
        })
    }
}

pub(super) fn declaration(decorators: Vec<String>) -> PythonFacts {
    let mut facts = PythonFacts {
        decorators,
        ..Default::default()
    };
    facts.is_abstract = facts.has("abstractmethod");
    facts.is_final = facts.has("final");
    facts.is_overload = facts.has("overload");
    facts
}

pub(super) fn accessor<'a>(name: &'a str, decorators: &'a [String]) -> Option<(&'a str, Accessor)> {
    decorators
        .iter()
        .find_map(|d| match d.trim_start_matches('@').trim() {
            "property" | "builtins.property" => Some((name, Accessor::Get)),
            path => {
                let (property, role) = path.rsplit_once('.')?;
                let role = match role {
                    "getter" => Accessor::Get,
                    "setter" => Accessor::Set,
                    "deleter" => Accessor::Delete,
                    _ => return None,
                };
                Some((property, role))
            }
        })
}

pub(super) fn specialization(
    source: &str,
    class: Node,
    facts: &PythonFacts,
) -> Option<PythonClass> {
    if facts.has("dataclass") {
        return Some(PythonClass::Dataclass);
    }
    let bases = class.child_by_field_name("superclasses")?;
    bases.named_children(&mut bases.walk()).find_map(|base| {
        let path = text(source, base).split('[').next()?.trim();
        match path.rsplit('.').next()? {
            "Enum" | "IntEnum" | "StrEnum" | "Flag" | "IntFlag" => Some(PythonClass::Enum),
            "ABC" | "ABCMeta" | "metaclass=ABCMeta" => Some(PythonClass::Abc),
            "Protocol" => Some(PythonClass::Protocol),
            "TypedDict" => Some(PythonClass::TypedDict),
            "BaseModel" | "RootModel" => Some(PythonClass::Pydantic),
            _ => None,
        }
    })
}

pub(super) fn yields(node: Node) -> bool {
    match node.kind() {
        "yield" => true,
        "function_definition" | "class_definition" | "lambda" => false,
        _ => node.named_children(&mut node.walk()).any(yields),
    }
}

pub(super) fn exports(source: &str, root: Node) -> Option<HashSet<String>> {
    let mut exports = None;
    for statement in root.named_children(&mut root.walk()) {
        if statement.kind() != "expression_statement" {
            continue;
        }
        let Some(item) = statement.named_child(0) else {
            continue;
        };
        if !item
            .child_by_field_name("left")
            .is_some_and(|n| text(source, n) == "__all__")
        {
            continue;
        }
        let right = item.child_by_field_name("right")?;
        if !matches!(right.kind(), "list" | "tuple" | "set") {
            return None;
        }
        let names = if item.kind() == "augmented_assignment" {
            exports.as_mut()?
        } else {
            exports.insert(HashSet::new())
        };
        for child in right.named_children(&mut right.walk()) {
            if child.kind() == "comment" {
                continue;
            }
            if child.kind() != "string" {
                return None;
            }
            names.insert(text(source, child).trim_matches(['\'', '"']).to_owned());
        }
    }
    exports
}
