//! Name-based call resolution with Rust scoping rules. Never guesses: more
//! than one candidate at a step leaves the call unresolved, except that a
//! single candidate in the caller's own file wins a tie. Calls into code
//! outside the project (std, third-party crates) are dropped.

use super::index::ModuleKey;
use super::{CallResolver, ResolvedCall, SymbolIndex};
use crate::analyzers::{CallSite, CalleeExpr, DefinedSymbol, Receiver};
use crate::model::{Language, NodeKind, Resolution};
use crate::walk::ProjectAnalysis;

pub struct HeuristicResolver;

impl CallResolver for HeuristicResolver {
    fn resolve(&self, project: &ProjectAnalysis, index: &SymbolIndex) -> Vec<ResolvedCall> {
        let mut out = Vec::new();
        for (file_idx, file) in project.files.iter().enumerate() {
            let resolve = match file.language {
                Language::Typescript => super::typescript::resolve_site,
                Language::Python => super::python::resolve_site,
                _ => resolve_site,
            };
            for (site_idx, site) in file.call_sites.iter().enumerate() {
                if let Some(target_id) = resolve(site, index) {
                    out.push(ResolvedCall {
                        file_idx,
                        site_idx,
                        target_id,
                        resolution: Resolution::Heuristic,
                        dispatch: false,
                    });
                }
            }
        }
        out
    }
}

fn resolve_site(site: &CallSite, index: &SymbolIndex) -> Option<String> {
    let caller = Caller::new(index, index.get(&site.caller_id)?);
    let target = match &site.callee {
        // `Self(..)`: the caller's own tuple struct.
        CalleeExpr::Plain { name } if name == "Self" => caller.own_type(),
        // A plain call names a function or a tuple struct.
        CalleeExpr::Plain { name } => caller.plain(name, |s| {
            matches!(s.node.kind, NodeKind::Function | NodeKind::Struct)
        }),
        CalleeExpr::Path { segments } => caller.path(segments),
        CalleeExpr::Method {
            receiver: Receiver::SelfValue,
            name,
        } => caller.own_method(name),
        CalleeExpr::Method {
            receiver: Receiver::Other,
            name,
        } => caller.any_method(name),
        CalleeExpr::StructLiteral { type_name } if type_name == "Self" => caller.own_type(),
        CalleeExpr::StructLiteral { type_name } => {
            caller.plain(type_name, |s| s.node.kind == NodeKind::Struct)
        }
        // Only front-end code invokes commands or uses TS syntactic/module targets.
        CalleeExpr::Command { .. } | CalleeExpr::Node { .. } | CalleeExpr::ModuleExport { .. } => {
            None
        }
    };
    target.map(|t| t.node.id.clone())
}

/// Functions and constructors the std prelude puts in scope everywhere: a
/// project item of the same name elsewhere is not what a bare call means.
const PRELUDE_FNS: &[&str] = &["drop", "Some", "Ok", "Err"];

/// Methods of common std types (`Vec`, `HashMap`, `String`, `str`,
/// `Option`, `Result`, iterators, slices) and of std traits. On a receiver
/// of unknown type, a project method with one of these names is no more
/// likely the target than the std one.
const STD_METHODS: &[&str] = &[
    // Collections.
    "push",
    "pop",
    "insert",
    "remove",
    "get",
    "get_mut",
    "contains",
    "contains_key",
    "len",
    "is_empty",
    "clear",
    "extend",
    "append",
    "drain",
    "entry",
    "or_insert",
    "or_insert_with",
    "or_default",
    "keys",
    "values",
    "values_mut",
    "first",
    "last",
    "split_at",
    "truncate",
    "retain",
    "sort",
    "sort_by",
    "sort_by_key",
    "dedup",
    "reverse",
    "join",
    "concat",
    "to_vec",
    "swap",
    "resize",
    "with_capacity",
    "capacity",
    "reserve",
    // Strings.
    "push_str",
    "as_str",
    "as_bytes",
    "trim",
    "split",
    "lines",
    "chars",
    "bytes",
    "starts_with",
    "ends_with",
    "replace",
    "to_lowercase",
    "to_uppercase",
    "parse",
    "find",
    "format",
    "write",
    "write_str",
    "write_all",
    "read",
    "read_to_string",
    "flush",
    // Option / Result.
    "unwrap",
    "expect",
    "unwrap_or",
    "unwrap_or_else",
    "unwrap_or_default",
    "ok",
    "err",
    "ok_or",
    "ok_or_else",
    "map",
    "map_err",
    "and_then",
    "or_else",
    "is_some",
    "is_none",
    "is_ok",
    "is_err",
    "as_ref",
    "as_mut",
    "as_deref",
    "take",
    "replace_with",
    "filter",
    // Iterators.
    "iter",
    "iter_mut",
    "into_iter",
    "next",
    "collect",
    "for_each",
    "filter_map",
    "flat_map",
    "fold",
    "any",
    "all",
    "count",
    "sum",
    "max",
    "min",
    "max_by_key",
    "min_by_key",
    "zip",
    "enumerate",
    "rev",
    "skip",
    "chain",
    "cloned",
    "copied",
    "position",
    "peekable",
    "inspect",
    "take_while",
    "skip_while",
    "windows",
    "chunks",
    // Std traits.
    "clone",
    "to_string",
    "to_owned",
    "into",
    "try_into",
    "from",
    "default",
    "eq",
    "cmp",
    "partial_cmp",
    "hash",
    "fmt",
    "borrow",
    "borrow_mut",
    "deref",
    "drop",
    "lock",
    "send",
    "recv",
    "spawn",
    "poll",
    "build",
    "new",
];

