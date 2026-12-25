//! Name-based call resolution with Python scoping: same-file scope →
//! import binding (absolute and relative, packages via `__init__.py`,
//! re-exports) → `self`/`cls` methods → a method name unique in the
//! project. Never guesses: several candidates leave a call unresolved.
//! Modules outside the project (stdlib, packages) are external: their
//! calls drop. Without a language server, duck-typed method calls on
//! unknown receivers stay unresolved by design.

use super::SymbolIndex;
use crate::analyzers::{CallSite, CalleeExpr, DefinedSymbol, ImportBinding, Receiver};
use crate::model::{Language, NodeKind};

/// The target of a Python call site, if one can be told.
pub(super) fn resolve_site(site: &CallSite, index: &SymbolIndex) -> Option<String> {
    let caller = Caller {
        index,
        symbol: index.get(&site.caller_id)?,
    };
    resolve_from(site, caller)
}

fn resolve_from(site: &CallSite, caller: Caller) -> Option<String> {
    let index = caller.index;
    let target = match &site.callee {
        CalleeExpr::Plain { name } => caller.plain(name),
        CalleeExpr::Path { segments } => caller.path(segments),
        CalleeExpr::Method {
            receiver: Receiver::SelfValue,
            name,
        } => caller.own_method(name),
        CalleeExpr::Method {
            receiver: Receiver::Other,
            name,
        } => caller.any_method(name),
        _ => None,
    }?;
    Some(index.instantiated(target).node.id.clone())
}

/// Methods of built-in types (lists, dicts, strings, files, sockets, …):
/// on a receiver of unknown type, a project method with one of these names
/// is no more likely the target than the built-in one.
const BUILTIN_METHODS: &[&str] = &[
    "append",
    "extend",
    "insert",
    "remove",
    "pop",
    "clear",
    "copy",
    "sort",
    "reverse",
    "index",
    "count",
    "get",
    "set",
    "setdefault",
    "update",
    "items",
    "keys",
    "values",
    "add",
    "discard",
    "union",
    "join",
    "split",
    "rsplit",
    "strip",
    "lstrip",
    "rstrip",
    "replace",
    "format",
    "startswith",
    "endswith",
    "lower",
    "upper",
    "title",
    "encode",
    "decode",
    "find",
    "read",
    "readline",
    "readlines",
    "write",
    "writelines",
    "close",
    "flush",
    "seek",
    "open",
    "send",
    "recv",
    "connect",
    "bind",
    "listen",
    "accept",
    "submit",
    "result",
    "cancel",
    "run",
    "start",
    "stop",
    "wait",
    "acquire",
    "release",
    "put",
    "fetch",
    "next",
    "match",
    "search",
    "group",
    "dump",
    "dumps",
    "load",
    "loads",
    "info",
    "debug",
    "warning",
    "error",
    "exception",
    "isoformat",
    "strftime",
    "total_seconds",
    "mkdir",
    "exists",
    "unlink",
    "resolve",
];

/// Imports may lead to further imports; stop after this many hops.
const MAX_HOPS: usize = 6;

struct Caller<'a> {
    index: &'a SymbolIndex,
    symbol: &'a DefinedSymbol,
}

/// How an import lookup ended.
enum Found<'a> {
    Symbol(&'a DefinedSymbol),
    /// The name leads out of the project (stdlib, a package): no edge.
    External,
    /// A module: the file that is it.
    Module(String),
    Unknown,
}

