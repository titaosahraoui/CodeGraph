//! Name-based call resolution with Rust scoping rules. Never guesses: more
//! than one candidate at a step leaves the call unresolved, except that a
//! single candidate in the caller's own file wins a tie. Calls into code
//! outside the project (std, third-party crates) are dropped.

use super::index::ModuleKey;
use super::{CallResolver, ResolvedCall, SymbolIndex};
use crate::analyzers::{
    CallSite, CalleeExpr, DefinedSymbol, Receiver, unwrap_rust_type_path,
};
use crate::model::{Language, NodeKind, Resolution};
use crate::walk::ProjectAnalysis;

pub struct HeuristicResolver;

impl CallResolver for HeuristicResolver {
    fn resolve(&self, project: &ProjectAnalysis, index: &SymbolIndex) -> Vec<ResolvedCall> {
        let mut out = Vec::new();
        for (file_idx, file) in project.files.iter().enumerate() {
            let resolved = |site: &CallSite| match file.language {
                Language::Typescript => super::typescript::resolve_site(site, index)
                    .map(|id| (id, Resolution::Heuristic)),
                Language::Python => super::python::resolve_site(site, index)
                    .map(|id| (id, Resolution::Heuristic)),
                Language::Rust => resolve_site(site, index),
            };
            for (site_idx, site) in file.call_sites.iter().enumerate() {
                if let Some((target_id, resolution)) = resolved(site) {
                    out.push(ResolvedCall {
                        file_idx,
                        site_idx,
                        target_id,
                        resolution,
                        dispatch: false,
                    });
                }
            }
        }
        out
    }
}

fn is_variant(s: &DefinedSymbol) -> bool {
    s.node.is_rust_variant()
}

fn is_plain_target(s: &DefinedSymbol) -> bool {
    matches!(s.node.kind, NodeKind::Function | NodeKind::Struct) || is_variant(s)
}

fn is_struct_literal_target(s: &DefinedSymbol) -> bool {
    s.node.kind == NodeKind::Struct || is_variant(s)
}

fn is_macro(s: &DefinedSymbol) -> bool {
    s.node.kind == NodeKind::Macro
}