/// Imports may name other imports; stop following them after this many hops.
const MAX_IMPORT_HOPS: usize = 4;

/// The calling function and the scope its calls are resolved in.
struct Caller<'a> {
    index: &'a SymbolIndex,
    symbol: &'a DefinedSymbol,
    /// The module the caller is declared in.
    module: ModuleKey,
}

impl<'a> Caller<'a> {
    fn new(index: &'a SymbolIndex, symbol: &'a DefinedSymbol) -> Self {
        Self {
            index,
            symbol,
            module: index.module_of(symbol),
        }
    }

    fn file(&self) -> &str {
        &self.symbol.node.file_path
    }

    /// Where the caller's paths are read from.
    fn scope(&self) -> Scope<'a> {
        Scope {
            module: self.module.clone(),
            file: &self.symbol.node.file_path,
        }
    }

    fn paths(&self) -> Paths<'a> {
        Paths { index: self.index }
    }

    /// `foo()` (or `Foo { .. }`), considering only symbols `accept` allows:
    /// same file → import binding → unique global match.
    fn plain(&self, name: &str, accept: fn(&DefinedSymbol) -> bool) -> Option<&'a DefinedSymbol> {
        let accepted = |found: Vec<&'a DefinedSymbol>| -> Vec<&'a DefinedSymbol> {
            found.into_iter().filter(|s| accept(s)).collect()
        };
        let local = accepted(self.same_file(name));
        if !local.is_empty() {
            return self.pick(local);
        }
        if let Some(found) = self.paths().imported(&self.scope(), name, &[], 0) {
            return self.pick(accepted(found));
        }
        if PRELUDE_FNS.contains(&name) {
            return None;
        }
        // Items of the caller's own file were judged by scope above: any
        // left are out of scope (e.g. private to an inline `mod`).
        let global = self
            .index
            .by_name(name)
            .into_iter()
            .filter(|s| s.owner.is_none() && s.enclosing_fn.is_none())
            .filter(|s| s.node.language == Language::Rust)
            .filter(|s| s.node.file_path != self.file())
            .collect();
        self.pick(accepted(global))
    }

    /// `x.name()` on a receiver of unknown type: the only method with that
    /// name in the project. A trait's declaration stands for its impls.
    fn any_method(&self, name: &str) -> Option<&'a DefinedSymbol> {
        // The receiver may well be a std type: ambiguous, so never guess.
        if STD_METHODS.contains(&name) {
            return None;
        }
        let methods: Vec<_> = self
            .index
            .by_name(name)
            .into_iter()
            .filter(|s| s.owner.is_some() && s.node.language == Language::Rust)
            .collect();
        let declarations: Vec<_> = methods
            .iter()
            .copied()
            .filter(|m| self.declared_by_trait(m))
            .collect();
        if let [declaration] = declarations.as_slice() {
            let trait_name = declaration.owner.as_deref();
            let all_impls_of_it = methods
                .iter()
                .all(|m| m.node.id == declaration.node.id || m.trait_name.as_deref() == trait_name);
            if all_impls_of_it {
                return Some(declaration);
            }
        }
        self.pick(methods)
    }

    /// Whether `method` is declared in a `trait` block (not an impl).
    fn declared_by_trait(&self, method: &DefinedSymbol) -> bool {
        method.trait_name.is_none()
            && method.owner.as_deref().is_some_and(|owner| {
                self.index
                    .by_name(owner)
                    .iter()
                    .any(|t| t.node.kind == NodeKind::Trait)
            })
    }

    /// Ownerless symbols named `name` in the caller's file that are in scope
    /// at the call: declared in the caller's function (or one enclosing it),
    /// else in the caller's module. The innermost scope wins.
    fn same_file(&self, name: &str) -> Vec<&'a DefinedSymbol> {
        let candidates = self.index.in_file(self.file(), name);
        let mut scope = Some(self.symbol);
        while let Some(function) = scope {
            let declared_here: Vec<_> = candidates
                .iter()
                .copied()
                .filter(|s| s.enclosing_fn.as_deref() == Some(function.node.id.as_str()))
                .collect();
            if !declared_here.is_empty() {
                return declared_here;
            }
            scope = function
                .enclosing_fn
                .as_deref()
                .and_then(|id| self.index.get(id));
        }
        candidates
            .into_iter()
            .filter(|s| s.enclosing_fn.is_none() && s.module == self.symbol.module)
            .collect()
    }

    /// `a::b::foo()`, `Type::assoc()` and `Self::assoc()`. `Type::new()`
    /// with no project `new` (e.g. one from `#[derive(new)]` or a macro)
    /// constructs the struct itself.
    fn path(&self, segments: &[String]) -> Option<&'a DefinedSymbol> {
        let target = if let [first, name] = segments
            && first == "Self"
        {
            self.own_method(name)
        } else {
            self.paths()
                .lookup(&self.scope(), segments, 0)
                .and_then(|found| self.pick(found))
        };
        match segments.split_last() {
            Some((last, type_path)) if target.is_none() && last == "new" => {
                self.constructed_struct(type_path)
            }
            _ => target,
        }
    }

    /// The struct a `type_path::new()` call constructs.
    fn constructed_struct(&self, type_path: &[String]) -> Option<&'a DefinedSymbol> {
        let found = match type_path {
            [only] if only == "Self" => vec![self.own_type()?],
            _ => self.paths().lookup(&self.scope(), type_path, 0)?,
        };
        let structs = found
            .into_iter()
            .filter(|s| s.node.kind == NodeKind::Struct)
            .collect();
        self.pick(structs)
    }

    /// `self.name()` / `Self::name()`: a method of the caller's own type,
    /// inherent methods first, else a method of a trait the type implements.
    fn own_method(&self, name: &str) -> Option<&'a DefinedSymbol> {
        let owner = self.symbol.owner.as_deref()?;
        let methods = methods_of_type(self.index, owner, self.own_type_id(), name);
        if !methods.is_empty() {
            return self.pick(prefer_inherent(methods));
        }
        let from_traits = self
            .index
            .traits_of(owner)
            .flat_map(|t| self.index.methods_of(t, name))
            .filter(|m| m.trait_name.is_none() && m.node.language == Language::Rust)
            .collect();
        self.pick(from_traits)
    }

    /// The node of the caller's own type, when its `impl` is in the same
    /// file as the type (only then are methods linked to their type).
    fn own_type_id(&self) -> Option<&'a str> {
        let parent = self.index.get(self.symbol.node.parent_id.as_deref()?)?;
        is_type(parent).then_some(parent.node.id.as_str())
    }

    /// `Self { .. }` / `Self(..)`: the caller's own type.
    fn own_type(&self) -> Option<&'a DefinedSymbol> {
        if let Some(id) = self.own_type_id() {
            return self.index.get(id);
        }
        let owner = self.symbol.owner.as_deref()?;
        let types = self
            .index
            .by_name(owner)
            .into_iter()
            .filter(|s| is_type(s) && s.node.language == Language::Rust)
            .collect();
        self.pick(types)
    }

    /// The only candidate, else the only one in the caller's file; `None`
    /// when there are zero or several (never guess).
    fn pick(&self, candidates: Vec<&'a DefinedSymbol>) -> Option<&'a DefinedSymbol> {
        if let [only] = candidates.as_slice() {
            return Some(only);
        }
        let mut local = candidates
            .into_iter()
            .filter(|s| s.node.file_path == self.file());
        match (local.next(), local.next()) {
            (Some(only), None) => Some(only),
            _ => None,
        }
    }
}