impl<'a> Caller<'a> {
    fn file(&self) -> &'a str {
        &self.symbol.node.file_path
    }

    /// `name(..)`: declared in scope, else imported. Python has no implicit
    /// project-wide scope: builtins and unknown names stay unresolved.
    fn plain(&self, name: &str) -> Option<&'a DefinedSymbol> {
        if let Some(found) = self.in_scope(name) {
            return Some(found);
        }
        let binding = binding(self.index, self.file(), name)?;
        match follow(self.index, self.file(), binding, 0) {
            Found::Symbol(s) => Some(s),
            _ => None,
        }
    }

    /// Callable ownerless symbols named `name` in the caller's file that are
    /// in scope at the call: declared in the caller (or a function enclosing
    /// it), else at the top level. The innermost scope wins.
    fn in_scope(&self, name: &str) -> Option<&'a DefinedSymbol> {
        let candidates: Vec<_> = self
            .index
            .in_file(self.file(), name)
            .into_iter()
            .filter(|s| is_callable(s))
            .collect();
        let mut scope = Some(self.symbol);
        while let Some(function) = scope {
            let declared_here: Vec<_> = candidates
                .iter()
                .copied()
                .filter(|s| s.enclosing_fn.as_deref() == Some(function.node.id.as_str()))
                .collect();
            if !declared_here.is_empty() {
                return only(declared_here);
            }
            scope = function
                .enclosing_fn
                .as_deref()
                .and_then(|id| self.index.get(id));
        }
        only(
            candidates
                .into_iter()
                .filter(|s| s.enclosing_fn.is_none())
                .collect(),
        )
    }

    /// `a.b.name(..)`: a module's export (through the longest imported
    /// module prefix), a class's method, else a method of an unknown receiver.
    fn path(&self, segments: &[String]) -> Option<&'a DefinedSymbol> {
        let (name, objects) = segments.split_last()?;
        // `import a.b.c` (or `import a.b as c`) then `a.b.c.f()` / `c.f()`.
        for len in (1..=objects.len()).rev() {
            let module = objects[..len].join(".");
            let Some(binding) = binding(self.index, self.file(), &module) else {
                continue;
            };
            let found = follow(self.index, self.file(), binding, 0);
            // The rest of the chain: submodules, then a class and its method.
            return self.member_chain(found, &objects[len..], name);
        }
        if let [object] = objects {
            if let Some(class) = self.in_scope(object) {
                return self.method_of(class, name);
            }
            return self.any_method(name);
        }
        // `obj.attr.method()`: an attribute of unknown type.
        self.any_method(name)
    }

    fn member_chain(
        &self,
        found: Found<'a>,
        rest: &[String],
        name: &str,
    ) -> Option<&'a DefinedSymbol> {
        match (found, rest) {
            (Found::Module(file), []) => match export(self.index, &file, name, 0) {
                Found::Symbol(s) => Some(s),
                _ => None,
            },
            (Found::Module(file), [first, more @ ..]) => {
                // A submodule, or a class exported by the module.
                match export(self.index, &file, first, 0) {
                    Found::Symbol(class) if more.is_empty() => self.method_of(class, name),
                    _ => {
                        let sub = submodule(self.index, &file, first)?;
                        self.member_chain(Found::Module(sub), more, name)
                    }
                }
            }
            (Found::Symbol(class), []) => self.method_of(class, name),
            _ => None,
        }
    }

    fn method_of(&self, class: &DefinedSymbol, name: &str) -> Option<&'a DefinedSymbol> {
        if class.node.kind != NodeKind::Class {
            return None;
        }
        self.index.member(&class.node.id, name)
    }

    /// `self.name()` / `cls.name()`: a method of the class the caller
    /// belongs to (also from a function nested in one of its methods).
    fn own_method(&self, name: &str) -> Option<&'a DefinedSymbol> {
        let mut scope = Some(self.symbol);
        while let Some(function) = scope {
            if function.owner.is_some() {
                let parent = self.index.get(function.node.parent_id.as_deref()?)?;
                let class = if parent
                    .node
                    .python
                    .as_ref()
                    .is_some_and(|facts| facts.is_property)
                {
                    self.index.get(parent.node.parent_id.as_deref()?)?
                } else {
                    parent
                };
                return self.index.member(&class.node.id, name);
            }
            scope = function
                .enclosing_fn
                .as_deref()
                .and_then(|id| self.index.get(id));
        }
        None
    }

    /// `x.name()` on a receiver of unknown type: the only Python method
    /// with that name in the project.
    fn any_method(&self, name: &str) -> Option<&'a DefinedSymbol> {
        if BUILTIN_METHODS.contains(&name) || (name.starts_with("__") && name.ends_with("__")) {
            return None;
        }
        let methods: Vec<_> = self
            .index
            .by_name(name)
            .into_iter()
            .filter(|s| s.node.kind == NodeKind::Method && s.node.language == Language::Python)
            .collect();
        only(methods)
    }
}

/// The binding of local name `name` in `file`, if it imports one.
fn binding<'a>(index: &'a SymbolIndex, file: &str, name: &str) -> Option<&'a ImportBinding> {
    index
        .file_scope(file)?
        .imports
        .iter()
        .find(|b| b.local_name == name && b.local_name != "*")
}

/// What an import binding in `from_file` brings in.
fn follow<'a>(
    index: &'a SymbolIndex,
    from_file: &str,
    binding: &ImportBinding,
    hops: usize,
) -> Found<'a> {
    let [module, imported] = binding.path.as_slice() else {
        return Found::Unknown;
    };
    let Some(file) = resolve_module(index, from_file, module) else {
        return if module.starts_with('.') {
            Found::Unknown
        } else {
            Found::External
        };
    };
    if imported == "*" {
        return Found::Module(file);
    }
    match export(index, &file, imported, hops + 1) {
        Found::Unknown => match submodule(index, &file, imported) {
            // `from pkg import submodule`.
            Some(sub) => Found::Module(sub),
            None => Found::Unknown,
        },
        found => found,
    }
}