fn resolve_site(site: &CallSite, index: &SymbolIndex) -> Option<(String, Resolution)> {
    let caller = Caller::new(index, index.get(&site.caller_id)?);
    let target = match &site.callee {
        // `Self(..)`: the caller's own tuple struct.
        CalleeExpr::Plain { name } if name == "Self" => caller.own_type_with_confidence(),
        // A plain call names a function, a tuple struct, or an imported enum variant.
        CalleeExpr::Plain { name } => caller.plain(name, is_plain_target),
        CalleeExpr::Path { segments } => caller.path(segments),
        CalleeExpr::Macro { segments } => caller.macro_call(segments),
        CalleeExpr::Method {
            receiver: Receiver::SelfValue,
            name,
        } => caller.own_method(name),
        CalleeExpr::Method {
            receiver: Receiver::SelfField { field },
            name,
        } => caller.self_field_method(field, name),
        CalleeExpr::Method {
            receiver:
                Receiver::Typed {
                    path,
                    only_if_struct,
                },
            name,
        } => caller.typed_method(path, *only_if_struct, name),
        CalleeExpr::Method {
            receiver: Receiver::Other,
            name,
        } => caller.any_method(name).map(|t| (t, Resolution::Heuristic)),
        CalleeExpr::StructLiteral { type_name } if type_name == "Self" => {
            caller.own_type_with_confidence()
        }
        CalleeExpr::StructLiteral { type_name } => caller.plain(type_name, is_struct_literal_target),
        // Only front-end code invokes commands or uses TS syntactic/module targets.
        CalleeExpr::Command { .. } | CalleeExpr::Node { .. } | CalleeExpr::ModuleExport { .. } => {
            None
        }
    };
    target.map(|(t, resolution)| (t.node.id.clone(), resolution))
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
    /// same file / import binding (`syntax`) → unique global match (`heuristic`).
    fn plain(
        &self,
        name: &str,
        accept: fn(&DefinedSymbol) -> bool,
    ) -> Option<(&'a DefinedSymbol, Resolution)> {
        let accepted = |found: Vec<&'a DefinedSymbol>| -> Vec<&'a DefinedSymbol> {
            found.into_iter().filter(|s| accept(s)).collect()
        };
        let local = accepted(self.same_file(name));
        if !local.is_empty() {
            return self.pick(local).map(|t| (t, Resolution::Syntax));
        }
        if let Some(found) = self.paths().imported(&self.scope(), name, &[], 0) {
            return self.pick(accepted(found)).map(|t| (t, Resolution::Syntax));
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
            .map(|t| (t, Resolution::Heuristic))
    }

    fn macro_call(&self, segments: &[String]) -> Option<(&'a DefinedSymbol, Resolution)> {
        match segments {
            [name] => self.plain(name, is_macro),
            _ => {
                let found = self
                    .paths()
                    .lookup(&self.scope(), segments, 0)?
                    .into_iter()
                    .filter(|s| is_macro(s))
                    .collect();
                self.pick(found).map(|t| (t, Resolution::Syntax))
            }
        }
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

    /// `a::b::foo()`, `Type::assoc()`, `Enum::Variant(..)` and `Self::assoc()`.
    /// `Type::new()` is strictly a call to `new`, never synthetic construction.
    fn path(&self, segments: &[String]) -> Option<(&'a DefinedSymbol, Resolution)> {
        if let [first, name] = segments
            && first == "Self"
        {
            return self.own_method(name);
        }
        let found = self.paths().lookup(&self.scope(), segments, 0)?;
        let target = self.pick(found)?;
        let resolution = if target.owner.is_some()
            && !is_variant(target)
            && target.node.parent_id.is_none()
        {
            Resolution::Heuristic
        } else {
            Resolution::Syntax
        };
        Some((target, resolution))
    }

    /// `self.field.method()`: follow one explicit field annotation on the
    /// caller's owning struct.
    fn self_field_method(
        &self,
        field: &str,
        name: &str,
    ) -> Option<(&'a DefinedSymbol, Resolution)> {
        let (owner, owner_conf) = self.own_type_with_confidence()?;
        let field_path = field_type_of(owner, field)?;
        let owner_scope = Scope {
            module: self.index.module_of(owner),
            file: &owner.node.file_path,
        };
        self.method_on_type_path(&field_path, false, name, &owner_scope, owner_conf)
    }

    /// `x.method()` where `x` has an explicit one-step type annotation or
    /// direct construction.
    fn typed_method(
        &self,
        path: &[String],
        only_if_struct: bool,
        name: &str,
    ) -> Option<(&'a DefinedSymbol, Resolution)> {
        self.method_on_type_path(path, only_if_struct, name, &self.scope(), Resolution::Syntax)
    }

    fn method_on_type_path(
        &self,
        path: &[String],
        only_if_struct: bool,
        name: &str,
        scope: &Scope,
        base_conf: Resolution,
    ) -> Option<(&'a DefinedSymbol, Resolution)> {
        if path.len() == 1 && path[0] == "Self" {
            return self.own_method(name);
        }
        if let Some(found) = self.paths().lookup(scope, path, 0) {
            let types: Vec<&'a DefinedSymbol> = if only_if_struct {
                found
                    .into_iter()
                    .filter_map(|s| {
                        if s.node.kind == NodeKind::Struct {
                            Some(s)
                        } else if is_variant(s) {
                            s.node
                                .parent_id
                                .as_deref()
                                .and_then(|id| self.index.get(id))
                        } else {
                            None
                        }
                    })
                    .collect()
            } else {
                found.into_iter().filter(|s| is_type(s)).collect()
            };
            if only_if_struct && types.is_empty() {
                // `let x = make_foo();` — not a struct or variant constructor;
                // never infer from a return value.
                return self.any_method(name).map(|t| (t, Resolution::Heuristic));
            }
            let ty = self.pick(types)?;
            return self.lookup_method_on_owner(
                &ty.name,
                Some(ty.node.id.as_str()),
                name,
                base_conf,
            );
        }
        if is_std_type_path(path) {
            return None;
        }
        if !only_if_struct
            && let [type_name] = path
        {
            let global_types: Vec<_> = self
                .index
                .by_name(type_name)
                .into_iter()
                .filter(|s| is_type(s) && s.node.language == Language::Rust)
                .collect();
            if !global_types.is_empty() {
                let ty = self.pick(global_types)?;
                return self.lookup_method_on_owner(
                    &ty.name,
                    Some(ty.node.id.as_str()),
                    name,
                    Resolution::Heuristic,
                );
            }
            return self.any_method(name).map(|t| (t, Resolution::Heuristic));
        }
        if only_if_struct {
            return self.any_method(name).map(|t| (t, Resolution::Heuristic));
        }
        None
    }

    fn lookup_method_on_owner(
        &self,
        owner: &str,
        owner_id: Option<&str>,
        name: &str,
        type_conf: Resolution,
    ) -> Option<(&'a DefinedSymbol, Resolution)> {
        let methods = methods_of_type(self.index, owner, owner_id, name);
        if !methods.is_empty() {
            let chosen = self.pick(prefer_inherent(methods))?;
            let owner_matches = owner_id.is_some() && chosen.node.parent_id.as_deref() == owner_id;
            let trait_ok = chosen
                .trait_name
                .as_deref()
                .is_none_or(|tr| self.trait_name_in_scope(tr));
            let conf = if type_conf == Resolution::Syntax && owner_matches && trait_ok {
                Resolution::Syntax
            } else {
                Resolution::Heuristic
            };
            return Some((chosen, conf));
        }
        let from_traits: Vec<_> = self
            .index
            .traits_of(owner)
            .flat_map(|t| self.index.methods_of(t, name))
            .filter(|m| m.trait_name.is_none() && m.node.language == Language::Rust)
            .collect();
        let chosen = self.pick(from_traits)?;
        let conf = if type_conf == Resolution::Syntax && owner_id.is_some() && self.trait_in_scope(chosen) {
            Resolution::Syntax
        } else {
            Resolution::Heuristic
        };
        Some((chosen, conf))
    }

    fn trait_name_in_scope(&self, trait_label: &str) -> bool {
        let raw = trait_label
            .split('<')
            .next()
            .unwrap_or(trait_label)
            .trim();
        let name = raw.rsplit("::").next().unwrap_or(raw);
        let in_file = self
            .same_file(name)
            .into_iter()
            .any(|s| s.node.kind == NodeKind::Trait);
        in_file
            || self
                .paths()
                .imported(&self.scope(), name, &[], 0)
                .is_some_and(|found| found.iter().any(|s| s.node.kind == NodeKind::Trait))
    }

    fn trait_in_scope(&self, method: &DefinedSymbol) -> bool {
        let Some(parent_id) = method.node.parent_id.as_deref() else {
            return false;
        };
        let Some(tr) = self.index.get(parent_id) else {
            return false;
        };
        tr.node.file_path == self.file()
            || self
                .paths()
                .imported(&self.scope(), &tr.name, &[], 0)
                .is_some_and(|found| found.iter().any(|s| s.node.id == tr.node.id))
    }

    /// `self.name()` / `Self::name()`: a method of the caller's own type,
    /// inherent methods first, else a method of a trait the type implements,
    /// else an enum variant for `Self::Variant(..)`.
    fn own_method(&self, name: &str) -> Option<(&'a DefinedSymbol, Resolution)> {
        let owner = self.symbol.owner.as_deref()?;
        let own_type_id = self.own_type_id();
        if let Some(found) =
            self.lookup_method_on_owner(owner, own_type_id, name, Resolution::Syntax)
        {
            return Some(found);
        }
        own_type_id
            .and_then(|id| self.index.get(id))
            .and_then(|ty| enum_variant(self.index, ty, name))
            .map(|variant| (variant, Resolution::Syntax))
    }

    /// The node of the caller's own type, when its `impl` is linked to it.
    fn own_type_id(&self) -> Option<&'a str> {
        let parent = self.index.get(self.symbol.node.parent_id.as_deref()?)?;
        is_type(parent).then_some(parent.node.id.as_str())
    }

    /// `Self { .. }` / `Self(..)`: the caller's own type with confidence.
    fn own_type_with_confidence(&self) -> Option<(&'a DefinedSymbol, Resolution)> {
        if let Some(id) = self.own_type_id() {
            return self.index.get(id).map(|t| (t, Resolution::Syntax));
        }
        let owner = self.symbol.owner.as_deref()?;
        let types = self
            .index
            .by_name(owner)
            .into_iter()
            .filter(|s| is_type(s) && s.node.language == Language::Rust)
            .collect();
        self.pick(types).map(|t| (t, Resolution::Heuristic))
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

    /// `T::name` where `type_path` is `[.., T]`: a method, associated
    /// function, or enum variant of the type `T` declared in module `..`.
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
        if !methods.is_empty() {
            return Some(prefer_inherent(methods));
        }
        if let Some(variant) = enum_variant(self.index, ty, name) {
            return Some(vec![variant]);
        }
        Some(Vec::new())
    }
}