/// A place paths are read from: a module, and the file whose `use`
/// bindings are in scope there.
struct Scope<'a> {
    module: ModuleKey,
    file: &'a str,
}

/// Path lookup (`crate::a::b`, `self::`, `super::`, imports, `Type::f`).
struct Paths<'a> {
    index: &'a SymbolIndex,
}

impl<'a> Paths<'a> {
    /// Candidates for `segments` read from `scope`, or `None` when the path
    /// leads outside the project (std, third-party crates) or nowhere known.
    fn lookup(
        &self,
        scope: &Scope,
        segments: &[String],
        hops: usize,
    ) -> Option<Vec<&'a DefinedSymbol>> {
        let (first, rest) = segments.split_first()?;
        let (krate, here) = &scope.module;
        let crate_root = || (krate.clone(), Vec::new());
        match first.as_str() {
            "crate" => self.lookup_absolute(&crate_root(), rest, hops),
            "self" => self.lookup_absolute(&scope.module, rest, hops),
            "super" => {
                let mut module = here.clone();
                let mut rest = rest;
                module.pop()?;
                while let Some((next, tail)) = rest.split_first()
                    && next == "super"
                {
                    module.pop()?;
                    rest = tail;
                }
                self.lookup_absolute(&(krate.clone(), module), rest, hops)
            }
            _ => {
                if let Some(found) = self.imported(scope, first, rest, hops) {
                    return Some(found);
                }
                // Relative to the scope's module, else to the crate root
                // (where `mod` declarations bring modules into scope).
                [scope.module.clone(), crate_root()]
                    .iter()
                    .find(|base| self.names_something(base, first))
                    .and_then(|base| self.lookup_absolute(base, segments, hops))
            }
        }
    }

    /// Resolves `name` (followed by `rest`) through the `use` bindings of
    /// `scope`'s file. `None` when no binding has that local name.
    fn imported(
        &self,
        scope: &Scope,
        name: &str,
        rest: &[String],
        hops: usize,
    ) -> Option<Vec<&'a DefinedSymbol>> {
        if hops >= MAX_IMPORT_HOPS {
            return None;
        }
        let bindings: Vec<_> = self
            .index
            .file_scope(scope.file)?
            .imports
            .iter()
            .filter(|b| b.local_name == name)
            .collect();
        if bindings.is_empty() {
            return None;
        }
        // A binding exists: whatever it names decides, even if that is
        // outside the project (then nothing is found and the call drops).
        let mut found = Vec::new();
        for binding in bindings {
            let mut full = binding.path.clone();
            full.extend(rest.iter().cloned());
            found.extend(self.lookup(scope, &full, hops + 1).unwrap_or_default());
        }
        Some(found)
    }

    /// Whether `name` is a module or an item declared in `base`.
    fn names_something(&self, (krate, path): &ModuleKey, name: &str) -> bool {
        let mut module = path.clone();
        module.push(name.to_string());
        self.index.has_module(&(krate.clone(), module))
            || !self
                .index
                .in_module(&(krate.clone(), path.clone()), name)
                .is_empty()
    }

    /// `rest` read from inside `base`: `[.., m, item]` is an item of module
    /// `base::..::m` (declared there or re-exported by a `pub use`), and
    /// `[.., T, f]` is an associated function or method of type `T`.
    fn lookup_absolute(
        &self,
        base: &ModuleKey,
        rest: &[String],
        hops: usize,
    ) -> Option<Vec<&'a DefinedSymbol>> {
        let (name, modules) = rest.split_last()?;
        let mut path = base.1.clone();
        path.extend(modules.iter().cloned());
        let module = (base.0.clone(), path);
        if self.index.has_module(&module) {
            let declared = self.index.in_module(&module, name);
            if !declared.is_empty() {
                return Some(declared);
            }
            return Some(self.reexported(&module, name, hops));
        }
        self.type_member(&module, name)
    }

    /// `name` brought into `module` by a `use` in one of its files.
    fn reexported(&self, module: &ModuleKey, name: &str, hops: usize) -> Vec<&'a DefinedSymbol> {
        self.index
            .files_of(module)
            .flat_map(|file| {
                let scope = Scope {
                    module: module.clone(),
                    file,
                };
                self.imported(&scope, name, &[], hops).unwrap_or_default()
            })
            .collect()
    }

    /// `T::name` where `type_path` is `[.., T]`: a method or associated
    /// function of the type `T` declared in module `..`.
    fn type_member(
        &self,
        (krate, type_path): &ModuleKey,
        name: &str,
    ) -> Option<Vec<&'a DefinedSymbol>> {
        let (type_name, type_module) = type_path.split_last()?;
        let types: Vec<_> = self
            .index
            .in_module(&(krate.clone(), type_module.to_vec()), type_name)
            .into_iter()
            .filter(|s| is_type(s))
            .collect();
        let [ty] = types.as_slice() else {
            return (!types.is_empty()).then(Vec::new);
        };
        let methods = methods_of_type(self.index, type_name, Some(&ty.node.id), name);
        Some(prefer_inherent(methods))
    }
}