/// The project symbol `file` exports as `name`: declared there, imported
/// (a re-export), or brought in by `from x import *`.
fn export<'a>(index: &'a SymbolIndex, file: &str, name: &str, hops: usize) -> Found<'a> {
    if hops > MAX_HOPS {
        return Found::Unknown;
    }
    let Some(scope) = index.file_scope(file) else {
        return Found::Unknown;
    };
    let declared: Vec<_> = index
        .in_file(file, name)
        .into_iter()
        .filter(|s| s.enclosing_fn.is_none() && is_callable(s))
        .collect();
    if let Some(found) = only(declared) {
        return Found::Symbol(found);
    }
    if let Some(binding) = binding(index, file, name) {
        return follow(index, file, binding, hops);
    }
    for star in scope.imports.iter().filter(|b| b.local_name == "*") {
        let [module, _] = star.path.as_slice() else {
            continue;
        };
        if let Some(target) = resolve_module(index, file, module)
            && let found @ Found::Symbol(_) = export(index, &target, name, hops + 1)
        {
            return found;
        }
    }
    Found::Unknown
}

/// The file of the submodule `name` of the package whose `__init__.py` (or
/// module file) is `file`.
fn submodule(index: &SymbolIndex, file: &str, name: &str) -> Option<String> {
    let dir = file.strip_suffix("/__init__.py")?;
    let dir = if dir == "__init__.py" { "" } else { dir };
    module_file(index, dir, &[name])
}

/// The analyzed file the module `base/<parts>` is: `<parts>.py` or the
/// package `<parts>/__init__.py`.
fn module_file(index: &SymbolIndex, base: &str, parts: &[&str]) -> Option<String> {
    let joined = parts.join("/");
    let path = match (base.is_empty(), joined.is_empty()) {
        (true, _) => joined,
        (false, true) => base.to_string(),
        (false, false) => format!("{base}/{joined}"),
    };
    let candidates = if path.is_empty() {
        vec!["__init__.py".to_string()]
    } else {
        vec![format!("{path}.py"), format!("{path}/__init__.py")]
    };
    candidates.into_iter().find(|c| index.has_file(c))
}

/// The analyzed file a module names, seen from `from_file`. Relative
/// modules (`.`, `..pkg`) count from the importing file's package. Absolute
/// ones are tried from the project root and from each folder above the
/// importing file and its `src` (package roots, `src/` layouts), nearest
/// first.
fn resolve_module(index: &SymbolIndex, from_file: &str, module: &str) -> Option<String> {
    let dir: Vec<&str> = {
        let mut parts: Vec<&str> = from_file.split('/').collect();
        parts.pop();
        parts
    };
    let dots = module.chars().take_while(|c| *c == '.').count();
    let rest = &module[dots..];
    let parts: Vec<&str> = rest.split('.').filter(|p| !p.is_empty()).collect();
    if dots > 0 {
        let up = dots - 1;
        let base = dir.get(..dir.len().checked_sub(up)?)?.join("/");
        return module_file(index, &base, &parts);
    }
    if parts.is_empty() {
        return None;
    }
    for depth in (0..=dir.len()).rev() {
        let base = dir[..depth].join("/");
        if let Some(found) = module_file(index, &base, &parts) {
            return Some(found);
        }
        let src = if base.is_empty() {
            "src".to_string()
        } else {
            format!("{base}/src")
        };
        if let Some(found) = module_file(index, &src, &parts) {
            return Some(found);
        }
    }
    None
}

/// What a name can call or construct: functions and classes.
fn is_callable(s: &DefinedSymbol) -> bool {
    matches!(s.node.kind, NodeKind::Function | NodeKind::Class)
}

fn only(candidates: Vec<&DefinedSymbol>) -> Option<&DefinedSymbol> {
    match candidates.as_slice() {
        [one] => Some(one),
        _ => None,
    }
}

/// Assignment-only modules exist only if an initializer calls project code.
/// Re-evaluate cached candidates since imported files may have changed.
pub(crate) fn finalize_startup(project: &mut crate::ProjectAnalysis, index: &mut SymbolIndex) {
    for file in &mut project.files {
        let Some((module, sites)) = &file.pending_python_init else {
            continue;
        };
        if sites.iter().any(|site| {
            resolve_from(
                site,
                Caller {
                    index,
                    symbol: module,
                },
            )
            .is_some()
        }) {
            index.add_symbol(module.clone());
            file.symbols.push(module.clone());
            file.call_sites.extend_from_slice(sites);
        }
    }
}