fn enum_variant<'a>(
    index: &'a SymbolIndex,
    ty: &DefinedSymbol,
    name: &str,
) -> Option<&'a DefinedSymbol> {
    (ty.node.kind == NodeKind::Enum)
        .then(|| index.member(&ty.node.id, name))
        .flatten()
        .filter(|s| is_variant(s))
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

const STD_BUILTIN_TYPES: &[&str] = &[
    "std",
    "core",
    "alloc",
    "Vec",
    "String",
    "Option",
    "Result",
    "Box",
    "Arc",
    "Rc",
    "Cow",
    "Pin",
    "RefCell",
    "Cell",
    "Mutex",
    "RwLock",
    "HashMap",
    "BTreeMap",
    "HashSet",
    "BTreeSet",
    "VecDeque",
    "Path",
    "PathBuf",
    "OsStr",
    "OsString",
    "u8",
    "u16",
    "u32",
    "u64",
    "u128",
    "usize",
    "i8",
    "i16",
    "i32",
    "i64",
    "i128",
    "isize",
    "str",
    "char",
    "bool",
    "f32",
    "f64",
];

fn is_std_type_path(path: &[String]) -> bool {
    path.first()
        .is_some_and(|first| STD_BUILTIN_TYPES.contains(&first.as_str()))
}

fn strip_visibility(entry: &str) -> &str {
    let s = entry.trim();
    if let Some(after_pub) = s.strip_prefix("pub") {
        let rest = after_pub.trim_start();
        if let Some(after_paren) = rest.strip_prefix('(')
            && let Some(close) = after_paren.find(')')
        {
            return after_paren[close + 1..].trim_start();
        }
        if after_pub.starts_with(char::is_whitespace) {
            return rest;
        }
    }
    s
}

fn field_type_of(owner: &DefinedSymbol, field: &str) -> Option<Vec<String>> {
    let facts = owner.node.rust.as_deref()?;
    if let Ok(idx) = field.parse::<usize>() {
        let entry = facts.fields.get(idx)?;
        return unwrap_rust_type_path(strip_visibility(entry));
    }
    for entry in &facts.fields {
        let rest = strip_visibility(entry);
        if let Some((name, ty)) = rest.split_once(':')
            && name.trim() == field
        {
            return unwrap_rust_type_path(ty);
        }
    }
    None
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