/// Methods named `name` of the type called `type_name`. When the type's node
/// is known (`type_id`), methods linked to a different type of the same name
/// are excluded: methods in the type's own file are linked to it, ones in
/// other files are only known by owner name.
fn methods_of_type<'a>(
    index: &'a SymbolIndex,
    type_name: &str,
    type_id: Option<&str>,
    name: &str,
) -> Vec<&'a DefinedSymbol> {
    let methods: Vec<_> = index
        .methods_of(type_name, name)
        .into_iter()
        .filter(|m| m.node.language == Language::Rust)
        .collect();
    let Some(type_id) = type_id else {
        return methods;
    };
    methods
        .into_iter()
        .filter(|m| {
            m.node
                .parent_id
                .as_deref()
                .is_none_or(|p| p == type_id || index.get(p).is_none_or(|parent| !is_type(parent)))
        })
        .collect()
}

/// Type declarations that a path segment before
/// `::` can name.
fn is_type(s: &DefinedSymbol) -> bool {
    matches!(
        s.node.kind,
        NodeKind::Struct | NodeKind::Enum | NodeKind::Trait | NodeKind::TypeAlias
    )
}

/// Inherent methods shadow trait methods of the same name.
fn prefer_inherent(methods: Vec<&DefinedSymbol>) -> Vec<&DefinedSymbol> {
    if methods.iter().any(|m| m.trait_name.is_none()) {
        methods
            .into_iter()
            .filter(|m| m.trait_name.is_none())
            .collect()
    } else {
        methods
    }
}

/// Relink on every analysis: a cached impl can outlive its defining file.
pub(super) fn link_owner(symbol: &mut DefinedSymbol, index: &SymbolIndex) {
    use crate::model::{OwnerCandidate, OwnerStatus};
    let Some(facts) = &symbol.node.rust else {
        return;
    };
    let (Some(written), Some(owner)) = (&facts.impl_type, &symbol.owner) else {
        return;
    };
    let path = written.split('<').next().unwrap_or_default();
    let segments: Vec<_> = if path.contains("::") {
        path.split("::").map(String::from).collect()
    } else {
        vec![owner.clone()]
    };
    let scope = Scope {
        module: index.module_of(symbol),
        file: &symbol.node.file_path,
    };
    let mut types: Vec<_> = Paths { index }
        .lookup(&scope, &segments, 0)
        .unwrap_or_default()
        .into_iter()
        .filter(|s| is_type(s))
        .collect();
    types.sort_by_key(|s| &s.node.id);
    types.dedup_by_key(|s| &s.node.id);
    if types.is_empty() && symbol.enclosing_fn.is_some() {
        return;
    }
    // Only classify a library owner on positive evidence. Missing project
    // imports and arbitrary unknown names remain unresolved.
    const BUILTINS: &[&str] = &[
        "std", "core", "alloc", "Vec", "String", "Option", "Result", "Box", "Cow", "u8", "u16",
        "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize", "str", "char",
        "bool", "f32", "f64",
    ];
    let library = BUILTINS.contains(&segments[0].as_str())
        || index
            .file_scope(&symbol.node.file_path)
            .is_some_and(|scope| {
                scope.imports.iter().any(|binding| {
                    binding.local_name == segments[0]
                        && binding
                            .path
                            .first()
                            .is_some_and(|s| matches!(s.as_str(), "std" | "core" | "alloc"))
                })
            });
    let node = &mut symbol.node;
    // Recompute the name even for cached impls whose old target disappeared.
    if let Some(label) = &mut node.owner_label {
        let args = label
            .label
            .find('<')
            .map(|pos| &label.label[pos..])
            .unwrap_or_default();
        let (name, kind) = match types.as_slice() {
            [target] => {
                let name = match &target.node.owner_label {
                    Some(prefix) => format!("{}::{}", prefix.label, target.name),
                    None => target.name.clone(),
                };
                (name, Some(target.node.kind))
            }
            _ => (segments.join("::"), None),
        };
        label.label = format!("{name}{args}");
        label.kind = kind;
    }
    node.owner_candidates.clear();
    node.parent_id = None;
    node.owner_status = Some(match types.as_slice() {
        [target] => {
            node.parent_id = Some(target.node.id.clone());
            OwnerStatus::Resolved
        }
        [] if library => OwnerStatus::Library,
        _ => {
            node.owner_candidates = types
                .iter()
                .map(|s| OwnerCandidate {
                    id: s.node.id.clone(),
                    file_path: s.node.file_path.clone(),
                    line: s.node.line_range.0,
                })
                .collect();
            OwnerStatus::Unresolved
        }
    });
}
